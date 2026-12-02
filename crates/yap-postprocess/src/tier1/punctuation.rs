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
use std::borrow::Cow;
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

/// Returns `true` if `haystack` contains `needle_lower` using zero-allocation ASCII
/// case-insensitive byte-window comparison.
///
/// # Parameters
/// - `haystack`: Input UTF-8 string slice to scan.
/// - `needle_lower`: Lowercase ASCII byte pattern to search for.
///
/// # Edge Cases & Safety
/// - Returns `true` immediately when `needle_lower` is empty (preventing `.windows(0)` panics).
/// - Returns `false` immediately when `haystack.len() < needle_lower.len()`.
/// - UTF-8 safe for pure ASCII needles: ASCII bytes (`0x00..=0x7F`) can never match inside
///   UTF-8 multi-byte leading (`>= 0xC0`) or continuation (`0x80..=0xBF`) bytes.
///
/// # Thread Safety
/// Pure, stateless, and `Send + Sync`.
#[inline]
fn contains_ascii_ci(haystack: &str, needle_lower: &[u8]) -> bool {
    let n = needle_lower.len();
    if n == 0 {
        return true;
    }
    if haystack.len() < n {
        return false;
    }
    haystack
        .as_bytes()
        .windows(n)
        .any(|w| w.eq_ignore_ascii_case(needle_lower))
}

/// Returns `true` if `haystack` starts with `prefix_lower` using zero-allocation
/// ASCII case-insensitive comparison.
///
/// # Parameters
/// - `haystack`: Candidate string slice (typically a trimmed match suffix).
/// - `prefix_lower`: Expected lowercase ASCII prefix.
///
/// # Edge Cases & Safety
/// - Returns `true` when `prefix_lower` is empty.
/// - Slices `.as_bytes()` after checking `haystack.len() >= n` so multi-byte UTF-8
///   boundaries can never cause a slice panic.
///
/// # Thread Safety
/// Pure, stateless, and `Send + Sync`.
#[inline]
fn starts_with_ascii_ci(haystack: &str, prefix_lower: &str) -> bool {
    let n = prefix_lower.len();
    haystack.len() >= n && haystack.as_bytes()[..n].eq_ignore_ascii_case(prefix_lower.as_bytes())
}

/// Returns `true` if `haystack` starts with any ASCII lowercase prefix in `prefixes_lower`.
#[inline]
fn starts_with_any_ascii_ci(haystack: &str, prefixes_lower: &[&str]) -> bool {
    prefixes_lower
        .iter()
        .any(|&term| starts_with_ascii_ci(haystack, term))
}

/// Returns `true` if `word` equals any candidate in `candidates` ASCII case-insensitively.
#[inline]
fn equals_any_ascii_ci(word: &str, candidates: &[&str]) -> bool {
    candidates.iter().any(|&w| w.eq_ignore_ascii_case(word))
}

/// Extracts the immediately preceding whitespace-separated token from `prefix`,
/// trimming outer punctuation while preserving internal/boundary hyphens.
#[inline]
fn prev_trimmed_word(prefix: &str) -> &str {
    prefix
        .trim_end()
        .split_whitespace()
        .last()
        .unwrap_or("")
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '-')
}

/// Applies `re.replace_all` to `text`, updating `text` only when a replacement occurred.
///
/// Avoids cloning or reallocating `text` when `re` returns `Cow::Borrowed`.
#[inline]
fn apply_regex(text: &mut Cow<'_, str>, re: &Regex, rep: &str) {
    let owned = match re.replace_all(text, rep) {
        Cow::Owned(s) => Some(s),
        Cow::Borrowed(_) => None,
    };
    if let Some(s) = owned {
        *text = Cow::Owned(s);
    }
}

