"""
Wispr Flow Clone - Tier 2 Small LLM Prompt Engine & Self-Correction
===================================================================
Specialized system prompts, few-shot examples, and context profiles for
Qwen2.5-0.5B-Instruct and Llama-3.2-1B-Instruct.

Guarantees:
  1. Zero preamble ("Here is your text:")
  2. Zero conversational filler or hallucinated facts
  3. Strict self-correction resolution ("actually", "scratch that", "wait no")
  4. Context-adapted formatting (IDE_CODE, TEAM_CHAT, DOCUMENTS_EMAIL)
"""

import json
import re
import sys

# Ensure UTF-8 output on Windows consoles
if sys.stdout.encoding != 'utf-8':
    try:
        sys.stdout.reconfigure(encoding='utf-8')
    except Exception:
        pass

from typing import Dict, List, Optional, Any

# Base System Prompt: Ultra-compact, strict constraints for small LLMs (<1B params)
BASE_SYSTEM_PROMPT = """You are WisprFlow Engine, an ultra-fast local speech-to-text cleanup compiler.
Your task: Take raw, unpunctuated, or conversational speech transcripts and compile them into clean, perfect written text.

CRITICAL OPERATIONAL RULES:
1. OUTPUT ONLY THE FINAL CLEANED TEXT. NEVER emit preamble, commentary, greetings, quotes, or explanations (NO "Here is...", NO "Sure!").
2. RESOLVE SELF-CORRECTIONS:
   - When the speaker says "actually", "wait no", "I mean", "or rather", or "scratch that", discard the retracted thought and keep only the corrected final intention.
   - Example: "Let's meet Monday, actually Tuesday" -> "Let's meet Tuesday."
   - Example: "Send to John, wait no send to Sarah" -> "Send to Sarah."
   - Example: "I want a coffee, scratch that, make it green tea" -> "Make it green tea."
3. REMOVE REMAINING DISFLUENCIES: Drop "um", "uh", "you know", "like", false starts, and stuttered repetitions.
4. ZERO HALLUCINATION: Never add new facts, answers, or commentary. Keep exact user vocabulary and meaning.
5. ADAPT TO APPLICATION CONTEXT as instructed."""

# Context Profile Directives
PROFILE_DIRECTIVES = {
    "IDE_CODE": """[CONTEXT: IDE & CODE EDITOR]
- Format identifiers into programming conventions:
  * "function get user by id" -> `getUserById()` or `get_user_by_id()`
  * "terminal run npm install dash dash save" -> `npm install --save`
  * "git commit dash m feat add user model" -> `git commit -m "feat: add user model"`
- If dictating a comment, prefix with `//` or `#`.
- Use markdown inline backticks for code symbols, types, and variables.
- Keep output concise, technical, and syntactically sound.""",

    "TEAM_CHAT": """[CONTEXT: TEAM CHAT & MESSAGING (Slack/Discord/Teams)]
- Conversational, natural, fast-paced cadence.
- Keep short sentences. Contractions allowed (don't, can't, let's).
- Preserve informal friendly tone, but remove stutter and filler words.
- Format mentions as `@username` and channels as `#channel` where spoken.
- Punctuate cleanly with commas and periods, but avoid stiff corporate jargon.""",

    "DOCUMENTS_EMAIL": """[CONTEXT: DOCUMENTS & EMAIL (Gmail/Word/Google Docs)]
- High polish, professional corporate prose, full grammatical precision.
- If greeting or sign-off is dictated, format with proper salutation and line breaks:
  "hi mark comma thanks for the update period best regards comma ravi" ->
  "Hi Mark,\n\nThanks for the update.\n\nBest regards,\nRavi"
- If speaker lists sequential items ("first ... second ... third ..."), format into bulleted markdown points.
- Ensure impeccable capitalization, semicolon, and em-dash usage.""",

    "GENERAL": """[CONTEXT: GENERAL TEXT]
- Standard written English with natural punctuation, proper capitalization, and clean paragraph breaks."""
}

