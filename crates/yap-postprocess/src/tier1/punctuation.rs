//! Spoken punctuation normalization module for Yap.
//!
//! Translates spoken punctuation keywords ("period", "full stop", "comma",
//! "question mark", "exclamation point", "colon", "semicolon", "ellipsis",
//! "em-dash", "open paren", "close paren", "open quote", "close quote",
//! "new line", "new paragraph") into their proper typographical symbols.
//!
//! Implements strict guard checks to prevent false conversions of legitimate
//! English uses of words like "period" ("grace period", "period of time"),
//! "quote" ("insurance quote", "price quote"), "dash" ("100m dash", "a dash of"),
//! and "new line" ("new line of products").
//!
//! Also supports technical symbols:
//! - Forward slash `/` and backslash `\`
//! - Vertical bar / pipe `|`
//! - Tilde `~`
//! - At sign `@`
//! - Hash / pound `#`
//! - Ampersand `&`
//! - Asterisk `*`
//! - Underscore `_`
//! - Brackets `[` and `]` (or `[]`)
//! - Braces `{` and `}` (or `{}`)

use regex::Regex;
use std::sync::LazyLock;

static RE_NEW_PARAGRAPH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bnew\s+paragraph\b").unwrap()
});
static RE_QUESTION_MARK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bquestion\s+mark\b").unwrap()
});
static RE_EXCLAMATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bexclamation\s+(?:point|mark)\b").unwrap()
});
static RE_ELLIPSIS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:ellipsis|dot\s+dot\s+dot)\b").unwrap()
});
static RE_SEMICOLON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bsemi[-\s]?colon\b").unwrap()
});
static RE_COMMA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bcomma\b").unwrap()
});
static RE_FULL_STOP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bfull\s+stop\b").unwrap()
});
static RE_EXPLICIT_DASH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:em[-\s]?dash|hyphen)\b").unwrap()
});
static RE_OPEN_PAREN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:open|left)\s+paren(?:thesis)?\b").unwrap()
});
static RE_CLOSE_PAREN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:close|right)\s+paren(?:thesis)?\b").unwrap()
});
static RE_EXPLICIT_CLOSE_QUOTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:close\s+quote|end\s+quote|unquote)\b").unwrap()
});
static RE_EXPLICIT_OPEN_QUOTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:open\s+quote|begin\s+quote|start\s+quote)\b").unwrap()
});

// Technical symbols regexes
static RE_FORWARD_SLASH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bforward\s+slash\b").unwrap()
});
static RE_BACKSLASH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bback\s*slash\b").unwrap()
});
static RE_EXPLICIT_PIPE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:vertical\s+bar|vertical\s+pipe|pipe\s+(?:symbol|character))\b").unwrap()
});
static RE_TILDE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:tilde\s+(?:symbol|character)|tilde)\b").unwrap()
});
static RE_AT_SIGN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bat\s+(?:sign|symbol)\b").unwrap()
});
static RE_HASH_SIGN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:hash\s+(?:tag|sign|symbol)|pound\s+sign|number\s+sign)\b").unwrap()
});
static RE_AMPERSAND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:ampersand|and\s+(?:sign|symbol))\b").unwrap()
});
static RE_ASTERISK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:asterisk|star\s+(?:symbol|sign))\b").unwrap()
});
static RE_UNDERSCORE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bunder\s*score\b").unwrap()
});
static RE_BRACKET_OPEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:open|left)\s+(?:square\s+)?bracket\b").unwrap()
});
static RE_BRACKET_CLOSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:close|right)\s+(?:square\s+)?bracket\b").unwrap()
});
static RE_BRACKETS_EMPTY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:empty\s+)?square\s+brackets\b").unwrap()
});
static RE_BRACE_OPEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:open|left)\s+(?:curly\s+)?(?:brace|bracket)\b").unwrap()
});
static RE_BRACE_CLOSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:close|right)\s+(?:curly\s+)?(?:brace|bracket)\b").unwrap()
});
static RE_BRACES_EMPTY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:empty\s+)?curly\s+braces\b").unwrap()
});

