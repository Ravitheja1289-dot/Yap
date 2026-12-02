//! Local dictionary auto-learning from post-paste user edits.
//!
//! Mirrors Wispr Flow's client-side alignment candidate extractor:
//! - Computes word-level Levenshtein alignment between pasted text and user-edited text.
//! - Extracts contiguous substitution spans (`<= 3` words).
//! - Filters stopwords, pure numbers, single-letter fragments, English contractions/possessives,
//!   and terms already present in the user's dictionary.
//! - Prioritizes capitalized / mixed-case / branded technical tokens and caps at 4 candidates.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::LazyLock;

static STOPWORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    [
        "a", "an", "and", "are", "as", "at", "be", "but", "by", "can", "could", "did", "do",
        "does", "for", "from", "had", "has", "have", "he", "her", "here", "hers", "him", "his",
        "i", "if", "in", "into", "is", "it", "its", "just", "me", "my", "no", "not", "of", "on",
        "or", "our", "out", "she", "so", "some", "that", "the", "their", "them", "then", "there",
        "these", "they", "this", "to", "too", "up", "us", "was", "we", "were", "what", "when",
        "where", "which", "who", "will", "with", "would", "you", "your",
    ]
    .into_iter()
    .collect()
});

/// Word-level alignment operation between pasted and edited text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlignmentOp {
    /// Identical token.
    Match(String),
    /// Substituted token `(original_pasted, corrected_edited)`.
    Sub(String, String),
    /// Inserted token in edited text.
    Ins(String),
    /// Deleted token from pasted text.
    Del(String),
}

/// Result of comparing pasted text against post-paste edited text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditAlignmentSummary {
    /// Ordered sequence of word alignment operations.
    pub ops: Vec<AlignmentOp>,
    /// Word-level Levenshtein distance.
    pub word_edit_distance: usize,
    /// Normalized edit ratio `[0.0, 1.0]`.
    pub normalized_distance: f64,
}

/// Candidate vocabulary entry extracted from user post-paste corrections.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoLearnCandidate {
    /// Original misrecognized phrase produced before edit.
    pub word: String,
    /// Corrected replacement phrase typed by the user.
    pub replacement: String,
    /// Priority score (higher for capitalized, camelCase, or technical tokens).
    pub priority_score: u32,
}

/// Computes word-level Levenshtein alignment between `pasted` and `edited`.
pub fn compute_word_alignment(pasted: &str, edited: &str) -> EditAlignmentSummary {
    let src: Vec<String> = pasted
        .split_whitespace()
        .map(clean_edge_punctuation)
        .filter(|s| !s.is_empty())
        .collect();
    let dst: Vec<String> = edited
        .split_whitespace()
        .map(clean_edge_punctuation)
        .filter(|s| !s.is_empty())
        .collect();

    let n = src.len();
    let m = dst.len();

    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in dp.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in dp[0].iter_mut().enumerate() {
        *cell = j;
    }

    for i in 1..=n {
        for j in 1..=m {
            let cost = usize::from(src[i - 1] != dst[j - 1]);
            dp[i][j] = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
        }
    }

    let word_edit_distance = dp[n][m];
    let denom = n.max(m).max(1) as f64;
    let normalized_distance = (word_edit_distance as f64) / denom;

    let mut ops = Vec::with_capacity(n.max(m));
    let mut i = n;
    let mut j = m;
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && src[i - 1] == dst[j - 1] {
            ops.push(AlignmentOp::Match(dst[j - 1].clone()));
            i -= 1;
            j -= 1;
        } else if i > 0 && j > 0 && dp[i][j] == dp[i - 1][j - 1] + 1 {
            ops.push(AlignmentOp::Sub(src[i - 1].clone(), dst[j - 1].clone()));
            i -= 1;
            j -= 1;
        } else if j > 0 && (i == 0 || dp[i][j] == dp[i][j - 1] + 1) {
            ops.push(AlignmentOp::Ins(dst[j - 1].clone()));
            j -= 1;
        } else {
            ops.push(AlignmentOp::Del(src[i - 1].clone()));
            i -= 1;
        }
    }
    ops.reverse();

    EditAlignmentSummary {
        ops,
        word_edit_distance,
        normalized_distance,
    }
}

