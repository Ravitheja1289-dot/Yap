//! Custom vocabulary dictionary and snippet macro expansion.
//!
//! Provides:
//! 1. Longest-phrase-first replacement with Unicode word boundaries (`\p{L}\p{N}_`)
//!    and English contraction guards (`'t` / `’t`) for developer jargon, branded
//!    keywords, and casing preservation (`kube ctl` -> `kubectl`, `post gres` ->
//!    `PostgreSQL`, `next j s` -> `Next.js`, `type script` -> `TypeScript`).
//! 2. Punctuation-stripped full-utterance snippet fast-path (`match_full_utterance_snippet`)
//!    and inline snippet macro expansions (`insert meeting link` -> `https://example.com/meet`,
//!    `/cal` -> calendar link) with rich template substitution (`{date}`, `{time}`,
//!    `{clipboard}`, `{app}`, `{selected}`).

use regex::{Regex, RegexSet};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// Compiled entry storing original phrase, pre-compiled case-insensitive regex, and target text.
#[derive(Debug, Clone)]
struct CompiledEntry {
    phrase: String,
    regex: Regex,
    target: String,
}

/// Manager for custom vocabulary replacements and snippet voice macros.
#[derive(Debug, Clone)]
pub struct CustomDictionaryManager {
    dictionary_entries: Vec<CompiledEntry>,
    dictionary_set: Option<RegexSet>,
    snippet_entries: Vec<CompiledEntry>,
    snippet_set: Option<RegexSet>,
    /// Maps `strip_punct_normalized(trigger)` -> index in `snippet_entries`.
    stripped_snippet_map: HashMap<String, usize>,
}

impl Default for CustomDictionaryManager {
    fn default() -> Self {
        Self::new()
    }
}

impl CustomDictionaryManager {
    /// Creates an empty [`CustomDictionaryManager`] with no dictionary entries or snippets.
    pub fn empty() -> Self {
        Self {
            dictionary_entries: Vec::new(),
            dictionary_set: None,
            snippet_entries: Vec::new(),
            snippet_set: None,
            stripped_snippet_map: HashMap::new(),
        }
    }

    /// Initializes with default developer dictionary entries and an empty snippet table (pre-compiled).
    pub fn new() -> Self {
        let mut mgr = Self::empty();

        // Standard developer dictionary entries
        mgr.insert_dictionary_raw("yap", "Yap");
        mgr.insert_dictionary_raw("yap flow", "Yap");
        mgr.insert_dictionary_raw("kube ctl", "kubectl");
        mgr.insert_dictionary_raw("post gres", "PostgreSQL");
        mgr.insert_dictionary_raw("postgres", "PostgreSQL");
        mgr.insert_dictionary_raw("next j s", "Next.js");
        mgr.insert_dictionary_raw("next js", "Next.js");
        mgr.insert_dictionary_raw("type script", "TypeScript");
        mgr.insert_dictionary_raw("git hub", "GitHub");
        mgr.insert_dictionary_raw("supa base", "Supabase");
        mgr.insert_dictionary_raw("supabase", "Supabase");
        mgr.insert_dictionary_raw("open a i", "OpenAI");
        mgr.insert_dictionary_raw("openai", "OpenAI");

        mgr.rebuild_dictionary_index();
        mgr.rebuild_snippet_index();
        mgr
    }

    /// Clears all custom dictionary entries, voice snippets, and compiled lookup indices.
    pub fn clear(&mut self) {
        self.dictionary_entries.clear();
        self.dictionary_set = None;
        self.snippet_entries.clear();
        self.snippet_set = None;
        self.stripped_snippet_map.clear();
    }

    /// Removes a custom dictionary entry matching `phrase` (ASCII case-insensitive after trimming).
    ///
    /// Rebuilds the dictionary index and returns `true` if an entry was removed.
    pub fn remove_dictionary_entry(&mut self, phrase: &str) -> bool {
        let trimmed = phrase.trim();
        if trimmed.is_empty() {
            return false;
        }
        let prev_len = self.dictionary_entries.len();
        self.dictionary_entries
            .retain(|e| !e.phrase.eq_ignore_ascii_case(trimmed));
        let removed = self.dictionary_entries.len() < prev_len;
        if removed {
            self.rebuild_dictionary_index();
        }
        removed
    }