/// Guard words immediately preceding "period" that prevent it from being treated
/// as a punctuation command (e.g., "grace period", "cooling-off period").
pub const PERIOD_GUARD_WORDS: &[&str] = &[
    "grace",
    "time",
    "trial",
    "pay",
    "class",
    "menstrual",
    "incubation",
    "cooling-off",
    "waiting",
];

/// Post-phrases following "period" that indicate common nouns rather than punctuation.
pub const PERIOD_GUARD_FOLLOWING: &[&str] = &[
    "of time",
    "time",
    "tracker",
    "pain",
    "piece",
];

/// Medical phrases following "colon" that prevent punctuation replacement.
pub const COLON_GUARD_FOLLOWING: &[&str] = &[
    "cancer",
    "polyps",
    "cleansing",
    "surgery",
];

/// Guard words preceding "new line" that indicate a commercial or literal line rather than a line break.
pub const NEW_LINE_GUARD_WORDS: &[&str] = &[
    "a",
    "the",
    "this",
    "that",
    "our",
    "their",
    "brand",
    "whole",
    "entire",
];

/// Guard phrases following "new line" that indicate a product line or business phrase.
pub const NEW_LINE_GUARD_FOLLOWING: &[&str] = &[
    "of",
    "products",
    "items",
    "cars",
    "clothing",
    "shoes",
    "apparel",
    "defense",
    "business",
    "work",
    "credit",
];

/// Guard words preceding "quote" that indicate a price estimate, insurance quote, or noun.
pub const QUOTE_GUARD_WORDS: &[&str] = &[
    "insurance",
    "price",
    "sales",
    "rate",
    "stock",
    "tax",
    "car",
    "auto",
    "home",
    "life",
    "health",
    "free",
    "written",
    "verbal",
    "contractor",
    "a",
    "an",
    "the",
    "my",
    "your",
    "his",
    "her",
    "our",
    "their",
    "this",
    "that",
    "another",
    "any",
    "get",
    "got",
    "give",
    "need",
    "requested",
    "request",
    "send",
    "received",
    "famous",
    "favorite",
    "great",
    "inspiring",
];

/// Guard words following "quote" that indicate a noun phrase or preposition.
pub const QUOTE_GUARD_FOLLOWING: &[&str] = &[
    "of",
    "for",
    "from",
    "on",
    "about",
    "to",
    "by",
    "is",
    "was",
    "will",
    "are",
    "were",
    "request",
    "estimate",
];

/// Guard words preceding "dash" indicating sprint distance, sport, or common idioms.
pub const DASH_GUARD_WORDS: &[&str] = &[
    "a",
    "door",
    "rainbow",
    "mad",
    "blind",
    "quick",
    "running",
    "sprint",
    "meter",
    "meters",
    "yard",
    "yards",
];

/// Guard words following "dash" indicating common idioms, cooking measurements, or gadgets.
pub const DASH_GUARD_FOLLOWING: &[&str] = &[
    "of",
    "to",
    "away",
    "out",
    "off",
    "for",
    "cam",
    "camera",
    "board",
    "button",
    "diet",
];