/// Applies a guarded `Cow`-returning replacement function, updating `text` only when modified.
#[inline]
fn apply_guarded<F>(text: &mut Cow<'_, str>, f: F)
where
    F: FnOnce(&str) -> Cow<'_, str>,
{
    let owned = match f(text) {
        Cow::Owned(s) => Some(s),
        Cow::Borrowed(_) => None,
    };
    if let Some(s) = owned {
        *text = Cow::Owned(s);
    }
}

/// Executes a guarded regex replacement over `text` without allocating on no-op inputs.
///
/// Returns `Cow::Borrowed(text)` immediately if `re` matches nothing, or if `keep_literal`
/// evaluates to `true` for every match found.
fn replace_guarded_with<'a, F>(
    text: &'a str,
    re: &Regex,
    replacement: &str,
    mut keep_literal: F,
) -> Cow<'a, str>
where
    F: FnMut(&str, usize, usize) -> bool,
{
    let mut matches = re.find_iter(text).peekable();
    if matches.peek().is_none() {
        return Cow::Borrowed(text);
    }

    let mut result: Option<String> = None;
    let mut last_idx = 0;

    for m in matches {
        let start = m.start();
        let end = m.end();
        if keep_literal(text, start, end) {
            continue;
        }

        let buf = result.get_or_insert_with(|| String::with_capacity(text.len()));
        buf.push_str(&text[last_idx..start]);
        buf.push_str(replacement);
        last_idx = end;
    }

    match result {
        Some(mut buf) => {
            buf.push_str(&text[last_idx..]);
            Cow::Owned(buf)
        }
        None => Cow::Borrowed(text),
    }
}

