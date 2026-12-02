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

use std::borrow::Cow;
use std::time::Instant;

/// Output result from Tier 1 execution including transformed text and latency metrics.
#[derive(Debug, Clone)]
pub struct Tier1Result {
    /// Fully formatted, sanitized text.
    pub text: String,
    /// Execution duration in milliseconds.
    pub elapsed_ms: f64,
    /// Number of custom dictionary and snippet substitutions applied.
    pub replacements_count: usize,
    /// Whether a trailing snippet fast-path bypassed further punctuation/capitalization.
    pub matched_full_snippet: bool,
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

    /// Access dictionary manager immutably.
    pub fn dictionary(&self) -> &CustomDictionaryManager {
        &self.dict_manager
    }

    /// Access mutable dictionary manager to register custom words or snippets.
    pub fn dictionary_mut(&mut self) -> &mut CustomDictionaryManager {
        &mut self.dict_manager
    }

    /// Executes the full Tier 1 deterministic pipeline on raw speech input.
    pub fn process(&self, raw_transcript: &str, clipboard_content: &str) -> Tier1Result {
        self.process_with_context(raw_transcript, clipboard_content, None, None)
    }

    /// Executes the full Tier 1 deterministic pipeline with optional active app and selected text
    /// context for rich snippet template substitution (`{app}`, `{selected}`).
    pub fn process_with_context(
        &self,
        raw_transcript: &str,
        clipboard_content: &str,
        app_name: Option<&str>,
        selected_text: Option<&str>,
    ) -> Tier1Result {
        self.process_with_options(
            raw_transcript,
            clipboard_content,
            app_name,
            selected_text,
            true,
            true,
        )
    }

    /// Executes the Tier 1 deterministic pipeline with explicit control over automatic
    /// punctuation/capitalization and spoken number/date/currency formatting.
    pub fn process_with_options(
        &self,
        raw_transcript: &str,
        clipboard_content: &str,
        app_name: Option<&str>,
        selected_text: Option<&str>,
        auto_punctuation: bool,
        format_numbers: bool,
    ) -> Tier1Result {
        let start = Instant::now();

        // Step 0: Punctuation-stripped full-utterance snippet fast-path (preserves exact macro expansion)
        if let Some(expanded) = self.dict_manager.match_full_utterance_snippet(
            raw_transcript,
            clipboard_content,
            app_name,
            selected_text,
        ) {
            return Tier1Result {
                text: expanded,
                elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
                replacements_count: 1,
                matched_full_snippet: true,
            };
        }

        // Step 1: Pre-dictionary & Snippet expansion
        let (mut text, snip_count) = self.dict_manager.apply_snippets_with_context(
            raw_transcript,
            clipboard_content,
            app_name,
            selected_text,
            None,
            None,
        );
        let (dict_text, dict_pre_count) = self.dict_manager.apply_dictionary_counted(&text);
        text = dict_text;

        // Step 2: Mask URLs and delicate tokens
        let mut masker = TokenMasker::new();
        text = masker.mask(&text);

        // Step 3 & 4: Spoken Punctuation Normalization and punctuation spacing cleanup
        if auto_punctuation {
            text = normalize_spoken_punctuation(&text);

            static RE_SPACE_PUNCT: std::sync::LazyLock<regex::Regex> =
                std::sync::LazyLock::new(|| regex::Regex::new(r"\s+([.,!?:;])").unwrap());
            if text.contains(' ')
                && text
                    .bytes()
                    .any(|b| matches!(b, b'.' | b',' | b'!' | b'?' | b':' | b';'))
            {
                let owned = match RE_SPACE_PUNCT.replace_all(&text, "$1") {
                    Cow::Owned(updated) => Some(updated),
                    Cow::Borrowed(_) => None,
                };
                if let Some(updated) = owned {
                    text = updated;
                }
            }
        }

        // Step 5: Numerical, Temporal, Currency, & Percentage Formatting
        if format_numbers {
            text = format_numbers_and_dates(text);
        }

        // Step 6: Disfluency & Stutter Filtering
        text = clean_disfluencies(&text);

        // Step 7: Post-casing, Punctuation Spacing, and Sentence Capitalization (or whitespace-only)
        text = if auto_punctuation {
            normalize_spacing_and_capitalization(&text)
        } else {
            collapse_whitespace_preserving_newlines(&text)
        };

        // Step 8: Unmask tokens and restore exact dictionary casing
        text = masker.unmask(&text);
        let (final_text, dict_post_count) = self.dict_manager.apply_dictionary_counted(&text);
        text = final_text;

        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

        Tier1Result {
            text,
            elapsed_ms,
            replacements_count: snip_count + dict_pre_count.max(dict_post_count),
            matched_full_snippet: false,
        }
    }
}

/// Collapses horizontal whitespace cleanly without inserting capitalization or punctuation.
fn collapse_whitespace_preserving_newlines(text: &str) -> String {
    static RE_MULTI_HSPACE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"[ \t]{2,}").unwrap());

    if text.trim().is_empty() {
        return String::new();
    }

    text.split('\n')
        .map(|line| RE_MULTI_HSPACE.replace_all(line.trim(), " ").into_owned())
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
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

    #[test]
    fn test_tier1_plain_passthrough_and_step4_fast_path() {
        let engine = Tier1Engine::new();
        let plain = "plain transcript without spaces before punctuation";
        let res = engine.process(plain, "");
        assert_eq!(res.text, "Plain transcript without spaces before punctuation");

        let with_punct = "hello , world ! how are you ?";
        let res2 = engine.process(with_punct, "");
        assert_eq!(res2.text, "Hello, world! How are you?");
    }

    #[test]
    fn test_process_with_options_flags() {
        let engine = Tier1Engine::new();
        let input = "um i think   we need twenty dollars period";

        // Disable auto_punctuation only: keeps numbers formatted, skips punctuation & casing
        let no_punct = engine.process_with_options(input, "", None, None, false, true);
        assert_eq!(no_punct.text, "i think we need $20 period");

        // Disable format_numbers only: keeps spoken punctuation & casing, skips number formatting
        let no_nums = engine.process_with_options(input, "", None, None, true, false);
        assert_eq!(no_nums.text, "I think we need twenty dollars.");

        // Disable both: removes disfluencies and collapses whitespace cleanly
        let minimal = engine.process_with_options(input, "", None, None, false, false);
        assert_eq!(minimal.text, "i think we need twenty dollars period");
    }
}
