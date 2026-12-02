# yap Architecture Specification
## Decoupled, Low-Latency Local Voice Dictation Engine for Windows

---

## 1. Clean-Room Architectural Foundation

yap is an ambient, local-first voice dictation system engineered for Windows 10 and Windows 11. It operates as an unobtrusive operating system extension: users press a physical hotkey anywhere across the desktop, speak naturally, and watch cleanly formatted, punctuated text appear at their active caret with sub-second latency.

```
+──────────────────────────────────────────────────────────────────────────────+
|                           yap CLEAN-ROOM CORE                        |
|                                                                              |
|   1. 100% Local Inference        whisper.cpp (Vulkan/AVX2) + Silero VAD v5   |
|   2. Non-Activating HUD          Win32 WS_EX_NOACTIVATE | SW_SHOWNA          |
|   3. Zero-Allocation Audio       WASAPI MMCSS Pro Audio + SPSC Ring Buffer   |
|   4. Hybrid Text Injection       Unicode SendInput (<200) / Clipboard (>=200)|
|   5. Two-Tier Smart Cleanup      Tier 1 Regex (<2ms) + Tier 2 SLM KV-Cache   |
+──────────────────────────────────────────────────────────────────────────────+
```

### 1.1 Clean-Room Independence
- **Clean-room naming & design**: yap is designed from the ground up without replicating proprietary internal schemas, proprietary wire protocols, or vendor-locked cloud dependencies.
- **Open standards**: All data contracts, configuration schemas (`docs/schemas/`), and IPC channels are independently authored using standard JSON Schema Draft 2020-12, standard Win32 APIs, and open-source foundation models (`whisper.cpp`, `llama.cpp`, `Silero VAD`).
- **Complete offline privacy**: Dictation, acoustic feature extraction, neural inference, and text post-processing execute entirely on the local device.

---

## 2. System Topology & Decoupled Subsystems

yap is organized into two strictly decoupled layers connected via in-process memory channels:
1. **The Native Host Core (Rust / C++20):** Manages OS hooks, hardware audio capture via Windows Audio Session API (WASAPI), lock-free Single-Producer Single-Consumer (SPSC) ring buffers, real-time Voice Activity Detection (VAD), neural speech recognition (`whisper.cpp`), small language model cleanup (`llama.cpp`), and synthetic input injection.
2. **The Ambient Floating HUD (Tauri v2 + WebView2):** An ultra-lightweight, borderless, transparent glassmorphic floating pill rendered via Microsoft Edge WebView2 Evergreen runtime, styled with Tailwind CSS v4, and animated at up to 120 FPS.

```mermaid
flowchart TD
    subgraph OS["Windows 10 / 11 Operating System"]
        KB_HOOK["Low-Level Keyboard Hook\n(WH_KEYBOARD_LL)"]
        WASAPI["WASAPI Audio Subsystem\n(16kHz 32-bit Float Mono)"]
        DWM["Desktop Window Manager\n(DirectComposition / Acrylic)"]
        INPUT["Target Active Foreground Window\n(SendInput Keystrokes)"]
    end

    subgraph Host["yap Native Host (Rust + C++ Core)"]
        T_HOOK["1. Hook Message Pump Thread\n(GetMessageW Loop)"]
        T_AUDIO["2. WASAPI Audio Capture Thread\n(AVRT MMCSS Pro Audio)"]
        PRE_ROLL["250ms Circular Pre-Roll Cache\n(4,000 f32 samples)"]
        RING_BUF[("Lock-Free SPSC Ring Buffer\n(rtrb / C++ spsc_ring_buffer)")]
        T_VAD["3. Silero VAD Worker Thread\n(30ms / 480-sample chunks)"]
        T_INFER["4. Neural STT & SLM Engine\n(whisper.cpp Vulkan/AVX2 + llama.cpp)"]
        T_POST["5. Post-Processing Engine\n(Tier 1 Regex + Tier 2 SLM)"]
        T_INJECT["6. Hybrid Keystroke Injector\n(SendInput vs Safe Clipboard)"]
    end

    subgraph HUD["Ambient Glassmorphic HUD (Tauri v2 / WebView2)"]
        UI_STATE["Reactive State Machine\n(Idle / Listening / Processing / Pasting)"]
        CANVAS["Reactive Waveform Visualizer\n(Canvas2D / WebGL2 @ 60-120 FPS)"]
    end

    KB_HOOK -->|Keydown / Keyup Transitions| T_HOOK
    T_HOOK -->|Atomic CAS Trigger| T_AUDIO
    T_HOOK -->|ShowWindow SW_SHOWNA| DWM
    WASAPI -->|Hardware PCM Blocks| T_AUDIO
    T_AUDIO -->|Pre-Speech Audio| PRE_ROLL
    T_AUDIO -->|Zero-Copy Push| RING_BUF
    PRE_ROLL -.->|Flush Pre-Roll upon Speech| T_VAD
    RING_BUF -->|Pop 480-sample frames| T_VAD
    T_VAD -->|Active Speech Buffer| T_INFER
    T_INFER -->|Raw Transcript Tokens| T_POST
    T_POST -->|Clean Formatted Text| T_INJECT
    T_INJECT -->|Unicode Input / Paste| INPUT

    T_AUDIO -.->|60Hz RMS Audio Channel| CANVAS
    T_VAD -.->|State Transitions| UI_STATE
    T_INFER -.->|Streaming Tokens Channel| UI_STATE
    DWM --- HUD
```

