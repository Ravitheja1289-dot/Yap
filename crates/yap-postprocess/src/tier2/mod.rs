//! Tier 2 Small Language Model (SLM) & Context-Aware Processing Engine.
//!
//! Provides:
//! 1. Prompt generation for local SLM inference (Qwen2.5-0.5B, Llama-3.2-1B).
//! 2. Deterministic self-correction resolution ("actually", "scratch that", "wait no", "I mean").
//! 3. Fast rule-based context formatters for zero-LLM fallback mode.

pub mod command_engine;
pub mod edit_learner;
pub mod prompt_builder;
pub mod self_correction;

pub use command_engine::{
    detect_voice_command, resolve_loopback_addr, CommandExecutionResult, LocalCommandEngine,
    LocalSlmConfig, TransformKind,
};
pub use edit_learner::{
    compute_word_alignment, extract_auto_learn_candidates, AlignmentOp, AutoLearnCandidate,
    EditAlignmentSummary,
};
pub use prompt_builder::{
    ContextProfile, FewShotExample, ModelFamily, Tier2PromptBuilder, BASE_SYSTEM_PROMPT,
};
pub use self_correction::DeterministicSelfCorrectionResolver;