/// Extracts up to 4 high-signal dictionary candidates from user post-paste edits.
pub fn extract_auto_learn_candidates(
    pasted: &str,
    edited: &str,
    existing_dictionary: &[String],
) -> Vec<AutoLearnCandidate> {
    let summary = compute_word_alignment(pasted, edited);
    // Reject massive rewrites where user replaced almost the entire sentence with unrelated text,
    // while still permitting multi-word casing/spelling refinements of the same underlying words.
    if summary.word_edit_distance == 0 {
        return Vec::new();
    }
    let ci_summary = compute_word_alignment(&pasted.to_lowercase(), &edited.to_lowercase());
    if summary.normalized_distance > 0.65 && ci_summary.normalized_distance > 0.65 {
        return Vec::new();
    }

    let known_lower: HashSet<String> = existing_dictionary
        .iter()
        .map(|s| s.trim().to_lowercase())
        .collect();

    let mut raw_candidates: Vec<AutoLearnCandidate> = Vec::new();
    let mut idx = 0usize;

    while idx < summary.ops.len() {
        if matches!(summary.ops[idx], AlignmentOp::Match(_)) {
            idx += 1;
            continue;
        }

        let mut pairs_all_sub = true;
        let mut src_span = Vec::new();
        let mut dst_span = Vec::new();

        while idx < summary.ops.len() && !matches!(summary.ops[idx], AlignmentOp::Match(_)) {
            match &summary.ops[idx] {
                AlignmentOp::Sub(s, d) => {
                    src_span.push(s.as_str());
                    dst_span.push(d.as_str());
                }
                AlignmentOp::Del(s) => {
                    pairs_all_sub = false;
                    src_span.push(s.as_str());
                }
                AlignmentOp::Ins(d) => {
                    pairs_all_sub = false;
                    dst_span.push(d.as_str());
                }
                AlignmentOp::Match(_) => {}
            }
            idx += 1;
        }

        if pairs_all_sub && src_span.len() == dst_span.len() && src_span.len() > 1 {
            // Evaluate 1-to-1 substitutions independently when they represent adjacent
            // token refinements rather than a single multi-word phrase rewrite.
            let mut emitted_any = false;
            for (w, r) in src_span.iter().zip(dst_span.iter()) {
                if is_valid_dictionary_candidate(w, r, &known_lower) {
                    emitted_any = true;
                    raw_candidates.push(AutoLearnCandidate {
                        priority_score: score_candidate(w, r),
                        word: (*w).to_string(),
                        replacement: (*r).to_string(),
                    });
                }
            }
            if emitted_any {
                continue;
            }
        }

        if src_span.is_empty() || dst_span.is_empty() || src_span.len() > 3 || dst_span.len() > 3 {
            continue;
        }

        let word = src_span.join(" ");
        let replacement = dst_span.join(" ");

        if !is_valid_dictionary_candidate(&word, &replacement, &known_lower) {
            continue;
        }

        raw_candidates.push(AutoLearnCandidate {
            priority_score: score_candidate(&word, &replacement),
            word,
            replacement,
        });
    }

    // Prioritize capitalized/mixed-case/technical tokens first, preserving stable order on ties.
    raw_candidates.sort_by(|a, b| b.priority_score.cmp(&a.priority_score));

    // Deduplicate case-insensitively and cap at 4 candidates per edit observation.
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(4);
    for cand in raw_candidates {
        let key = cand.replacement.to_lowercase();
        if seen.insert(key) {
            out.push(cand);
            if out.len() >= 4 {
                break;
            }
        }
    }
    out
}