---

## 3. Tauri v2 Application & Crate Layout

The project adheres to a clean workspace layout where high-performance native crates are composed under Tauri v2:

```
yap-clone/
├── Cargo.toml                          # Cargo workspace manifest
├── crates/
│   ├── yap-audio/                    # WASAPI stream management, resampler, RMS calculation
│   │   ├── Cargo.toml
│   │   └── src/lib.rs
│   ├── yap-context/                  # Active window tracking & UI Automation context inspector
│   │   ├── Cargo.toml
│   │   └── src/lib.rs
│   ├── yap-hotkey/                   # WH_KEYBOARD_LL hook pump & Caps Lock state machine
│   │   ├── Cargo.toml
│   │   └── src/lib.rs
│   └── yap-injector/                 # Win32 SendInput & safe clipboard swap engine
│       ├── Cargo.toml
│       └── src/lib.rs
├── rust_core/                          # In-process engine orchestration
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs
│       ├── ring_buffer.rs              # SPSC lock-free circular buffer wrapper
│       ├── vad.rs                      # Silero VAD ONNX wrapper & hysteresis
│       ├── stt.rs                      # whisper.cpp Vulkan/AVX2 binding
│       └── slm.rs                      # llama.cpp Tier 2 SLM wrapper
├── native/                             # High-performance C++20 core engine
│   ├── include/yap/
│   │   ├── audio_pipeline_types.hpp    # Unified C/C++ audio types & configs
│   │   ├── spsc_ring_buffer.hpp        # Lock-free SPSC Ring Buffer (alignas 64)
│   │   ├── silero_vad_onnx.hpp         # Silero VAD v5 ONNX session wrapper
│   │   ├── whisper_engine.hpp          # whisper.cpp C++ wrapper with zero-copy decode
│   │   └── llama_dictation_engine.hpp  # llama.cpp Tier 2 SLM engine with persistent KV-cache
│   └── src/
│       ├── spsc_ring_buffer.cpp
│       ├── silero_vad_onnx.cpp
│       ├── whisper_engine.cpp
│       └── llama_dictation_engine.cpp
├── src-tauri/                          # Tauri v2 host orchestration
│   ├── Cargo.toml
│   ├── tauri.conf.json                 # Window styles, effects: ["acrylic"], no decorations
│   └── src/
│       ├── main.rs                     # Native binary entrypoint
│       ├── lib.rs                      # Clean composition root & tauri::Builder setup
│       ├── model_manager.rs            # Streaming model lifecycle & local storage
│       └── commands/                   # Hexagonal Ports & Adapters command modules
│           ├── mod.rs                  # Module registry and aggregate re-exports
│           ├── window.rs               # Win32 non-activating HUD & window controls
│           ├── model.rs                # Model status, streaming download, cancellation, deletion
│           └── dictation.rs            # Engine status, audio pipeline events, and text injection
├── ui/                                 # Lightweight WebView2 frontend (Clean Architecture)
│   ├── package.json
│   ├── src/
│   │   ├── core/                       # Pure Domain & Business Logic (Framework-Agnostic)
│   │   │   ├── entities/               # Domain models (dictation, models, transcription)
│   │   │   └── ports/                  # Ports (IAudioEngine, ISpeechRecognizer, ITauriIpc)
│   │   ├── infrastructure/             # Adapters implementing Core Ports
│   │   │   ├── audio/                  # WebAudioEngine (AudioContext, AnalyserNode, FFT RMS)
│   │   │   ├── speech/                 # WebSpeechRecognitionAdapter (webkitSpeechRecognition, VAD)
│   │   │   └── tauri/                  # TauriIpcClient (isolated IPC commands & event bridges)
│   │   ├── components/                 # Presentation Layer
│   │   │   ├── hud/                    # Floating glassmorphic pill & waveform visualizer
│   │   │   ├── hub/                    # History Hub Window & transcript management
│   │   │   ├── studio/                 # Full YapStudio workspace & configuration
│   │   │   └── onboarding/             # 6-step setup & permissions wizard
│   │   ├── state/
│   │   │   ├── hudStateMachine.ts      # Reactive HUD state machine with injected ports
│   │   │   └── test_clean_architecture.ts # Clean architecture integration test suite
│   │   └── styles/
│   │       ├── glassmorphism.css       # Specular highlight, backdrop blur, tokens
│   │       └── index.css               # Tailwind CSS v4 entrypoint
└── docs/
    ├── ARCHITECTURE.md                 # System topology, concurrency, data pipeline
    ├── HARDWARE_AND_BENCHMARKS.md      # Grounded benchmark profile & memory accounting
    ├── INJECTION_AND_OS_INTEGRATION.md # App strategy matrix, hooks, UIPI, SendInput
    ├── PRIVACY_AND_SECURITY.md         # UIA IsPassword, denylist, DPAPI, code signing
    └── schemas/                        # Independent JSON Schema definitions
```

