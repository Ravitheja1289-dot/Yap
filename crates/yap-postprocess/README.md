# `yap-postprocess`

> Ultra-low-latency (<0.5ms), deterministic rule-based and context-aware post-processing compiler for the Yap Windows voice dictation engine.

---

## 1. Overview

`yap-postprocess` compiles raw, unpunctuated, disfluent automated speech recognition (ASR) transcripts into clean, professionally formatted, context-sensitive written text. It is built as a hybrid two-tier pipeline:

1. **Tier 1 (Deterministic Rule Engine):** Sub-millisecond ($<0.5\text{ms}$), zero-hallucination processing written entirely in safe, idiomatic Rust.
   - **Token Masking:** Protects URLs (`https://...`), package identifiers, and dotted tech keywords (`Next.js`, `node.js`, `vue.js`) from downstream punctuation mutations.
   - **Spoken Punctuation Normalization:** Translates spoken keywords (`period`, `full stop`, `comma`, `question mark`, `exclamation point`, `colon`, `semicolon`, `ellipsis`, `em-dash`, `open/close paren`, `open/close quote`, `new line`, `new paragraph`) into typographical symbols, enforced with strict period guard words (`grace period`, `trial period`, `period of time`).
   - **Spelled-Out Number, Date, Time, Currency, & Percentage Normalization:**
     - Dates: `"november twenty first"` $\to$ `"November 21st"`, `"january first twenty twenty six"` $\to$ `"January 1, 2026"`
     - Currencies: `"twenty dollars"` $\to$ `"$20"`, `"fifty cents"` $\to$ `"$0.50"`, `"ten million dollars"` $\to$ `"$10,000,000"`, `"five hundred euros"` $\to$ `"€500"`
     - Percentages: `"five percent"` $\to$ `"5%"`, `"zero point five percent"` $\to$ `"0.5%"`
     - Times: `"four thirty p m"` $\to$ `"4:30 PM"`, `"ten o'clock"` $\to$ `"10:00"`
     - Phone Numbers: `"plus one eight hundred five five five zero one nine nine"` $\to$ `"+1 800-555-0199"`, `"five five five one two three four"` $\to$ `"555-1234"`
   - **Disfluency & Stutter Suppression:** Filters vocal filler sounds (`um`, `uh`, `ah`, `erm`, `hmm`, `like, uh`) and accidental stutter words (`the the` $\to$ `the`, `is is` $\to$ `is`) while strictly preserving deliberate repeated numbers (`five five five`).
   - **Custom Dictionary & Snippets:** Instant phrase replacement (`kube ctl` $\to$ `kubectl`, `post gres` $\to$ `PostgreSQL`) and dynamic snippet macro expansion (`insert zoom link` $\to$ `https://zoom.us/j/...`).
   - **Spacing, Casing, and Quotation Typography:** Cleans spaces around punctuation, capitalizes sentence starts, applies American quotation typography (`."`), and capitalizes standalone pronoun `"I"`.
2. **Tier 2 (SLM & Context Engine):**
   - **Deterministic Self-Correction Resolver:** Detects retraction cues (`actually`, `scratch that`, `cancel that`, `wait no`, `I mean`, `or rather`) and resolves the correction ($O(1)$ rule-based pass).
   - **Local SLM Prompt Compiler:** Token-ready few-shot ChatML (Qwen2.5-0.5B-Instruct) and Header (Llama-3.2-1B-Instruct) prompt builder injecting application context profiles (`IDE_CODE`, `TEAM_CHAT`, `DOCUMENTS_EMAIL`, `GENERAL`).

---

## 2. Benchmark Verification

Tested against the complete 35-case benchmark dataset from `scratch/benchmark_dataset.json`:

```
================================================================
RUST BENCHMARK EXECUTION SUMMARY
================================================================
Tests Passed: 35/35 (100.0%)

Latency Statistics (Rust Post-Processing Engine):
  Min Latency:     0.175 ms
  Average:         0.260 ms
  P50 (Median):    0.246 ms
  P90:             0.360 ms
  P99:             0.452 ms
  Max Latency:     0.452 ms
  Target Budget:  < 2.0 ms  -> MEETS BUDGET
================================================================
```

---

## 3. Usage Example

```rust
use yap_postprocess::{YapPostProcessor, ContextProfile};

fn main() {
    let processor = YapPostProcessor::new();

    // 1. Spoken Punctuation & Numbers
    let res = processor.process(
        "the kickoff is on november twenty first period please send twenty dollars full stop",
        ContextProfile::General,
        ""
    );
    assert_eq!(res.text, "The kickoff is on November 21st. Please send $20.");

    // 2. Self-Correction Resolution
    let res2 = processor.process(
        "let's meet Monday, actually Tuesday at three pm",
        ContextProfile::General,
        ""
    );
    assert_eq!(res2.text, "Let's meet Tuesday at 3:00 PM");

    // 3. Tier 2 SLM Prompt Generation
    let prompt = processor.build_slm_prompt(
        "function get user profile by id open paren user id close paren",
        ContextProfile::IdeCode,
    );
    assert!(prompt.contains("<|im_start|>system"));
}
```

---

## 4. Architecture & Module Structure

```
crates/yap-postprocess/
├── Cargo.toml
├── README.md
├── src/
│   ├── lib.rs                   # Public API & YapPostProcessor orchestrator
│   ├── tier1/
│   │   ├── mod.rs               # Tier1Engine pipeline coordinator
│   │   ├── tokens.rs            # Token masking & unmasking (URLs, Next.js)
│   │   ├── punctuation.rs       # Spoken punctuation with guard words
│   │   ├── numbers.rs           # Spelled numbers, dates, times, currencies, phones
│   │   ├── disfluency.rs        # Filler word stripping & stutter suppression
│   │   ├── spacing_casing.rs    # Punctuation spacing & sentence capitalization
│   │   └── dictionary.rs        # Custom dictionary & voice snippet macros
│   └── tier2/
│       ├── mod.rs               # Tier 2 exports & definitions
│       ├── prompt_builder.rs    # Qwen ChatML & Llama-3.2 Header prompt builder
│       └── self_correction.rs   # Deterministic retraction resolver
└── tests/
    └── benchmark_suite.rs       # Complete 35-case benchmark regression harness
```

---

## 5. Thread Safety & Zero-Allocation Guarantees

- **Stateless & Thread-Safe:** All core engines (`Tier1Engine`, `DeterministicSelfCorrectionResolver`, `Tier2PromptBuilder`, `YapPostProcessor`) implement `Send + Sync + Clone`.
- **Pre-compiled Regex Automata:** All regular expressions are compiled once using `std::sync::LazyLock` or pre-allocated inside `CustomDictionaryManager::new()`. Zero regular expression compilation occurs during transcript processing.
- **Microsecond Execution:** Memory allocations are bounded to the size of the transcript buffer, running in under 500 microseconds on modern x86_64 CPUs.
