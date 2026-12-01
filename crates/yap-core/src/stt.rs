//! # Real-Time Whisper Speech-to-Text Engine
//!
//! Provides local, offline speech-to-text transcription powered by `whisper-rs`
//! (`whisper.cpp` GGML models) with Voice Activity Detection (VAD) silence
//! gating and automatic 16 kHz resampling.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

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
}

/// Speech-to-Text Transcriber Engine backed by `whisper-rs`.
pub struct SpeechToTextEngine {
    mode: DictationMode,
    energy_threshold: f32,
    min_speech_duration_ms: u32,
    custom_dictionary: Vec<(String, String)>,
    context: Option<Arc<WhisperContext>>,
    model_path: Option<PathBuf>,
}

impl SpeechToTextEngine {
    /// Creates a new STT engine with default low-latency parameters and no model loaded.
    pub fn new() -> Self {
        Self {
            mode: DictationMode::AutoPolish,
            energy_threshold: 0.008,
            min_speech_duration_ms: 250,
            custom_dictionary: vec![
                ("yap".to_string(), "Yap".to_string()),
                ("yapping".to_string(), "Yapping".to_string()),
                ("yapper".to_string(), "Yapper".to_string()),
            ],
            context: None,
            model_path: None,
        }
    }

    /// Loads a Whisper GGML `.bin` model from disk into memory.
    ///
    /// # Arguments
    /// * `path` - Filesystem path to the GGML `.bin` model file.
    ///
    /// # Errors
    /// Returns [`SttError::InferenceError`] if the file does not exist or `whisper.cpp`
    /// fails to initialize the context.
    pub fn load_model(&mut self, path: &Path) -> Result<(), SttError> {
        if !path.exists() {
            return Err(SttError::InferenceError(format!(
                "Whisper GGML model file not found at '{}'",
                path.display()
            )));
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

        self.context = Some(Arc::new(ctx));
        self.model_path = Some(path.to_path_buf());
        Ok(())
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

    /// Transcribes mono PCM audio samples into text using the loaded Whisper GGML model.
    ///
    /// # Arguments
    /// * `samples` - Mono PCM audio samples in `[-1.0, 1.0]`.
    /// * `sample_rate` - Sample rate of `samples` in Hz (resampled to 16 kHz if different).
    /// * `context_prompt` - Optional initial prompt / vocabulary bias for Whisper decoding.
    ///
    /// # Reliability Guarantees
    /// - Returns empty text cleanly if audio is below VAD speech duration threshold.
    /// - Returns [`SttError::InferenceError`] if speech is detected but no model is loaded.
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

        // 1. Voice Activity Detection (VAD) / Silence detection (20ms frames)
        let mut active_frames = 0usize;
        let frame_size = (sample_rate as usize / 50).max(1);

        for chunk in samples.chunks(frame_size) {
            let chunk_rms = (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32).sqrt();
            if chunk_rms > self.energy_threshold {
                active_frames += 1;
            }
        }

        let active_duration_ms = (active_frames * 20) as u32;

        // If essentially total silence (< min duration active speech), return empty cleanly
        if active_duration_ms < self.min_speech_duration_ms {
            let elapsed = start.elapsed().as_secs_f64() * 1000.0;
            return Ok(TranscriptionResult {
                text: String::new(),
                raw_text: String::new(),
                latency_ms: elapsed,
                speech_duration_sec,
                confidence: 0.0,
                is_fallback: false,
            });
        }

        // 2. Ensure Whisper model is loaded
        let ctx = self.context.as_ref().ok_or_else(|| {
            SttError::InferenceError(
                "No Whisper GGML model loaded. Please download a model in Yap Hub.".to_string(),
            )
        })?;

        // 3. Resample to 16 kHz mono if needed
        let samples_16k: Cow<'_, [f32]> = if sample_rate == DEFAULT_SAMPLE_RATE {
            Cow::Borrowed(samples)
        } else {
            Cow::Owned(resample_mono_to_16k(samples, sample_rate)?)
        };

        // 4. Create Whisper state and configure FullParams
        let mut state = ctx.create_state().map_err(|e| {
            SttError::InferenceError(format!("Failed to create Whisper inference state: {e}"))
        })?;

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(Some("en"));
        params.set_no_context(true);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);

        let n_threads = std::thread::available_parallelism()
            .map(|n| n.get().min(4) as i32)
            .unwrap_or(4);
        params.set_n_threads(n_threads);

        if let Some(prompt) = context_prompt {
            let trimmed = prompt.trim();
            if !trimmed.is_empty() {
                params.set_initial_prompt(trimmed);
            }
        }

        // 5. Run Whisper inference
        state.full(params, &samples_16k).map_err(|e| {
            SttError::InferenceError(format!("Whisper inference failed: {e}"))
        })?;

        // 6. Extract all segments
        let num_segments = state.full_n_segments().map_err(|e| {
            SttError::InferenceError(format!("Failed to read Whisper segment count: {e}"))
        })?;

        let mut segments = Vec::with_capacity(num_segments.max(0) as usize);
        for i in 0..num_segments {
            let seg_text = state.full_get_segment_text(i).map_err(|e| {
                SttError::InferenceError(format!("Failed to read Whisper segment {i}: {e}"))
            })?;
            let trimmed = seg_text.trim();
            if !trimmed.is_empty() {
                segments.push(trimmed.to_string());
            }
        }

        let raw_transcription = segments.join(" ");

        // 7. Post-apply mode adjustments and custom dictionary (word-boundary safe)
        let mut final_text = self.apply_mode_formatting(&raw_transcription, self.mode);
        for (pattern, replacement) in &self.custom_dictionary {
            let escaped = regex::escape(pattern);
            if let Ok(re) = regex::Regex::new(&format!(r"(?i)\b{escaped}\b")) {
                final_text = re.replace_all(&final_text, replacement.as_str()).into_owned();
            }
        }

        let elapsed = start.elapsed().as_secs_f64() * 1000.0;

        Ok(TranscriptionResult {
            text: final_text,
            raw_text: raw_transcription,
            latency_ms: elapsed,
            speech_duration_sec,
            confidence: 0.95,
            is_fallback: false,
        })
    }

    /// Mode-based text transformations.
    fn apply_mode_formatting(&self, text: &str, mode: DictationMode) -> String {
        match mode {
            DictationMode::Raw => text.to_string(),
            DictationMode::Formal => {
                let mut s = text.to_string();
                s = s.replace("can't", "cannot");
                s = s.replace("won't", "will not");
                s = s.replace("doesn't", "does not");
                s = s.replace("don't", "do not");
                s = s.replace("it's", "it is");
                s
            }
            DictationMode::Code => {
                static RE_FN: std::sync::LazyLock<regex::Regex> =
                    std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)\bfunction\b").unwrap());
                static RE_SEMI: std::sync::LazyLock<regex::Regex> =
                    std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)\bsemi\s+colon\b").unwrap());
                let s = RE_FN.replace_all(text, "fn");
                RE_SEMI.replace_all(&s, ";").into_owned()
            }
            DictationMode::AutoPolish => text.to_string(),
        }
    }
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
}
