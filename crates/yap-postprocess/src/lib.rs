//! # `yap-postprocess`
//!
//! High-performance, low-latency (<2ms) post-processing compiler for the Yap
//! desktop voice dictation engine.
//!
//! Translates raw, disfluent speech-to-text transcripts into clean, professional,
//! context-aware written text through a two-tier architecture:
//! - **Tier 1 (Deterministic Rule Engine):** Token masking, spoken punctuation, spelled-out
//!   number / date / time / currency formatting, disfluency & stutter filtering, custom
//!   vocabulary dictionary (longest-first Unicode boundaries + full-utterance snippet
//!   fast-path), and sentence capitalization.
//! - **Tier 2 (SLM, Command & Learning Engine):** Token-ready prompt compiler for local SLMs,
//!   deterministic speech self-correction resolution ("actually", "scratch that", "wait no",
//!   "I mean"), Wispr-style post-paste dictionary auto-learning (`edit_learner`), and 100%
//!   local Command Mode transforms (`command_engine`).

pub mod tier1;
pub mod tier2;

pub use tier1::dictionary::CustomDictionaryManager;
pub use tier1::tokens::TokenMasker;
pub use tier1::{Tier1Engine, Tier1Result};
pub use tier2::command_engine::{
    detect_voice_command, resolve_loopback_addr, CommandExecutionResult, LocalCommandEngine,
    LocalSlmConfig, TransformKind,
};
pub use tier2::edit_learner::{
    compute_word_alignment, extract_auto_learn_candidates, AlignmentOp, AutoLearnCandidate,
    EditAlignmentSummary,
};
pub use tier2::prompt_builder::{
    ContextProfile, FewShotExample, ModelFamily, Tier2PromptBuilder, BASE_SYSTEM_PROMPT,
};
pub use tier2::self_correction::DeterministicSelfCorrectionResolver;

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use std::time::Instant;

/// Output tone and formatting style applied by [`YapPostProcessor::process_full`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ToneStyle {
    /// Standard context-aware cleanup, punctuation, capitalization, and formatting.
    #[default]
    AutoPolish,
    /// Return trimmed raw transcript directly without rewrites or dictionary substitution.
    Raw,
    /// Technical/IDE formatting (upgrades `General` profile to `IdeCode`).
    Code,
    /// Formal business prose (expands contractions, removes mild fillers, upgrades `General`).
    Formal,
}

/// Fine-grained deterministic feature toggles for [`YapPostProcessor::process_full`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostProcessOptions {
    /// Enable spoken punctuation translation and automatic capitalization/spacing rules.
    pub auto_punctuation: bool,
    /// Enable spoken number, date, currency, percentage, time, and phone formatting.
    pub format_numbers: bool,
}

impl Default for PostProcessOptions {
    fn default() -> Self {
        Self {
            auto_punctuation: true,
            format_numbers: true,
        }
    }
}

/// Final output returned from the unified post-processing pipeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostProcessOutput {
    /// Final formatted text ready for synthetic clipboard injection.
    pub text: String,
    /// Execution duration in milliseconds.
    pub latency_ms: f64,
    /// Model prompt generated for Tier 2 SLM inference (if enabled/applicable).
    pub slm_prompt: Option<String>,
    /// Number of custom dictionary or snippet replacements applied.
    #[serde(default)]
    pub replacements_count: usize,
    /// `true` if the user ended the dictation with a spoken `"press enter"` / `"hit enter"` command.
    #[serde(default)]
    pub should_press_enter: bool,
}

/// Unified post-processing orchestrator coordinating Tier 1 and Tier 2 engines.
#[derive(Debug, Clone)]
pub struct YapPostProcessor {
    tier1: Tier1Engine,
    self_corr_resolver: DeterministicSelfCorrectionResolver,
    prompt_builder: Tier2PromptBuilder,
}

impl Default for YapPostProcessor {
    fn default() -> Self {
        Self::new()
    }
}

