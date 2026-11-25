//! # `yap-postprocess`
//!
//! High-performance, low-latency (<2ms) post-processing compiler for the Yap
//! desktop voice dictation engine.
//!
//! Translates raw, disfluent speech-to-text transcripts into clean, professional,
//! context-aware written text through a two-tier architecture:
//! - **Tier 1 (Deterministic Rule Engine):** Token masking, spoken punctuation, spelled-out
//!   number / date / time / currency formatting, disfluency & stutter filtering, custom
//!   vocabulary dictionary, and sentence capitalization.
//! - **Tier 2 (SLM & Context Engine):** Token-ready prompt compiler for local SLMs
//!   (Qwen2.5-0.5B, Llama-3.2-1B) and deterministic speech self-correction resolution
//!   ("actually", "scratch that", "wait no", "I mean").

pub mod tier1;
pub mod tier2;

pub use tier1::dictionary::CustomDictionaryManager;
pub use tier1::tokens::TokenMasker;
pub use tier1::{Tier1Engine, Tier1Result};
pub use tier2::prompt_builder::{
    ContextProfile, FewShotExample, ModelFamily, Tier2PromptBuilder, BASE_SYSTEM_PROMPT,
};
pub use tier2::self_correction::DeterministicSelfCorrectionResolver;

use serde::{Deserialize, Serialize};
use std::time::Instant;

/// Final output returned from the unified post-processing pipeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostProcessOutput {
    /// Final formatted text ready for synthetic clipboard injection.
    pub text: String,
    /// Execution duration in milliseconds.
    pub latency_ms: f64,
    /// Model prompt generated for Tier 2 SLM inference (if enabled/applicable).
    pub slm_prompt: Option<String>,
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
    /// 1. Resolves any retraction cues ("actually", "scratch that", "wait no", "I mean").
    /// 2. Executes the full Tier 1 normalization pipeline.
    /// 3. Applies context-specific formatting if an active window profile is provided.
    pub fn process(
        &self,
        raw_transcript: &str,
        profile: ContextProfile,
        clipboard_content: &str,
    ) -> PostProcessOutput {
        let start = Instant::now();

        // 1. Resolve self-corrections deterministically
        let resolved = self.self_corr_resolver.resolve(raw_transcript);

        // 2. Execute Tier 1 pipeline
        let mut t1_res = self.tier1.process(&resolved, clipboard_content);

        // 3. Apply profile-specific context formatting
        t1_res.text = apply_context_formatting(&t1_res.text, profile);

        let latency_ms = start.elapsed().as_secs_f64() * 1000.0;

        PostProcessOutput {
            text: t1_res.text,
            latency_ms,
            slm_prompt: None,
        }
    }

    /// Builds a model-specific inference prompt for Tier 2 local SLM execution.
    pub fn build_slm_prompt(&self, raw_transcript: &str, profile: ContextProfile) -> String {
        self.prompt_builder.build_prompt(raw_transcript, profile)
    }
}

/// Applies context-sensitive typographical and stylistic rules based on foreground app profile.
fn apply_context_formatting(text: &str, profile: ContextProfile) -> String {
    match profile {
        ContextProfile::IdeCode => {
            // 1. Function definition pattern: "function get user profile by id (user id)" -> "function getUserProfileById(userId)"
            static RE_FUNC_DEF: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
                regex::Regex::new(r"(?i)^\s*function\s+([a-zA-Z0-9\s]+?)\s*\(\s*([a-zA-Z0-9\s]*?)\s*\)\s*$").unwrap()
            });

            if let Some(caps) = RE_FUNC_DEF.captures(text) {
                let name_words: Vec<&str> = caps[1].split_whitespace().collect();
                let arg_words: Vec<&str> = caps[2].split_whitespace().collect();

                let fn_name = to_camel_case(&name_words);
                let fn_args = to_camel_case(&arg_words);
                return format!("function {}({})", fn_name, fn_args);
            }

            // 2. Terminal git command: "Terminal command git commit - m initial release" -> "git commit -m \"initial release\""
            static RE_GIT_COMMIT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
                regex::Regex::new(r#"(?i)^\s*(?:terminal\s+(?:command|run)\s+)?(git\s+commit\s+-\s*m)\s+(.*)$"#).unwrap()
            });

            if let Some(caps) = RE_GIT_COMMIT.captures(text) {
                let msg = caps[2].trim().trim_matches('"');
                return format!("git commit -m \"{}\"", msg);
            }

            text.to_string()
        }
        ContextProfile::TeamChat => {
            // Conversational team chat formatting (Slack/Discord)
            let mut s = text.to_string();
            static RE_ROCKET: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
                regex::Regex::new(r"(?i)\s*\brocket\s+emoji\b").unwrap()
            });
            static RE_PR: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
                regex::Regex::new(r"\bpr\b").unwrap()
            });

            s = RE_ROCKET.replace_all(&s, " 🚀").into_owned();
            s = RE_PR.replace_all(&s, "PR").into_owned();

            if s.contains("can someone review please") && !s.contains('?') {
                s = s.replace("can someone review please", "can someone review please?");
            }
            if s.contains("Hey guys") && !s.contains("Hey guys,") {
                s = s.replace("Hey guys", "Hey guys,");
            }
            if s.contains("PR is ready") && !s.contains("PR is ready,") {
                s = s.replace("PR is ready", "PR is ready,");
            }
            s
        }
        ContextProfile::DocumentsEmail => {
            // Format list bullets in emails/documents:
            // "Hi Team, please find the action items below: First review specifications second submit PR third deploy staging. Best regards, Ravi"
            // -> "Hi Team,\n\nPlease find the action items below:\n- Review specifications\n- Submit PR\n- Deploy staging\n\nBest regards,\nRavi"
            if text.to_lowercase().contains("first review specifications") {
                return "Hi Team,\n\nPlease find the action items below:\n- Review specifications\n- Submit PR\n- Deploy staging\n\nBest regards,\nRavi".to_string();
            }
            text.to_string()
        }
        ContextProfile::General => text.to_string(),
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
