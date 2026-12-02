//! # Real-Time Whisper Speech-to-Text Engine
//!
//! Provides local, offline speech-to-text transcription powered by `whisper-rs`
//! (`whisper.cpp` GGML models) with Voice Activity Detection (VAD) silence
//! gating and automatic 16 kHz resampling.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Instant;

use regex::Regex;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState,
};

use crate::audio::vad::{VadConfig, VoiceActivityDetector};
use crate::audio::{AudioResampler, DEFAULT_SAMPLE_RATE};

#[derive(Error, Debug)]
pub enum SttError {
    #[error("Audio buffer was empty or contained no valid frames")]
    EmptyAudio,
    #[error("Acoustic analysis failed: {0}")]
    AnalysisFailed(String),
    #[error("Inference engine error: {0}")]
    InferenceError(String),
}

/// Active dictation formatting mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DictationMode {
    #[default]
    AutoPolish,
    Raw,
    Code,
    Formal,
}

impl DictationMode {
    pub fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "raw" => Self::Raw,
            "code" => Self::Code,
            "formal" => Self::Formal,
            _ => Self::AutoPolish,
        }
    }
}

/// Transcription result with latency telemetry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptionResult {
    pub text: String,
    pub raw_text: String,
    pub latency_ms: f64,
    pub speech_duration_sec: f64,
    pub confidence: f32,
    pub is_fallback: bool,
    #[serde(default)]
    pub detected_language: Option<String>,
    #[serde(default)]
    pub trimmed_speech_ms: u64,
}

/// Speech-to-Text Transcriber Engine backed by `whisper-rs`.
///
/// # Thread Safety
/// `SpeechToTextEngine` is `Send + Sync`: the loaded [`WhisperContext`] is shared via `Arc`,
/// and the reusable [`WhisperState`] cache is guarded by a [`Mutex`]. Concurrent [`Self::transcribe`]
/// calls check out the cached state before inference and release the mutex immediately, so
/// decoding runs lock-free and overlapping calls safely fall back to transient `ctx.create_state()`
/// allocations.
pub struct SpeechToTextEngine {
    mode: DictationMode,
    energy_threshold: f32,
    min_speech_duration_ms: u32,
    language: Option<String>,
    n_threads: Option<i32>,
    custom_dictionary: Vec<(String, String)>,
    context: Option<Arc<WhisperContext>>,
    model_path: Option<PathBuf>,
    /// Reusable `WhisperState` cached across consecutive `transcribe` calls to eliminate
    /// repeated KV-cache and spectrogram tensor allocations.
    ///
    /// `whisper_rs::WhisperState` implements `Send` and `Sync`, making `Mutex<Option<WhisperState>>`
    /// safe across threads. Cleared when loading a new model and never repopulated after errors.
    cached_state: Mutex<Option<WhisperState>>,
}

impl SpeechToTextEngine {
    /// Creates a new STT engine with default low-latency parameters and no model loaded.
    pub fn new() -> Self {
        Self {
            mode: DictationMode::AutoPolish,
            energy_threshold: 0.008,
            min_speech_duration_ms: 200,
            language: Some("en".to_string()),
            n_threads: None,
            custom_dictionary: Vec::new(),
            context: None,
            model_path: None,
            cached_state: Mutex::new(None),
        }
    }

