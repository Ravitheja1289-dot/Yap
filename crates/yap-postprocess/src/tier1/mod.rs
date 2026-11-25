//! Tier 1 Deterministic Post-Processing Engine.
//!
//! Sub-millisecond (<1ms), zero-hallucination deterministic cleanup compiler
//! that performs token masking, spoken punctuation translation, number/date/time
//! formatting, disfluency suppression, and capitalization.

pub mod dictionary;
pub mod disfluency;
pub mod numbers;
pub mod punctuation;
pub mod spacing_casing;
pub mod tokens;

use dictionary::CustomDictionaryManager;
use disfluency::clean_disfluencies;
use numbers::format_numbers_and_dates;
use punctuation::normalize_spoken_punctuation;
use spacing_casing::normalize_spacing_and_capitalization;
use tokens::TokenMasker;

use std::time::Instant;

/// Output result from Tier 1 execution including transformed text and latency metrics.
#[derive(Debug, Clone)]
pub struct Tier1Result {
    /// Fully formatted, sanitized text.
    pub text: String,
    /// Execution duration in milliseconds.
    pub elapsed_ms: f64,
}

/// Thread-safe Tier 1 deterministic post-processing engine.
#[derive(Debug, Clone)]
pub struct Tier1Engine {
    dict_manager: CustomDictionaryManager,
}

impl Default for Tier1Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Tier1Engine {
    /// Creates a new Tier 1 engine with default configurations.
    pub fn new() -> Self {
        Self {
            dict_manager: CustomDictionaryManager::new(),
        }
    }

    /// Creates an engine with a custom dictionary manager.
    pub fn with_dictionary(dict_manager: CustomDictionaryManager) -> Self {
        Self { dict_manager }
    }

    /// Access mutable dictionary manager to register custom words or snippets.
    pub fn dictionary_mut(&mut self) -> &mut CustomDictionaryManager {
        &mut self.dict_manager
    }

    /// Executes the full Tier 1 deterministic pipeline on raw speech input.
    pub fn process(&self, raw_transcript: &str, clipboard_content: &str) -> Tier1Result {
        let start = Instant::now();

        // Step 1: Pre-dictionary & Snippet expansion
        let mut text = self
            .dict_manager
            .apply_snippets(raw_transcript, clipboard_content, None, None);
        text = self.dict_manager.apply_dictionary(&text);

        // Step 2: Mask URLs and delicate tokens
        let mut masker = TokenMasker::new();
        text = masker.mask(&text);

        // Step 3: Spoken Punctuation Normalization
        text = normalize_spoken_punctuation(&text);

        // Step 4: Spacing cleanup before number matching
        static RE_SPACE_PUNCT: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new(r"\s+([.,!?:;])").unwrap());
        text = RE_SPACE_PUNCT.replace_all(&text, "$1").into_owned();

        // Step 5: Numerical, Temporal, Currency, & Percentage Formatting
        text = format_numbers_and_dates(text);

        // Step 6: Disfluency & Stutter Filtering
        text = clean_disfluencies(&text);

        // Step 7: Post-casing, Punctuation Spacing, and Sentence Capitalization
        text = normalize_spacing_and_capitalization(&text);

        // Step 8: Unmask tokens and restore exact dictionary casing
        text = masker.unmask(&text);
        text = self.dict_manager.apply_dictionary(&text);

        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

        Tier1Result { text, elapsed_ms }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tier1_punct_001() {
        let engine = Tier1Engine::new();
        let input = "hello world period how are you today question mark";
        // Pre-warm to initialize LazyLock regexes
        let _ = engine.process(input, "");

        let res = engine.process(input, "");
        assert_eq!(res.text, "Hello world. How are you today?");
        assert!(res.elapsed_ms < 25.0, "Latency was {}ms", res.elapsed_ms);
    }

    #[test]
    fn test_tier1_disf_001() {
        let engine = Tier1Engine::new();
        let input = "um i was thinking that uh we should maybe ah push the release date";
        let res = engine.process(input, "");
        assert_eq!(
            res.text,
            "I was thinking that we should maybe push the release date"
        );
    }
}