---

## 4. Thread-Decoupled Concurrency Model

Real-time audio processing and natural speech dictation cannot tolerate thread preemption, memory locks, or garbage collection pauses. yap implements a **strict six-thread decoupled concurrency architecture**:

```
+────────────────────────────────────────────────────────────────────────────────────────────+
| Thread 1: Tauri / Win32 GUI Main Thread                                                   |
| - Runs the Win32 HWND message loop, tray icon lifecycle, and WebView2 IPC controller.     |
| - Never performs blocking I/O, audio processing, or inference.                            |
+────────────────────────────────────────────────────────────────────────────────────────────+
| Thread 2: Dedicated Windows Hook Thread (`WH_KEYBOARD_LL`)                                 |
| - Hosts a dedicated GetMessageW/DispatchMessageW pump to intercept keyboard transitions.   |
| - Executes hook callbacks in < 100 microseconds; queues events via lock-free atomic CAS.   |
+────────────────────────────────────────────────────────────────────────────────────────────+
| Thread 3: WASAPI Real-Time Audio Capture Thread                                           |
| - Registered with OS Multimedia Class Scheduler Service (MMCSS Pro Audio).                 |
| - Zero-allocation audio callback writes 16kHz f32 samples to SPSC ring buffer & pre-roll.  |
+────────────────────────────────────────────────────────────────────────────────────────────+
| Thread 4: Silero VAD Worker Thread                                                         |
| - Pulls 30ms (480 samples) frames from the ring buffer.                                   |
| - Runs Silero VAD v5 ONNX model; maintains state hysteresis and hangover frames.          |
+────────────────────────────────────────────────────────────────────────────────────────────+
| Thread 5: Neural STT & SLM Inference Worker Thread                                         |
| - Computes 80-channel log-mel spectrogram for Whisper.                                     |
| - Executes whisper.cpp (Vulkan / AVX2) and Tier 2 SLM (llama.cpp with persistent KV).     |
+────────────────────────────────────────────────────────────────────────────────────────────+
| Thread 6: Synthetic Keystroke & Clipboard Injector Thread                                  |
| - Evaluates text length: fires SendInput (Unicode) for <200 chars or Clipboard for >=200. |
| - Performs modifier release verification (GetAsyncKeyState) before pasting.                 |
+────────────────────────────────────────────────────────────────────────────────────────────+
```

