# System Architecture: Wispr Flow Clone (Windows)
## High-Performance, Ambient Voice Dictation Engine

---

## 1. System Topology & Architectural Overview

The Wispr Flow Clone is engineered as an ambient, ultra-low latency desktop voice dictation engine specifically optimized for Windows 10 & 11. It consists of two decoupled subsystems:
1. **The Native Rust Host Core:** Manages native OS hooks, hardware audio capture via WASAPI, lock-free ring buffers, real-time Voice Activity Detection (VAD), local Whisper inference via DirectML/Vulkan, and synthetic keystroke injection.
2. **The Modern Web UI (HUD):** A lightweight, borderless, transparent glassmorphic floating pill rendered via Microsoft Edge WebView2 Evergreen runtime, styled with Tailwind CSS v4 and animated at 120 FPS.

```mermaid
flowchart TD
    subgraph Windows_OS["Windows 10 / 11 Operating System"]
        KB_HOOK["Low-Level Keyboard Hook (WH_KEYBOARD_LL)"]
        WASAPI["WASAPI Audio Subsystem (16kHz Mono)"]
        DWM["Desktop Window Manager (DirectComposition / Acrylic)"]
        INPUT["Target Foreground Window (SendInput Keystrokes)"]
    end

    subgraph Rust_Core["Native Host Core (Rust / Tauri v2)"]
        THREAD_HOOK["1. Hook Message Pump Thread"]
        THREAD_AUDIO["2. WASAPI Audio Capture Thread"]
        RING_BUF[("Lock-Free SPSC Ring Buffer (rtrb)")]
        THREAD_VAD["3. Silero VAD Worker Thread"]
        THREAD_INFER["4. Whisper / DirectML Inference Engine"]
        THREAD_INJECT["5. Keystroke Injector Thread"]
    end

    subgraph Web_HUD["Glassmorphic Floating HUD (WebView2)"]
        UI_STORE["Reactive HUD State Machine (Idle/Rec/Transcribing/Done)"]
        CANVAS["120 FPS Canvas/WebGL Audio Waveform Visualizer"]
    end

    KB_HOOK -->|Keydown / Keyup Events| THREAD_HOOK
    THREAD_HOOK -->|Atomic State Flip| THREAD_AUDIO
    THREAD_HOOK -->|ShowWindow SW_SHOWNA| DWM
    WASAPI -->|PCM Audio Frames| THREAD_AUDIO
    THREAD_AUDIO -->|Zero-Copy Push| RING_BUF
    RING_BUF -->|Pop 480 Samples (30ms)| THREAD_VAD
    THREAD_VAD -->|Speech Segment Buffer| THREAD_INFER
    THREAD_INFER -->|Finalized UTF-8 Text| THREAD_INJECT
    THREAD_INJECT -->|SendInput Synthesized Events| INPUT

    THREAD_AUDIO -.->|60Hz RMS Amplitudes via IPC Channel| CANVAS
    THREAD_VAD -.->|State Transitions| UI_STORE
    THREAD_INFER -.->|Streaming Partial Tokens| UI_STORE
    DWM --- Web_HUD
```

---

## 2. Thread-Decoupled Concurrency Model

Real-time audio and speech recognition cannot tolerate jitter, thread preemption, or lock contention. Wispr Flow Clone employs a **strict six-thread decoupled concurrency architecture**:

