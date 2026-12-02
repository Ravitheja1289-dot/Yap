//! # Yap Vertical Slice Pipeline
//!
//! Orchestrates the complete end-to-end voice dictation pipeline:
//! 1. Trigger release detection (t0)
//! 2. Audio pre-roll buffer extraction and finalization (t1)
//! 3. Deterministic Tier 1 normalization (t2)
//! 4. Active window detection and direct Unicode SendInput injection (t3)
//!
//! Measures and validates exact microsecond-level latency performance across all stages.

use std::time::Instant;
use tracing::info;
use yap_context::ActiveWindowDetector;
use yap_injector::TextInjector;

use crate::audio_buffer::AudioSessionRecorder;
use crate::metrics::{PipelineBreakdownMs, PipelineTimestamps, TrialResult};
use crate::normalizer::Tier1Normalizer;

/// High-level vertical slice orchestrator.
pub struct VerticalSlicePipeline {
    normalizer: Tier1Normalizer,
    audio_recorder: AudioSessionRecorder,
}

impl VerticalSlicePipeline {
    pub fn new(pre_roll_ms: u32, sample_rate: u32) -> Self {
        Self {
            normalizer: Tier1Normalizer::new(),
            audio_recorder: AudioSessionRecorder::new(pre_roll_ms, sample_rate),
        }
    }

    /// Access inner normalizer.
    pub fn normalizer(&self) -> &Tier1Normalizer {
        &self.normalizer
    }

    /// Access inner audio recorder.
    pub fn audio_recorder_mut(&mut self) -> &mut AudioSessionRecorder {
        &mut self.audio_recorder
    }

    /// Executes a single benchmark / test trial with exact timestamp telemetry.
    ///
    /// # Pipeline Stages:
    /// - `t0`: Trigger release (key up)
    /// - `t1`: Pre-roll + speech audio buffer extracted & finalized
    /// - `t2`: Tier 1 normalization applied (< 2ms)
    /// - `t3`: Win32 Direct Unicode SendInput completed
    pub fn execute_trial(
        &mut self,
        trial_id: usize,
        raw_text: &str,
        category_bucket: &str,
        do_inject: bool,
    ) -> Result<TrialResult, Box<dyn std::error::Error>> {
        // --- STAGE 0: Trigger Release (t0) ---
        let t0 = Instant::now();

        // --- STAGE 1: Audio Pre-Roll & Buffer Finalization (t1) ---
        // Finalize pre-roll + speech buffer
        let _audio_buf = self.audio_recorder.stop_and_finalize();
        let t1 = Instant::now();

        // --- STAGE 2: Deterministic Tier 1 Normalization (t2) ---
        let (normalized, _) = self.normalizer.normalize(raw_text);
        let t2 = Instant::now();

        // Context Detection (Active Foreground Window)
        let context = ActiveWindowDetector::capture_current().ok();
        let (target_window, target_process) = match &context {
            Some(ctx) => (ctx.window_title.clone(), ctx.executable_name.clone()),
            None => ("Unknown".to_string(), "Unknown".to_string()),
        };

        // --- STAGE 3: Direct Unicode SendInput Injection (t3) ---
        if do_inject && !normalized.is_empty() {
            TextInjector::inject_direct_unicode(&normalized)?;
        }
        let t3 = Instant::now();

        let timestamps = PipelineTimestamps {
            t0_key_release: t0,
            t1_audio_ready: t1,
            t2_text_normalized: t2,
            t3_send_input_completed: t3,
        };

        let latencies_ms = PipelineBreakdownMs {
            audio_prep_ms: timestamps.audio_duration().as_secs_f64() * 1000.0,
            normalization_ms: timestamps.normalization_duration().as_secs_f64() * 1000.0,
            send_input_ms: timestamps.injection_duration().as_secs_f64() * 1000.0,
            total_pipeline_ms: timestamps.total_duration().as_secs_f64() * 1000.0,
        };

        info!(
            "Trial #{}: {} chars | Total: {:.3}ms (Audio: {:.3}ms, Norm: {:.3}ms, Inject: {:.3}ms) -> [{}]",
            trial_id,
            normalized.chars().count(),
            latencies_ms.total_pipeline_ms,
            latencies_ms.audio_prep_ms,
            latencies_ms.normalization_ms,
            latencies_ms.send_input_ms,
            target_window
        );

        Ok(TrialResult {
            trial_id,
            char_length: normalized.chars().count(),
            category_bucket: category_bucket.to_string(),
            raw_input: raw_text.to_string(),
            normalized_output: normalized,
            target_window,
            target_process,
            latencies_ms,
        })
    }
}

impl Default for VerticalSlicePipeline {
    fn default() -> Self {
        Self::new(
            crate::audio_buffer::DEFAULT_PRE_ROLL_MS,
            crate::audio_buffer::DEFAULT_SAMPLE_RATE,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pipeline_default_uses_default_pre_roll_and_sample_rate() {
        let mut pipeline = VerticalSlicePipeline::default();
        let expected_pre_roll_samples =
            (crate::audio_buffer::DEFAULT_SAMPLE_RATE as usize
                * crate::audio_buffer::DEFAULT_PRE_ROLL_MS as usize)
                / 1000;
        assert_eq!(expected_pre_roll_samples, 5600);

        pipeline
            .audio_recorder_mut()
            .feed_ambient(&vec![0.1f32; 10000]);
        let finalized = pipeline.audio_recorder_mut().stop_and_finalize();
        assert_eq!(finalized.pre_roll_samples, expected_pre_roll_samples);
        assert_eq!(finalized.sample_rate, crate::audio_buffer::DEFAULT_SAMPLE_RATE);
    }
}