/// Normalizes spoken punctuation phrases and technical symbols into written typographical symbols.
///
/// Uses zero-wasted-pass ASCII case-insensitive substring pre-checks and `Cow<'_, str>`
/// copy-on-write state so regex passes whose trigger keywords do not appear are skipped
/// completely without heap allocations.
///
/// # Parameters
/// - `input`: Raw or token-masked transcript text.
///
/// # Edge Cases
/// - Preserves literal English phrases guarded by prefix/suffix context ("grace period",
///   "period of time", "insurance quote", "100m dash", "new line of products", "colon cancer").
/// - Avoids false matches on superstrings via word-boundary regexes after substring pre-checks.
/// - Cleanly passes through plain text with a single final allocation.
///
/// # Thread Safety
/// Safe for concurrent invocation across threads; all compiled regexes reside in `LazyLock`.
pub fn normalize_spoken_punctuation(input: &str) -> String {
    let mut text = Cow::Borrowed(input);

    // 1. Structural line and paragraph breaks
    if contains_ascii_ci(&text, b"paragraph") {
        apply_regex(&mut text, &RE_NEW_PARAGRAPH, "\n\n");
    }
    if contains_ascii_ci(&text, b"new") && contains_ascii_ci(&text, b"line") {
        apply_guarded(&mut text, replace_newline_guarded);
    }

    // 2. High-priority explicit punctuation phrases
    if contains_ascii_ci(&text, b"question") {
        apply_regex(&mut text, &RE_QUESTION_MARK, "?");
    }
    if contains_ascii_ci(&text, b"exclamation") {
        apply_regex(&mut text, &RE_EXCLAMATION, "!");
    }
    if contains_ascii_ci(&text, b"ellipsis") || contains_ascii_ci(&text, b"dot") {
        apply_regex(&mut text, &RE_ELLIPSIS, "...");
    }
    if contains_ascii_ci(&text, b"colon") {
        apply_regex(&mut text, &RE_SEMICOLON, ";");
    }
    if contains_ascii_ci(&text, b"comma") {
        apply_regex(&mut text, &RE_COMMA, ",");
    }
    if contains_ascii_ci(&text, b"full") {
        apply_regex(&mut text, &RE_FULL_STOP, ".");
    }

    // 3. Colon with context guard
    if contains_ascii_ci(&text, b"colon") {
        apply_guarded(&mut text, replace_colon_guarded);
    }

    // 4. Period with context guard
    if contains_ascii_ci(&text, b"period") {
        apply_guarded(&mut text, replace_period_guarded);
    }

    // 5. Technical Symbols
    if contains_ascii_ci(&text, b"slash") {
        if contains_ascii_ci(&text, b"forward") {
            apply_regex(&mut text, &RE_FORWARD_SLASH, "/");
        }
        if contains_ascii_ci(&text, b"slash") {
            apply_guarded(&mut text, replace_slash_guarded);
        }
        if contains_ascii_ci(&text, b"back") && contains_ascii_ci(&text, b"slash") {
            apply_regex(&mut text, &RE_BACKSLASH, "\\");
        }
    }
    if contains_ascii_ci(&text, b"pipe") || contains_ascii_ci(&text, b"vertical") {
        apply_regex(&mut text, &RE_EXPLICIT_PIPE, "|");
    }
    if contains_ascii_ci(&text, b"pipe") {
        apply_guarded(&mut text, replace_pipe_guarded);
    }
    if contains_ascii_ci(&text, b"tilde") {
        apply_regex(&mut text, &RE_TILDE, "~");
    }
    if contains_ascii_ci(&text, b"sign") || contains_ascii_ci(&text, b"symbol") {
        apply_regex(&mut text, &RE_AT_SIGN, "@");
    }
    if contains_ascii_ci(&text, b"hash")
        || contains_ascii_ci(&text, b"pound")
        || contains_ascii_ci(&text, b"number")
    {
        apply_regex(&mut text, &RE_HASH_SIGN, "#");
    }
    if contains_ascii_ci(&text, b"ampersand")
        || contains_ascii_ci(&text, b"sign")
        || contains_ascii_ci(&text, b"symbol")
    {
        apply_regex(&mut text, &RE_AMPERSAND, "&");
    }
    if contains_ascii_ci(&text, b"asterisk") || contains_ascii_ci(&text, b"star") {
        apply_regex(&mut text, &RE_ASTERISK, "*");
    }
    if contains_ascii_ci(&text, b"under") && contains_ascii_ci(&text, b"score") {
        apply_regex(&mut text, &RE_UNDERSCORE, "_");
    }
    if contains_ascii_ci(&text, b"bracket") {
        if contains_ascii_ci(&text, b"square") {
            apply_regex(&mut text, &RE_BRACKETS_EMPTY, "[]");
        }
        if contains_ascii_ci(&text, b"bracket") {
            apply_regex(&mut text, &RE_BRACKET_OPEN, "[");
        }
        if contains_ascii_ci(&text, b"bracket") {
            apply_regex(&mut text, &RE_BRACKET_CLOSE, "]");
        }
    }
    if contains_ascii_ci(&text, b"brace") || contains_ascii_ci(&text, b"bracket") {
        if contains_ascii_ci(&text, b"brace") {
            apply_regex(&mut text, &RE_BRACES_EMPTY, "{}");
        }
        if contains_ascii_ci(&text, b"brace") || contains_ascii_ci(&text, b"bracket") {
            apply_regex(&mut text, &RE_BRACE_OPEN, "{");
        }
        if contains_ascii_ci(&text, b"brace") || contains_ascii_ci(&text, b"bracket") {
            apply_regex(&mut text, &RE_BRACE_CLOSE, "}");
        }
    }

    // 6. Dashes, Parentheses, and Quotes
    if contains_ascii_ci(&text, b"dash") || contains_ascii_ci(&text, b"hyphen") {
        apply_regex(&mut text, &RE_EXPLICIT_DASH, " - ");
        if contains_ascii_ci(&text, b"dash") {
            apply_guarded(&mut text, replace_dash_guarded);
        }
    }
    if contains_ascii_ci(&text, b"paren") {
        apply_regex(&mut text, &RE_OPEN_PAREN, "(");
        if contains_ascii_ci(&text, b"paren") {
            apply_regex(&mut text, &RE_CLOSE_PAREN, ")");
        }
    }
    if contains_ascii_ci(&text, b"quote") {
        apply_regex(&mut text, &RE_EXPLICIT_CLOSE_QUOTE, "\"");
        if contains_ascii_ci(&text, b"quote") {
            apply_regex(&mut text, &RE_EXPLICIT_OPEN_QUOTE, "\"");
        }
        if contains_ascii_ci(&text, b"quote") {
            apply_guarded(&mut text, replace_quote_guarded);
        }
    }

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

    if text.bytes().any(|b| b.is_ascii_whitespace())
        && text
            .bytes()
            .any(|b| matches!(b, b'.' | b',' | b'!' | b'?' | b':' | b';'))
    {
        apply_regex(&mut text, &RE_SPACE_BEFORE_PUNCT, "$1");
    }
    if text.contains('"') {
        apply_regex(&mut text, &RE_QUOTE_CLEAN, "\"$1\"");
    }
    if text.contains('(') && text.contains(')') {
        apply_regex(&mut text, &RE_PAREN_CLEAN, "($1)");
    }
    if text.contains('[') && text.contains(']') {
        apply_regex(&mut text, &RE_BRACKET_CLEAN, "[$1]");
    }
    if text.contains('{') && text.contains('}') {
        apply_regex(&mut text, &RE_BRACE_CLEAN, "{$1}");
    }

    text.into_owned()
}

