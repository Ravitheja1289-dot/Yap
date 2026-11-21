//! # Rust Tier 2 SLM Disfluency Post-Processor
//!
//! Provides fast regex and language model grammar cleanup for dictation turns.

use std::time::Instant;

pub struct SlmPostProcessor {
    system_prompt: String,
    temperature: f32,
}

#[derive(Debug, Clone)]
pub struct CleanOutput {
    pub cleaned_text: String,
    pub latency_ms: u128,
}

impl SlmPostProcessor {
    pub fn new(system_prompt: Option<&str>, temperature: Option<f32>) -> Self {
        Self {
            system_prompt: system_prompt.unwrap_or(
                "You are an expert voice dictation cleaner. Remove filler words (um, uh, like), fix punctuation, and output ONLY the clean text."
            ).to_string(),
            temperature: temperature.unwrap_or(0.1),
        }
    }

    /// Fast-path rule-based cleaner (fallback if local SLM is warming up or on battery-saving mode)
    pub fn clean_fast_heuristic(&self, raw: &str) -> String {
        let mut s = raw.to_string();

        // Common filler words regex replacements
        let fillers = [
            " um, ", " um ", " Um, ", " Um ",
            " uh, ", " uh ", " Uh, ", " Uh ",
            " you know, ", " you know ",
            " like, ", " like ",
            " I mean, "
        ];

        for filler in &fillers {
            s = s.replace(filler, " ");
        }

        // Clean extra whitespace
        let cleaned: Vec<&str> = s.split_whitespace().collect();
        cleaned.join(" ")
    }
}
