# Smart Dictation & Two-Tier Post-Processing Architecture

## 1. High-Level Design Topology

Voice transcription systems encounter significant spoken friction: disfluencies (*"um"*, *"uh"*, *"like, uh"*), false starts, vocalized punctuation (*"period"*, *"comma"*, *"new paragraph"*), spoken dates (*"november twenty first"*), spelled numbers (*"ten million dollars"*), and speaker self-corrections (*"actually"*, *"scratch that"*).

Yap implements a **Two-Tier Post-Processing Pipeline**:

```mermaid
flowchart LR
    A["Raw STT Transcript<br/>(Whisper / ASR)"] --> B["Tier 1 Deterministic Engine<br/>(&lt;0.5ms Rust Crate)"]
    B --> C{"Context & Correction<br/>Check"}
    C -->|"Simple Dictation"| D["Direct Text Injection<br/>(SendInput / Clipboard)"]
    C -->|"Complex Self-Correction<br/>or Code Synthesis"| E["Tier 2 SLM Engine<br/>(Qwen2.5 / Llama-3.2)"]
    E --> D
```

---

## 2. Tier 1: Deterministic Compilation Engine (`yap-postprocess::tier1`)

The Tier 1 engine is implemented in 100% safe, idiomatic Rust with zero external process overhead. It executes in **under 0.5ms** ($P50 = 0.246\text{ms}, P99 = 0.452\text{ms}$).

### 2.1 Eight-Stage Pipeline Sequence

1. **Voice Snippets & Macros Expansion:**
   Replaces spoken triggers like `"insert zoom link"` or `"/cal"` with pre-configured templates, expanding dynamic variables (`{date}`, `{time}`, `{clipboard}`).
2. **Custom Dictionary Pre-Pass:**
   Maps spoken developer phrases to exact target casing (`"kube ctl"` $\to$ `"kubectl"`, `"post gres"` $\to$ `"PostgreSQL"`, `"next j s"` $\to$ `"Next.js"`, `"type script"` $\to$ `"TypeScript"`).
3. **Token Masking:**
   Protects URLs (`https://...`) and dotted technical words (`Next.js`, `node.js`, `vue.js`) by replacing them with opaque markers (`__TOKEN_URL_0__`, `__TOKEN_DICT_1__`).
4. **Spoken Punctuation Normalization:**
   Translates spoken punctuation commands to typographical characters:
   - `"new paragraph"` $\to$ `\n\n`, `"new line"` $\to$ `\n`
   - `"question mark"` $\to$ `?`, `"exclamation mark"` $\to$ `!`
   - `"semicolon"` $\to$ `;`, `"colon"` $\to$ `:`
   - `"comma"` $\to$ `,`, `"full stop"` $\to$ `.`
   - Guarded `"period"`: Evaluates surrounding tokens. If preceded by guard words (*"grace"*, *"trial"*, *"cooling-off"*) or followed by common phrases (*"period of time"*), the word *"period"* is preserved as a literal noun.
   - Quotation and parenthesis pairs: `"open quote ... close quote"` $\to$ `"...""`.
5. **Numerical, Temporal, Currency, & Phone Formatting:**
   - **Phone Numbers (first priority):** Formats 7-digit (`555-1234`), 10-digit (`555-0199`), and 11-digit international sequences (`+1 800-555-0199`).
   - **Dates:** Spoken months with ordinals (*"november twenty first"* $\to$ *"November 21st"*) and years (*"january first twenty twenty six"* $\to$ *"January 1, 2026"*).
   - **Currencies:** Spelled numbers with dollars, cents, euros, and pounds (*"twenty dollars"* $\to$ *"$20"*, *"fifty cents"* $\to$ *"$0.50"*, *"ten million dollars"* $\to$ *"$10,000,000"*).
   - **Percentages:** Spoken percentages and decimals (*"five percent"* $\to$ *"5%"*, *"zero point five percent"* $\to$ *"0.5%"*).
   - **Times:** Spoken 12-hour times with minutes and meridiem markers (*"four thirty p m"* $\to$ *"4:30 PM"*, *"ten o'clock"* $\to$ *"10:00"*).
6. **Disfluency & Stutter Suppression:**
   - Strips filler sounds (*"um"*, *"uh"*, *"ah"*, *"erm"*, *"hmm"*).
   - Eliminates stuttered repeated words (*"the the"* $\to$ *"the"*, *"is is"* $\to$ *"is"*) while strictly preserving deliberate repeated number words (*"five five five"*).
7. **Spacing, Typography, & Sentence Capitalization:**
   - Removes spaces before punctuation marks.
   - Inserts space after punctuation marks (except when sandwiched between digits, preserving `10,000`, `4:30`, and `0.5%`).
   - Resolves American quotation typography (`" .` $\to$ `."`).
   - Capitalizes standalone pronoun `"I"` and contractions (`"I'm"`, `"I've"`).
   - Capitalizes the start of each sentence and line.
8. **Token Unmasking & Custom Dictionary Post-Pass:**
   Restores literal URLs and ensures pristine casing of technical dictionary entries.

---

## 3. Tier 2: SLM Context & Self-Correction Engine (`yap-postprocess::tier2`)

### 3.1 Deterministic Self-Correction Resolver

Before invoking heavy SLM generation, retraction cues are resolved deterministically in $<0.2\text{ms}$:
- **"actually":** Replaces immediately preceding entity (`"Let's meet Monday, actually Tuesday"` $\to$ `"Let's meet Tuesday"`).
- **"scratch that" / "cancel that":** Discards the retracted clause and resolves anaphoric references (`"I want to delete the file, scratch that, keep it backed up"` $\to$ `"Keep the file backed up"`).
- **"wait no" / "no wait":** Replaces preceding recipient or statement while preserving direct objects (`"send the deck to John, wait no send it to Sarah please"` $\to$ `"Send the deck to Sarah please"`).
- **"I mean" / "or rather":** Corrects misspoken numbers or terms (`"three errors, I mean five errors"` $\to$ `"five errors"`).

### 3.2 Context-Aware SLM Prompt Compiler

For rich document generation or code synthesis, `Tier2PromptBuilder` produces token-ready prompt envelopes tailored to the foreground application detected via Win32 UI Automation:

| Context Profile | Target Environment | Directive Focus |
| :--- | :--- | :--- |
| `IDE_CODE` | VS Code, Visual Studio, Terminal | Format camelCase/snake_case functions, command-line arguments, backtick formatting |
| `TEAM_CHAT` | Slack, Discord, Microsoft Teams | Casual friendly tone, short sentences, `@mentions` and `#channels` |
| `DOCUMENTS_EMAIL` | Word, Gmail, Google Docs | Formal corporate prose, salutations, markdown bullet points for sequential lists |
| `GENERAL` | Browser, Notepad, Other | Clean standard English prose |

---

## 4. Benchmark Performance Metrics

The complete gold test suite (`scratch/benchmark_dataset.json`, 35 test cases) passes with a **100.0% success rate**:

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