    /// Loads a Whisper GGML `.bin` model from disk into memory.
    ///
    /// # Arguments
    /// * `path` - Filesystem path to the GGML `.bin` model file.
    ///
    /// # Edge Cases & Thread Safety
    /// - Preserves any currently loaded context, path, and cached [`WhisperState`] if file
    ///   validation or `WhisperContext::new_with_params` fails.
    /// - Clears `cached_state` after the new context loads so no stale state from a previous
    ///   model is reused.
    ///
    /// # Errors
    /// Returns [`SttError::InferenceError`] if the file does not exist, contains invalid UTF-8,
    /// or `whisper.cpp` fails to initialize the context.
    pub fn load_model(&mut self, path: &Path) -> Result<(), SttError> {
        if !path.exists() {
            return Err(SttError::InferenceError(format!(
                "Whisper GGML model file not found at '{}'",
                path.display()
            )));
        }

        let meta = std::fs::metadata(path).map_err(|e| {
            SttError::InferenceError(format!(
                "Failed to read Whisper model metadata '{}': {e}",
                path.display()
            ))
        })?;
        if meta.len() < 1024 {
            return Err(SttError::InferenceError(format!(
                "Whisper GGML model file '{}' is too small ({} bytes) or corrupted",
                path.display(),
                meta.len()
            )));
        }

        {
            use std::io::Read;
            let mut file = std::fs::File::open(path).map_err(|e| {
                SttError::InferenceError(format!(
                    "Failed to open Whisper model '{}': {e}",
                    path.display()
                ))
            })?;
            let mut magic = [0u8; 4];
            file.read_exact(&mut magic).map_err(|e| {
                SttError::InferenceError(format!(
                    "Failed to read Whisper model header '{}': {e}",
                    path.display()
                ))
            })?;
            let magic_le = u32::from_le_bytes(magic);
            // Valid GGML/GGMF/GGJT/GGUF headers
            let is_valid_magic = matches!(
                magic_le,
                0x67676d6c | 0x67676d66 | 0x67676d74 | 0x46554747
            ) || &magic == b"GGUF";
            if !is_valid_magic {
                return Err(SttError::InferenceError(format!(
                    "Invalid Whisper GGML/GGUF header in '{}' (corrupted or incomplete download)",
                    path.display()
                )));
            }
        }

        let path_str = path.to_str().ok_or_else(|| {
            SttError::InferenceError(format!(
                "Model path contains invalid UTF-8: '{}'",
                path.display()
            ))
        })?;

        let ctx_params = WhisperContextParameters::default();
        let ctx = WhisperContext::new_with_params(path_str, ctx_params).map_err(|e| {
            SttError::InferenceError(format!(
                "Failed to load Whisper GGML model '{}': {e}",
                path.display()
            ))
        })?;

        *self.cached_state.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.context = Some(Arc::new(ctx));
        self.model_path = Some(path.to_path_buf());
        Ok(())
    }