```
+────────────────────────────────────────────────────────────────────────────────────────────+
| Thread 1: Tauri / Win32 GUI Main Thread                                                   |
| - Manages Win32 HWND event pump, tray icon lifecycle, and WebView2 controller.            |
+────────────────────────────────────────────────────────────────────────────────────────────+
| Thread 2: Dedicated Windows Hook Thread (`WH_KEYBOARD_LL`)                                 |
| - Runs a dedicated GetMessageW/DispatchMessageW pump to capture raw keyboard transitions.  |
| - Signals Thread 3 & Thread 1 via atomic CAS in < 50 microseconds.                         |
+────────────────────────────────────────────────────────────────────────────────────────────+
| Thread 3: WASAPI Real-Time Audio Capture Thread                                           |
| - Pre-initialized CPAL stream running at OS high-priority (AVRT MMCSS `Pro Audio`).       |
| - Writes raw 16kHz f32 samples directly into lock-free SPSC circular ring buffer.          |
+────────────────────────────────────────────────────────────────────────────────────────────+
| Thread 4: Silero VAD Analysis Worker Thread                                               |
| - Pulls 30ms (480 samples) chunks from ring buffer.                                       |
| - Runs ONNX Runtime session (Silero VAD v5). Applies state hysteresis filter.             |
+────────────────────────────────────────────────────────────────────────────────────────────+
| Thread 5: Whisper STT Inference Worker Thread                                             |
| - Runs quantized Whisper model (INT8/FP16) on GPU/NPU via DirectML or Vulkan.             |
| - Computes mel-spectrogram and generates beam-search transcription tokens.                 |
+────────────────────────────────────────────────────────────────────────────────────────────+
| Thread 6: Synthetic Keystroke Injector Thread                                             |
| - Injects characters into previous active HWND using Win32 `SendInput` (Unicode mode).    |
| - Completely non-blocking; handles typing cadence and clipboard paste fallback.           |
+────────────────────────────────────────────────────────────────────────────────────────────+
```

---

## 3. Memory Pipelines & Ring Buffering

### 3.1 SPSC Lock-Free Ring Buffer (`rtrb`)
To guarantee that the WASAPI audio thread is never blocked by memory allocations, mutex contention, or OS scheduler latency, audio data flows through a **Single-Producer Single-Consumer (SPSC) Lock-Free Circular Buffer**:

$$\text{Capacity} = 16000 \text{ samples/sec} \times 10 \text{ seconds} = 160,000 \text{ floats} \approx 640 \text{ KB}$$

- **Producer:** Audio capture callback invokes `producer.push_slice(samples)`. If the ring buffer is saturated, oldest unread non-speech samples are gracefully dropped.
- **Consumer:** The VAD thread polls `consumer.pop_slice(&mut chunk_buffer)` in 480-sample increments (30ms windows).

### 3.2 Zero-Copy Speech Accumulator
When VAD detects active speech, samples are written into a contiguous pre-allocated `Vec<f32>` buffer. Zero-copy slices (`&[f32]`) are directly passed to the Whisper audio preprocessor without intermediate heap reallocations.

---

## 4. Mathematical Formulations

### 4.1 Root Mean Square (RMS) & Decibel Envelope
To drive the reactive audio visualizer at 60 FPS, the audio thread computes the instantaneous RMS energy and logarithmic decibel level:

$$\text{RMS} = \sqrt{\frac{1}{N} \sum_{i=0}^{N-1} x[i]^2}$$

$$\text{dB} = 20 \log_{10}\left(\max\left(\text{RMS}, 10^{-5}\right)\right)$$

Normalized amplitude for the HUD visualizer:

$$A_{\text{norm}} = \text{clamp}\left(\frac{\text{dB} + 60.0}{60.0}, 0.0, 1.0\right)$$

### 4.2 Voice Activity Detection (VAD) Hysteresis
To prevent rapid flickering between speech and non-speech states during brief pauses or breathing, a dual-threshold state machine with hangover frames is implemented:

$$\text{State}_{t} = \begin{cases} 
\text{SPEECH} & \text{if } P_{\text{VAD}}(t) \ge \theta_{\text{start}} \\
\text{SPEECH} & \text{if } \text{State}_{t-1} = \text{SPEECH} \text{ and } P_{\text{VAD}}(t) \ge \theta_{\text{end}} \\
\text{HANGOVER} & \text{if } \text{State}_{t-1} = \text{SPEECH} \text{ and } P_{\text{VAD}}(t) < \theta_{\text{end}} \text{ and } H(t) < H_{\text{max}} \\
\text{SILENCE} & \text{otherwise}
\end{cases}$$