/// Normalizes spoken punctuation phrases and technical symbols into written typographical symbols.
pub fn normalize_spoken_punctuation(input: &str) -> String {
    // 1. Structural line and paragraph breaks
    let mut text = RE_NEW_PARAGRAPH.replace_all(input, "\n\n").into_owned();
    text = replace_newline_guarded(&text);

    // 2. High-priority explicit punctuation phrases
    text = RE_QUESTION_MARK.replace_all(&text, "?").into_owned();
    text = RE_EXCLAMATION.replace_all(&text, "!").into_owned();
    text = RE_ELLIPSIS.replace_all(&text, "...").into_owned();
    text = RE_SEMICOLON.replace_all(&text, ";").into_owned();
    text = RE_COMMA.replace_all(&text, ",").into_owned();
    text = RE_FULL_STOP.replace_all(&text, ".").into_owned();

    // 3. Colon with context guard
    text = replace_colon_guarded(&text);

    // 4. Period with context guard
    text = replace_period_guarded(&text);

    // 5. Technical Symbols
    text = RE_FORWARD_SLASH.replace_all(&text, "/").into_owned();
    text = replace_slash_guarded(&text);
    text = RE_BACKSLASH.replace_all(&text, "\\").into_owned();
    text = RE_EXPLICIT_PIPE.replace_all(&text, "|").into_owned();
    text = replace_pipe_guarded(&text);
    text = RE_TILDE.replace_all(&text, "~").into_owned();
    text = RE_AT_SIGN.replace_all(&text, "@").into_owned();
    text = RE_HASH_SIGN.replace_all(&text, "#").into_owned();
    text = RE_AMPERSAND.replace_all(&text, "&").into_owned();
    text = RE_ASTERISK.replace_all(&text, "*").into_owned();
    text = RE_UNDERSCORE.replace_all(&text, "_").into_owned();
    text = RE_BRACKETS_EMPTY.replace_all(&text, "[]").into_owned();
    text = RE_BRACKET_OPEN.replace_all(&text, "[").into_owned();
    text = RE_BRACKET_CLOSE.replace_all(&text, "]").into_owned();
    text = RE_BRACES_EMPTY.replace_all(&text, "{}").into_owned();
    text = RE_BRACE_OPEN.replace_all(&text, "{").into_owned();
    text = RE_BRACE_CLOSE.replace_all(&text, "}").into_owned();

    // 6. Dashes, Parentheses, and Quotes
    text = RE_EXPLICIT_DASH.replace_all(&text, " - ").into_owned();
    text = replace_dash_guarded(&text);
    text = RE_OPEN_PAREN.replace_all(&text, "(").into_owned();
    text = RE_CLOSE_PAREN.replace_all(&text, ")").into_owned();
    text = RE_EXPLICIT_CLOSE_QUOTE.replace_all(&text, "\"").into_owned();
    text = RE_EXPLICIT_OPEN_QUOTE.replace_all(&text, "\"").into_owned();
    text = replace_quote_guarded(&text);

    // 7. Fix whitespace around attached punctuation, quotes, brackets, and parentheses
    static RE_SPACE_BEFORE_PUNCT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\s+([.,!?:;])").unwrap()
    });
    static RE_QUOTE_CLEAN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#""\s*([^"]+?)\s*""#).unwrap()
    });
    static RE_PAREN_CLEAN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\(\s*([^)]+?)\s*\)").unwrap()
    });
    static RE_BRACKET_CLEAN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\[\s*([^\]]+?)\s*\]").unwrap()
    });
    static RE_BRACE_CLEAN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\{\s*([^}]+?)\s*\}").unwrap()
    });

    text = RE_SPACE_BEFORE_PUNCT.replace_all(&text, "$1").into_owned();
    text = RE_QUOTE_CLEAN.replace_all(&text, "\"$1\"").into_owned();
    text = RE_PAREN_CLEAN.replace_all(&text, "($1)").into_owned();
    text = RE_BRACKET_CLEAN.replace_all(&text, "[$1]").into_owned();
    text = RE_BRACE_CLEAN.replace_all(&text, "{$1}").into_owned();

    text
}

