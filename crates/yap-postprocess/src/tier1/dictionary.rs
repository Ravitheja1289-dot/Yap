//! Custom vocabulary dictionary and snippet macro expansion.
//!
//! Provides:
//! 1. Exact phrase replacement for developer jargon, branded keywords, and
//!    casing preservation (`kube ctl` -> `kubectl`, `post gres` -> `PostgreSQL`,
//!    `next j s` -> `Next.js`, `type script` -> `TypeScript`).
//! 2. Snippet macro expansions (`insert zoom link` -> `https://zoom.us/j/...`,
//!    `/cal` -> calendar link) with dynamic template substitution (`{date}`,
//!    `{time}`, `{clipboard}`).

use regex::Regex;

/// Compiled entry storing pre-compiled regex for sub-microsecond matching.
#[derive(Debug, Clone)]
struct CompiledEntry {
    regex: Regex,
    target: String,
}

/// Manager for custom vocabulary replacements and snippet voice macros.
#[derive(Debug, Clone)]
pub struct CustomDictionaryManager {
    dictionary_entries: Vec<CompiledEntry>,
    snippet_entries: Vec<CompiledEntry>,
}

impl Default for CustomDictionaryManager {
    fn default() -> Self {
        Self::new()
    }
}

impl CustomDictionaryManager {
    /// Initializes with default developer dictionary and standard snippets (pre-compiled).
    pub fn new() -> Self {
        let mut mgr = Self {
            dictionary_entries: Vec::new(),
            snippet_entries: Vec::new(),
        };

        // Standard developer dictionary entries
        mgr.add_dictionary_entry("yap", "Yap");
        mgr.add_dictionary_entry("yap flow", "Yap");
        mgr.add_dictionary_entry("kube ctl", "kubectl");
        mgr.add_dictionary_entry("post gres", "PostgreSQL");
        mgr.add_dictionary_entry("postgres", "PostgreSQL");
        mgr.add_dictionary_entry("next j s", "Next.js");
        mgr.add_dictionary_entry("next js", "Next.js");
        mgr.add_dictionary_entry("type script", "TypeScript");
        mgr.add_dictionary_entry("git hub", "GitHub");
        mgr.add_dictionary_entry("supa base", "Supabase");
        mgr.add_dictionary_entry("supabase", "Supabase");
        mgr.add_dictionary_entry("open a i", "OpenAI");
        mgr.add_dictionary_entry("openai", "OpenAI");

        // Standard snippets
        mgr.add_snippet("/cal", "https://cal.com/ravitheja/30min");
        mgr.add_snippet("insert calendar link", "https://cal.com/ravitheja/30min");
        mgr.add_snippet("/zoom", "https://zoom.us/j/9876543210");
        mgr.add_snippet("insert zoom link", "https://zoom.us/j/9876543210");
        mgr.add_snippet("insert my zoom", "https://zoom.us/j/9876543210");

        mgr
    }

    /// Adds or overrides custom dictionary terms with pre-compiled regex.
    pub fn add_dictionary_entry(&mut self, phrase: &str, target: &str) {
        let pattern = format!(r"(?i)\b{}\b", regex::escape(phrase));
        if let Ok(re) = Regex::new(&pattern) {
            self.dictionary_entries.retain(|e| !e.regex.as_str().eq_ignore_ascii_case(&pattern));
            self.dictionary_entries.push(CompiledEntry {
                regex: re,
                target: target.to_string(),
            });
        }
    }

    /// Adds or overrides voice snippets/macros with pre-compiled regex.
    pub fn add_snippet(&mut self, trigger: &str, template: &str) {
        let pattern = format!(r"(?i)(?:^|\b){}(?:\b|$)", regex::escape(trigger));
        if let Ok(re) = Regex::new(&pattern) {
            self.snippet_entries.retain(|e| !e.regex.as_str().eq_ignore_ascii_case(&pattern));
            self.snippet_entries.push(CompiledEntry {
                regex: re,
                target: template.to_string(),
            });
        }
    }

    /// Applies custom dictionary phrase replacements using pre-compiled regexes.
    pub fn apply_dictionary(&self, text: &str) -> String {
        let mut result = text.to_string();
        for entry in &self.dictionary_entries {
            result = entry.regex.replace_all(&result, entry.target.as_str()).into_owned();
        }
        result
    }

    /// Expands voice snippets and macros using pre-compiled regexes.
    pub fn apply_snippets(
        &self,
        text: &str,
        clipboard_content: &str,
        date_str: Option<&str>,
        time_str: Option<&str>,
    ) -> String {
        let mut result = text.to_string();
        let default_date = "2026-11-21";
        let default_time = "12:00";
        let d_str = date_str.unwrap_or(default_date);
        let t_str = time_str.unwrap_or(default_time);

        for entry in &self.snippet_entries {
            if entry.regex.is_match(&result) {
                let expanded = entry
                    .target
                    .replace("{date}", d_str)
                    .replace("{time}", t_str)
                    .replace("{clipboard}", clipboard_content);
                result = entry.regex.replace_all(&result, expanded.as_str()).into_owned();
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_custom_dictionary_replacement() {
        let mgr = CustomDictionaryManager::new();
        let input = "deploy the pod using kube ctl and connect to post gres.";
        let out = mgr.apply_dictionary(input);
        assert_eq!(out, "deploy the pod using kubectl and connect to PostgreSQL.");
    }

    #[test]
    fn test_next_js_typescript() {
        let mgr = CustomDictionaryManager::new();
        let input = "we migrated our app to next j s and type script.";
        let out = mgr.apply_dictionary(input);
        assert_eq!(out, "we migrated our app to Next.js and TypeScript.");
    }

    #[test]
    fn test_snippet_macro() {
        let mgr = CustomDictionaryManager::new();
        let input = "here is the meeting link: insert zoom link";
        let out = mgr.apply_snippets(input, "", None, None);
        assert_eq!(
            out,
            "here is the meeting link: https://zoom.us/j/9876543210"
        );
    }
}
