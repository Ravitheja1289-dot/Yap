//! Disfluency and stutter suppression module.
//!
//! Cleans conversational filler words ("um", "uh", "ah", "erm", "er", "hmm"),
//! filters accidental stutter repetitions ("the the" -> "the", "is is" -> "is"),
//! and suppresses hyphenated syllable/letter stutters ("w-w-what" -> "what", "th-th-this" -> "this")
//! while strictly preserving intentional repeated numbers ("five five five")
//! and valid English hyphenated words ("twenty-first", "state-of-the-art", "x-ray").

use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

static RE_LIKE_UH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\blike,\s*uh\b|\blike\s+uh\b").unwrap()
});

static RE_FILLERS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:um|uh|ah|erm|er|hmm)\b,?\s*").unwrap()
});

static NUMBER_WORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    let mut s = HashSet::new();
    let words = [
        "zero", "oh", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
        "ten", "eleven", "twelfth", "twelve", "thirteen", "fourteen", "fifteen", "sixteen",
        "seventeen", "eighteen", "nineteen", "twenty", "thirty", "forty", "fifty", "sixty",
        "seventy", "eighty", "ninety", "hundred", "thousand", "million", "billion", "point",
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
    ];
    for &w in &words {
        s.insert(w);
    }
    s
});

/// Cleans filler words and stutter repetitions from the transcript.
pub fn clean_disfluencies(input: &str) -> String {
    // 1. "like, uh" / "like uh" -> "like "
    let mut text = RE_LIKE_UH.replace_all(input, "like ").into_owned();

    // 2. Strip fillers ("um", "uh", "ah", "erm", "er", "hmm")
    text = RE_FILLERS.replace_all(&text, "").into_owned();

    // 3. Repeated word stutter suppression (pass 1 and pass 2 for triple stutters)
    text = suppress_stutter(&text);
    text = suppress_stutter(&text);

    // 4. Hyphenated syllable and letter stutter suppression ("w-w-what", "th-th-this")
    text = suppress_hyphenated_stutter(&text);

    text
}

/// Suppresses repeated word stutters like "the the" -> "the", while preserving repeated numbers like "five five five".
fn suppress_stutter(text: &str) -> String {
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| {
            let mut result = Vec::new();
            let mut prev_word = String::new();

            for token in line.split_whitespace() {
                let clean = token
                    .trim_matches(|c: char| !c.is_alphanumeric())
                    .to_lowercase();
                if !clean.is_empty() && clean == prev_word {
                    if NUMBER_WORDS.contains(clean.as_str()) {
                        // Preserve intentional repeated numbers like "five five five"
                        result.push(token);
                    } else {
                        // Suppress stutter
                        continue;
                    }
                } else {
                    result.push(token);
                }
                if !clean.is_empty() {
                    prev_word = clean;
                }
            }
            result.join(" ")
        })
        .collect();

    lines.join("\n")
}

/// Suppresses hyphenated letter and syllable stutters (e.g. "w-w-what" -> "what", "th-th-this" -> "this").
///
/// Preserves legitimate hyphenated words such as "twenty-first", "state-of-the-art",
/// "user-friendly", "cooling-off", "x-ray", "e-mail", and "t-shirt".
fn suppress_hyphenated_stutter(text: &str) -> String {
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| {
            let mut tokens = Vec::new();

            for token in line.split_whitespace() {
                tokens.push(clean_hyphenated_token(token));
            }

            tokens.join(" ")
        })
        .collect();

    lines.join("\n")
}