---

## 5. Audio Ring Buffer, Pre-Roll & Capture Pipeline

### 5.1 Lock-Free SPSC Ring Buffer (`rtrb` / `spsc_ring_buffer`)
Audio data captured from WASAPI flows to the VAD thread through a Single-Producer Single-Consumer (SPSC) Lock-Free Circular Buffer. The buffer structures use cache-line alignment (`alignas(64)`) to prevent CPU core false sharing between write and read pointers:

$$\text{Capacity} = 16,000 \text{ samples/sec} \times 10 \text{ seconds} = 160,000 \text{ floats} \approx 640 \text{ KB}$$

- **Producer (Audio Thread):** Calls `producer.push_slice(samples)`. If buffer saturation occurs, oldest unread non-speech samples are gracefully dropped while incrementing an atomic drop counter.
- **Consumer (VAD Thread):** Polls `consumer.pop_slice(&mut chunk_buffer)` in 480-sample increments (30ms windows).

### 5.2 250ms Circular Pre-Roll Audio Cache
A major defect in naive Voice Activity Detection pipelines is **first-syllable clipping**: human speech begins 100–250ms before energy crosses the detection threshold $\theta_{\text{start}}$. 

yap maintains an in-memory circular pre-roll buffer of exactly **4,000 samples** (250ms @ 16kHz). When speech start is declared:
1. The 4,000 pre-roll samples are prepended immediately to the speech accumulator.
2. Subsequent active audio frames append seamlessly.
3. This guarantees that initial consonants (*"p"*, *"t"*, *"k"*, *"s"*) are captured intact.

### 5.3 Zero-Allocation Rule in Audio Callback
In compliance with MMCSS `Pro Audio` constraints:
- **Strictly Prohibited:** Any heap allocations (`Box::new`, `malloc`, `Vec::push`), mutex locking, file/network I/O, or dynamic dispatch.
- **Mandatory:** Audio data is written exclusively into pre-allocated memory slices.

---

## 6. The Whisper 30-Second Window Reality & Latency Mathematics

### 6.1 The Mathematical Reality of OpenAI Whisper
A common misconception in naive speech-to-text integration is assuming that transcribing a 3-second utterance requires only 10% of the compute required for a 30-second utterance. **This is mathematically false for OpenAI Whisper.**

1. **Fixed 30.0-Second Mel Spectrogram:**
   Whisper's audio preprocessor converts 16kHz audio into an 80-channel log-mel spectrogram using a 25ms window (400 samples) and 10ms hop (160 samples):
   
   $$\text{Mel Frames} = \frac{30.0 \text{ seconds} \times 16,000 \text{ samples/sec}}{160 \text{ samples/hop}} = 3,000 \text{ frames}$$

2. **Fixed-Size Encoder Input:**
   Regardless of whether the user speaks for 1.2 seconds or 28 seconds, the audio buffer is **zero-padded to exactly 30.0 seconds** (3,000 mel frames). The Transformer encoder forward pass:
   - Processes the full $3000 \times 80$ spectrogram.
   - Passes it through 2 1D-convolutional downsampling layers ($3000 \to 1500$ temporal frames).
   - Executes $N$ Transformer encoder layers (6 layers in Base, 12 in Small, 32 in Large-v3-Turbo) with full self-attention over the 1500 hidden states.
   
3. **Computational Distribution:**
   On modern consumer hardware (e.g. 12th Gen Intel Core i5-12450H), the **Encoder pass represents 60–75% of total compute time** for short utterances. The autoregressive decoder runs only for the actual number of generated tokens (typically 12–25 tokens for a short phrase), completing in 40–80ms.