/// Guarded replacement of the phrase "new line", avoiding corruption in phrases like "new line of products".
///
/// Returns `Cow::Borrowed` when no unguarded matches occur. Thread-safe via `LazyLock`.
fn replace_newline_guarded(text: &str) -> Cow<'_, str> {
    static RE_NEW_LINE_WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bnew\s*line\b").unwrap()
    });

    replace_guarded_with(text, &RE_NEW_LINE_WORD, "\n", |full, start, end| {
        let suffix = full[end..].trim_start();
        if starts_with_any_ascii_ci(suffix, NEW_LINE_GUARD_FOLLOWING) {
            return true;
        }
        let prev_word = prev_trimmed_word(&full[..start]);
        equals_any_ascii_ci(prev_word, NEW_LINE_GUARD_WORDS)
    })
}

/// Guarded replacement of the word "dash", avoiding corruption in phrases like "100m dash" or "a dash of salt".
///
/// Returns `Cow::Borrowed` when no unguarded matches occur. Thread-safe via `LazyLock`.
fn replace_dash_guarded(text: &str) -> Cow<'_, str> {
    static RE_DASH_WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bdash\b").unwrap()
    });

    replace_guarded_with(text, &RE_DASH_WORD, " - ", |full, start, end| {
        let suffix = full[end..].trim_start();
        let has_guarded_suffix = starts_with_any_ascii_ci(suffix, DASH_GUARD_FOLLOWING);

        let prev_word = prev_trimmed_word(&full[..start]);
        let is_distance_or_number = if prev_word.ends_with(['m', 'M']) && prev_word.len() > 1 {
            prev_word[..prev_word.len() - 1]
                .bytes()
                .all(|b| b.is_ascii_digit())
        } else {
            !prev_word.is_empty() && prev_word.bytes().all(|b| b.is_ascii_digit())
        };

        has_guarded_suffix
            || is_distance_or_number
            || equals_any_ascii_ci(prev_word, DASH_GUARD_WORDS)
    })
}

/// Guarded replacement of standalone "quote", avoiding corruption in phrases like "insurance quote".
///
/// Returns `Cow::Borrowed` when no unguarded matches occur. Thread-safe via `LazyLock`.
fn replace_quote_guarded(text: &str) -> Cow<'_, str> {
    static RE_QUOTE_WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bquote\b").unwrap()
    });

    replace_guarded_with(text, &RE_QUOTE_WORD, "\"", |full, start, end| {
        let suffix = full[end..].trim_start();
        let has_guarded_suffix = starts_with_any_ascii_ci(suffix, QUOTE_GUARD_FOLLOWING);

        let prev_word = prev_trimmed_word(&full[..start]);
        has_guarded_suffix || equals_any_ascii_ci(prev_word, QUOTE_GUARD_WORDS)
    })
}

/// Guarded replacement of the word "slash", avoiding corruption in phrases like "slash prices" or "and slash".
///
/// Returns `Cow::Borrowed` when no unguarded matches occur. Thread-safe via `LazyLock`.
fn replace_slash_guarded(text: &str) -> Cow<'_, str> {
    static RE_SLASH_WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bslash\b").unwrap()
    });
    const SLASH_GUARD_FOLLOWING: &[&str] = &["and burn", "prices", "costs", "guitarist"];

    replace_guarded_with(text, &RE_SLASH_WORD, "/", |full, start, end| {
        let suffix = full[end..].trim_start();
        if starts_with_any_ascii_ci(suffix, SLASH_GUARD_FOLLOWING) {
            return true;
        }
        let prev_word = full[..start]
            .trim_end()
            .split_whitespace()
            .last()
            .unwrap_or("");
        prev_word.eq_ignore_ascii_case("and") || prev_word.eq_ignore_ascii_case("or")
    })
}