fn clean_hyphenated_token(token: &str) -> String {
    if !token.contains('-') {
        return token.to_string();
    }

    // Separate leading/trailing punctuation
    let trim_start_idx = token.find(|c: char| c.is_alphanumeric()).unwrap_or(0);
    let trim_end_idx = token
        .rfind(|c: char| c.is_alphanumeric())
        .map(|i| i + 1)
        .unwrap_or(token.len());

    let leading_punct = &token[..trim_start_idx];
    let trailing_punct = &token[trim_end_idx..];
    let core = &token[trim_start_idx..trim_end_idx];

    let parts: Vec<&str> = core.split('-').collect();
    if parts.len() < 2 {
        return token.to_string();
    }

    let last_part = parts.last().unwrap();
    if last_part.is_empty() || !last_part.chars().all(|c| c.is_alphabetic()) {
        return token.to_string();
    }

    let prefix_parts = &parts[..parts.len() - 1];

    // Every prefix part must be alphabetic and length 1..=3
    for p in prefix_parts {
        if p.is_empty() || p.len() > 3 || !p.chars().all(|c| c.is_alphabetic()) {
            return token.to_string();
        }
    }

    let last_lower = last_part.to_lowercase();
    let first_p_lower = prefix_parts[0].to_lowercase();

    // Check if the root word starts with the stutter prefix
    if !last_lower.starts_with(&first_p_lower) {
        return token.to_string();
    }

    // If 3+ parts (e.g. "w-w-what", "th-th-this"):
    // All prefix parts must match each other
    let is_stutter = if parts.len() >= 3 {
        prefix_parts.iter().all(|p| p.to_lowercase() == first_p_lower)
    } else {
        // 2 parts: e.g. "w-what", "c-can", "th-this"
        if first_p_lower.len() == 1 {
            true
        } else {
            // Digraphs: "th", "wh", "sh", "ch"
            matches!(first_p_lower.as_str(), "th" | "wh" | "sh" | "ch")
        }
    };

    if is_stutter {
        // Check if original token started with an uppercase letter
        let is_capitalized = core.chars().next().map(|c| c.is_uppercase()).unwrap_or(false);
        let cleaned_word = if is_capitalized {
            let mut chars = last_part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => last_part.to_string(),
            }
        } else {
            last_part.to_string()
        };

        format!("{}{}{}", leading_punct, cleaned_word, trailing_punct)
    } else {
        token.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clean_fillers() {
        let raw = "um i was thinking that uh we should maybe ah push the release date";
        let cleaned = clean_disfluencies(raw);
        assert_eq!(
            cleaned.trim(),
            "i was thinking that we should maybe push the release date"
        );
    }

    #[test]
    fn test_clean_like_uh_and_erm() {
        let raw = "we had like, uh erm fifty customers sign up yesterday";
        let cleaned = clean_disfluencies(raw);
        assert_eq!(cleaned.trim(), "we had like fifty customers sign up yesterday");
    }

    #[test]
    fn test_stutter_suppression() {
        let raw = "the the system is is ready to go";
        let cleaned = clean_disfluencies(raw);
        assert_eq!(cleaned.trim(), "the system is ready to go");
    }

    #[test]
    fn test_stutter_preserve_numbers() {
        let raw = "call five five five one two three four";
        let cleaned = clean_disfluencies(raw);
        assert_eq!(cleaned.trim(), "call five five five one two three four");
    }

    #[test]
    fn test_hyphenated_stutter_suppression() {
        let raw = "w-w-what did you say about th-th-this feature?";
        let cleaned = clean_disfluencies(raw);
        assert_eq!(cleaned.trim(), "what did you say about this feature?");
    }

    #[test]
    fn test_hyphenated_stutter_capitalization() {
        let raw = "W-w-what is going on here?";
        let cleaned = clean_disfluencies(raw);
        assert_eq!(cleaned.trim(), "What is going on here?");
    }

    #[test]
    fn test_preserve_valid_hyphenated_words() {
        let raw = "the state-of-the-art user-friendly system had a cooling-off period and an x-ray check";
        let cleaned = clean_disfluencies(raw);
        assert_eq!(
            cleaned.trim(),
            "the state-of-the-art user-friendly system had a cooling-off period and an x-ray check"
        );
    }
}
