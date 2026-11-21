//! # Rust STT Engine wrapping whisper.cpp
//!
//! Exposes zero-copy ingestion of Float32 audio slices, vocabulary prompt conditioning,
//! and low-latency greedy decoding configuration.

use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};
use std::time::Instant;

pub struct WhisperTranscriber {
    ctx: WhisperContext,
    n_threads: i32,
    initial_prompt: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SttResult {
    pub text: String,
    pub latency_ms: u128,
}

impl WhisperTranscriber {
    pub fn new(model_path: &str, n_threads: Option<i32>) -> Result<Self, Box<dyn std::error::Error>> {
        let mut cparams = WhisperContextParameters::default();
        cparams.use_gpu(true);

        let ctx = WhisperContext::new_with_params(model_path, cparams)?;
        let threads = n_threads.unwrap_or(4).clamp(2, 8);

        Ok(Self {
            ctx,
            n_threads: threads,
            initial_prompt: None,
        })
    }

    pub fn set_initial_prompt(&mut self, prompt: &str) {
        self.initial_prompt = Some(prompt.to_string());
    }

    /// Transcribes 16kHz float32 audio samples with zero copy.
    pub fn transcribe(&self, samples: &[f32], custom_prompt: Option<&str>) -> Result<SttResult, Box<dyn std::error::Error>> {
        let start = Instant::now();

        // GREEDY strategy for lowest perceived latency
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_n_threads(self.n_threads);
        params.set_language(Some("en"));
        params.set_no_context(true);
        params.set_single_segment(true);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        params.set_suppress_blank(true);
        params.set_suppress_non_speech_tokens(true);

        // Deterministic single-pass decoding without temperature fallback loops
        params.set_temperature(0.0);
        params.set_temperature_inc(0.0);

        // Inject vocabulary bias
        let prompt = custom_prompt.or(self.initial_prompt.as_deref());
        if let Some(p) = prompt {
            params.set_initial_prompt(p);
        }

        let mut state = self.ctx.create_state()?;
        state.full(params, samples)?;

        let num_segments = state.full_n_segments()?;
        let mut full_text = String::new();

        for i in 0..num_segments {
            if let Ok(segment) = state.full_get_segment_text(i) {
                full_text.push_str(&segment);
            }
        }

        let trimmed = full_text.trim_start().to_string();
        let latency_ms = start.elapsed().as_millis();

        Ok(SttResult {
            text: trimmed,
            latency_ms,
        })
    }
}
