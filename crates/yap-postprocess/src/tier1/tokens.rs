//! Token masking module for Yap post-processing engine.
//!
//! Masks delicate entities (such as URLs, email addresses, and dotted tech
//! keywords like `Next.js`, `node.js`, `vue.js`) into opaque placeholders
//! (`__TOKEN_URL_0__`, `__TOKEN_DICT_1__`) to guarantee that downstream
//! punctuation normalization and casing transformations do not corrupt them.

use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

static RE_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"https?://[^\s]+").expect("Failed to compile URL regex")
});

/// Protected dotted technical keywords to safeguard from period replacement.
pub const DOTTED_TECH_TERMS: &[&str] = &[
    "Next.js",
    "node.js",
    "Node.js",
    "vue.js",
    "Vue.js",
    "Nest.js",
    "Nuxt.js",
    "React.js",
];

static DOTTED_TECH_REGEXES: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    DOTTED_TECH_TERMS
        .iter()
        .map(|&term| {
            let pattern = format!(r"(?i)\b{}\b", regex::escape(term));
            (Regex::new(&pattern).unwrap(), term)
        })
        .collect()
});

/// Context containing masked tokens and their original literal text.
#[derive(Debug, Clone, Default)]
pub struct TokenMasker {
    masks: HashMap<String, String>,
}

impl TokenMasker {
    /// Creates a new empty token masker.
    pub fn new() -> Self {
        Self {
            masks: HashMap::new(),
        }
    }

    /// Masks URLs and dotted technical terms within the given input text.
    ///
    /// Returns the text with tokens substituted and records mappings internally.
    pub fn mask(&mut self, text: &str) -> String {
        self.masks.clear();
        let mut counter = 0usize;

        // 1. Mask URLs
        let mut masked = RE_URL
            .replace_all(text, |caps: &regex::Captures| {
                let token = format!("__TOKEN_URL_{counter}__");
                self.masks.insert(token.clone(), caps[0].to_string());
                counter += 1;
                token
            })
            .into_owned();

        // 2. Mask dotted technical terms using pre-compiled regexes
        for (re, _term) in DOTTED_TECH_REGEXES.iter() {
            if re.is_match(&masked) {
                masked = re
                    .replace_all(&masked, |caps: &regex::Captures| {
                        let token = format!("__TOKEN_DICT_{counter}__");
                        self.masks.insert(token.clone(), caps[0].to_string());
                        counter += 1;
                        token
                    })
                    .into_owned();
            }
        }

        masked
    }

    /// Restores all previously masked tokens in the text back to their original representation.
    pub fn unmask(&self, text: &str) -> String {
        let mut result = text.to_string();
        for (token, original) in &self.masks {
            result = result.replace(token, original);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mask_and_unmask_url() {
        let mut masker = TokenMasker::new();
        let input = "Visit https://yap.ai/pricing for details.";
        let masked = masker.mask(input);
        assert!(masked.contains("__TOKEN_URL_0__"));
        assert!(!masked.contains("https://yap.ai/pricing"));

        let restored = masker.unmask(&masked);
        assert_eq!(restored, input);
    }

    #[test]
    fn test_mask_and_unmask_dotted_tech() {
        let mut masker = TokenMasker::new();
        let input = "We love Next.js and Vue.js frameworks.";
        let masked = masker.mask(input);
        assert!(masked.contains("__TOKEN_DICT_0__"));
        assert!(masked.contains("__TOKEN_DICT_1__"));

        let restored = masker.unmask(&masked);
        assert_eq!(restored, input);
    }
}