    /// Removes a voice snippet matching `trigger` (ASCII case-insensitive after trimming).
    ///
    /// Rebuilds the snippet index and returns `true` if a snippet was removed.
    pub fn remove_snippet(&mut self, trigger: &str) -> bool {
        let trimmed = trigger.trim();
        if trimmed.is_empty() {
            return false;
        }
        let prev_len = self.snippet_entries.len();
        self.snippet_entries
            .retain(|e| !e.phrase.eq_ignore_ascii_case(trimmed));
        let removed = self.snippet_entries.len() < prev_len;
        if removed {
            self.rebuild_snippet_index();
        }
        removed
    }

    /// Adds or overrides a custom dictionary term, keeping entries sorted longest-phrase-first.
    pub fn add_dictionary_entry(&mut self, phrase: &str, target: &str) {
        if self.insert_dictionary_raw(phrase, target) {
            self.rebuild_dictionary_index();
        }
    }

    /// Adds or overrides a voice snippet/macro, keeping entries sorted longest-trigger-first.
    pub fn add_snippet(&mut self, trigger: &str, template: &str) {
        if self.insert_snippet_raw(trigger, template) {
            self.rebuild_snippet_index();
        }
    }

    /// Returns all registered dictionary phrases (longest-first).
    pub fn dictionary_phrases(&self) -> Vec<String> {
        self.dictionary_entries
            .iter()
            .map(|e| e.phrase.clone())
            .collect()
    }

    /// Strips punctuation, lowercases, and normalizes whitespace for full-utterance snippet lookup.
    ///
    /// Dashes (`-`, `–`, `—`) act as word separators; all other non-alphanumeric,
    /// non-whitespace characters are removed.
    pub fn strip_punct_normalized(s: &str) -> String {
        let mut buf = String::with_capacity(s.len());
        let mut prev_space = true;

        for ch in s.chars() {
            if ch.is_alphanumeric() {
                for lc in ch.to_lowercase() {
                    buf.push(lc);
                }
                prev_space = false;
            } else if ch.is_whitespace() || matches!(ch, '-' | '–' | '—') {
                if !prev_space {
                    buf.push(' ');
                    prev_space = true;
                }
            }
        }

        if buf.ends_with(' ') {
            buf.pop();
        }
        buf
    }

    /// Checks whether the entire utterance (normalized by stripping punctuation and lowercasing)
    /// matches a registered snippet trigger, returning the template-expanded replacement.
    pub fn match_full_utterance_snippet(
        &self,
        raw_asr: &str,
        clipboard: &str,
        app_name: Option<&str>,
        selected_text: Option<&str>,
    ) -> Option<String> {
        let trimmed = raw_asr.trim();
        if trimmed.is_empty() {
            return None;
        }

        // Handle slash-command full utterances like `"/cal."` without matching bare `"Cal."`
        if trimmed.starts_with('/') {
            let clean_slash = trimmed
                .trim_end_matches(|c: char| !c.is_alphanumeric() && c != '/');
            for entry in &self.snippet_entries {
                if entry.phrase.starts_with('/') && entry.phrase.eq_ignore_ascii_case(clean_slash) {
                    let (date_str, time_str) = format_utc_datetime_now();
                    return Some(expand_template(
                        &entry.target,
                        clipboard,
                        app_name,
                        selected_text,
                        &date_str,
                        &time_str,
                    ));
                }
            }
        }

        let norm = Self::strip_punct_normalized(trimmed);
        if norm.is_empty() {
            return None;
        }

        let &idx = self.stripped_snippet_map.get(&norm)?;
        let entry = self.snippet_entries.get(idx)?;
        let (date_str, time_str) = format_utc_datetime_now();
        Some(expand_template(
            &entry.target,
            clipboard,
            app_name,
            selected_text,
            &date_str,
            &time_str,
        ))
    }

    /// Applies custom dictionary phrase replacements using longest-first, Unicode-boundary matching.
    pub fn apply_dictionary(&self, text: &str) -> String {
        self.apply_dictionary_counted(text).0
    }

    /// Applies custom dictionary replacements and returns `(formatted_text, replacements_count)`.
    pub fn apply_dictionary_counted(&self, text: &str) -> (String, usize) {
        if text.is_empty() || self.dictionary_entries.is_empty() {
            return (text.to_string(), 0);
        }

        let Some(ref set) = self.dictionary_set else {
            return (text.to_string(), 0);
        };

        let set_matches = set.matches(text);
        if !set_matches.matched_any() {
            return (text.to_string(), 0);
        }

        apply_entries_non_overlapping(text, &self.dictionary_entries, &set_matches, |target| {
            target.to_string()
        })
    }