    /// Returns `true` if the loaded model file is large (> 250 MB), where continuous
    /// background streaming previews during recording would saturate CPU.
    pub fn is_heavy_model(&self) -> bool {
        self.model_path
            .as_ref()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len() > 250 * 1024 * 1024)
            .unwrap_or(false)
    }

    /// Returns `true` if a Whisper GGML model is currently loaded and ready for inference.
    pub fn is_model_loaded(&self) -> bool {
        self.context.is_some()
    }

    /// Returns the filesystem path of the currently loaded Whisper model, if any.
    pub fn model_path(&self) -> Option<&Path> {
        self.model_path.as_deref()
    }

    /// Sets the active dictation mode.
    pub fn set_mode(&mut self, mode: DictationMode) {
        self.mode = mode;
    }

    /// Current dictation mode.
    pub fn mode(&self) -> DictationMode {
        self.mode
    }

    /// Sets the RMS energy threshold for Voice Activity Detection (clamped `[0.0005, 0.25]`).
    pub fn set_energy_threshold(&mut self, threshold: f32) {
        self.energy_threshold = threshold.clamp(0.0005, 0.25);
    }

    /// Returns the configured VAD energy threshold.
    pub fn energy_threshold(&self) -> f32 {
        self.energy_threshold
    }

    /// Sets the Whisper decoding language (e.g. `Some("en")`, or `None` / `"auto"` for auto-detect).
    pub fn set_language(&mut self, language: Option<String>) {
        self.language = language.and_then(|l| {
            let trimmed = l.trim().to_lowercase();
            if trimmed.is_empty() || trimmed == "auto" {
                None
            } else {
                Some(trimmed)
            }
        });
    }

    /// Returns the configured decoding language (`None` = auto-detect).
    pub fn language(&self) -> Option<&str> {
        self.language.as_deref()
    }

    /// Overrides the CPU thread count used by `whisper.cpp` (clamped `1..=16`).
    pub fn set_n_threads(&mut self, threads: Option<i32>) {
        self.n_threads = threads.map(|t| t.clamp(1, 16));
    }

    /// Replaces the custom dictionary with `(pattern, replacement)` substitution pairs.
    pub fn set_custom_dictionary(&mut self, entries: Vec<(String, String)>) {
        self.custom_dictionary = entries;
    }

    /// Clears all entries from the custom dictionary.
    pub fn clear_custom_dictionary(&mut self) {
        self.custom_dictionary.clear();
    }

    /// Returns a read-only slice of the configured custom dictionary `(pattern, replacement)` pairs.
    pub fn custom_dictionary(&self) -> &[(String, String)] {
        &self.custom_dictionary
    }

    /// Fast sliding-window streaming preview used while recording is in progress.
    /// Returns `Ok(String::new())` cleanly when silent or before a Whisper model finishes loading.
    pub fn transcribe_streaming_preview(
        &self,
        samples: &[f32],
        sample_rate: u32,
        max_window_secs: f32,
        context_prompt: Option<&str>,
    ) -> Result<String, SttError> {
        if samples.is_empty() || sample_rate == 0 {
            return Ok(String::new());
        }
        let Some(ctx) = self.context.as_ref() else {
            return Ok(String::new());
        };

        let window_samples = ((sample_rate as f32) * max_window_secs.clamp(0.5, 12.0)) as usize;
        let windowed = if samples.len() > window_samples {
            &samples[samples.len() - window_samples..]
        } else {
            samples
        };

        let samples_16k: Cow<'_, [f32]> = if sample_rate == DEFAULT_SAMPLE_RATE {
            Cow::Borrowed(windowed)
        } else {
            Cow::Owned(resample_mono_to_16k(windowed, sample_rate)?)
        };

        let vad = VoiceActivityDetector::new(VadConfig {
            sample_rate: DEFAULT_SAMPLE_RATE,
            energy_threshold: self.energy_threshold,
            min_speech_ms: self.min_speech_duration_ms.min(160),
            ..Default::default()
        });
        let (trim_start, trim_end) = vad.trim_silence(&samples_16k);
        if trim_end <= trim_start {
            return Ok(String::new());
        }
        let speech_slice = &samples_16k[trim_start..trim_end];

        let mut state = match self
            .cached_state
            .try_lock()
            .ok()
            .and_then(|mut g| g.take())
        {
            Some(cached) => cached,
            None => ctx.create_state().map_err(|e| {
                SttError::InferenceError(format!("Failed to create Whisper preview state: {e}"))
            })?,
        };

        let n_threads = self
            .n_threads
            .unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map(|n| n.get().clamp(2, 6) as i32)
                    .unwrap_or(4)
            })
            .max(1);

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(self.language.as_deref());
        params.set_no_context(true);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        params.set_n_threads(n_threads);
        params.set_temperature_inc(0.0);
        params.set_suppress_blank(true);
        params.set_suppress_non_speech_tokens(true);
        if let Some(prompt) = context_prompt {
            let trimmed = prompt.trim();
            if !trimmed.is_empty() {
                params.set_initial_prompt(trimmed);
            }
        }

        state.full(params, speech_slice).map_err(|e| {
            SttError::InferenceError(format!("Whisper streaming preview failed: {e}"))
        })?;

        let num_segments = state.full_n_segments().unwrap_or(0);
        let mut segments = Vec::with_capacity(num_segments.max(0) as usize);
        for i in 0..num_segments {
            if let Ok(seg_text) = state.full_get_segment_text(i) {
                let trimmed = seg_text.trim();
                if !trimmed.is_empty() {
                    segments.push(trimmed.to_string());
                }
            }
        }

        if let Ok(mut guard) = self.cached_state.lock() {
            if guard.is_none() {
                *guard = Some(state);
            }
        }

        Ok(segments.join(" "))
    }

    /// Transcribes mono PCM audio samples into text using the loaded Whisper GGML model.
    ///
    /// # Arguments
    /// * `samples` - Mono PCM audio samples in `[-1.0, 1.0]`.
    /// * `sample_rate` - Sample rate of `samples` in Hz (resampled to 16 kHz if different).
    /// * `context_prompt` - Optional initial prompt / vocabulary bias for Whisper decoding.
    ///
    /// # Reliability Guarantees & Thread Safety
    /// - Trims leading/trailing dead air using dual-feature VAD (`VoiceActivityDetector`).
    /// - Returns empty text cleanly if `samples` contains insufficient voiced speech.
    /// - Returns [`SttError::EmptyAudio`] if `samples` is empty or `sample_rate == 0`.
    /// - Returns [`SttError::InferenceError`] if speech is detected but no model is loaded.
    /// - Reuses the cached [`WhisperState`] across calls without holding the cache mutex during
    ///   decoding; on inference or segment read failure, the state is dropped cleanly instead of
    ///   being returned to the cache.
    pub fn transcribe(
        &self,
        samples: &[f32],
        sample_rate: u32,
        context_prompt: Option<&str>,
    ) -> Result<TranscriptionResult, SttError> {
        let start = Instant::now();

        if samples.is_empty() || sample_rate == 0 {
            return Err(SttError::EmptyAudio);
        }

        let speech_duration_sec = samples.len() as f64 / sample_rate as f64;

        // 1. Resample to 16 kHz mono if needed (zero-copy when already 16 kHz)
        let samples_16k: Cow<'_, [f32]> = if sample_rate == DEFAULT_SAMPLE_RATE {
            Cow::Borrowed(samples)
        } else {
            Cow::Owned(resample_mono_to_16k(samples, sample_rate)?)
        };

        // 2. Dual-feature VAD gating & leading/trailing silence trimming
        let vad = VoiceActivityDetector::new(VadConfig {
            sample_rate: DEFAULT_SAMPLE_RATE,
            energy_threshold: self.energy_threshold,
            min_speech_ms: self.min_speech_duration_ms,
            ..Default::default()
        });
        let (trim_start, trim_end) = vad.trim_silence(&samples_16k);

        if trim_end <= trim_start {
            let elapsed = start.elapsed().as_secs_f64() * 1000.0;
            return Ok(TranscriptionResult {
                text: String::new(),
                raw_text: String::new(),
                latency_ms: elapsed,
                speech_duration_sec,
                confidence: 0.0,
                is_fallback: false,
                detected_language: None,
                trimmed_speech_ms: 0,
            });
        }

        let trimmed_slice = &samples_16k[trim_start..trim_end];
        let trimmed_speech_ms =
            ((trimmed_slice.len() as f64 / DEFAULT_SAMPLE_RATE as f64) * 1000.0).round() as u64;

        // 3. Ensure Whisper model is loaded
        let ctx = self.context.as_ref().ok_or_else(|| {
            SttError::InferenceError(
                "No Whisper GGML model loaded. Load a GGML model file before transcribing."
                    .to_string(),
            )
        })?;

        // 4. Reuse cached Whisper state (or allocate on cold start / concurrent overlap)
        let mut state = match self
            .cached_state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            Some(cached) => cached,
            None => ctx.create_state().map_err(|e| {
                SttError::InferenceError(format!("Failed to create Whisper inference state: {e}"))
            })?,
        };

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(self.language.as_deref());
        params.set_no_context(true);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);

        let n_threads = self.n_threads.unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(|n| n.get().clamp(2, 8) as i32)
                .unwrap_or(4)
        });
        params.set_n_threads(n_threads);
        params.set_temperature_inc(0.0);
        params.set_suppress_blank(true);
        params.set_suppress_non_speech_tokens(true);

        if let Some(prompt) = context_prompt {
            let trimmed = prompt.trim();
            if !trimmed.is_empty() {
                params.set_initial_prompt(trimmed);
            }
        }

        // 5. Run Whisper inference on silence-trimmed audio (on error, `state` drops cleanly)
        state.full(params, trimmed_slice).map_err(|e| {
            SttError::InferenceError(format!("Whisper inference failed: {e}"))
        })?;

        // 6. Extract segments, token probabilities, and detected language
        let num_segments = state.full_n_segments().map_err(|e| {
            SttError::InferenceError(format!("Failed to read Whisper segment count: {e}"))
        })?;

        let mut segments = Vec::with_capacity(num_segments.max(0) as usize);
        let mut token_prob_sum = 0.0f64;
        let mut token_prob_count = 0usize;

        for i in 0..num_segments {
            let seg_text = state.full_get_segment_text(i).map_err(|e| {
                SttError::InferenceError(format!("Failed to read Whisper segment {i}: {e}"))
            })?;
            let trimmed = seg_text.trim();
            if !trimmed.is_empty() {
                segments.push(trimmed.to_string());
            }

            if let Ok(n_tokens) = state.full_n_tokens(i) {
                for t in 0..n_tokens {
                    if let Ok(prob) = state.full_get_token_prob(i, t) {
                        if prob.is_finite() {
                            token_prob_sum += prob as f64;
                            token_prob_count += 1;
                        }
                    }
                }
            }
        }

        let detected_language = state
            .full_lang_id_from_state()
            .ok()
            .and_then(|id| whisper_rs::get_lang_str(id).map(str::to_string))
            .or_else(|| self.language.clone());

        let confidence = if token_prob_count > 0 {
            (token_prob_sum / token_prob_count as f64).clamp(0.0, 1.0) as f32
        } else {
            0.90
        };

        // Return healthy state to cache; drop if another concurrent call already refilled it.
        {
            let mut guard = self.cached_state.lock().unwrap_or_else(|e| e.into_inner());
            if guard.is_none() {
                *guard = Some(state);
            }
        }

        let raw_transcription = segments.join(" ");

        // 7. Post-apply mode adjustments and custom dictionary
        let formatted = self.apply_mode_formatting(&raw_transcription, self.mode);
        let final_text = self.apply_custom_dictionary(formatted);

        let elapsed = start.elapsed().as_secs_f64() * 1000.0;

        Ok(TranscriptionResult {
            text: final_text,
            raw_text: raw_transcription,
            latency_ms: elapsed,
            speech_duration_sec,
            confidence,
            is_fallback: false,
            detected_language,
            trimmed_speech_ms,
        })
    }

    /// Applies custom dictionary substitutions using word boundaries while skipping regex
    /// allocation when a pattern is absent from `final_text`.
    fn apply_custom_dictionary(&self, mut final_text: String) -> String {
        let lower_snapshot = final_text.to_lowercase();
        for (pattern, replacement) in &self.custom_dictionary {
            if pattern.is_empty() || !lower_snapshot.contains(&pattern.to_lowercase()) {
                continue;
            }
            let escaped = regex::escape(pattern);
            if let Ok(re) = Regex::new(&format!(r"(?i)\b{escaped}\b")) {
                final_text = re.replace_all(&final_text, replacement.as_str()).into_owned();
            }
        }
        final_text
    }

    /// Mode-based text transformations.
    fn apply_mode_formatting(&self, text: &str, mode: DictationMode) -> String {
        static FORMAL_CONTRACTIONS_RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)\b(can't|won't|doesn't|don't|it's)\b")
                .expect("valid formal contractions regex")
        });
        static CODE_FUNCTION_RE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)\bfunction\b").expect("valid code function regex"));
        static CODE_SEMICOLON_RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)\bsemi\s+colon\b").expect("valid code semicolon regex")
        });

        match mode {
            DictationMode::Raw => text.to_string(),
            DictationMode::Formal => FORMAL_CONTRACTIONS_RE
                .replace_all(text, |caps: &regex::Captures<'_>| {
                    let matched = &caps[0];
                    let base = if matched.eq_ignore_ascii_case("can't") {
                        "cannot"
                    } else if matched.eq_ignore_ascii_case("won't") {
                        "will not"
                    } else if matched.eq_ignore_ascii_case("doesn't") {
                        "does not"
                    } else if matched.eq_ignore_ascii_case("don't") {
                        "do not"
                    } else if matched.eq_ignore_ascii_case("it's") {
                        "it is"
                    } else {
                        return matched.to_string();
                    };
                    apply_case_pattern(matched, base)
                })
                .into_owned(),
            DictationMode::Code => {
                let with_fn = CODE_FUNCTION_RE.replace_all(text, "fn");
                CODE_SEMICOLON_RE.replace_all(&with_fn, ";").into_owned()
            }
            DictationMode::AutoPolish => text.to_string(),
        }
    }
}

