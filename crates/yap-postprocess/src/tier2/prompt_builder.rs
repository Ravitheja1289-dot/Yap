//! Tier 2 Small Language Model (SLM) Prompt Builder.
//!
//! Generates few-shot formatted prompts for local small language models (<1B parameters):
//! - Qwen2.5-0.5B-Instruct (ChatML format)
//! - Llama-3.2-1B-Instruct (Llama 3 Header format)
//! - Raw / Plaintext format
//!
//! Tailors prompt instructions with context-aware directives based on the
//! active foreground application window (IDE/Code, Team Chat, Documents/Email, General).

use serde::{Deserialize, Serialize};

/// Supported Small Language Model families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelFamily {
    /// Qwen ChatML formatting: `<|im_start|>system\n...<|im_end|>`
    Qwen,
    /// Llama 3 formatting: `<|begin_of_text|><|start_header_id|>system<|end_header_id|>\n...<|eot_id|>`
    Llama3,
    /// Generic plaintext `SYSTEM: ...\nUSER: ...\nASSISTANT:` format.
    Raw,
}

/// Active application domain context profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContextProfile {
    General,
    IdeCode,
    TeamChat,
    DocumentsEmail,
}

impl ContextProfile {
    /// Parses string representation (e.g., from Win32 context detector).
    pub fn from_str_loose(s: &str) -> Self {
        match s.to_uppercase().as_str() {
            "IDE_CODE" | "IDE" | "CODE" | "CODEEDITOR" | "TERMINAL" => Self::IdeCode,
            "TEAM_CHAT" | "CHAT" | "MESSAGING" | "CHATCOLLABORATION" => Self::TeamChat,
            "DOCUMENTS_EMAIL" | "DOCS" | "EMAIL" | "DOCUMENTEMAIL" => Self::DocumentsEmail,
            _ => Self::General,
        }
    }

    /// Directive instructions injected into the system prompt.
    pub fn directive(&self) -> &'static str {
        match self {
            Self::IdeCode => {
                "[CONTEXT: IDE & CODE EDITOR]\n\
                 - Format identifiers into programming conventions:\n\
                   * \"function get user by id\" -> `getUserById()` or `get_user_by_id()`\n\
                   * \"terminal run npm install dash dash save\" -> `npm install --save`\n\
                   * \"git commit dash m feat add user model\" -> `git commit -m \"feat: add user model\"`\n\
                 - If dictating a comment, prefix with `//` or `#`.\n\
                 - Use markdown inline backticks for code symbols, types, and variables.\n\
                 - Keep output concise, technical, and syntactically sound."
            }
            Self::TeamChat => {
                "[CONTEXT: TEAM CHAT & MESSAGING (Slack/Discord/Teams)]\n\
                 - Conversational, natural, fast-paced cadence.\n\
                 - Keep short sentences. Contractions allowed (don't, can't, let's).\n\
                 - Preserve informal friendly tone, but remove stutter and filler words.\n\
                 - Format mentions as `@username` and channels as `#channel` where spoken.\n\
                 - Punctuate cleanly with commas and periods, but avoid stiff corporate jargon."
            }
            Self::DocumentsEmail => {
                "[CONTEXT: DOCUMENTS & EMAIL (Gmail/Word/Google Docs)]\n\
                 - High polish, professional corporate prose, full grammatical precision.\n\
                 - If greeting or sign-off is dictated, format with proper salutation and line breaks:\n\
                   \"hi mark comma thanks for the update period best regards comma alex\" ->\n\
                   \"Hi Mark,\\n\\nThanks for the update.\\n\\nBest regards,\\nAlex\"\n\
                 - If speaker lists sequential items (\"first ... second ... third ...\"), format into bulleted markdown points.\n\
                 - Ensure impeccable capitalization, semicolon, and em-dash usage."
            }
            Self::General => {
                "[CONTEXT: GENERAL TEXT]\n\
                 - Standard written English with natural punctuation, proper capitalization, and clean paragraph breaks."
            }
        }
    }
}

/// A few-shot training example pair (raw transcript -> cleaned text).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FewShotExample {
    pub raw: String,
    pub clean: String,
}