/// Guarded replacement of the phrase "new line", avoiding corruption in phrases like "new line of products".
fn replace_newline_guarded(text: &str) -> String {
    static RE_NEW_LINE_WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bnew\s*line\b").unwrap()
    });

    let mut result = String::with_capacity(text.len());
    let mut last_idx = 0;

    for m in RE_NEW_LINE_WORD.find_iter(text) {
        let start = m.start();
        let end = m.end();

        // 1. Check following phrase: if "of", "products", etc., keep literal "new line"
        let suffix = text[end..].trim_start();
        let suffix_lower = suffix.to_lowercase();
        let has_guarded_suffix = NEW_LINE_GUARD_FOLLOWING
            .iter()
            .any(|&term| suffix_lower.starts_with(term));

        if has_guarded_suffix {
            result.push_str(&text[last_idx..end]);
            last_idx = end;
            continue;
        }

        // 2. Check preceding word: if "a", "the", "our", etc., keep literal "new line"
        let prefix = text[..start].trim_end();
        let prev_word = prefix
            .split_whitespace()
            .last()
            .unwrap_or("")
            .trim_matches(|c: char| !c.is_alphanumeric() && c != '-')
            .to_lowercase();

        let has_guarded_prefix = NEW_LINE_GUARD_WORDS
            .iter()
            .any(|&w| w.eq_ignore_ascii_case(&prev_word));

        result.push_str(&text[last_idx..start]);
        if has_guarded_prefix {
            result.push_str(&text[start..end]);
        } else {
            result.push('\n');
        }
        last_idx = end;
    }
    result.push_str(&text[last_idx..]);
    result
}

/// Guarded replacement of the word "dash", avoiding corruption in phrases like "100m dash" or "a dash of salt".
fn replace_dash_guarded(text: &str) -> String {
    static RE_DASH_WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bdash\b").unwrap()
    });

    let mut result = String::with_capacity(text.len());
    let mut last_idx = 0;

    for m in RE_DASH_WORD.find_iter(text) {
        let start = m.start();
        let end = m.end();

        // Suffix check
        let suffix = text[end..].trim_start();
        let suffix_lower = suffix.to_lowercase();
        let has_guarded_suffix = DASH_GUARD_FOLLOWING
            .iter()
            .any(|&term| suffix_lower.starts_with(term));

        // Prefix check
        let prefix = text[..start].trim_end();
        let prev_word = prefix
            .split_whitespace()
            .last()
            .unwrap_or("")
            .trim_matches(|c: char| !c.is_alphanumeric() && c != '-')
            .to_lowercase();

        // Check if preceding word is a sprint distance like "100m", "50m", "100", "40", or in guard words
        let is_distance_or_number = {
            if prev_word.ends_with('m') && prev_word.len() > 1 {
                prev_word[..prev_word.len() - 1].chars().all(|c| c.is_ascii_digit())
            } else {
                !prev_word.is_empty() && prev_word.chars().all(|c| c.is_ascii_digit())
            }
        };

        let has_guarded_prefix = is_distance_or_number
            || DASH_GUARD_WORDS
                .iter()
                .any(|&w| w.eq_ignore_ascii_case(&prev_word));

        result.push_str(&text[last_idx..start]);
        if has_guarded_suffix || has_guarded_prefix {
            result.push_str(&text[start..end]);
        } else {
            result.push_str(" - ");
        }
        last_idx = end;
    }
    result.push_str(&text[last_idx..]);
    result
}

/// Guarded replacement of standalone "quote", avoiding corruption in phrases like "insurance quote".
fn replace_quote_guarded(text: &str) -> String {
    static RE_QUOTE_WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bquote\b").unwrap()
    });

    let mut result = String::with_capacity(text.len());
    let mut last_idx = 0;

    for m in RE_QUOTE_WORD.find_iter(text) {
        let start = m.start();
        let end = m.end();

        // Suffix check
        let suffix = text[end..].trim_start();
        let suffix_lower = suffix.to_lowercase();
        let has_guarded_suffix = QUOTE_GUARD_FOLLOWING
            .iter()
            .any(|&term| suffix_lower.starts_with(term));

        // Prefix check
        let prefix = text[..start].trim_end();
        let prev_word = prefix
            .split_whitespace()
            .last()
            .unwrap_or("")
            .trim_matches(|c: char| !c.is_alphanumeric() && c != '-')
            .to_lowercase();

        let has_guarded_prefix = QUOTE_GUARD_WORDS
            .iter()
            .any(|&w| w.eq_ignore_ascii_case(&prev_word));

        result.push_str(&text[last_idx..start]);
        if has_guarded_suffix || has_guarded_prefix {
            result.push_str(&text[start..end]);
        } else {
            result.push('"');
        }
        last_idx = end;
    }
    result.push_str(&text[last_idx..]);
    result
}

