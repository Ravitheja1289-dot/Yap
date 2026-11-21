# Engineering Standards & Architectural Rules
## Wispr Flow Clone: Imported Patterns from Industry-Leading Repositories

This document codifies the engineering rules, conventions, and architectural constraints imported from battle-tested open-source repositories and industry systems: **whisper.cpp**, **Tauri v2**, **Raycast**, **cpal / rust-audio**, and **Microsoft Win32 / WebView2 SDK**.

---

## 1. Real-Time Audio Capture Rules (Imported from `rust-audio/cpal`)

### Rule 1.1: Absolute Zero Allocation in the Audio Callback
The WASAPI audio capture callback executes inside the OS high-priority Multimedia Class Scheduler Service (MMCSS `Pro Audio`) thread.
- **PROHIBITED:** Any heap allocation (`Box::new`, `Vec::push`, `String::from`), mutex acquisition (`std::sync::Mutex::lock`), dynamic dispatch, or file/network I/O inside the audio callback.
- **MANDATORY:** All audio transfer from the hardware callback to worker threads must use a lock-free Single-Producer Single-Consumer (SPSC) ring buffer (`rtrb::Producer::push_slice`). If the ring buffer is full, drop samples and increment an atomic drop counter; **NEVER BLOCK**.

### Rule 1.2: Standard Sample Rate Normalization
- All audio ingested from WASAPI hardware devices (which may report 44.1kHz, 48kHz, 96kHz, or 192kHz) must be resampled immediately using linear interpolation or band-limited sinc interpolation to **16,000 Hz, 32-bit single-channel IEEE float PCM** before entering the VAD or Whisper processing pipeline.

---

## 2. Voice Activity Detection & Whisper Inference Rules (Imported from `whisper.cpp` & `Silero VAD`)

### Rule 2.1: Fixed Chunk Windowing for Silero VAD v5
- The Silero VAD v5 ONNX model expects input tensor chunks of exactly **480 samples** (corresponding to 30ms @ 16kHz) or **960 samples** (60ms).
- Feed audio in strict 480-sample segments with normalized values $x \in [-1.0, 1.0]$.
- Hidden states (`h` and `c` tensors) must be preserved across consecutive chunks within an active recording session and cleared only when transitioning back to `IDLE`.

### Rule 2.2: Quantization & Hardware Acceleration Fallback Chain
- For local transcription, default to **Quantized INT8 / FP16** models to minimize memory footprint and execution latency.
- Hardware execution provider priority chain:
  1. **DirectML (ONNX Runtime):** Universal hardware acceleration on Windows 10/11 across Intel Arc/Iris, AMD Radeon, NVIDIA GeForce, and Qualcomm Snapdragon NPUs.
  2. **Vulkan / OpenVINO:** High-performance fallback for integrated GPUs.
  3. **CPU AVX2 / AVX-512 (whisper.cpp):** Multithreaded CPU SIMD fallback when no compatible GPU or NPU is available.

---

## 3. Windows Native Windowing & Hotkey Rules (Imported from `Raycast` & `Win32 SDK`)

### Rule 3.1: Non-Activating Window Presentation (`WS_EX_NOACTIVATE`)
- The voice dictation HUD must **NEVER** steal input focus from the active foreground application.
- The window must be registered with `WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW`.
- To un-hide the window upon hotkey press, invoke `ShowWindow(hwnd, SW_SHOWNA)`. **NEVER** invoke `ShowWindow(hwnd, SW_SHOW)` or `SetForegroundWindow(hwnd)`.

### Rule 3.2: Dedicated Thread for Low-Level Keyboard Hooks (`WH_KEYBOARD_LL`)
- Win32 low-level hooks set via `SetWindowsHookExW(WH_KEYBOARD_LL, ...)` require a dedicated Windows message pump (`GetMessageW`).
- The hook callback must return within the OS timeout threshold (< 100ms, typically 20–50ms on modern Windows) or Windows will silently unhook the process.
- **Rule:** The hook callback must only perform atomic bitwise checks and immediately return `CallNextHookEx`. All hotkey signaling is dispatched asynchronously via lock-free channels.

### Rule 3.3: Native Keystroke Injection (`SendInput`)
- Text injection must use Win32 `SendInput` with `KEYEVENTF_UNICODE` (`KEYBDINPUT.dwFlags = KEYEVENTF_UNICODE`).
- This bypasses active keyboard layouts (QWERTY, Dvorak, AZERTY) and directly emits UTF-16 character codes into the target HWND.
- For large blocks of text (> 250 characters), write text directly to the Windows Clipboard (`OpenClipboard` / `SetClipboardData(CF_UNICODETEXT)`) and synthesize a single `Ctrl + V` key combination to prevent slow typing lag.

---

## 4. Tauri v2 & WebView2 Optimization Rules

### Rule 4.1: Working Set Trimming on Idle
- When the HUD window transitions to the hidden state, explicitly command the WebView2 controller to lower its memory target level:
  `controller.put_MemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW)`.
- Trigger Windows working set trimming via Win32 `SetProcessWorkingSetSize(GetCurrentProcess(), (SIZE_T)-1, (SIZE_T)-1)`.

### Rule 4.2: High-Frequency IPC Streaming via Channels
- **PROHIBITED:** Emitting raw audio waveform data using global event dispatchers (`app.emit(...)`) which incur JSON serialization overhead and multiple event listener traversals.
- **MANDATORY:** Use Tauri 2.0 `tauri::ipc::Channel<T>` for 60Hz/120Hz waveform streaming.

### Rule 4.3: Grayscale Font Antialiasing for Translucent Backdrops
- On transparent windows, Chromium subpixel antialiasing produces edge artifacts due to pre-multiplied DWM alpha blending.
- All HUD text elements must explicitly enforce:
  ```css
  -webkit-font-smoothing: antialiased;
  -moz-osx-font-smoothing: grayscale;
  text-rendering: optimizeLegibility;
  ```

---

## 5. Coding Conventions & Naming Rules

- **Rust Backend:**
  - Follow idiomatic Rust 2021 edition conventions (`clippy` warnings treated as errors).
  - Explicit error types using `thiserror` for library modules and `anyhow` for top-level entrypoints.
  - Concurrency: Atomic variables use strict memory ordering (`Acquire` / `Release` / `Relaxed` where appropriate; no casual `SeqCst` unless required).
- **Web Frontend:**
  - Strict TypeScript (`"strict": true` in `tsconfig.json`).
  - Functional components with reactive stores (SolidJS Signals or Svelte 5 Runes).
  - Utility-first styling via Tailwind CSS v4. No custom unscoped `.css` files.