impl YapPostProcessor {
    /// Initializes a new post-processor with default dictionary and Qwen model family.
    pub fn new() -> Self {
        Self {
            tier1: Tier1Engine::new(),
            self_corr_resolver: DeterministicSelfCorrectionResolver::new(),
            prompt_builder: Tier2PromptBuilder::new(ModelFamily::Qwen),
        }
    }

    /// Access Tier 1 engine immutably.
    pub fn tier1(&self) -> &Tier1Engine {
        &self.tier1
    }

    /// Access mutable Tier 1 engine for adding custom words and snippets.
    pub fn tier1_mut(&mut self) -> &mut Tier1Engine {
        &mut self.tier1
    }

    /// Access reference to prompt builder.
    pub fn prompt_builder(&self) -> &Tier2PromptBuilder {
        &self.prompt_builder
    }

    /// Executes the primary fast deterministic pipeline (<2ms).
    ///
    /// 1. Extracts trailing `"press enter"` / `"hit enter"` voice command if present.
    /// 2. Resolves any retraction cues ("actually", "scratch that", "wait no", "I mean").
    /// 3. Executes the full Tier 1 normalization pipeline (including full-utterance snippets).
    /// 4. Applies generalized context-specific formatting if an active window profile is provided.
    /// 5. Re-checks full-utterance snippets against the raw transcript so snippet triggers survive formatting.
    pub fn process(
        &self,
        raw_transcript: &str,
        profile: ContextProfile,
        clipboard_content: &str,
    ) -> PostProcessOutput {
        self.process_with_context(raw_transcript, profile, clipboard_content, None, None)
    }

    /// Context-rich overload supplying active application name and selected text for snippets.
    pub fn process_with_context(
        &self,
        raw_transcript: &str,
        profile: ContextProfile,
        clipboard_content: &str,
        app_name: Option<&str>,
        selected_text: Option<&str>,
    ) -> PostProcessOutput {
        self.process_full(
            raw_transcript,
            profile,
            ToneStyle::AutoPolish,
            PostProcessOptions::default(),
            clipboard_content,
            app_name,
            selected_text,
        )
    }

    /// Executes the full unified post-processing pipeline with explicit [`ToneStyle`],
    /// [`PostProcessOptions`] flags, and active foreground application context.
    #[allow(clippy::too_many_arguments)]
    pub fn process_full(
        &self,
        raw_transcript: &str,
        profile: ContextProfile,
        tone: ToneStyle,
        options: PostProcessOptions,
        clipboard_content: &str,
        app_name: Option<&str>,
        selected_text: Option<&str>,
    ) -> PostProcessOutput {
        let start = Instant::now();

        let (stripped_transcript, should_press_enter) = extract_press_enter_command(raw_transcript);

        if tone == ToneStyle::Raw {
            return PostProcessOutput {
                text: stripped_transcript.trim().to_string(),
                latency_ms: start.elapsed().as_secs_f64() * 1000.0,
                slm_prompt: None,
                replacements_count: 0,
                should_press_enter,
            };
        }

        // 1. Check full-utterance snippet fast-path on raw utterance before any rewrites
        if let Some(expanded) = self.tier1.dictionary().match_full_utterance_snippet(
            &stripped_transcript,
            clipboard_content,
            app_name,
            selected_text,
        ) {
            return PostProcessOutput {
                text: expanded,
                latency_ms: start.elapsed().as_secs_f64() * 1000.0,
                slm_prompt: None,
                replacements_count: 1,
                should_press_enter,
            };
        }

        // 2. Resolve self-corrections deterministically
        let resolved = self.self_corr_resolver.resolve(&stripped_transcript);

        // 3. Execute Tier 1 pipeline honoring auto_punctuation and format_numbers toggles
        let mut t1_res = self.tier1.process_with_options(
            &resolved,
            clipboard_content,
            app_name,
            selected_text,
            options.auto_punctuation,
            options.format_numbers,
        );

        // 4. Resolve effective ContextProfile for tone overrides
        let effective_profile = match (tone, profile) {
            (ToneStyle::Code, ContextProfile::General) => ContextProfile::IdeCode,
            (ToneStyle::Formal, ContextProfile::General) => ContextProfile::DocumentsEmail,
            _ => profile,
        };

        // 5. Apply profile-specific context formatting unless full snippet already matched
        if !t1_res.matched_full_snippet {
            if options.auto_punctuation || effective_profile == ContextProfile::IdeCode {
                t1_res.text = apply_context_formatting(&t1_res.text, effective_profile);
            }
            if tone == ToneStyle::Formal {
                t1_res.text = apply_formal_tone_polish(&t1_res.text, options.auto_punctuation);
            }
        }

        let latency_ms = start.elapsed().as_secs_f64() * 1000.0;

        PostProcessOutput {
            text: t1_res.text,
            latency_ms,
            slm_prompt: None,
            replacements_count: t1_res.replacements_count,
            should_press_enter,
        }
    }