```
+─────────────────────────────────────────────────────────────────────────────+
|                     WHISPER 30-SECOND WINDOW LATENCY BREAKDOWN              |
|                                                                             |
|  [ 3.5s User Utterance ] ───► [ Padded with 26.5s Silence to 30.0s ]        |
|                                      │                                      |
|                                      ▼                                      |
|  Log-Mel Spectrogram Extraction (3,000 frames x 80 channels)   ~8 - 12 ms   |
|                                      │                                      |
|                                      ▼                                      |
|  Transformer Encoder Forward Pass (Fixed 30s mel window)     ~180 - 220 ms  |
|                                      │                                      |
|                                      ▼                                      |
|  Autoregressive Cross-Attention Decoder (15 tokens @ Greedy)   ~45 - 75 ms  |
|                                      │                                      |
|                                      ▼                                      |
|  Tier 1 Deterministic Regex & Rule Normalization                ~1 - 2 ms   |
|                                      │                                      |
|                                      ▼                                      |
|  Win32 Hybrid Input Injection (SendInput / Clipboard)          ~10 - 18 ms  |
|                                      │                                      |
|  TOTAL REALISTIC END-TO-END PERCEIVED LATENCY:               ~350 - 430 ms  |
+─────────────────────────────────────────────────────────────────────────────+
```

### 6.2 Realistic Latency Budget vs. Mythical Claims
Previous naive documentation claimed end-to-end latencies of ~100ms on low-power hardware. When grounded in the fixed 30s encoder cost, the true p50 latency budget for Whisper Base on mid-range x86 hardware (Intel Core i5-12450H) is **~350–450ms**, delivering an instantaneous, frictionless user feel without violating physical hardware compute limits.

---

## 7. Two-Tier Smart Dictation & AI Post-Processing Engine

Raw acoustic transcription contains vocal hesitations, disfluencies, spoken punctuation, and verbal slips of the tongue. yap executes a **two-tier normalization pipeline**:

```mermaid
flowchart TD
    RAW["Raw Transcription Tokens\n('uh send the quarterly report to Sarah wait no John by 5pm period')"] --> T1["Tier 1: Deterministic Rule & Regex Engine\n(< 2ms, 0 MB VRAM, Synchronous CPU)"]

    subgraph T1_Pipe["Tier 1 Pipeline (< 2ms)"]
        T1 --> P1["1. Spoken Punctuation Normalizer\n('period' -> '.', 'new line' -> '\\n')"]
        P1 --> P2["2. Disfluency & Stutter Stripper\n('uh', 'um', 'I I think' -> 'I think')"]
        P2 --> P3["3. Numerical, Currency & Date Formatter\n('5pm' -> '5:00 PM', 'twenty dollars' -> '$20')"]
        P3 --> P4["4. Custom Dictionary & Snippet Expander\n('yap', '/zoom' macro expansion)"]
        P4 --> P5["5. Typographical & Grammar Linter\n(Capitalization, spacing)"]
    end

    P5 --> GATE{"Self-Correction Cue Detected?\n('wait no', 'actually', 'scratch that')\nOR Code Context Active?"}

    GATE -- "No Cues (Clean Dictation)" --> INJECT["Direct Win32 Hybrid Injection\nTotal Post-Processing: < 2ms"]

    GATE -- "Cues Detected" --> T2["Tier 2: llama.cpp SLM Engine\n(Qwen2.5-0.5B / Llama-3.2-1B Q4_K_M)"]

    subgraph T2_Pipe["Tier 2 SLM Engine (60 - 90ms)"]
        T2 --> KV["Persistent Pre-Warmed KV-Cache\n(Zero System Prompt Re-eval)"]
        KV --> SLM_DEC["Greedy Token Generation (140+ tok/s)\n(Context-aware correction)"]
        SLM_DEC --> ROLLBACK["KV-Cache Sequence Rollback\n(llama_kv_cache_seq_rm)"]
    end

    ROLLBACK --> INJECT
```