    /// Expands voice snippets and macros using pre-compiled longest-first regexes.
    pub fn apply_snippets(
        &self,
        text: &str,
        clipboard_content: &str,
        date_str: Option<&str>,
        time_str: Option<&str>,
    ) -> String {
        self.apply_snippets_with_context(
            text,
            clipboard_content,
            None,
            None,
            date_str,
            time_str,
        )
        .0
    }

    /// Expands voice snippets with full template context (`{date}`, `{time}`, `{clipboard}`,
    /// `{app}`, `{selected}`) and returns `(formatted_text, replacements_count)`.
    pub fn apply_snippets_with_context(
        &self,
        text: &str,
        clipboard_content: &str,
        app_name: Option<&str>,
        selected_text: Option<&str>,
        date_str: Option<&str>,
        time_str: Option<&str>,
    ) -> (String, usize) {
        if text.is_empty() || self.snippet_entries.is_empty() {
            return (text.to_string(), 0);
        }

        let Some(ref set) = self.snippet_set else {
            return (text.to_string(), 0);
        };

        let set_matches = set.matches(text);
        if !set_matches.matched_any() {
            return (text.to_string(), 0);
        }

        let (computed_date, computed_time) = if date_str.is_none() || time_str.is_none() {
            format_utc_datetime_now()
        } else {
            (String::new(), String::new())
        };
        let d_str = date_str.unwrap_or(&computed_date);
        let t_str = time_str.unwrap_or(&computed_time);

        apply_entries_non_overlapping(text, &self.snippet_entries, &set_matches, |template| {
            expand_template(
                template,
                clipboard_content,
                app_name,
                selected_text,
                d_str,
                t_str,
            )
        })
    }

    fn insert_dictionary_raw(&mut self, phrase: &str, target: &str) -> bool {
        let trimmed = phrase.trim();
        if trimmed.is_empty() {
            return false;
        }
        let Some(re) = compile_phrase_regex(trimmed) else {
            return false;
        };
        self.dictionary_entries
            .retain(|e| !e.phrase.eq_ignore_ascii_case(trimmed));
        self.dictionary_entries.push(CompiledEntry {
            phrase: trimmed.to_string(),
            regex: re,
            target: target.to_string(),
        });
        true
    }

    fn insert_snippet_raw(&mut self, trigger: &str, template: &str) -> bool {
        let trimmed = trigger.trim();
        if trimmed.is_empty() {
            return false;
        }
        let Some(re) = compile_phrase_regex(trimmed) else {
            return false;
        };
        self.snippet_entries
            .retain(|e| !e.phrase.eq_ignore_ascii_case(trimmed));
        self.snippet_entries.push(CompiledEntry {
            phrase: trimmed.to_string(),
            regex: re,
            target: template.to_string(),
        });
        true
    }

    fn rebuild_dictionary_index(&mut self) {
        if self.dictionary_entries.is_empty() {
            self.dictionary_set = None;
            return;
        }
        sort_entries_longest_first(&mut self.dictionary_entries);
        let patterns: Vec<&str> = self
            .dictionary_entries
            .iter()
            .map(|e| e.regex.as_str())
            .collect();
        self.dictionary_set = RegexSet::new(&patterns).ok();
    }

    fn rebuild_snippet_index(&mut self) {
        self.stripped_snippet_map.clear();
        if self.snippet_entries.is_empty() {
            self.snippet_set = None;
            return;
        }
        sort_entries_longest_first(&mut self.snippet_entries);
        let patterns: Vec<&str> = self
            .snippet_entries
            .iter()
            .map(|e| e.regex.as_str())
            .collect();
        self.snippet_set = RegexSet::new(&patterns).ok();

        for (idx, entry) in self.snippet_entries.iter().enumerate() {
            // Keep slash commands out of the punctuation-stripped map so `"Cal."` does not hijack `"/cal"`.
            if entry.phrase.starts_with('/') {
                continue;
            }
            let norm = Self::strip_punct_normalized(&entry.phrase);
            if !norm.is_empty() {
                // Longest-first order guarantees longer phrase keeps priority on collisions.
                self.stripped_snippet_map.entry(norm).or_insert(idx);
            }
        }
    }
}

/// Sorts compiled entries by phrase length descending, breaking ties lexicographically.
fn sort_entries_longest_first(entries: &mut [CompiledEntry]) {
    entries.sort_by(|a, b| {
        b.phrase
            .len()
            .cmp(&a.phrase.len())
            .then_with(|| a.phrase.cmp(&b.phrase))
    });
}

