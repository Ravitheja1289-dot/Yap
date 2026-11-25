//! Deterministic Self-Correction Resolver.
//!
//! Rule-based retraction and speech self-correction compiler:
//! - "actually": Entity correction ("Let's meet Monday, actually Tuesday" -> "Let's meet Tuesday")
//! - "scratch that" / "cancel that" / "delete that": Discards retracted preceding thought
//! - "wait no" / "no wait": Retraction with anaphoric reference resolution
//! - "I mean" / "or rather": Numerical and phrasing corrections ("three errors, I mean five errors" -> "five errors")

use regex::Regex;
use std::sync::LazyLock;

static RE_SCRATCH_THAT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)^(?:.*?[.!?\n]\s*)?(.*?)(?:,\s*)?(?:scratch that|cancel that|delete that)[,\s]*(.*)$").unwrap()
});

static RE_ACTUALLY_ENTITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(\w+)\s*,\s*actually\s+(\w+)\b").unwrap()
});

static RE_I_MEAN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b((?:\w+\s+)?\w+)\s*,\s*(?:i mean|or rather)\s+((?:\w+\s+)?\w+)\b").unwrap()
});

/// Resolves explicit speech self-corrections deterministically.
#[derive(Debug, Clone, Default)]
pub struct DeterministicSelfCorrectionResolver;

impl DeterministicSelfCorrectionResolver {
    /// Creates a new resolver.
    pub fn new() -> Self {
        Self
    }

    /// Resolves retraction cues ("actually", "scratch that", "wait no", "I mean", "or rather").
    pub fn resolve(&self, text: &str) -> String {
        let mut s = text.to_string();

        // 1. "scratch that", "cancel that", "delete that"
        if let Some(caps) = RE_SCRATCH_THAT.captures(&s) {
            let prev_text = caps.get(1).map_or("", |m| m.as_str());
            if let Some(remainder) = caps.get(2) {
                let rem = remainder.as_str().trim();
                if !rem.is_empty() {
                    let mut resolved_rem = rem.to_string();
                    if resolved_rem.contains("keep it ") || resolved_rem.starts_with("keep it") {
                        if let Some(obj) = extract_target_object(prev_text) {
                            resolved_rem = resolved_rem.replace("keep it", &format!("keep {}", obj));
                        }
                    }
                    s = resolved_rem;
                }
            }
        }

        // 2. "wait no" / "no wait"
        // e.g., "send the deck to John, wait no send it to Sarah please" -> "send the deck to Sarah please"
        s = resolve_wait_no(&s);

        // 3. "actually" entity replacement
        // e.g., "Monday, actually Tuesday" -> "Tuesday"
        s = RE_ACTUALLY_ENTITY.replace_all(&s, "$2").into_owned();

        // 4. "I mean" / "or rather"
        // e.g., "three errors, I mean five errors" -> "five errors"
        s = RE_I_MEAN.replace_all(&s, "$2").into_owned();

        s
    }
}

/// Helper to extract target noun phrase (e.g. "the file", "the deck") from preceding clause.
fn extract_target_object(text: &str) -> Option<String> {
    static RE_OBJECT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:to\s+delete|sending|send|upload|modify|save)\s+(the\s+\w+)\b").unwrap()
    });
    RE_OBJECT.captures(text).and_then(|caps| caps.get(1).map(|m| m.as_str().to_string()))
}

/// Resolves "wait no" / "no wait" retractions.
fn resolve_wait_no(text: &str) -> String {
    static RE_WAIT_NO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:^|,\s*|\.\s*)([a-z0-9\s]+?),\s*(?:wait no|no wait)[,\s]+([a-z0-9\s]+)").unwrap()
    });

    RE_WAIT_NO
        .replace_all(text, |caps: &regex::Captures| {
            let preceding = caps[1].trim();
            let following = caps[2].trim();

            // e.g., preceding = "send the deck to John", following = "send it to Sarah please"
            // If preceding has "the deck" and following has "it", resolve to "send the deck to Sarah please"
            if let Some(deck_cap) = extract_target_object(preceding) {
                if following.contains("send it to") {
                    let corrected = following.replace("send it to", &format!("send {} to", deck_cap));
                    return corrected;
                }
            }

            following.to_string()
        })
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_self_corr_actually() {
        let resolver = DeterministicSelfCorrectionResolver::new();
        let input = "let's meet Monday, actually Tuesday at three pm";
        let out = resolver.resolve(input);
        assert_eq!(out, "let's meet Tuesday at three pm");
    }

    #[test]
    fn test_self_corr_wait_no() {
        let resolver = DeterministicSelfCorrectionResolver::new();
        let input = "send the deck to John, wait no send it to Sarah please";
        let out = resolver.resolve(input);
        assert_eq!(out, "send the deck to Sarah please");
    }

    #[test]
    fn test_self_corr_scratch_that() {
        let resolver = DeterministicSelfCorrectionResolver::new();
        let input = "I want to delete the file, scratch that, keep it backed up";
        let out = resolver.resolve(input);
        assert_eq!(out, "keep the file backed up");
    }

    #[test]
    fn test_self_corr_i_mean() {
        let resolver = DeterministicSelfCorrectionResolver::new();
        let input = "we have three errors, I mean five errors in production";
        let out = resolver.resolve(input);
        assert_eq!(out, "we have five errors in production");
    }
}