### 7.1 Tier 1: Deterministic Rule & Regex Engine (< 2ms)
- **Spoken Punctuation:** Maps `"comma"` $\to$ `,`, `"period"` $\to$ `.`, `"question mark"` $\to$ `?`, `"new line"` $\to$ `\n`, `"new paragraph"` $\to$ `\n\n`.
- **Disfluencies:** Cleans hesitation particles (`\b(um|uh|er|ah)\b`) and stuttered tokens (`\b(we\s+){2,}\b` $\to$ `"we "`).
- **Numbers & Currencies:** Formats `"twenty dollars"` $\to$ `$20`, `"four thirty pm"` $\to$ `4:30 PM`, `"November twenty first"` $\to$ `November 21st`.
- **Custom Dictionary:** Matches user-defined phonetic variants (e.g. `"kube ctl"` $\to$ `"kubectl"`).
- **Snippets:** Expands voice triggers (e.g. `"/zoom"` $\to$ `https://zoom.us/j/123456789`).

### 7.2 Tier 2: Persistent KV-Cache SLM Post-Processor (60–90ms)
When complex self-correction cues (*"actually"*, *"wait no"*, *"scratch that"*) or code context is detected:
- An ultra-fast Small Language Model (Qwen2.5-0.5B or Llama-3.2-1B `Q4_K_M`) runs via `llama.cpp`.
- **Persistent KV-Cache:** The base system prompt is pre-computed into the KV-cache at application launch. Only new utterance tokens are evaluated ($<1\text{ms}$ prompt eval).
- **Fast Sequence Rollback:** After generating the corrected output, the session state is rolled back in $O(1)$ time via `llama_kv_cache_seq_rm(ctx, 0, n_keep, -1)`.

---

## 8. Non-Focus-Stealing Windows Integration

Standard Win32 window display commands (`ShowWindow(hwnd, SW_SHOW)`) force Windows to transfer input focus (`SetFocus`) to the newly displayed window. This breaks voice dictation because the target application (VS Code, Word, Slack) loses focus, causing subsequent typing injection to fail.

### 8.1 The Solution: `SW_SHOWNA` + `WS_EX_NOACTIVATE`
yap registers the HUD window handle (`HWND`) with specific non-activating extended styles:

```rust
// Applied during Tauri v2 window creation
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowLongW, SetWindowLongW, GWL_EXSTYLE,
    WS_EX_NOACTIVATE, WS_EX_TOPMOST, WS_EX_TOOLWINDOW
};

unsafe {
    let hwnd = window.hwnd().unwrap().0 as isize;
    let mut ex_style = GetWindowLongW(hwnd as _, GWL_EXSTYLE);
    ex_style |= (WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW) as i32;
    SetWindowLongW(hwnd as _, GWL_EXSTYLE, ex_style);
}
```

When displaying the HUD upon hotkey trigger:
```rust
use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNA};

unsafe {
    // Shows window in current position without activating or stealing keyboard focus!
    ShowWindow(hwnd as _, SW_SHOWNA);
}
```

---

## 9. Floating HUD State Machine & Geometry

```mermaid
stateDiagram-v2
    [*] --> Idle

    state Idle {
        [*] --> Hidden : Default Setting
        [*] --> AmbientDot : Micro-indicator Setting
    }

    Idle --> Listening : Hotkey Down (Push-to-Talk) / Toggle Trigger
    
    state Listening {
        [*] --> ExpandingPill
        ExpandingPill --> ActiveRecording : Animation Complete (120ms)
        ActiveRecording --> ActiveRecording : 60Hz Waveform Streaming
    }

    Listening --> Processing : Hotkey Up / VAD Silence Detected
    Listening --> Cancelled : Escape Tapped / Utterance < 250ms

    state Processing {
        [*] --> MorphToCompact
        MorphToCompact --> RunningInference : Shimmer & Pulse
        RunningInference --> InferenceComplete : Text Stream Received
    }

    Processing --> Pasting : Inference Success (Valid Text)
    Processing --> Error : Inference Failure / Empty Speech

    state Pasting {
        [*] --> GreenFlash
        GreenFlash --> InjectInput : SendInput / Safe Clipboard Paste
        InjectInput --> FadeOut : Timeout (150ms)
    }

    state Error {
        [*] --> RedShakeAnimation
        RedShakeAnimation --> ShowTooltip : Display Reason
        ShowTooltip --> FadeOut : Timeout (1200ms)
    }

    state Cancelled {
        [*] --> CollapseAnimation : Shrink to 0px
        CollapseAnimation --> Idle : Timeout (150ms)
    }

    Pasting --> Idle
    Error --> Idle
    Cancelled --> Idle
```