/// Compiles a case-insensitive phrase matcher allowing flexible horizontal whitespace between tokens.
fn compile_phrase_regex(phrase: &str) -> Option<Regex> {
    let parts: Vec<String> = phrase.split_whitespace().map(regex::escape).collect();
    let body = if parts.len() > 1 {
        parts.join(r"[ \t]+")
    } else {
        regex::escape(phrase)
    };
    Regex::new(&format!(r"(?i){}", body)).ok()
}

/// Returns `true` for Unicode letters, Unicode numbers, and `_` (matching `[^\p{L}\p{N}_]`).
#[inline]
fn is_unicode_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Verifies Unicode word boundaries and guards English contractions (`'t` / `’t` and trailing apostrophe suffixes).
fn has_valid_boundaries(text: &str, start: usize, end: usize) -> bool {
    let prefix = &text[..start];
    if let Some(prev) = prefix.chars().next_back() {
        if is_unicode_word_char(prev) {
            return false;
        }
        // Guard suffix fragments like `t` in `don't` or `s` in `user's`.
        if matches!(prev, '\'' | '’') {
            let before_apos = prefix[..prefix.len() - prev.len_utf8()].chars().next_back();
            if before_apos.is_some_and(is_unicode_word_char) {
                return false;
            }
        }
    }

    let suffix = &text[end..];
    if let Some(next) = suffix.chars().next() {
        if is_unicode_word_char(next) {
            return false;
        }
        // Guard `'t` / `’t` contractions so e.g. `"can"` never matches inside `"can't"` / `"can’t"`.
        if matches!(next, '\'' | '’') {
            let after_apos = &suffix[next.len_utf8()..];
            if let Some(ch) = after_apos.chars().next() {
                if matches!(ch, 't' | 'T') {
                    let after_t = after_apos[ch.len_utf8()..].chars().next();
                    if after_t.map_or(true, |c| !is_unicode_word_char(c)) {
                        return false;
                    }
                }
            }
        }
    }

    true
}

/// Collects longest-first, non-overlapping, boundary-validated matches and applies them in one pass.
fn apply_entries_non_overlapping<F>(
    text: &str,
    entries: &[CompiledEntry],
    set_matches: &regex::SetMatches,
    render_target: F,
) -> (String, usize)
where
    F: Fn(&str) -> String,
{
    let mut accepted: Vec<(usize, usize, String)> = Vec::new();

    for idx in set_matches.iter() {
        let entry = &entries[idx];
        let mut rendered_cache: Option<String> = None;
        let mut cursor = 0usize;

        while cursor <= text.len() {
            let Some(m) = entry.regex.find_at(text, cursor) else {
                break;
            };
            let start = m.start();
            let end = m.end();

            if start == end {
                break;
            }

            let overlaps = accepted
                .iter()
                .any(|(s, e, _)| start < *e && end > *s);

            if !overlaps && has_valid_boundaries(text, start, end) {
                let target = rendered_cache
                    .get_or_insert_with(|| render_target(&entry.target))
                    .clone();
                accepted.push((start, end, target));
                cursor = end;
            } else {
                let step = text[start..]
                    .chars()
                    .next()
                    .map_or(1, |c| c.len_utf8());
                cursor = start + step;
            }
        }
    }

    if accepted.is_empty() {
        return (text.to_string(), 0);
    }

    accepted.sort_by_key(|(start, _, _)| *start);

    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    let mut replacements_count = 0usize;

    for (start, end, target) in accepted {
        out.push_str(&text[last..start]);
        if &text[start..end] != target {
            replacements_count += 1;
        }
        out.push_str(&target);
        last = end;
    }
    out.push_str(&text[last..]);

    (out, replacements_count)
}