- Start threshold: $\theta_{\text{start}} = 0.65$
- End threshold: $\theta_{\text{end}} = 0.35$
- Hangover frames: $H_{\text{max}} = 16 \text{ frames} \approx 480\text{ ms}$ of silence before ending speech segment.

### 4.3 Mel-Filterbank Transformation (Whisper STT Preprocessor)
Whisper converts 16kHz audio into an 80-channel log-mel spectrogram using a 25ms window (400 samples) and 10ms hop (160 samples):

$$S(f, t) = \left| \sum_{n=0}^{N-1} x[t \cdot H + n] \cdot w[n] \cdot e^{-j 2\pi f n / N} \right|^2$$

$$\text{Mel}(m, t) = \ln\left( \max\left( \sum_{k=0}^{K-1} H_m(k) \cdot S(k, t), 10^{-5} \right) \right)$$

---

## 5. End-to-End Data Flow Pipeline

```mermaid
sequenceDiagram
    autonumber
    actor User
    participant Hook as Win32 Hook Thread
    participant Audio as WASAPI Capture Thread
    participant VAD as Silero VAD Thread
    participant Whisper as Whisper DirectML Engine
    participant HUD as WebView2 Glassmorphic HUD
    participant Target as Active Foreground App

    User->>Hook: Press Hotkey (e.g. Fn / Alt+Space)
    par Instant Wake
        Hook->>Audio: Signal Recording Active (Atomic CAS)
        Hook->>HUD: ShowWindow(SW_SHOWNA)
    end
    HUD-->>User: HUD Pill Expands to 'Listening' (3-7 ms)
    
    loop Real-Time Audio Capture
        Audio->>HUD: Stream RMS Amplitudes (60Hz Channel)
        HUD-->>User: Dynamic Audio Waveform Pulsates
        Audio->>VAD: Push 30ms Audio Chunks (SPSC Buffer)
        VAD->>VAD: Silero VAD Probability Calculation
    end

    User->>Hook: Release Hotkey (Push-to-Talk) OR VAD Silence
    Hook->>Audio: Signal Recording Stop
    Audio->>Whisper: Pass Full Speech Buffer
    HUD-->>User: State Morphs to 'Transcribing' (Shimmer)
    
    Whisper->>Whisper: DirectML GPU Neural Inference
    Whisper-->>Target: Win32 SendInput (Keystroke Injection)
    Whisper->>HUD: Emit Done Event
    HUD-->>User: State Morphs to 'Done' (Checkmark, Slide-hide)
```

---

## 6. Windows-Specific Non-Focus Stealing UI Execution

A critical flaw in naive desktop voice implementations is window focus hijacking:
1. When a voice HUD window appears, standard Win32 `ShowWindow(hwnd, SW_SHOW)` causes Windows to transfer input keyboard focus (`SetFocus`) to the HUD window.
2. When the user finishes speaking, the target window (e.g., Visual Studio Code or Google Docs) has lost keyboard focus, causing synthetic keystrokes to fail or vanish into void!

### The Solution: `SW_SHOWNA` + `WS_EX_NOACTIVATE`
Wispr Flow Clone enforces strict non-activating window styles at window creation:
```rust
// Applied in Tauri v2 window initialization
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowLongW, SetWindowLongW, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOPMOST, WS_EX_TOOLWINDOW
};

unsafe {
    let hwnd = window.hwnd().unwrap().0 as isize;
    let mut ex_style = GetWindowLongW(hwnd as _, GWL_EXSTYLE);
    ex_style |= (WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW) as i32;
    SetWindowLongW(hwnd as _, GWL_EXSTYLE, ex_style);
}
```
When showing the HUD window upon hotkey press:
```rust
use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNA};
unsafe {
    ShowWindow(hwnd as _, SW_SHOWNA); // Shows window without activating or stealing focus!
}
```
This guarantees that the active editor or document never loses focus, allowing synthetic typing to inject seamlessly.