/// Guarded replacement of the word "slash".
fn replace_slash_guarded(text: &str) -> String {
    static RE_SLASH_WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bslash\b").unwrap()
    });

    let mut result = String::with_capacity(text.len());
    let mut last_idx = 0;

    for m in RE_SLASH_WORD.find_iter(text) {
        let start = m.start();
        let end = m.end();

        let suffix = text[end..].trim_start();
        let suffix_lower = suffix.to_lowercase();
        let is_slash_burn_or_prices = suffix_lower.starts_with("and burn")
            || suffix_lower.starts_with("prices")
            || suffix_lower.starts_with("costs")
            || suffix_lower.starts_with("guitarist");

        let prefix = text[..start].trim_end();
        let prev_word = prefix
            .split_whitespace()
            .last()
            .unwrap_or("")
            .to_lowercase();
        let is_and_slash = prev_word == "and" || prev_word == "or";

        result.push_str(&text[last_idx..start]);
        if is_slash_burn_or_prices || is_and_slash {
            result.push_str(&text[start..end]);
        } else {
            result.push('/');
        }
        last_idx = end;
    }
    result.push_str(&text[last_idx..]);
    result
}

/// Guarded replacement of the word "pipe" to '|'.
fn replace_pipe_guarded(text: &str) -> String {
    static RE_PIPE_WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bpipe\b").unwrap()
    });

    let mut result = String::with_capacity(text.len());
    let mut last_idx = 0;

    for m in RE_PIPE_WORD.find_iter(text) {
        let start = m.start();
        let end = m.end();

        let suffix = text[end..].trim_start();
        let suffix_lower = suffix.to_lowercase();
        let is_pipe_dream = suffix_lower.starts_with("dream")
            || suffix_lower.starts_with("line")
            || suffix_lower.starts_with("lines")
            || suffix_lower.starts_with("cleaner")
            || suffix_lower.starts_with("wrench")
            || suffix_lower.starts_with("tobacco");

        let prefix = text[..start].trim_end();
        let prev_word = prefix
            .split_whitespace()
            .last()
            .unwrap_or("")
            .to_lowercase();
        let is_physical_pipe = matches!(
            prev_word.as_str(),
            "water" | "lead" | "drain" | "smoking" | "tobacco" | "copper" | "gas" | "oil" | "a" | "the"
        );

        result.push_str(&text[last_idx..start]);
        if is_pipe_dream || is_physical_pipe {
            result.push_str(&text[start..end]);
        } else {
            result.push('|');
        }
        last_idx = end;
    }
    result.push_str(&text[last_idx..]);
    result
}

/// Guarded replacement of the word "colon".
fn replace_colon_guarded(text: &str) -> String {
    static RE_COLON_WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bcolon\b").unwrap()
    });

    let mut result = String::with_capacity(text.len());
    let mut last_idx = 0;

    for m in RE_COLON_WORD.find_iter(text) {
        let start = m.start();
        let end = m.end();

        // Check preceding text for "semi"
        let prefix = text[..start].trim_end();
        let is_semi = prefix.ends_with("semi")
            || prefix.ends_with("semi-")
            || prefix.ends_with("semi ");

        // Check following text for medical terms
        let suffix = text[end..].trim_start();
        let suffix_lower = suffix.to_lowercase();
        let is_medical = COLON_GUARD_FOLLOWING
            .iter()
            .any(|&term| suffix_lower.starts_with(term));

        result.push_str(&text[last_idx..start]);
        if is_semi || is_medical {
            result.push_str(&text[start..end]);
        } else {
            result.push(':');
        }
        last_idx = end;
    }
    result.push_str(&text[last_idx..]);
    result
}