/// Single-pass template expansion supporting `{date}`, `{time}`, `{clipboard}`, `{app}`, `{selected}`.
fn expand_template(
    template: &str,
    clipboard: &str,
    app_name: Option<&str>,
    selected_text: Option<&str>,
    date_str: &str,
    time_str: &str,
) -> String {
    if !template.contains('{') {
        return template.to_string();
    }

    let mut out = String::with_capacity(template.len() + 32);
    let mut rest = template;

    while let Some(open_idx) = rest.find('{') {
        out.push_str(&rest[..open_idx]);
        let after_open = &rest[open_idx..];
        if let Some(close_idx) = after_open.find('}') {
            let token = &after_open[1..close_idx];
            match token {
                "date" => out.push_str(date_str),
                "time" => out.push_str(time_str),
                "clipboard" => out.push_str(clipboard),
                "app" => out.push_str(app_name.unwrap_or("")),
                "selected" => out.push_str(selected_text.unwrap_or("")),
                _ => out.push_str(&after_open[..=close_idx]),
            }
            rest = &after_open[close_idx + 1..];
        } else {
            out.push_str(after_open);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

/// Formats the current `std::time::SystemTime` as `(YYYY-MM-DD, HH:MM)` UTC.
pub fn format_utc_datetime_now() -> (String, String) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_timestamp_utc(secs)
}

/// Converts Unix epoch seconds into `(YYYY-MM-DD, HH:MM)` UTC using Howard Hinnant's civil calendar algorithm.
fn format_unix_timestamp_utc(secs: u64) -> (String, String) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if month <= 2 { 1 } else { 0 };

    (
        format!("{:04}-{:02}-{:02}", year, month, day),
        format!("{:02}:{:02}", hour, minute),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_custom_dictionary_replacement() {
        let mgr = CustomDictionaryManager::new();
        let input = "deploy the pod using kube ctl and connect to post gres.";
        let (out, count) = mgr.apply_dictionary_counted(input);
        assert_eq!(out, "deploy the pod using kubectl and connect to PostgreSQL.");
        assert_eq!(count, 2);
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
        let mut mgr = CustomDictionaryManager::new();
        mgr.add_snippet("insert zoom link", "https://example.com/meet");
        let input = "here is the meeting link: insert zoom link";
        let out = mgr.apply_snippets(input, "", None, None);
        assert_eq!(
            out,
            "here is the meeting link: https://example.com/meet"
        );
    }

    #[test]
    fn test_longest_phrase_first_and_no_re_replacement() {
        let mut mgr = CustomDictionaryManager::new();
        mgr.add_dictionary_entry("yap", "YAP");
        mgr.add_dictionary_entry("yap flow studio", "Yap Flow Studio");

        let (out, count) = mgr.apply_dictionary_counted("Try yap flow studio and yap today.");
        assert_eq!(out, "Try Yap Flow Studio and YAP today.");
        assert_eq!(count, 2);
    }

    #[test]
    fn test_adjacent_repeated_words_and_unicode_boundaries() {
        let mut mgr = CustomDictionaryManager::new();
        mgr.add_dictionary_entry("café", "Café");
        mgr.add_dictionary_entry("über", "Über");

        let (out, count) = mgr.apply_dictionary_counted("café café! décafé superüber über-fast");
        assert_eq!(out, "Café Café! décafé superüber Über-fast");
        assert_eq!(count, 3);
    }

    #[test]
    fn test_contraction_guards_and_underscore_boundaries() {
        let mut mgr = CustomDictionaryManager::new();
        mgr.add_dictionary_entry("can", "CAN");
        mgr.add_dictionary_entry("won", "WON");
        mgr.add_dictionary_entry("t", "TEE");

        let (out, count) = mgr.apply_dictionary_counted("we can't and won’t, but we can win. can_do");
        assert_eq!(out, "we can't and won’t, but we CAN win. can_do");
        assert_eq!(count, 1);
    }

    #[test]
    fn test_slash_snippet_boundary() {
        let mut mgr = CustomDictionaryManager::new();
        mgr.add_snippet("/cal", "https://example.com/cal");
        mgr.add_snippet("/zoom", "https://example.com/meet");
        let (out, count) = mgr.apply_snippets_with_context(
            "Book via /cal or /zoom",
            "",
            None,
            None,
            None,
            None,
        );
        assert_eq!(
            out,
            "Book via https://example.com/cal or https://example.com/meet"
        );
        assert_eq!(count, 2);
    }

    #[test]
    fn test_strip_punct_normalized_and_full_utterance_fast_path() {
        assert_eq!(
            CustomDictionaryManager::strip_punct_normalized("  Insert, ZOOM link?! "),
            "insert zoom link"
        );
        assert_eq!(
            CustomDictionaryManager::strip_punct_normalized("Follow-up email."),
            "follow up email"
        );

        let mut mgr = CustomDictionaryManager::new();
        mgr.add_snippet("insert zoom link", "https://example.com/meet");
        mgr.add_snippet("/cal", "https://example.com/cal");
        assert_eq!(
            mgr.match_full_utterance_snippet("Insert zoom link.", "", None, None),
            Some("https://example.com/meet".to_string())
        );
        assert_eq!(
            mgr.match_full_utterance_snippet("/cal.", "", None, None),
            Some("https://example.com/cal".to_string())
        );
        assert_eq!(
            mgr.match_full_utterance_snippet("Cal.", "", None, None),
            None
        );
        assert_eq!(
            mgr.match_full_utterance_snippet("please insert zoom link", "", None, None),
            None
        );
    }

    #[test]
    fn test_rich_template_tokens_and_real_system_time() {
        let mut mgr = CustomDictionaryManager::new();
        mgr.add_snippet(
            "bug report",
            "[{date} {time}] App={app} Sel={selected} Clip={clipboard}",
        );

        let (d_before, _) = format_utc_datetime_now();
        let (out, count) = mgr.apply_snippets_with_context(
            "bug report",
            "{selected}",
            Some("Code.exe"),
            Some("panic!()"),
            None,
            None,
        );
        let (d_after, _) = format_utc_datetime_now();
        assert_eq!(count, 1);
        assert!(out.contains("App=Code.exe Sel=panic!() Clip={selected}"));
        assert!(out.contains(&d_before) || out.contains(&d_after));
        assert!(out.starts_with('['));
        let bracket_end = out.find(']').expect("closing bracket");
        let ts = &out[1..bracket_end];
        let (date_part, time_part) = ts.split_once(' ').expect("date and time");
        assert_eq!(date_part.len(), 10);
        assert_eq!(&date_part[4..5], "-");
        assert_eq!(&date_part[7..8], "-");
        assert!(date_part
            .bytes()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit()));
        assert_eq!(time_part.len(), 5);
        assert_eq!(&time_part[2..3], ":");
        assert!(time_part
            .bytes()
            .enumerate()
            .all(|(i, b)| i == 2 || b.is_ascii_digit()));

        let (d, t) = format_unix_timestamp_utc(0);
        assert_eq!(d, "1970-01-01");
        assert_eq!(t, "00:00");
    }

    #[test]
    fn test_empty_clear_and_remove_methods() {
        let mut empty = CustomDictionaryManager::empty();
        assert!(empty.dictionary_phrases().is_empty());
        assert!(empty.dictionary_set.is_none());
        assert!(empty.snippet_set.is_none());
        assert_eq!(empty.apply_dictionary("kube ctl"), "kube ctl");
        assert_eq!(
            empty.match_full_utterance_snippet("/cal", "", None, None),
            None
        );

        empty.add_dictionary_entry("rust lang", "Rust");
        empty.add_snippet("/meet", "https://example.com/meet");
        assert!(empty.dictionary_set.is_some());
        assert!(empty.snippet_set.is_some());
        assert_eq!(empty.apply_dictionary("rust lang"), "Rust");
        assert_eq!(
            empty.match_full_utterance_snippet("/meet", "", None, None),
            Some("https://example.com/meet".to_string())
        );

        assert!(empty.remove_dictionary_entry("  RUST LANG  "));
        assert!(!empty.remove_dictionary_entry("rust lang"));
        assert!(!empty.remove_dictionary_entry("   "));
        assert!(empty.dictionary_phrases().is_empty());
        assert!(empty.dictionary_set.is_none());
        assert_eq!(empty.apply_dictionary("rust lang"), "rust lang");

        assert!(empty.remove_snippet(" /MEET "));
        assert!(!empty.remove_snippet("/meet"));
        assert!(!empty.remove_snippet(""));
        assert!(empty.snippet_set.is_none());
        assert_eq!(
            empty.match_full_utterance_snippet("/meet", "", None, None),
            None
        );

        let mut mgr = CustomDictionaryManager::new();
        assert!(!mgr.dictionary_phrases().is_empty());
        assert_eq!(
            mgr.match_full_utterance_snippet("/cal", "", None, None),
            None
        );
        assert_eq!(
            mgr.match_full_utterance_snippet("insert zoom link", "", None, None),
            None
        );

        mgr.add_snippet("/cal", "https://example.com/cal");
        assert!(mgr.snippet_set.is_some());
        mgr.clear();
        assert!(mgr.dictionary_phrases().is_empty());
        assert!(mgr.dictionary_set.is_none());
        assert!(mgr.snippet_set.is_none());
        assert_eq!(mgr.apply_dictionary("kube ctl"), "kube ctl");
        assert_eq!(
            mgr.match_full_utterance_snippet("/cal", "", None, None),
            None
        );
    }
}