pub const BASE_SYSTEM_PROMPT: &str = "\
You are Yap Engine, an ultra-fast local speech-to-text cleanup compiler.\n\
Your task: Take raw, unpunctuated, or conversational speech transcripts and compile them into clean, perfect written text.\n\
\n\
CRITICAL OPERATIONAL RULES:\n\
1. OUTPUT ONLY THE FINAL CLEANED TEXT. NEVER emit preamble, commentary, greetings, quotes, or explanations (NO \"Here is...\", NO \"Sure!\").\n\
2. RESOLVE SELF-CORRECTIONS:\n\
   - When the speaker says \"actually\", \"wait no\", \"I mean\", \"or rather\", or \"scratch that\", discard the retracted thought and keep only the corrected final intention.\n\
   - Example: \"Let's meet Monday, actually Tuesday\" -> \"Let's meet Tuesday.\"\n\
   - Example: \"Send to John, wait no send to Sarah\" -> \"Send to Sarah.\"\n\
   - Example: \"I want a coffee, scratch that, make it green tea\" -> \"Make it green tea.\"\n\
3. REMOVE REMAINING DISFLUENCIES: Drop \"um\", \"uh\", \"you know\", \"like\", false starts, and stuttered repetitions.\n\
4. ZERO HALLUCINATION: Never add new facts, answers, or commentary. Keep exact user vocabulary and meaning.\n\
5. ADAPT TO APPLICATION CONTEXT as instructed.";

/// Builder for constructing token-ready inference prompts.
#[derive(Debug, Clone)]
pub struct Tier2PromptBuilder {
    pub model_family: ModelFamily,
}

impl Default for Tier2PromptBuilder {
    fn default() -> Self {
        Self::new(ModelFamily::Qwen)
    }
}

impl Tier2PromptBuilder {
    /// Creates a new prompt builder for the target model family.
    pub fn new(model_family: ModelFamily) -> Self {
        Self { model_family }
    }

    /// Selects relevant few-shot examples for the specified context profile.
    pub fn get_few_shot_examples(profile: ContextProfile) -> Vec<FewShotExample> {
        let mut examples = vec![
            FewShotExample {
                raw: "uh let's schedule the meeting for monday morning actually wait no tuesday at ten am period".to_string(),
                clean: "Let's schedule the meeting for Tuesday at 10:00 AM.".to_string(),
            },
            FewShotExample {
                raw: "i want to thank everyone for their hard work on the release scratch that on the quarterly roadmap".to_string(),
                clean: "I want to thank everyone for their hard work on the quarterly roadmap.".to_string(),
            },
            FewShotExample {
                raw: "can you send the report to mark wait no send it to lisa and cc mark comma please".to_string(),
                clean: "Can you send the report to Lisa and CC Mark, please?".to_string(),
            },
        ];

        match profile {
            ContextProfile::IdeCode => {
                examples.extend(vec![
                    FewShotExample {
                        raw: "const user count equals get active users count open paren close paren semicolon".to_string(),
                        clean: "const userCount = getActiveUsersCount();".to_string(),
                    },
                    FewShotExample {
                        raw: "write a comment to do refactor this loop to use promise dot all".to_string(),
                        clean: "// TODO: Refactor this loop to use Promise.all".to_string(),
                    },
                    FewShotExample {
                        raw: "terminal command docker compose up dash d build".to_string(),
                        clean: "docker compose up -d --build".to_string(),
                    },
                    FewShotExample {
                        raw: "let's create a function named process audio chunk wait actually process raw audio buffer".to_string(),
                        clean: "processRawAudioBuffer()".to_string(),
                    },
                ]);
            }
            ContextProfile::TeamChat => {
                examples.extend(vec![
                    FewShotExample {
                        raw: "hey team uh the pr is ready for review can someone take a look question mark".to_string(),
                        clean: "Hey team, the PR is ready for review. Can someone take a look?".to_string(),
                    },
                    FewShotExample {
                        raw: "jumping on the zoom call in five minutes wait no make that ten minutes gotta grab water".to_string(),
                        clean: "Jumping on the Zoom call in 10 minutes, gotta grab water.".to_string(),
                    },
                    FewShotExample {
                        raw: "awesome work on the demo fire emoji".to_string(),
                        clean: "Awesome work on the demo! 🔥".to_string(),
                    },
                ]);
            }
            ContextProfile::DocumentsEmail => {
                examples.extend(vec![
                    FewShotExample {
                        raw: "dear sarah comma thank you for sending over the revised contract period we reviewed section four and have two questions colon first comma what is the indemnity cap question mark second comma when is the effective date question mark best regards comma alex".to_string(),
                        clean: "Dear Sarah,\n\nThank you for sending over the revised contract. We reviewed Section 4 and have two questions:\n- What is the indemnity cap?\n- When is the effective date?\n\nBest regards,\nAlex".to_string(),
                    },
                    FewShotExample {
                        raw: "summary of deliverables colon point one architecture design doc point two api specs point three test coverage report".to_string(),
                        clean: "Summary of deliverables:\n- Architecture design doc\n- API specs\n- Test coverage report".to_string(),
                    },
                ]);
            }
            ContextProfile::General => {}
        }

        examples
    }