/// Guarded replacement of the word "pipe" to `'|'`, preserving idioms like "pipe dream" and physical pipes.
///
/// Returns `Cow::Borrowed` when no unguarded matches occur. Thread-safe via `LazyLock`.
fn replace_pipe_guarded(text: &str) -> Cow<'_, str> {
    static RE_PIPE_WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bpipe\b").unwrap()
    });
    const PIPE_GUARD_FOLLOWING: &[&str] = &[
        "dream", "line", "lines", "cleaner", "wrench", "tobacco",
    ];
    const PIPE_GUARD_PREFIXES: &[&str] = &[
        "water", "lead", "drain", "smoking", "tobacco", "copper", "gas", "oil", "a", "the",
    ];

    replace_guarded_with(text, &RE_PIPE_WORD, "|", |full, start, end| {
        let suffix = full[end..].trim_start();
        if starts_with_any_ascii_ci(suffix, PIPE_GUARD_FOLLOWING) {
            return true;
        }
        let prev_word = full[..start]
            .trim_end()
            .split_whitespace()
            .last()
            .unwrap_or("");
        equals_any_ascii_ci(prev_word, PIPE_GUARD_PREFIXES)
    })
}

/// Guarded replacement of the word "colon", avoiding corruption in medical terms and "semi-colon" fallbacks.
///
/// Returns `Cow::Borrowed` when no unguarded matches occur. Thread-safe via `LazyLock`.
fn replace_colon_guarded(text: &str) -> Cow<'_, str> {
    static RE_COLON_WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bcolon\b").unwrap()
    });

    replace_guarded_with(text, &RE_COLON_WORD, ":", |full, start, end| {
        let prefix = full[..start].trim_end();
        let is_semi =
            prefix.ends_with("semi") || prefix.ends_with("semi-") || prefix.ends_with("semi ");
        if is_semi {
            return true;
        }
        let suffix = full[end..].trim_start();
        starts_with_any_ascii_ci(suffix, COLON_GUARD_FOLLOWING)
    })
}

