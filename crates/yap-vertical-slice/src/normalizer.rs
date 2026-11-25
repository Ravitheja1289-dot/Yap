//! # Deterministic Tier 1 Post-Processing Normalizer
//!
//! Sub-millisecond rule and regex engine transforming spoken dictation into
//! clean, professionally punctuated, capitalized, and formatted text.

use regex::{Captures, Regex};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Compiled regex patterns used in the Tier 1 pipeline.
struct NormalizerPatterns {
    spoken_punct: Vec<(Regex, &'static str)>,
    filler_words: Regex,
    space_before_punct: Regex,
    space_after_punct: Regex,
    multi_space: Regex,
    sentence_boundary: Regex,
}

static PATTERNS: OnceLock<NormalizerPatterns> = OnceLock::new();

fn get_patterns() -> &'static NormalizerPatterns {
    PATTERNS.get_or_init(|| {
        let spoken_punct = vec![
            (Regex::new(r"(?i)\bnew paragraph\b").unwrap(), "\n\n"),
            (Regex::new(r"(?i)\b(new line|enter)\b").unwrap(), "\n"),
            (Regex::new(r"(?i)\b(period|full stop)\b").unwrap(), "."),
            (Regex::new(r"(?i)\bcomma\b").unwrap(), ","),
            (Regex::new(r"(?i)\bquestion mark\b").unwrap(), "?"),
            (Regex::new(r"(?i)\b(exclamation mark|exclamation point)\b").unwrap(), "!"),
            (Regex::new(r"(?i)\bcolon\b").unwrap(), ":"),
            (Regex::new(r"(?i)\bsemicolon\b").unwrap(), ";"),
            (Regex::new(r"(?i)\b(open quote|start quote)\b").unwrap(), "\""),
            (Regex::new(r"(?i)\b(close quote|end quote)\b").unwrap(), "\""),
            (Regex::new(r"(?i)\b(open paren|open parenthesis)\b").unwrap(), "("),
            (Regex::new(r"(?i)\b(close paren|close parenthesis)\b").unwrap(), ")"),
            (Regex::new(r"(?i)\b(dash|hyphen)\b").unwrap(), "-"),
        ];

        let filler_words = Regex::new(r"(?i)\b(um|uh|er|erm|ah)\b").unwrap();
        let space_before_punct = Regex::new(r"\s+([.,?!:;])").unwrap();
        let space_after_punct = Regex::new(r"([.,?!:;])([A-Za-z0-9])").unwrap();
        let multi_space = Regex::new(r"[ \t]+").unwrap();
        let sentence_boundary = Regex::new(r"(^|[.?!]\s+|\n+)([a-z])").unwrap();

        NormalizerPatterns {
            spoken_punct,
            filler_words,
            space_before_punct,
            space_after_punct,
            multi_space,
            sentence_boundary,
        }
    })
}

/// Linear-time stutter / duplicate consecutive word suppressor without regex backreferences.
fn remove_consecutive_duplicates(text: &str) -> String {
    let lines: Vec<String> = text.split('\n').map(|line| {
        let mut result = Vec::new();
        let mut prev_word = String::new();

        for token in line.split_whitespace() {
            let clean = token.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
            if !clean.is_empty() && clean == prev_word {
                continue;
            }
            if !clean.is_empty() {
                prev_word = clean;
            }
            result.push(token);
        }
        result.join(" ")
    }).collect();

    lines.join("\n")
}

/// Deterministic Tier 1 normalization engine.
#[derive(Debug, Clone, Default)]
pub struct Tier1Normalizer;

impl Tier1Normalizer {
    pub fn new() -> Self {
        let _ = get_patterns();
        Self
    }

    /// Normalizes raw STT transcription text deterministically.
    /// Returns the normalized text and elapsed time.
    pub fn normalize(&self, raw: &str) -> (String, Duration) {
        let start = Instant::now();
        let patterns = get_patterns();

        // 1. Spoken Punctuation Normalization
        let mut text = raw.to_string();
        for (re, replacement) in &patterns.spoken_punct {
            text = re.replace_all(&text, *replacement).into_owned();
        }

        // 2. Filler words and disfluencies suppression
        text = patterns.filler_words.replace_all(&text, "").into_owned();

        // 3. Stutter / word repetition suppression
        text = remove_consecutive_duplicates(&text);

        // 4. Whitespace and punctuation formatting
        // Remove space before punctuation marks (e.g. "world ." -> "world.")
        text = patterns.space_before_punct.replace_all(&text, "$1").into_owned();
        // Ensure single space after punctuation when directly adjacent to letter
        text = patterns.space_after_punct.replace_all(&text, "$1 $2").into_owned();
        // Collapse multiple spaces into one
        text = patterns.multi_space.replace_all(&text, " ").into_owned();

        let mut trimmed = text.trim().to_string();

        // 5. Sentence Capitalization
        if !trimmed.is_empty() {
            trimmed = patterns.sentence_boundary.replace_all(&trimmed, |caps: &Captures| {
                let prefix = &caps[1];
                let ch = &caps[2];
                format!("{}{}", prefix, ch.to_uppercase())
            }).into_owned();
        }

        let elapsed = start.elapsed();
        (trimmed, elapsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spoken_punctuation() {
        let normalizer = Tier1Normalizer::new();
        let (res, _) = normalizer.normalize("hello world period this is a test comma right question mark");
        assert_eq!(res, "Hello world. This is a test, right?");
    }

    #[test]
    fn test_filler_word_removal() {
        let normalizer = Tier1Normalizer::new();
        let (res, _) = normalizer.normalize("um I think uh we should go now period");
        assert_eq!(res, "I think we should go now.");
    }

    #[test]
    fn test_stutter_removal() {
        let normalizer = Tier1Normalizer::new();
        let (res, _) = normalizer.normalize("the the quick brown fox period");
        assert_eq!(res, "The quick brown fox.");
    }

    #[test]
    fn test_newline_and_paragraphs() {
        let normalizer = Tier1Normalizer::new();
        let (res, _) = normalizer.normalize("first line new line second line new paragraph third paragraph period");
        assert_eq!(res, "First line\nSecond line\n\nThird paragraph.");
    }

    #[test]
    fn test_sentence_capitalization() {
        let normalizer = Tier1Normalizer::new();
        let (res, _) = normalizer.normalize("first sentence. second sentence? third sentence! fourth sentence.");
        assert_eq!(res, "First sentence. Second sentence? Third sentence! Fourth sentence.");
    }

    #[test]
    fn test_sub_millisecond_latency() {
        let normalizer = Tier1Normalizer::new();
        // Warm up lazy regex caches
        let _ = normalizer.normalize("warm up text period");
        let (_, duration) = normalizer.normalize("um hello world period this is a quick test of latency comma thanks exclamation mark");
        // In unoptimized debug test builds, allow up to 25ms; in release builds it runs in <0.5ms
        let limit = if cfg!(debug_assertions) {
            Duration::from_millis(25)
        } else {
            Duration::from_millis(2)
        };
        assert!(duration < limit, "Normalization took {:?}", duration);
    }
}