    /// Builds a model-specific inference prompt for Tier 2 local SLM execution.
    pub fn build_slm_prompt(&self, raw_transcript: &str, profile: ContextProfile) -> String {
        self.prompt_builder.build_prompt(raw_transcript, profile)
    }
}

/// Strips trailing `"press enter"` / `"hit enter"` voice command, returning `(cleaned, triggered)`.
pub fn extract_press_enter_command(text: &str) -> (String, bool) {
    static RE_PRESS_ENTER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)[,\s]*\b(?:press|hit)\s+enter\b[.!?\s]*$").unwrap()
    });
    if RE_PRESS_ENTER.is_match(text) {
        let stripped = RE_PRESS_ENTER.replace(text, "").trim().to_string();
        (stripped, true)
    } else {
        (text.to_string(), false)
    }
}

/// Applies context-sensitive typographical and stylistic rules based on foreground app profile.
fn apply_context_formatting(text: &str, profile: ContextProfile) -> String {
    match profile {
        ContextProfile::IdeCode => {
            // 1. Function definition pattern: "function get user profile by id (user id)" -> "function getUserProfileById(userId)"
            static RE_FUNC_DEF: LazyLock<Regex> = LazyLock::new(|| {
                Regex::new(r"(?i)^\s*function\s+([a-zA-Z0-9\s]+?)\s*\(\s*([a-zA-Z0-9\s]*?)\s*\)\s*$").unwrap()
            });

            if let Some(caps) = RE_FUNC_DEF.captures(text) {
                let name_words: Vec<&str> = caps[1].split_whitespace().collect();
                let arg_words: Vec<&str> = caps[2].split_whitespace().collect();

                let fn_name = to_camel_case(&name_words);
                let fn_args = to_camel_case(&arg_words);
                return format!("function {}({})", fn_name, fn_args);
            }

            // 2. Terminal git command: "Terminal command git commit - m initial release" -> "git commit -m \"initial release\""
            static RE_GIT_COMMIT: LazyLock<Regex> = LazyLock::new(|| {
                Regex::new(r#"(?i)^\s*(?:terminal\s+(?:command|run)\s+)?(git\s+commit\s+-\s*m)\s+(.*)$"#).unwrap()
            });

            if let Some(caps) = RE_GIT_COMMIT.captures(text) {
                let msg = caps[2].trim().trim_matches('"');
                return format!("git commit -m \"{}\"", msg);
            }

            text.to_string()
        }
        ContextProfile::TeamChat => {
            // Conversational team chat formatting (Slack/Discord/Teams)
            let mut s = text.to_string();
            static RE_ROCKET: LazyLock<Regex> =
                LazyLock::new(|| Regex::new(r"(?i)\s*\brocket\s+emoji\b").unwrap());
            static RE_PR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bpr\b").unwrap());
            static RE_AT_MENTION: LazyLock<Regex> =
                LazyLock::new(|| Regex::new(r"\b[Aa]t\s+([A-Z][a-zA-Z0-9_-]{1,30})\b").unwrap());

            s = RE_ROCKET.replace_all(&s, " 🚀").into_owned();
            s = RE_PR.replace_all(&s, "PR").into_owned();
            s = RE_AT_MENTION.replace_all(&s, "@$1").into_owned();
            format_team_chat_punctuation(&s)
        }
        ContextProfile::DocumentsEmail => format_email_and_lists(text),
        ContextProfile::General => text.to_string(),
    }
}

/// Applies general English conversational punctuation rules for Team Chat:
/// 1. Vocative greeting comma insertion (`"Hey team ..."` / `"Hi folks ..."` -> `"Hey team, ..."`).
/// 2. Clause-joining comma before an independent modal request (`"... ready can someone ..."` -> `"... ready, can someone ..."`).
/// 3. Interrogative `?` on inverted modal/auxiliary questions missing terminal punctuation, preserving trailing emojis.
fn format_team_chat_punctuation(text: &str) -> String {
    static RE_VOCATIVE_GREETING: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^((?:hey|hi|hello)\s+(?:guys|team|folks|everyone|everybody|all|y'all|there))\s+([a-zA-Z0-9@#(])",
        )
        .unwrap()
    });
    static RE_MODAL_CLAUSE_BREAK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b([a-z0-9)]+)\s+((?:can|could|would|will)\s+(?:someone|anyone|somebody|anybody|you|we))\b",
        )
        .unwrap()
    });
    static RE_LEADING_GREETING_COMMA: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^(?:hey|hi|hello)\s+(?:guys|team|folks|everyone|everybody|all|y'all|there),\s*",
        )
        .unwrap()
    });
    static RE_INTERROGATIVE_CLAUSE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)(?:^|,\s*|;\s*|:\s*|\b(?:and|or|so)\s+)(?:can|could|would|will|should|did|does|is|are|was|were|have|has)\s+(?:someone|anyone|somebody|anybody|you|we|they|it|this|that|there|the)\b",
        )
        .unwrap()
    });

    const NO_COMMA_BEFORE_MODAL: &[&str] = &[
        "and", "or", "but", "so", "yet", "nor", "that", "if", "whether", "when", "while",
        "because", "since", "unless", "hey", "hi", "hello", "guys", "team", "folks", "everyone",
        "everybody", "all", "there",
    ];

    let mut s = RE_VOCATIVE_GREETING.replace(&text, "$1, $2").into_owned();
    s = RE_MODAL_CLAUSE_BREAK
        .replace_all(&s, |caps: &regex::Captures| {
            let prev = &caps[1];
            let modal = &caps[2];
            if NO_COMMA_BEFORE_MODAL
                .iter()
                .any(|w| prev.eq_ignore_ascii_case(w))
            {
                caps[0].to_string()
            } else {
                format!("{prev}, {modal}")
            }
        })
        .into_owned();

    let (core, emoji_suffix) = split_trailing_emojis(&s);
    let trimmed_core = core.trim_end();
    if !trimmed_core.is_empty()
        && !trimmed_core.ends_with(['.', '!', '?', ':', ';'])
    {
        let last_sentence = trimmed_core
            .rsplit_once(['.', '!', '?'])
            .map(|(_, tail)| tail.trim_start())
            .unwrap_or(trimmed_core);
        let without_greeting = RE_LEADING_GREETING_COMMA
            .replace(last_sentence, "")
            .into_owned();
        if RE_INTERROGATIVE_CLAUSE.is_match(without_greeting.trim()) {
            return format!("{trimmed_core}?{emoji_suffix}");
        }
    }

    s
}

