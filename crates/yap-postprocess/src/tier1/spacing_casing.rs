//! Spacing, typography, and sentence capitalization normalization.
//!
//! Cleans up punctuation spacing:
//! - Eliminates spaces before punctuation marks (`,`, `.`, `!`, `?`, `:`, `;`).
//! - Ensures a space after punctuation marks (unless between numeric digits like `10,000` or `4:30`).
//! - Removes duplicate punctuation (e.g. `,,` -> `,`, `,.` -> `.`).
//! - Fixes parentheses and quotation typography (`" ... "` -> `"..."`, `".` -> `."`).
//! - Capitalizes standalone pronoun "I" and contractions (`I'm`, `I've`, `I'll`, `I'd`).
//! - Capitalizes the start of each sentence and paragraph.

use regex::Regex;
use std::sync::LazyLock;

static RE_SPACE_BEFORE_PUNCT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\s+([.,!?:;])").unwrap()
});

static RE_REDUNDANT_PUNCT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([,;:])\s*[,;:]+").unwrap()
});

static RE_COMMA_PERIOD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\s*,\s*\.").unwrap()
});

static RE_OPEN_PAREN_SPACE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\(\s+").unwrap()
});

static RE_CLOSE_PAREN_SPACE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\s+\)").unwrap()
});

static RE_QUOTE_INTERNAL_SPACE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""\s+([^"]+?)\s+""#).unwrap()
});

static RE_QUOTE_PUNCT_TYPO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""([.,!?;])"#).unwrap()
});

static RE_I_PRONOUN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(i)('m|'ve|'ll|'d|\b)").unwrap()
});

static RE_MULTI_SPACE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[ \t]{2,}").unwrap()
});

static RE_CAP_AFTER_PUNCT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([.!?:]\s+)([a-z])").unwrap()
});

/// Normalizes spacing around punctuation, cleans redundant symbols, and capitalizes sentences.
pub fn normalize_spacing_and_capitalization(text: &str) -> String {
    if text.trim().is_empty() {
        return String::new();
    }

    // 1. Remove space before punctuation marks
    let mut s = RE_SPACE_BEFORE_PUNCT.replace_all(text, "$1").into_owned();

    // 2. Ensure space after punctuation (except between digits like 10,000 or 4:30 or 0.5)
    s = add_space_after_punct(&s);

    // 3. Redundant punctuation cleanup
    s = RE_REDUNDANT_PUNCT.replace_all(&s, "$1").into_owned();
    s = RE_COMMA_PERIOD.replace_all(&s, ".").into_owned();

    // 4. Parentheses and quotes typography
    s = RE_OPEN_PAREN_SPACE.replace_all(&s, "(").into_owned();
    s = RE_CLOSE_PAREN_SPACE.replace_all(&s, ")").into_owned();
    s = RE_QUOTE_INTERNAL_SPACE.replace_all(&s, "\"$1\"").into_owned();
    // American typographical rule: punctuation inside trailing quotes (". -> .")
    s = RE_QUOTE_PUNCT_TYPO.replace_all(&s, "$1\"").into_owned();

    // 5. Capitalize pronoun "I" and contractions
    s = RE_I_PRONOUN
        .replace_all(&s, |caps: &regex::Captures| {
            let suffix = &caps[2];
            format!("I{}", suffix)
        })
        .into_owned();

    // 6. Sentence capitalization across lines and paragraphs
    let lines: Vec<&str> = s.split('\n').collect();
    let mut capitalized_lines = Vec::with_capacity(lines.len());

    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            capitalized_lines.push(String::new());
            continue;
        }

        // Capitalize first character (or first character after leading quote)
        let mut chars = trimmed.chars();
        let mut capitalized = String::new();
        if let Some(first_ch) = chars.next() {
            if first_ch == '"' {
                capitalized.push('"');
                if let Some(second_ch) = chars.next() {
                    capitalized.extend(second_ch.to_uppercase());
                    capitalized.extend(chars);
                }
            } else {
                capitalized.extend(first_ch.to_uppercase());
                capitalized.extend(chars);
            }
        }

        // Capitalize after sentence boundaries (. ! ? :) followed by space
        capitalized = RE_CAP_AFTER_PUNCT
            .replace_all(&capitalized, |caps: &regex::Captures| {
                let boundary = &caps[1];
                let ch = &caps[2];
                format!("{}{}", boundary, ch.to_uppercase())
            })
            .into_owned();

        capitalized_lines.push(capitalized);
    }

    let joined = capitalized_lines.join("\n");
    RE_MULTI_SPACE.replace_all(&joined, " ").trim().to_string()
}

/// Adds a space after punctuation marks `,`, `;`, `!`, `?`, `.`, `:`
/// when immediately followed by an alphanumeric character, but preserves
/// digit-punctuation-digit sequences like `10,000`, `4:30`, and `0.5%`.
fn add_space_after_punct(input: &str) -> String {
    let mut result = String::with_capacity(input.len() + 16);
    let chars: Vec<char> = input.chars().collect();
    let len = chars.len();

    for i in 0..len {
        let ch = chars[i];
        result.push(ch);

        if matches!(ch, ',' | ';' | '!' | '?' | '.' | ':') && i + 1 < len {
            let next_ch = chars[i + 1];
            let prev_ch = if i > 0 { Some(chars[i - 1]) } else { None };

            // Don't add space if already followed by whitespace, quote, paren, or punctuation
            if next_ch.is_whitespace() || matches!(next_ch, '"' | ')' | ']' | '}' | '.' | ',' | '?' | '!') {
                continue;
            }

            // Check if between two digits (e.g., 10,000 or 4:30 or 0.5)
            let prev_is_digit = prev_ch.map_or(false, |c| c.is_ascii_digit());
            let next_is_digit = next_ch.is_ascii_digit();

            if prev_is_digit && next_is_digit && matches!(ch, ',' | ':' | '.') {
                continue;
            }

            // If followed by an alphanumeric character, insert space
            if next_ch.is_alphanumeric() {
                result.push(' ');
            }
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spacing_basic() {
        let raw = "hello world .how are you today ?";
        let res = normalize_spacing_and_capitalization(raw);
        assert_eq!(res, "Hello world. How are you today?");
    }

    #[test]
    fn test_quotes_and_parens() {
        let raw = "he was late ( as usual ) .";
        let res = normalize_spacing_and_capitalization(raw);
        assert_eq!(res, "He was late (as usual).");
    }

    #[test]
    fn test_american_quote_typography() {
        let raw = "\"the only limit to our realization of tomorrow is our doubts of today\" .";
        let res = normalize_spacing_and_capitalization(raw);
        assert_eq!(
            res,
            "\"The only limit to our realization of tomorrow is our doubts of today.\""
        );
    }

    #[test]
    fn test_preserve_numbers_and_times() {
        let raw = "raised $10,000,000 at 4:30 PM with 0.5% margin .";
        let res = normalize_spacing_and_capitalization(raw);
        assert_eq!(res, "Raised $10,000,000 at 4:30 PM with 0.5% margin.");
    }

    #[test]
    fn test_capitalize_i() {
        let raw = "i was thinking that i'm ready .";
        let res = normalize_spacing_and_capitalization(raw);
        assert_eq!(res, "I was thinking that I'm ready.");
    }
}