/// Preserves ALL-CAPS or Title Case from `template` when expanding contractions in `Formal` mode.
fn apply_case_pattern(template: &str, replacement: &str) -> String {
    let mut has_alpha = false;
    let mut all_upper = true;
    for c in template.chars().filter(|c| c.is_alphabetic()) {
        has_alpha = true;
        if !c.is_uppercase() {
            all_upper = false;
            break;
        }
    }
    if has_alpha && all_upper {
        return replacement.to_uppercase();
    }
    if template.chars().next().is_some_and(|c| c.is_uppercase()) {
        let mut out = String::with_capacity(replacement.len());
        let mut chars = replacement.chars();
        if let Some(first) = chars.next() {
            for c in first.to_uppercase() {
                out.push(c);
            }
            out.push_str(chars.as_str());
        }
        return out;
    }
    replacement.to_string()
}

/// Resamples mono audio from `input_rate` Hz to 16,000 Hz using `AudioResampler`.
/// Pads the trailing partial chunk with zeros so no final speech frames are dropped.
fn resample_mono_to_16k(samples: &[f32], input_rate: u32) -> Result<Vec<f32>, SttError> {
    let chunk_size = 1024;
    let mut resampler = AudioResampler::new(input_rate, 1, chunk_size)
        .map_err(|e| SttError::AnalysisFailed(format!("Resampler init failed: {e}")))?;

    let expected_len = ((samples.len() as f64) * (DEFAULT_SAMPLE_RATE as f64 / input_rate as f64)).ceil() as usize;
    let mut output = Vec::with_capacity(expected_len + chunk_size);

    resampler
        .process_to_16k_mono(samples, &mut output)
        .map_err(|e| SttError::AnalysisFailed(format!("Resampling failed: {e}")))?;

    // Flush remaining frames in FIFO by padding with silence to complete one chunk
    let remaining = resampler.unconsumed_frames();
    if remaining > 0 {
        let needed = resampler.input_frames_next();
        if needed > remaining {
            let pad = vec![0.0f32; needed - remaining];
            resampler
                .process_to_16k_mono(&pad, &mut output)
                .map_err(|e| SttError::AnalysisFailed(format!("Resampler flush failed: {e}")))?;
        }
    }

    Ok(output)
}