fn is_emoji_or_variation_char(c: char) -> bool {
    let cp = c as u32;
    matches!(
        cp,
        0x2600..=0x27BF | 0x1F300..=0x1FAFF | 0xFE00..=0xFE0F | 0x200D
    )
}

fn split_trailing_emojis(s: &str) -> (&str, &str) {
    let trimmed_end = s.trim_end();
    let mut split_idx = trimmed_end.len();
    let mut saw_emoji = false;

    for (idx, ch) in trimmed_end.char_indices().rev() {
        if is_emoji_or_variation_char(ch) {
            saw_emoji = true;
            split_idx = idx;
        } else if ch.is_whitespace() && saw_emoji {
            split_idx = idx;
        } else {
            break;
        }
    }

    if saw_emoji {
        (&s[..split_idx], &s[split_idx..])
    } else {
        (trimmed_end, &s[trimmed_end.len()..])
    }
}

/// Applies formal prose rules: case-preserving contraction expansion, mild conversational
/// filler removal, and terminal punctuation polish when `auto_punctuation` is enabled.
fn apply_formal_tone_polish(text: &str, auto_punctuation: bool) -> String {
    let mut s = tier2::command_engine::expand_formal_contractions(text);
    s = remove_mild_conversational_fillers(&s);

    if !auto_punctuation {
        return s;
    }

    static RE_CAP_AFTER_SENTENCE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"([.!?][ \t]+)([a-z])").unwrap());
    let lines: Vec<String> = s
        .split('\n')
        .map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                String::new()
            } else {
                let cap_start = capitalize_first_char(trimmed);
                RE_CAP_AFTER_SENTENCE
                    .replace_all(&cap_start, |caps: &regex::Captures| {
                        format!("{}{}", &caps[1], caps[2].to_uppercase())
                    })
                    .into_owned()
            }
        })
        .collect();
    s = lines.join("\n").trim().to_string();

    if !s.is_empty() && !s.ends_with(['.', '!', '?', ':', ';', '"', ')']) {
        let non_empty_lines: Vec<&str> = s
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        let is_bullet_or_signoff = non_empty_lines.len() >= 2
            && (non_empty_lines.last().is_some_and(|l| l.starts_with("- "))
                || non_empty_lines
                    .get(non_empty_lines.len() - 2)
                    .is_some_and(|prev| prev.ends_with(',')));
        if !is_bullet_or_signoff {
            s.push('.');
        }
    }

    s
}