/// Guarded replacement of the word "period".
fn replace_period_guarded(text: &str) -> String {
    static RE_PERIOD_WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bperiod\b").unwrap()
    });

    let mut result = String::with_capacity(text.len());
    let mut last_idx = 0;

    for m in RE_PERIOD_WORD.find_iter(text) {
        let start = m.start();
        let end = m.end();

        // 1. Check following phrase: if "of time", "tracker", etc., do NOT replace
        let suffix = text[end..].trim_start();
        let suffix_lower = suffix.to_lowercase();
        let has_guarded_suffix = PERIOD_GUARD_FOLLOWING
            .iter()
            .any(|&term| suffix_lower.starts_with(term));

        if has_guarded_suffix {
            result.push_str(&text[last_idx..end]);
            last_idx = end;
            continue;
        }

        // 2. Check preceding word: if "grace", "trial", etc., do NOT replace this one
        let prefix = text[..start].trim_end();
        let prev_word = prefix
            .split_whitespace()
            .last()
            .unwrap_or("")
            .trim_matches(|c: char| !c.is_alphanumeric() && c != '-')
            .to_lowercase();

        let has_guarded_prefix = PERIOD_GUARD_WORDS
            .iter()
            .any(|&w| w.eq_ignore_ascii_case(&prev_word));

        result.push_str(&text[last_idx..start]);
        if has_guarded_prefix {
            // Keep literal "period"
            result.push_str(&text[start..end]);
        } else {
            result.push('.');
        }
        last_idx = end;
    }
    result.push_str(&text[last_idx..]);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spoken_punctuation_basic() {
        let raw = "hello world period how are you today question mark";
        let norm = normalize_spoken_punctuation(raw);
        assert_eq!(norm, "hello world. how are you today?");
    }

    #[test]
    fn test_spoken_punctuation_edge_grace_period() {
        let raw = "the employee is currently within their grace period period";
        let norm = normalize_spoken_punctuation(raw);
        assert_eq!(norm, "the employee is currently within their grace period.");
    }

    #[test]
    fn test_spoken_punctuation_edge_period_of_time() {
        let raw = "over a long period of time comma results will improve period";
        let norm = normalize_spoken_punctuation(raw);
        assert_eq!(norm, "over a long period of time, results will improve.");
    }

    #[test]
    fn test_spoken_punctuation_quotes_and_parens() {
        let raw = "open quote hello world close quote open paren as usual close paren";
        let norm = normalize_spoken_punctuation(raw);
        assert_eq!(norm, "\"hello world\" (as usual)");
    }

    #[test]
    fn test_context_guard_insurance_quote() {
        let raw = "i need an insurance quote for my car period";
        let norm = normalize_spoken_punctuation(raw);
        assert_eq!(norm, "i need an insurance quote for my car.");
    }

    #[test]
    fn test_context_guard_100m_dash() {
        let raw = "he won the 100m dash yesterday period";
        let norm = normalize_spoken_punctuation(raw);
        assert_eq!(norm, "he won the 100m dash yesterday.");
    }

    #[test]
    fn test_context_guard_new_line_of_products() {
        let raw = "we launched a new line of products this spring period";
        let norm = normalize_spoken_punctuation(raw);
        assert_eq!(norm, "we launched a new line of products this spring.");
    }

    #[test]
    fn test_technical_symbols() {
        let raw = "path forward slash to backslash file pipe symbol grep at sign domain hash sign test ampersand done asterisk score under score";
        let norm = normalize_spoken_punctuation(raw);
        assert_eq!(norm, "path / to \\ file | grep @ domain # test & done * score _");
    }

    #[test]
    fn test_brackets_and_braces() {
        let raw = "open bracket item one close bracket open brace config close brace";
        let norm = normalize_spoken_punctuation(raw);
        assert_eq!(norm, "[item one] {config}");
    }
}