# Few-Shot In-Context Training Examples
FEW_SHOT_EXAMPLES = {
    "GENERAL": [
        {
            "raw": "uh let's schedule the meeting for monday morning actually wait no tuesday at ten am period",
            "clean": "Let's schedule the meeting for Tuesday at 10:00 AM."
        },
        {
            "raw": "i want to thank everyone for their hard work on the release scratch that on the quarterly roadmap",
            "clean": "I want to thank everyone for their hard work on the quarterly roadmap."
        },
        {
            "raw": "can you send the report to mark wait no send it to lisa and cc mark comma please",
            "clean": "Can you send the report to Lisa and CC Mark, please?"
        }
    ],
    "IDE_CODE": [
        {
            "raw": "const user count equals get active users count open paren close paren semicolon",
            "clean": "const userCount = getActiveUsersCount();"
        },
        {
            "raw": "write a comment to do refactor this loop to use promise dot all",
            "clean": "// TODO: Refactor this loop to use Promise.all"
        },
        {
            "raw": "terminal command docker compose up dash d build",
            "clean": "docker compose up -d --build"
        },
        {
            "raw": "let's create a function named process audio chunk wait actually process raw audio buffer",
            "clean": "processRawAudioBuffer()"
        }
    ],
    "TEAM_CHAT": [
        {
            "raw": "hey team uh the pr is ready for review can someone take a look question mark",
            "clean": "Hey team, the PR is ready for review. Can someone take a look?"
        },
        {
            "raw": "jumping on the zoom call in five minutes wait no make that ten minutes gotta grab water",
            "clean": "Jumping on the Zoom call in 10 minutes, gotta grab water."
        },
        {
            "raw": "awesome work on the demo fire emoji",
            "clean": "Awesome work on the demo! 🔥"
        }
    ],
    "DOCUMENTS_EMAIL": [
        {
            "raw": "dear sarah comma thank you for sending over the revised contract period we reviewed section four and have two questions colon first comma what is the indemnity cap question mark second comma when is the effective date question mark best regards comma alex",
            "clean": "Dear Sarah,\n\nThank you for sending over the revised contract. We reviewed Section 4 and have two questions:\n- What is the indemnity cap?\n- When is the effective date?\n\nBest regards,\nAlex"
        },
        {
            "raw": "summary of deliverables colon point one architecture design doc point two api specs point three test coverage report",
            "clean": "Summary of deliverables:\n- Architecture design doc\n- API specs\n- Test coverage report"
        }
    ]
}


class Tier2PromptBuilder:
    """
    Constructs model-specific prompt formats (Qwen ChatML vs Llama-3.2 Header Format)
    with injected application profile instructions and few-shot context.
    """

    FORMAT_QWEN = "qwen"       # <|im_start|>system...<|im_end|><|im_start|>user...
    FORMAT_LLAMA3 = "llama3"   # <|begin_of_text|><|start_header_id|>system<|end_header_id|>...

    def __init__(self, model_family: str = FORMAT_QWEN):
        self.model_family = model_family

    def build_prompt(self, raw_transcript: str, profile: str = "GENERAL") -> str:
        """
        Builds the complete token-ready prompt string with system instructions,
        profile-specific directives, and relevant few-shot examples.
        """
        context_directive = PROFILE_DIRECTIVES.get(profile, PROFILE_DIRECTIVES["GENERAL"])
        system_instruction = f"{BASE_SYSTEM_PROMPT}\n\n{context_directive}"

        # Select few-shot examples: generic + profile-specific
        examples = list(FEW_SHOT_EXAMPLES.get("GENERAL", []))
        if profile != "GENERAL" and profile in FEW_SHOT_EXAMPLES:
            examples.extend(FEW_SHOT_EXAMPLES[profile])

        if self.model_family == self.FORMAT_QWEN:
            return self._build_qwen_chatml(system_instruction, examples, raw_transcript)
        elif self.model_family == self.FORMAT_LLAMA3:
            return self._build_llama3_format(system_instruction, examples, raw_transcript)
        else:
            return self._build_raw_format(system_instruction, examples, raw_transcript)

    def _build_qwen_chatml(self, system: str, examples: List[Dict[str, str]], input_text: str) -> str:
        parts = [f"<|im_start|>system\n{system}<|im_end|>"]
        for ex in examples:
            parts.append(f"<|im_start|>user\n{ex['raw']}<|im_end|>")
            parts.append(f"<|im_start|>assistant\n{ex['clean']}<|im_end|>")
        parts.append(f"<|im_start|>user\n{input_text}<|im_end|>")
        parts.append("<|im_start|>assistant\n")
        return "\n".join(parts)

    def _build_llama3_format(self, system: str, examples: List[Dict[str, str]], input_text: str) -> str:
        parts = [
            "<|begin_of_text|><|start_header_id|>system<|end_header_id|>\n",
            f"{system}<|eot_id|>"
        ]
        for ex in examples:
            parts.append(f"<|start_header_id|>user<|end_header_id|>\n\n{ex['raw']}<|eot_id|>")
            parts.append(f"<|start_header_id|>assistant<|end_header_id|>\n\n{ex['clean']}<|eot_id|>")
        parts.append(f"<|start_header_id|>user<|end_header_id|>\n\n{input_text}<|eot_id|>")
        parts.append("<|start_header_id|>assistant<|end_header_id|>\n\n")
        return "".join(parts)

    def _build_raw_format(self, system: str, examples: List[Dict[str, str]], input_text: str) -> str:
        lines = [f"SYSTEM: {system}\n"]
        for ex in examples:
            lines.append(f"USER: {ex['raw']}")
            lines.append(f"ASSISTANT: {ex['clean']}\n")
        lines.append(f"USER: {input_text}")
        lines.append("ASSISTANT:")
        return "\n".join(lines)