/// Guarded replacement of the word "period", avoiding corruption in phrases like "grace period" or "period of time".
///
/// Returns `Cow::Borrowed` when no unguarded matches occur. Thread-safe via `LazyLock`.
fn replace_period_guarded(text: &str) -> Cow<'_, str> {
    static RE_PERIOD_WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bperiod\b").unwrap()
    });

    replace_guarded_with(text, &RE_PERIOD_WORD, ".", |full, start, end| {
        let suffix = full[end..].trim_start();
        if starts_with_any_ascii_ci(suffix, PERIOD_GUARD_FOLLOWING) {
            return true;
        }
        let prev_word = prev_trimmed_word(&full[..start]);
        equals_any_ascii_ci(prev_word, PERIOD_GUARD_WORDS)
    })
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

    #[test]
    fn test_ascii_ci_helpers_and_edge_cases() {
        assert!(contains_ascii_ci("Hello World", b""));
        assert!(contains_ascii_ci("FORWARD SLASH", b"slash"));
        assert!(contains_ascii_ci("Tilde", b"tilde"));
        assert!(!contains_ascii_ci("abc", b"abcd"));
        assert!(!contains_ascii_ci("", b"a"));
        assert!(!contains_ascii_ci("über naïve café", b"cafe"));
        assert!(contains_ascii_ci("über Slash café", b"slash"));

        assert!(starts_with_ascii_ci("Products here", ""));
        assert!(starts_with_ascii_ci("Products here", "products"));
        assert!(starts_with_ascii_ci("OF TIME", "of time"));
        assert!(!starts_with_ascii_ci("of", "of time"));
        assert!(!starts_with_ascii_ci("über", "uber"));
    }

    #[test]
    fn test_case_insensitive_technical_symbols_and_unquote() {
        assert_eq!(
            normalize_spoken_punctuation("api FORWARD SLASH users"),
            "api / users"
        );
        assert_eq!(
            normalize_spoken_punctuation("home Tilde slash config"),
            "home ~ / config"
        );
        assert_eq!(
            normalize_spoken_punctuation("OPEN CURLY BRACKET key CLOSE CURLY BRACKET"),
            "{key}"
        );
        assert_eq!(
            normalize_spoken_punctuation("OPEN QUOTE hello world unquote"),
            "\"hello world\""
        );
        assert_eq!(
            normalize_spoken_punctuation("OPEN QUOTE hello world UNQUOTE"),
            "\"hello world\""
        );
        assert_eq!(
            normalize_spoken_punctuation(
                "BACKSLASH path VERTICAL BAR grep AT SIGN host POUND SIGN tag AND SIGN run STAR SYMBOL key UNDER SCORE id"
            ),
            "\\ path | grep @ host # tag & run * key _ id"
        );
        assert_eq!(
            normalize_spoken_punctuation(
                "EMPTY SQUARE BRACKETS and EMPTY CURLY BRACES LEFT PARENTHESIS ok RIGHT PARENTHESIS"
            ),
            "[] and {} (ok)"
        );
    }

    #[test]
    fn test_false_substring_match_safety() {
        let inputs = [
            "the periodical arrived on time",
            "an underscoreless identifier is valid",
            "the quotation was approved yesterday",
            "keep unquoted strings intact",
            "they slashed prices across the board",
            "that idea was a pipedream",
            "her dashed hopes recovered quickly",
            "scheduled a colonoscopy next week",
            "avoid extra semicolons and commas",
            "a bracketed expression inside parentheses",
        ];
        for text in inputs {
            assert_eq!(normalize_spoken_punctuation(text), text);
        }

        // Case-insensitive guard checks remain intact
        assert_eq!(
            normalize_spoken_punctuation("within the GRACE PERIOD PERIOD"),
            "within the GRACE PERIOD."
        );
        assert_eq!(
            normalize_spoken_punctuation("need an INSURANCE QUOTE today PERIOD"),
            "need an INSURANCE QUOTE today."
        );
        assert_eq!(
            normalize_spoken_punctuation("won the 100M DASH yesterday PERIOD"),
            "won the 100M DASH yesterday."
        );
        assert_eq!(
            normalize_spoken_punctuation("a NEW LINE OF PRODUCTS launched"),
            "a NEW LINE OF PRODUCTS launched"
        );
        assert_eq!(
            normalize_spoken_punctuation("screen for COLON CANCER early"),
            "screen for COLON CANCER early"
        );
    }

    #[test]
    fn test_plain_text_passthrough_and_zero_alloc_guarded_cow() {
        let plain = [
            "",
            "plain text without any punctuation commands",
            "Hello, world! Everything already looks clean: 100% ready.",
            "Café résumé naïve — unicode stays intact",
        ];
        for text in plain {
            assert_eq!(normalize_spoken_punctuation(text), text);
        }

        // Guarded helpers return Cow::Borrowed when there are no matches or all matches are guarded
        assert!(matches!(
            replace_period_guarded("the periodical is here"),
            Cow::Borrowed(_)
        ));
        assert!(matches!(
            replace_period_guarded("within their grace period"),
            Cow::Borrowed(_)
        ));
        assert!(matches!(
            replace_newline_guarded("a new line of products"),
            Cow::Borrowed(_)
        ));
        assert!(matches!(
            replace_quote_guarded("an insurance quote for you"),
            Cow::Borrowed(_)
        ));
        assert!(matches!(
            replace_dash_guarded("the 100m dash event"),
            Cow::Borrowed(_)
        ));
        assert!(matches!(
            replace_colon_guarded("colon cancer screening"),
            Cow::Borrowed(_)
        ));
        assert!(matches!(
            replace_slash_guarded("slash prices today"),
            Cow::Borrowed(_)
        ));
        assert!(matches!(
            replace_pipe_guarded("just a pipe dream"),
            Cow::Borrowed(_)
        ));
    }
}