fn clean_edge_punctuation(token: &str) -> String {
    token
        .trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '.' | '-' | '_' | '\'' | '’' | '/'))
        .to_string()
}

fn is_valid_dictionary_candidate(word: &str, replacement: &str, known_lower: &HashSet<String>) -> bool {
    let w_lower = word.to_lowercase();
    let r_lower = replacement.to_lowercase();

    if w_lower == r_lower && word == replacement {
        return false;
    }
    if replacement.chars().count() < 2 || word.chars().count() < 2 {
        return false;
    }
    if known_lower.contains(&w_lower) || known_lower.contains(&r_lower) {
        return false;
    }
    if replacement.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
        return false;
    }
    if has_english_contraction_suffix(word) || has_english_contraction_suffix(replacement) {
        return false;
    }

    let r_tokens: Vec<&str> = r_lower.split_whitespace().collect();
    if r_tokens.iter().all(|t| STOPWORDS.contains(t)) {
        return false;
    }

    // Require either phonetic/spelling proximity OR capitalization/casing normalization
    w_lower == r_lower || char_similarity(&w_lower, &r_lower) >= 0.35
}

fn has_english_contraction_suffix(s: &str) -> bool {
    let lower = s.to_lowercase();
    ["'s", "'t", "'ll", "'ve", "'re", "'d", "'m", "’s", "’t", "’ll", "’ve", "’re", "’d", "’m"]
        .iter()
        .any(|suf| lower.ends_with(suf))
}

fn score_candidate(word: &str, replacement: &str) -> u32 {
    let mut score = 10u32;
    if replacement.chars().any(|c| c.is_uppercase()) {
        score += 30;
    }
    if replacement.chars().skip(1).any(|c| c.is_uppercase())
        || replacement.contains('.')
        || replacement.contains('_')
        || replacement.contains('-')
    {
        score += 25;
    }
    if word.eq_ignore_ascii_case(replacement) && word != replacement {
        score += 15;
    }
    score
}

fn char_similarity(a: &str, b: &str) -> f64 {
    let av: Vec<char> = a.chars().collect();
    let bv: Vec<char> = b.chars().collect();
    let n = av.len();
    let m = bv.len();
    if n == 0 && m == 0 {
        return 1.0;
    }
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut curr = vec![0usize; m + 1];
    for i in 1..=n {
        curr[0] = i;
        for j in 1..=m {
            let cost = usize::from(av[i - 1] != bv[j - 1]);
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    let dist = prev[m] as f64;
    let max_len = n.max(m).max(1) as f64;
    1.0 - (dist / max_len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_technical_brand_corrections() {
        let pasted = "Deploy kubernates with post gres and antigravity";
        let edited = "Deploy Kubernetes with PostgreSQL and Antigravity";
        let candidates = extract_auto_learn_candidates(pasted, edited, &[]);

        assert!(!candidates.is_empty());
        assert!(candidates.iter().any(|c| c.word == "kubernates" && c.replacement == "Kubernetes"));
        assert!(candidates.iter().any(|c| c.word == "post gres" && c.replacement == "PostgreSQL"));
        assert!(candidates.iter().any(|c| c.word == "antigravity" && c.replacement == "Antigravity"));
    }

    #[test]
    fn test_filters_stopwords_contractions_and_known_entries() {
        let pasted = "We don't want the kubernates thing";
        let edited = "We won't need a Kubernetes feature";
        let known = vec!["Kubernetes".to_string()];
        let candidates = extract_auto_learn_candidates(pasted, edited, &known);

        assert!(candidates.is_empty());
    }

    #[test]
    fn test_caps_at_four_candidates_prioritizing_capitalized() {
        let pasted = "use alpha beta gamma delta epsilon";
        let edited = "use Alpha Beta Gamma Delta Epsilon";
        let candidates = extract_auto_learn_candidates(pasted, edited, &[]);
        assert_eq!(candidates.len(), 4);
    }
}