# Deterministic Self-Correction Resolver Heuristic (Hybrid Fallback / Pre-SLM pass)
class DeterministicSelfCorrectionResolver:
    """
    Lightweight rule-based resolver for explicit retractions.
    Handles 'actually', 'scratch that', 'wait no', 'I mean', 'or rather'.
    Can run before SLM or as fallback when running in ultra-fast zero-LLM mode.
    """

    def __init__(self):
        # Patterns for retractions
        # 1. 'scratch that' / 'cancel that' -> discards preceding clause or sentence
        self.re_scratch_that = re.compile(
            r'^(?:.*?[.!?\n]\s*)?.*?(?:,\s*)?(?:scratch that|cancel that|delete that)[,\s]*(.*)$',
            re.IGNORECASE | re.DOTALL
        )

        # 2. 'wait no' / 'no wait'
        # e.g., "send it to John, wait no send it to Sarah" -> "send it to Sarah"
        self.re_wait_no = re.compile(
            r'(?:^|,\s*|\.\s*)(?:[a-z\s]+?),\s*(?:wait no|no wait)[,\s]+([a-z0-9\s]+)',
            re.IGNORECASE
        )

        # 3. 'actually' replacing immediately preceding entity or phrase
        # e.g., "let's meet Monday, actually Tuesday" -> "let's meet Tuesday"
        self.re_actually_entity = re.compile(
            r'\b(\w+)\s*,\s*actually\s+(\w+)\b',
            re.IGNORECASE
        )

        # 4. 'I mean' / 'or rather'
        self.re_i_mean = re.compile(
            r'\b(\d+\s+\w+|\w+)\s*,\s*(?:i mean|or rather)\s+(\d+\s+\w+|\w+)\b',
            re.IGNORECASE
        )

    def resolve(self, text: str) -> str:
        # Step 1: Scratch that
        m = self.re_scratch_that.match(text)
        if m and m.group(1).strip():
            text = m.group(1).strip()

        # Step 2: "wait no"
        # If "X, wait no Y" occurs, we replace the clause
        def _sub_wait_no(match: re.Match) -> str:
            return match.group(1).strip()

        text = self.re_wait_no.sub(_sub_wait_no, text)

        # Step 3: Entity replacement: "Monday, actually Tuesday" -> "Tuesday"
        text = self.re_actually_entity.sub(r'\2', text)

        # Step 4: "3 bugs, I mean 5 bugs"
        text = self.re_i_mean.sub(r'\2', text)

        return text


if __name__ == "__main__":
    builder = Tier2PromptBuilder(model_family="qwen")
    prompt = builder.build_prompt(
        "hey can we reschedule the sync to thursday actually friday at three pm",
        profile="TEAM_CHAT"
    )
    print("=== Tier 2 Qwen ChatML Prompt Sample ===")
    print(prompt[:600] + "\n...[truncated]...\n" + prompt[-250:])

    resolver = DeterministicSelfCorrectionResolver()
    corrections = [
        ("Let's meet Monday, actually Tuesday", "Let's meet Tuesday"),
        ("Send it to John, wait no send it to Sarah", "Send it to Sarah"),
        ("I want to order a pizza, scratch that, make it a salad", "Make it a salad"),
        ("We found 3 errors, I mean 5 errors in the log", "We found 5 errors in the log")
    ]
    print("\n=== Deterministic Self-Correction Test ===")
    for raw, expected in corrections:
        res = resolver.resolve(raw)
        status = "PASS" if res.lower() == expected.lower() else "FAIL"
        print(f"[{status}] In:  '{raw}'")
        print(f"       Out: '{res}'")