### 9.1 HUD Geometry Specifications
- **Positioning:** Docked 32px above the bottom-center of the primary monitor (or dynamically tracking active caret coordinates via UI Automation when enabled).
- **Idle Dimensions:** 0px height (Hidden) or 12px circular ambient dot.
- **Listening Dimensions:** 260px width $\times$ 44px height, rounded pill (radius 22px).
- **Processing Dimensions:** 180px width $\times$ 44px height (pulsing shimmer).
- **Pasting Dimensions:** 220px width $\times$ 44px height (success checkmark + emerald glow).

---

## 10. Tauri v2 IPC Command & Channel Specification

yap utilizes Tauri v2 typed binary `Channel<T>` to stream real-time data to the UI with zero JSON serialization overhead:

### 10.1 `stream_waveform_channel`
Streams 60Hz normalized audio energy and frequency bands to the reactive canvas visualizer:
```rust
#[tauri::command]
pub async fn stream_waveform_channel(
    channel: tauri::ipc::Channel<VisualizerFrame>,
    state: tauri::State<'_, Arc<AppState>>
) -> Result<(), String>;
```

```typescript
export interface VisualizerFrame {
  /** Root Mean Square energy normalized between 0.0 and 1.0 */
  rms: number;
  /** Instantaneous decibel level, clamped [-60.0, 0.0] */
  decibels: number;
  /** 8-band frequency energy bins for multi-bar visualizer */
  frequencyBands: number[]; // length: 8, values: [0.0 - 1.0]
  /** Timestamp in milliseconds from recording start */
  timestampMs: number;
}
```

### 10.2 `stream_transcription_channel`
Streams intermediate partial transcription tokens in real-time as generated:
```rust
#[tauri::command]
pub async fn stream_transcription_channel(
    channel: tauri::ipc::Channel<TranscriptionToken>,
    state: tauri::State<'_, Arc<AppState>>
) -> Result<(), String>;
```

```typescript
export interface TranscriptionToken {
  text: string;
  confidence: number;
  isFinal: boolean;
}
```

### 10.3 Core Dictation Control Commands
```rust
#[tauri::command]
pub fn start_recording(state: tauri::State<'_, Arc<AppState>>) -> Result<(), String>;

#[tauri::command]
pub async fn stop_recording(
    state: tauri::State<'_, Arc<AppState>>
) -> Result<TranscriptionResult, String>;

#[tauri::command]
pub fn cancel_recording(state: tauri::State<'_, Arc<AppState>>) -> Result<(), String>;

#[tauri::command]
pub fn get_settings(state: tauri::State<'_, Arc<AppState>>) -> Result<AppSettings, String>;

#[tauri::command]
pub fn update_settings(
    new_settings: AppSettings,
    state: tauri::State<'_, Arc<AppState>>
) -> Result<(), String>;
```

---

## 11. Local-First Wispr-Parity Architecture (Updated Subsystem Topology)

All subsystems in the workspace execute **100% locally on-device** with consolidated crate boundaries (`Cargo.toml` workspace includes `crates/yap-core`, which re-exports `yap-audio`, `yap-hotkey`, `yap-context`, and `yap-injector` alongside `yap-core::stt`, `yap-core::normalizer`, and `yap-core::pipeline`):