    /// Constructs the full, token-ready prompt string with injected instructions and few-shot examples.
    pub fn build_prompt(&self, raw_transcript: &str, profile: ContextProfile) -> String {
        let system_instruction = format!("{}\n\n{}", BASE_SYSTEM_PROMPT, profile.directive());
        let examples = Self::get_few_shot_examples(profile);

        match self.model_family {
            ModelFamily::Qwen => self.build_qwen_chatml(&system_instruction, &examples, raw_transcript),
            ModelFamily::Llama3 => self.build_llama3_format(&system_instruction, &examples, raw_transcript),
            ModelFamily::Raw => self.build_raw_format(&system_instruction, &examples, raw_transcript),
        }
    }

    fn build_qwen_chatml(
        &self,
        system: &str,
        examples: &[FewShotExample],
        input_text: &str,
    ) -> String {
        let mut parts = vec![format!("<|im_start|>system\n{}<|im_end|>", system)];
        for ex in examples {
            parts.push(format!("<|im_start|>user\n{}<|im_end|>", ex.raw));
            parts.push(format!("<|im_start|>assistant\n{}<|im_end|>", ex.clean));
        }
        parts.push(format!("<|im_start|>user\n{}<|im_end|>", input_text));
        parts.push("<|im_start|>assistant\n".to_string());
        parts.join("\n")
    }

    fn build_llama3_format(
        &self,
        system: &str,
        examples: &[FewShotExample],
        input_text: &str,
    ) -> String {
        let mut parts = vec![
            "<|begin_of_text|><|start_header_id|>system<|end_header_id|>\n".to_string(),
            format!("{}<|eot_id|>", system),
        ];
        for ex in examples {
            parts.push(format!("<|start_header_id|>user<|end_header_id|>\n\n{}<|eot_id|>", ex.raw));
            parts.push(format!("<|start_header_id|>assistant<|end_header_id|>\n\n{}<|eot_id|>", ex.clean));
        }
        parts.push(format!("<|start_header_id|>user<|end_header_id|>\n\n{}<|eot_id|>", input_text));
        parts.push("<|start_header_id|>assistant<|end_header_id|>\n\n".to_string());
        parts.concat()
    }

    fn build_raw_format(
        &self,
        system: &str,
        examples: &[FewShotExample],
        input_text: &str,
    ) -> String {
        let mut lines = vec![format!("SYSTEM: {}\n", system)];
        for ex in examples {
            lines.push(format!("USER: {}", ex.raw));
            lines.push(format!("ASSISTANT: {}\n", ex.clean));
        }
        lines.push(format!("USER: {}", input_text));
        lines.push("ASSISTANT:".to_string());
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_qwen_chatml_generation() {
        let builder = Tier2PromptBuilder::new(ModelFamily::Qwen);
        let prompt = builder.build_prompt("schedule for monday actually tuesday", ContextProfile::General);
        assert!(prompt.contains("<|im_start|>system"));
        assert!(prompt.contains("<|im_start|>user\nschedule for monday actually tuesday<|im_end|>"));
        assert!(prompt.ends_with("<|im_start|>assistant\n"));
    }

    #[test]
    fn test_llama3_header_generation() {
        let builder = Tier2PromptBuilder::new(ModelFamily::Llama3);
        let prompt = builder.build_prompt("run npm install", ContextProfile::IdeCode);
        assert!(prompt.contains("<|begin_of_text|>"));
        assert!(prompt.contains("<|start_header_id|>system<|end_header_id|>"));
        assert!(prompt.contains("[CONTEXT: IDE & CODE EDITOR]"));
        assert!(prompt.ends_with("<|start_header_id|>assistant<|end_header_id|>\n\n"));
    }
}