/// Removes mild spoken conversational fillers left over after Tier 1 while preserving `\n` structure.
fn remove_mild_conversational_fillers(text: &str) -> String {
    static RE_LEADING_FILLER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(^|[.!?][ \t]+)(?:basically|honestly|literally|you know|i mean|like),?[ \t]+")
            .unwrap()
    });
    static RE_PAREN_FILLER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i),[ \t]*(?:basically|honestly|literally|you know|i mean|like)[ \t]*,")
            .unwrap()
    });
    static RE_INLINE_SLANG_FILLER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)[ \t]+\b(?:kinda|sorta)\b").unwrap());
    static RE_MID_FILLER_BEFORE_WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)[ \t]+\b(?:basically|literally)\b([ \t]+[a-zA-Z])").unwrap()
    });
    static RE_MULTI_HSPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]{2,}").unwrap());

    text.split('\n')
        .map(|line| {
            let mut l = RE_PAREN_FILLER.replace_all(line, "").into_owned();
            l = RE_LEADING_FILLER.replace_all(&l, "$1").into_owned();
            l = RE_INLINE_SLANG_FILLER.replace_all(&l, "").into_owned();
            l = RE_MID_FILLER_BEFORE_WORD.replace_all(&l, "$1").into_owned();
            RE_MULTI_HSPACE.replace_all(l.trim(), " ").into_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Generalized formatter for sequential spoken lists ("First ... second ... third ...",
/// "point one ... point two ..."), email salutations, and sign-offs.
fn format_email_and_lists(text: &str) -> String {
    let mut s = text.to_string();

    // 1. Format email salutation at start (e.g. "Hi Team, please find..." -> "Hi Team,\n\nPlease find...")
    static RE_GREETING: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?i)((?:hi|hello|hey|dear)\s+[A-Za-z0-9_.\- ]{1,40}?),\s+([a-zA-Z].*)$").unwrap()
    });
    if let Some(caps) = RE_GREETING.captures(&s) {
        let greeting = caps[1].trim();
        let body = capitalize_first_char(caps[2].trim());
        s = format!("{greeting},\n\n{body}");
    }

    // 2. Format sequential spoken list items ("First X second Y third Z" or "point one X point two Y")
    s = format_sequential_list_items(&s);

    // 3. Format trailing email sign-offs ("Best regards, Alex" -> "\n\nBest regards,\nAlex")
    static RE_SIGNOFF: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\s*\b(best regards|kind regards|warm regards|sincerely|cheers|thanks|thank you),\s+([A-Z][A-Za-z0-9.\- ]{1,40})\.?$").unwrap()
    });
    if let Some(caps) = RE_SIGNOFF.captures(&s) {
        let full_match = caps.get(0).unwrap();
        let raw_prefix = s[..full_match.start()].trim_end();
        let prefix = if raw_prefix
            .lines()
            .last()
            .is_some_and(|line| line.trim_start().starts_with("- "))
        {
            raw_prefix.trim_end_matches('.')
        } else {
            raw_prefix
        };
        let closing = caps[1].trim();
        let sender = caps[2].trim();
        if !prefix.is_empty() {
            s = format!("{prefix}\n\n{closing},\n{sender}");
        } else {
            s = format!("{closing},\n{sender}");
        }
    }

    s
}