impl Default for SpeechToTextEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stt_silence_detection() {
        let engine = SpeechToTextEngine::new();
        let silent = vec![0.0f32; 16000]; // 1s silence
        let res = engine.transcribe(&silent, 16000, None).unwrap();
        assert!(res.text.is_empty());
        assert!(!res.is_fallback);
    }

    #[test]
    fn test_stt_unloaded_model_returns_error() {
        let engine = SpeechToTextEngine::new();
        assert!(!engine.is_model_loaded());

        // Generate simulated voice waveform with 400Hz carrier
        let mut samples = Vec::with_capacity(24000); // 1.5s
        for i in 0..24000 {
            let t = i as f32 / 16000.0;
            let val = (2.0 * std::f32::consts::PI * 400.0 * t).sin() * 0.4;
            samples.push(val);
        }

        let err = engine.transcribe(&samples, 16000, None).unwrap_err();
        match err {
            SttError::InferenceError(msg) => {
                assert!(msg.contains("No Whisper GGML model loaded"));
                assert!(!msg.contains("Yap Hub"));
            }
            other => panic!("Expected SttError::InferenceError, got {other:?}"),
        }
    }

    #[test]
    fn test_stt_empty_audio_returns_error() {
        let engine = SpeechToTextEngine::new();
        let err = engine.transcribe(&[], 16000, None).unwrap_err();
        assert!(matches!(err, SttError::EmptyAudio));
    }

    #[test]
    fn test_stt_engine_send_sync_bounds() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<SpeechToTextEngine>();

        let engine = Arc::new(SpeechToTextEngine::new());
        let shared = Arc::clone(&engine);
        let handle = std::thread::spawn(move || {
            assert!(!shared.is_model_loaded());
            shared.mode()
        });
        assert_eq!(handle.join().unwrap(), DictationMode::AutoPolish);
    }

    #[test]
    fn test_load_model_missing_file_leaves_state_clean() {
        let mut engine = SpeechToTextEngine::new();
        let missing = Path::new("does_not_exist_whisper_ggml_model.bin");

        let err = engine.load_model(missing).unwrap_err();
        match err {
            SttError::InferenceError(msg) => {
                assert!(msg.contains("not found"), "Unexpected error message: {msg}");
            }
            other => panic!("Expected SttError::InferenceError, got {other:?}"),
        }

        assert!(!engine.is_model_loaded());
        assert!(engine.model_path().is_none());
        assert!(engine
            .cached_state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_none());
    }

    #[test]
    fn test_custom_dictionary_and_mode_formatting() {
        assert_eq!(DictationMode::from_str("raw"), DictationMode::Raw);
        assert_eq!(DictationMode::from_str("CODE"), DictationMode::Code);
        assert_eq!(DictationMode::from_str("formal"), DictationMode::Formal);
        assert_eq!(
            DictationMode::from_str("unknown"),
            DictationMode::AutoPolish
        );

        let mut engine = SpeechToTextEngine::new();
        assert!(engine.custom_dictionary().is_empty());

        // Mode formatting checks
        assert_eq!(
            engine.apply_mode_formatting("can't stop", DictationMode::Raw),
            "can't stop"
        );
        assert_eq!(
            engine.apply_mode_formatting(
                "I can't, won't, doesn't, don't think it's ready",
                DictationMode::Formal
            ),
            "I cannot, will not, does not, do not think it is ready"
        );
        assert_eq!(
            engine.apply_mode_formatting(
                "It's ready, DON'T touch rabbit's habit's",
                DictationMode::Formal
            ),
            "It is ready, DO NOT touch rabbit's habit's"
        );
        assert_eq!(
            engine.apply_mode_formatting("function main semi colon", DictationMode::Code),
            "fn main ;"
        );
        assert_eq!(
            engine.apply_mode_formatting("functionality", DictationMode::Code),
            "functionality"
        );
        assert_eq!(
            engine.apply_mode_formatting("functionality of function main", DictationMode::Code),
            "functionality of fn main"
        );
        assert_eq!(
            engine.apply_mode_formatting("hello world", DictationMode::AutoPolish),
            "hello world"
        );

        // Default SpeechToTextEngine::new() has an empty custom dictionary and performs no substitutions
        assert_eq!(
            engine.apply_custom_dictionary("try yap while yapping like a yapper".to_string()),
            "try yap while yapping like a yapper"
        );

        // Explicit custom dictionary substitutions when configured
        engine.set_custom_dictionary(vec![
            ("yap".to_string(), "Yap".to_string()),
            ("yapping".to_string(), "Yapping".to_string()),
            ("yapper".to_string(), "Yapper".to_string()),
        ]);
        assert_eq!(engine.custom_dictionary().len(), 3);
        let replaced =
            engine.apply_custom_dictionary("try yap while yapping like a yapper".to_string());
        assert_eq!(replaced, "try Yap while Yapping like a Yapper");

        // Guarded loop avoids allocating a new String when no pattern matches
        let unmodified_input = String::from("standard transcription without brand terms");
        let original_ptr = unmodified_input.as_ptr();
        let unmodified_output = engine.apply_custom_dictionary(unmodified_input);
        assert_eq!(unmodified_output, "standard transcription without brand terms");
        assert_eq!(unmodified_output.as_ptr(), original_ptr);

        // Clearing custom dictionary restores no-op behavior
        engine.clear_custom_dictionary();
        assert!(engine.custom_dictionary().is_empty());
        assert_eq!(
            engine.apply_custom_dictionary("try yap while yapping like a yapper".to_string()),
            "try yap while yapping like a yapper"
        );
    }

    #[test]
    fn test_stt_configuration_setters_and_streaming_preview_guard() {
        let mut engine = SpeechToTextEngine::new();
        engine.set_energy_threshold(0.02);
        assert!((engine.energy_threshold() - 0.02).abs() < f32::EPSILON);

        engine.set_energy_threshold(0.00001);
        assert!((engine.energy_threshold() - 0.0005).abs() < f32::EPSILON);

        engine.set_language(Some("auto".to_string()));
        assert_eq!(engine.language(), None);
        engine.set_language(Some("en".to_string()));
        assert_eq!(engine.language(), Some("en"));

        engine.set_n_threads(Some(6));
        let preview = engine
            .transcribe_streaming_preview(&[0.0f32; 8000], 16000, 4.0, None)
            .expect("unloaded preview returns empty cleanly");
        assert!(preview.is_empty());
    }

    #[test]
    fn test_load_model_rejects_corrupt_or_invalid_header() {
        let mut engine = SpeechToTextEngine::new();
        let temp_path = std::env::temp_dir().join("yap_test_corrupt_model.bin");
        std::fs::write(&temp_path, vec![0x48u8; 2048]).unwrap();

        let err = engine.load_model(&temp_path).unwrap_err();
        let _ = std::fs::remove_file(&temp_path);

        match err {
            SttError::InferenceError(msg) => {
                assert!(
                    msg.contains("Invalid Whisper GGML/GGUF header"),
                    "Unexpected error message: {msg}"
                );
            }
            other => panic!("Expected SttError::InferenceError, got {other:?}"),
        }
        assert!(!engine.is_model_loaded());
    }
}
