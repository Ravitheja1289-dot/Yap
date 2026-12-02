//! # Yap Unified Straight-Line Pipeline
//!
//! Orchestrates the complete end-to-end voice dictation pipeline:
//! Audio Capture -> Speech-to-Text -> Normalizer -> Context -> Win32 SendInput.
//!
//! Provides sub-microsecond state transitions and microsecond-level latency breakdown.

use std::time::Instant;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tracing::info;

use crate::audio::{AudioSessionRecorder, FinalizedAudioBuffer, DEFAULT_PRE_ROLL_MS, DEFAULT_SAMPLE_RATE};
use crate::context::ActiveWindowDetector;
use crate::injector::TextInjector;
use crate::normalizer::Tier1Normalizer;
use crate::stt::{DictationMode, SpeechToTextEngine, SttError};

#[derive(Error, Debug)]
pub enum PipelineError {
    #[error("STT error: {0}")]
    SttFailed(#[from] SttError),
    #[error("Injection error: {0}")]
    InjectionFailed(#[from] crate::injector::InjectionError),
}

/// Latency telemetry across each pipeline stage in milliseconds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineLatencyBreakdown {
    pub audio_prep_ms: f64,
    pub stt_transcription_ms: f64,
    pub normalization_ms: f64,
    pub context_ms: f64,
    pub send_input_ms: f64,
    pub total_pipeline_ms: f64,
}

/// Result returned from an executed dictation pipeline cycle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineOutput {
    pub raw_text: String,
    pub normalized_text: String,
    pub target_window: String,
    pub target_process: String,
    pub speech_duration_sec: f64,
    pub latencies_ms: PipelineLatencyBreakdown,
}

/// Unified straight-line dictation orchestrator.
pub struct YapPipeline {
    audio_recorder: AudioSessionRecorder,
    stt_engine: SpeechToTextEngine,
    normalizer: Tier1Normalizer,
}

impl YapPipeline {
    /// Creates a new unified Yap pipeline.
    pub fn new() -> Self {
        Self {
            audio_recorder: AudioSessionRecorder::new(DEFAULT_PRE_ROLL_MS, DEFAULT_SAMPLE_RATE),
            stt_engine: SpeechToTextEngine::new(),
            normalizer: Tier1Normalizer::new(),
        }
    }

    /// Access inner audio recorder mutably.
    pub fn audio_recorder_mut(&mut self) -> &mut AudioSessionRecorder {
        &mut self.audio_recorder
    }

    /// Access inner STT engine mutably.
    pub fn stt_engine_mut(&mut self) -> &mut SpeechToTextEngine {
        &mut self.stt_engine
    }

    /// Access inner normalizer.
    pub fn normalizer(&self) -> &Tier1Normalizer {
        &self.normalizer
    }

    /// Set dictation formatting mode.
    pub fn set_mode(&mut self, mode: DictationMode) {
        self.stt_engine.set_mode(mode);
    }

    /// Begins recording when the trigger is activated.
    pub fn start_recording(&mut self) {
        self.audio_recorder.start_recording();
    }

    /// Appends incoming audio frames to the pipeline.
    pub fn feed_audio(&mut self, samples: &[f32]) {
        if self.audio_recorder.is_recording() {
            self.audio_recorder.append_recording(samples);
        } else {
            self.audio_recorder.feed_ambient(samples);
        }
    }

    /// Returns true if currently in an active recording session.
    pub fn is_recording(&self) -> bool {
        self.audio_recorder.is_recording()
    }

    /// Stops recording, executes STT, normalizes, detects active window, and injects directly.
    pub fn stop_and_transcribe(&mut self, do_inject: bool) -> Result<PipelineOutput, PipelineError> {
        let t0 = Instant::now();

        // 1. Audio Pre-Roll & Buffer Finalization
        let audio_buf: FinalizedAudioBuffer = self.audio_recorder.stop_and_finalize();
        let t1 = Instant::now();

        // 2. Active Window Context Detection (captured before injection)
        let context = ActiveWindowDetector::capture_current().ok();
        let (target_window, target_process, context_hint) = match &context {
            Some(ctx) => (
                ctx.window_title.clone(),
                ctx.executable_name.clone(),
                format!("{} {}", ctx.executable_name, ctx.window_title),
            ),
            None => ("Unknown".to_string(), "Unknown".to_string(), String::new()),
        };
        let t2 = Instant::now();

        // 3. Fast Speech-to-Text Transcription
        let stt_result = self.stt_engine.transcribe(
            &audio_buf.samples,
            audio_buf.sample_rate,
            Some(&context_hint),
        )?;
        let t3 = Instant::now();

        // 4. Deterministic Tier 1 Normalization
        let (normalized_text, _) = if self.stt_engine.mode() == DictationMode::Raw {
            (stt_result.text.clone(), std::time::Duration::ZERO)
        } else {
            self.normalizer.normalize(&stt_result.text)
        };
        let t4 = Instant::now();

        // 5. Direct Win32 Unicode SendInput Injection
        if do_inject && !normalized_text.is_empty() {
            let inject_ctx = context.unwrap_or_default();
            TextInjector::inject(&normalized_text, &inject_ctx)?;
        }
        let t5 = Instant::now();

        let latencies_ms = PipelineLatencyBreakdown {
            audio_prep_ms: t1.duration_since(t0).as_secs_f64() * 1000.0,
            context_ms: t2.duration_since(t1).as_secs_f64() * 1000.0,
            stt_transcription_ms: t3.duration_since(t2).as_secs_f64() * 1000.0,
            normalization_ms: t4.duration_since(t3).as_secs_f64() * 1000.0,
            send_input_ms: t5.duration_since(t4).as_secs_f64() * 1000.0,
            total_pipeline_ms: t5.duration_since(t0).as_secs_f64() * 1000.0,
        };

        info!(
            "Yap Pipeline: '{}' -> '{}' | Total: {:.2}ms (Audio: {:.2}ms, STT: {:.2}ms, Norm: {:.2}ms, Inject: {:.2}ms) -> [{}]",
            stt_result.raw_text,
            normalized_text,
            latencies_ms.total_pipeline_ms,
            latencies_ms.audio_prep_ms,
            latencies_ms.stt_transcription_ms,
            latencies_ms.normalization_ms,
            latencies_ms.send_input_ms,
            target_window
        );

        Ok(PipelineOutput {
            raw_text: stt_result.raw_text,
            normalized_text,
            target_window,
            target_process,
            speech_duration_sec: audio_buf.duration.as_secs_f64(),
            latencies_ms,
        })
    }
}

impl Default for YapPipeline {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pipeline_straight_line_flow() {
        let mut pipeline = YapPipeline::new();

        // Feed ambient samples
        pipeline.feed_audio(&vec![0.01f32; 8000]);

        // Start recording
        pipeline.start_recording();
        assert!(pipeline.is_recording());

        // Feed speech samples (1.5 seconds)
        let mut speech = Vec::with_capacity(24000);
        for i in 0..24000 {
            let t = i as f32 / 16000.0;
            speech.push((2.0 * std::f32::consts::PI * 350.0 * t).sin() * 0.35);
        }
        pipeline.feed_audio(&speech);

        // Stop and transcribe without a loaded Whisper model: must return clear InferenceError (no fake fallback)
        let err = pipeline.stop_and_transcribe(false).unwrap_err();
        assert!(
            matches!(err, PipelineError::SttFailed(SttError::InferenceError(_))),
            "Expected SttFailed(InferenceError), got {err:?}"
        );
    }
}