/// Converts sequential ordinal enumerations (`first ... second ... third ...` or
/// `point one ... point two ...`) into Markdown bullet lists when >= 2 markers appear.
fn format_sequential_list_items(text: &str) -> String {
    static RE_ORDINAL_MARKER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?P<sep>^|[:.\n]\s*|\s+)(?P<marker>(?:point|item|number)\s+(?:one|two|three|four|five|1|2|3|4|5)|first|second|third|fourth|fifth)(?:,|\s)+").unwrap()
    });

    let caps_list: Vec<regex::Captures<'_>> = RE_ORDINAL_MARKER.captures_iter(text).collect();
    if caps_list.len() < 2 {
        return text.to_string();
    }

    // Check that first marker looks like "first" or "point/item/number one/1"
    let first_marker = caps_list[0].name("marker").map(|m| m.as_str().to_lowercase()).unwrap_or_default();
    if !(first_marker.contains("first") || first_marker.contains("one") || first_marker.contains('1')) {
        return text.to_string();
    }

    let first_marker_start = caps_list[0].name("marker").map(|m| m.start()).unwrap_or(0);
    let intro = text[..first_marker_start].trim();

    let mut bullets = Vec::with_capacity(caps_list.len());
    for i in 0..caps_list.len() {
        let item_start = caps_list[i].get(0).unwrap().end();
        let item_end = if i + 1 < caps_list.len() {
            caps_list[i + 1].get(0).unwrap().start()
        } else {
            text.len()
        };
        let raw_item = text[item_start..item_end]
            .trim()
            .trim_end_matches(['.', ',', ';'])
            .trim();
        if !raw_item.is_empty() {
            bullets.push(format!("- {}", capitalize_first_char(raw_item)));
        }
    }

    if bullets.len() < 2 {
        return text.to_string();
    }

    if intro.is_empty() {
        bullets.join("\n")
    } else {
        format!("{intro}\n{}", bullets.join("\n"))
    }
}