1. **Always-Warm MMCSS Audio Pre-Roll (`yap-audio` + `DictationCoordinator`)**:
   - The `yap-audio-preroll` worker elevates priority via `ProAudioThreadGuard::enable()` (`avrt.dll` `AvSetMmThreadCharacteristicsW("Pro Audio")` + `THREAD_PRIORITY_HIGHEST`) and supports dynamic device selection via `enumerate_input_devices()` and `AudioCaptureEngine::new_with_device`.
   - `ZeroAllocPreRollBuffer` retains `350 ms` (`5,600` samples at `16 kHz`) ahead of hotkey triggers so early syllables are never clipped.
   - Dual-feature `VoiceActivityDetector` (`crates/yap-audio/src/vad.rs`) combines adaptive noise-floor RMS gating, Goertzel speech-band spectral ratio (`300–3400 Hz`), ZCR click rejection, and `trim_silence` before Whisper inference.
2. **Configurable Low-Latency Hotkey State Machine (`yap-hotkey`)**:
   - `HotkeyMode::HybridHoldOrDoubleTap` supports Push-to-Talk (`>= 250ms` hold), double-tap Hands-Free lock (`SessionAction::LockHandsFree`), and rapid triple-tap cancellation (`CancelRecording`), alongside `HotkeyMode::ChordWithVariants` (e.g., `Ctrl + Win` with Start Menu suppression inside `low_level_keyboard_proc`), `SessionAction::StartCommandMode` (`Ctrl + Shift + Space`), stale-key sweeping (`sweep_stale_keys`), `EventQueue::dropped_events_count()`, and live `GlobalHookManager::update_mode()`.
3. **Concurrent UIA Caret Inspection & Verified Injection (`yap-context`, `yap-injector`)**:
   - `ActiveWindowDetector::extract_caret_context_async()` inspects `preceding_text`, `after_text`, `selected_text`, `has_selection`, `is_password`, `is_editable` (`UIA_IsEnabledPropertyId` + `UIA_ValuePatternId::CurrentIsReadOnly`), and `focused_element_hash` while recording is underway.
   - Expanded `SENSITIVE_PROCESS_DENYLIST` covers password managers (`1password.exe`, `bitwarden.exe`, `keepass.exe`, `credentialuibroker.exe`, `dashlane.exe`, `lastpass.exe`, `roboform.exe`, `keeper.exe`, `enpass.exe`, `nordpass.exe`, `protonpass.exe`, `authy.exe`).
   - `TextInjector::inject_with_report()` performs boundary adaptation (`match_casing_and_spacing`), chunked terminal pasting (`split_terminal_chunks`), overwrite detection (`ClipboardGuard::was_overwritten()`), bounded `verify_insertion_via_uia()` returning `VerificationStatus`, and trailing `VK_RETURN` execution (`send_enter_key`) for spoken `"press enter"`.
4. **Tier 1/2 Post-Processing, Command Mode & Edit Auto-Learning (`yap-postprocess`)**:
   - `dictionary.rs` compiles `RegexSet` longest-first Unicode-boundary automata with contraction guards (`'t`/`’t`), template tokens (`{date}`, `{time}`, `{clipboard}`, `{app}`, `{selected}`), and punctuation-stripped snippet matching.
   - `LocalCommandEngine` runs deterministic offline transforms (`Polish`, `Shorten`, `Bulletize`, `Formalize`, `CodeComment`, `FixGrammar`) with optional strictly-loopback (`127.0.0.1` / `localhost`) SLM calls validated via `resolve_loopback_addr`.
   - `edit_learner.rs` inspects bounded post-paste focused text snapshots (`ActiveWindowDetector::read_focused_text_snapshot`) via Levenshtein word alignment (`extract_auto_learn_candidates`) and persists up to 4 high-signal terms per edit as `"USER_EDITS"` dictionary items.
5. **SQLite WAL Persistence (`src-tauri/src/storage_manager.rs`)**:
   - Stores `history`, `dictionary`, `settings`, `notes`, and `metadata` in `%LOCALAPPDATA%\Yap\yap.sqlite` (`PRAGMA journal_mode = WAL`, `PRAGMA auto_vacuum = INCREMENTAL`), automatically migrating legacy `.json` files to `.json.migrated` on first boot.