fn capitalize_first_char(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn to_camel_case(words: &[&str]) -> String {
    if words.is_empty() {
        return String::new();
    }
    let mut res = words[0].to_lowercase();
    for word in &words[1..] {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            res.push_str(&first.to_uppercase().to_string());
            res.push_str(&chars.as_str().to_lowercase());
        }
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generalized_email_and_list_formatting() {
        let proc = YapPostProcessor::new();
        let input = "hi team, please review the action items below: first finalize benchmarks second wire sqlite third run cargo tests. Best regards, Alex";
        let out = proc.process(input, ContextProfile::DocumentsEmail, "");
        assert_eq!(
            out.text,
            "Hi team,\n\nPlease review the action items below:\n- Finalize benchmarks\n- Wire sqlite\n- Run cargo tests\n\nBest regards,\nAlex"
        );
    }

    #[test]
    fn test_press_enter_extraction() {
        let proc = YapPostProcessor::new();
        let out = proc.process("deploy to staging press enter", ContextProfile::TeamChat, "");
        assert_eq!(out.text, "Deploy to staging");
        assert!(out.should_press_enter);
    }

    #[test]
    fn test_full_utterance_snippet_survives_processing() {
        let mut proc = YapPostProcessor::new();
        proc.tier1_mut()
            .dictionary_mut()
            .add_snippet("insert zoom link", "https://example.com/meet");
        let out = proc.process("Insert zoom link.", ContextProfile::DocumentsEmail, "");
        assert_eq!(out.text, "https://example.com/meet");
        assert_eq!(out.replacements_count, 1);
    }

    #[test]
    fn test_process_full_tone_styles_and_options() {
        let proc = YapPostProcessor::new();

        // ToneStyle::Raw skips disfluencies, punctuation, and dictionary while honoring press enter
        let raw_out = proc.process_full(
            "  um kube ctl period press enter ",
            ContextProfile::General,
            ToneStyle::Raw,
            PostProcessOptions::default(),
            "",
            None,
            None,
        );
        assert_eq!(raw_out.text, "um kube ctl period");
        assert_eq!(raw_out.replacements_count, 0);
        assert!(raw_out.slm_prompt.is_none());
        assert!(raw_out.should_press_enter);

        // ToneStyle::Code upgrades General -> IdeCode
        let code_out = proc.process_full(
            "function get user profile by id open paren user id close paren",
            ContextProfile::General,
            ToneStyle::Code,
            PostProcessOptions::default(),
            "",
            None,
            None,
        );
        assert_eq!(code_out.text, "function getUserProfileById(userId)");

        // ToneStyle::Formal expands contractions case-preservingly, removes mild fillers, polishes prose
        let formal_out = proc.process_full(
            "basically, we can't ship yet because I'm gonna verify they're ready and you're set",
            ContextProfile::General,
            ToneStyle::Formal,
            PostProcessOptions::default(),
            "",
            None,
            None,
        );
        assert_eq!(
            formal_out.text,
            "We cannot ship yet because I am going to verify they are ready and you are set."
        );

        let formal_filler = proc.process_full(
            "we should, you know, deploy soon",
            ContextProfile::General,
            ToneStyle::Formal,
            PostProcessOptions::default(),
            "",
            None,
            None,
        );
        assert_eq!(formal_filler.text, "We should deploy soon.");

        // ToneStyle::Formal preserves multi-line email sign-off without appending a trailing period
        let formal_email = proc.process_full(
            "hi team comma we won't deploy until Friday period best regards comma alex",
            ContextProfile::General,
            ToneStyle::Formal,
            PostProcessOptions::default(),
            "",
            None,
            None,
        );
        assert_eq!(
            formal_email.text,
            "Hi team,\n\nWe will not deploy until Friday.\n\nBest regards,\nAlex"
        );

        // PostProcessOptions disabling punctuation and numbers
        let opts_off = proc.process_full(
            "um we need twenty dollars period",
            ContextProfile::General,
            ToneStyle::AutoPolish,
            PostProcessOptions {
                auto_punctuation: false,
                format_numbers: false,
            },
            "",
            None,
            None,
        );
        assert_eq!(opts_off.text, "we need twenty dollars period");
    }

    #[test]
    fn test_general_team_chat_punctuation_rules() {
        let proc = YapPostProcessor::new();

        let chat1 = proc.process(
            "hey team the build is green could you merge this rocket emoji",
            ContextProfile::TeamChat,
            "",
        );
        assert_eq!(
            chat1.text,
            "Hey team, the build is green, could you merge this? 🚀"
        );

        let chat2 = proc.process(
            "hi folks i pushed the hotfix",
            ContextProfile::TeamChat,
            "",
        );
        assert_eq!(chat2.text, "Hi folks, I pushed the hotfix");

        let chat3 = proc.process(
            "hey guys the PR is ready and can someone deploy",
            ContextProfile::TeamChat,
            "",
        );
        assert_eq!(
            chat3.text,
            "Hey guys, the PR is ready and can someone deploy?"
        );
    }
}
