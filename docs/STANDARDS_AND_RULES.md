# Yap Engineering Standards, Patterns & Rules
## Architectural Constraints, Systems Programming Rules & Top-Repository Benchmarks

---

## 1. Industry Benchmarks & Repository Precedents

The architectural foundations and engineering conventions of **Yap** are directly adopted from industry-leading, battle-tested open-source repositories and operating system integration standards:

| Technology Domain | Benchmark Repositories | Adopted Architecture & Patterns |
| :--- | :--- | :--- |
| **Real-Time Audio Ingestion** | **OBS Studio**, **Linux JACK/ALSA**, **Rust `rtrb`** | Zero-allocation audio callbacks, SPSC lock-free ring buffering, 64-byte cache-line alignment, OS MMCSS Pro Audio scheduling. |
| **Low-Level OS Hooks** | **Microsoft PowerToys**, **Chromium Win32 Shell** | Dedicated-thread `WH_KEYBOARD_LL` message pump, sub-100µs callback execution to prevent hook timeouts, atomic event offloading. |
| **Windowing & Focus Integrity** | **Windows Terminal**, **Electron / CEF Overlay** | Extended styles `WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW`, non-activating display via `SW_SHOWNA`. |
| **Text Keystroke Injection** | **AutoHotkey**, **Chromium Input Dispatcher** | Direct Win32 Unicode `SendInput` (`KEYEVENTF_UNICODE`), modifier state clearing (`GetAsyncKeyState`), clipboard isolation guard. |
| **Deterministic Parsing** | **ripgrep**, **BurntSushi `regex`** | Pre-compiled regex automata (`OnceLock`), sub-2ms deterministic string normalizer, single-pass allocations. |
| **Frontend State & Visuals** | **Tauri v2 Core**, **Tailwind CSS v4** | Pure deterministic state machine, zero `any` TypeScript types, decoupled 60-120 FPS Canvas2D waveform rendering. |

---

## 2. Low-Latency Audio Systems Standards

### 2.1 The Zero-Allocation Rule in Audio Callbacks
Audio hardware interrupts and WASAPI buffers operate on hard real-time deadlines. Missing an audio buffer deadline by even 2 milliseconds results in audible clicks, audio buffer underflow, and corrupted acoustic features for speech recognition models.

In compliance with real-time audio standards (derived from OBS Studio and JACK):
- **STRICTLY FORBIDDEN in the audio callback:**
  - Dynamic heap allocations (`malloc`, `free`, `Box::new`, `Vec::push`, `String::from`).
  - Mutex locking (`std::sync::Mutex`, `parking_lot::Mutex`, Win32 `CRITICAL_SECTION`).
  - File or network I/O (`println!`, `tracing::info!`, logging, file writing).
  - System calls that may block or sleep (`thread::sleep`, condition variables).
- **MANDATORY in the audio callback:**
  - Write exclusively into pre-allocated memory buffers.
  - Transfer audio frames using lock-free Single-Producer Single-Consumer (SPSC) primitives.
  - Return control to the OS audio scheduler in under $200\,\mu\text{s}$.

### 2.2 SPSC Lock-Free Ring Buffering (`rtrb`)
To communicate between the real-time WASAPI callback thread and the speech recognition worker thread, Yap utilizes a Single-Producer Single-Consumer (SPSC) lock-free ring buffer:

```rust
use rtrb::{RingBuffer, Producer, Consumer};

// Pre-allocate 10 seconds of 16kHz 32-bit float audio (160,000 samples = ~640 KB)
let (producer, consumer) = RingBuffer::<f32>::new(160_000);
```

#### Cache-Line Padding & False Sharing Elimination
In multi-core CPU architectures (x86-64 and ARM64), adjacent data within the same 64-byte cache line can cause **false sharing**: when Core A writes to the buffer's write index, Core B's L1 cache line containing the read index is invalidated, incurring a 20–80 cycle penalty.

- All ring buffer structures MUST enforce 64-byte alignment:
  ```rust
  #[repr(align(64))]
  pub struct AlignedIndex {
      pub value: std::sync::atomic::AtomicUsize,
  }
  ```
- Memory accesses MUST use explicit acquire-release semantics:
  - Producer writes data $\to$ updates `write_ptr` with `Ordering::Release`.
  - Consumer reads `write_ptr` with `Ordering::Acquire` $\to$ reads data $\to$ updates `read_ptr` with `Ordering::Release`.

### 2.3 OS MMCSS Pro Audio Registration
On Windows, standard threads can be preempted by background OS services. The audio capture thread MUST register with the Windows Multimedia Class Scheduler Service (MMCSS):

```rust
use windows::core::w;
use windows::Win32::System::Threading::{AvSetMmThreadCharacteristicsW, AvRevertMmThreadCharacteristics};

let mut task_index = 0u32;
let handle = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task_index) };
if handle.is_ok() {
    tracing::info!("Audio thread successfully promoted to MMCSS Pro Audio priority.");
}
```

---

## 3. Win32 Desktop Windowing & Hook Standards

### 3.1 Non-Activating Window Standard (`WS_EX_NOACTIVATE`)
Voice dictation operates across arbitrary third-party desktop applications (e.g. VS Code, Chrome, Slack, Word). If the dictation UI ever steals keyboard focus, the user's active cursor is lost, breaking text entry and disrupting the user workflow.

#### Mandatory Window Extended Styles
All floating overlays, HUD widgets, and visual indicator windows MUST configure the following Win32 extended styles upon window creation:

```rust
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, ShowWindow,
    GWL_EXSTYLE, SW_SHOWNA, SW_HIDE,
    WS_EX_NOACTIVATE, WS_EX_TOPMOST, WS_EX_TOOLWINDOW,
};

/// Enforces non-activating, topmost, toolwindow styles on the target HWND.
pub fn apply_noactivate_styles(hwnd: HWND) {
    unsafe {
        let current_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let ex_style = (WS_EX_NOACTIVATE.0 | WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0) as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, current_style | ex_style);
    }
}
```

#### Window Display API
- **FORBIDDEN:** Calling `ShowWindow(hwnd, SW_SHOW)` or `SetForegroundWindow(hwnd)` on the HUD.
- **MANDATORY:** Always display the HUD using `ShowWindow(hwnd, SW_SHOWNA)` (Show Window No Activate).

### 3.2 Low-Level Keyboard Hook (`WH_KEYBOARD_LL`) Standards
Windows monitors low-level keyboard hooks (`SetWindowsHookExW(WH_KEYBOARD_LL, ...)`). If a hook callback fails to return within the timeout specified by `HKEY_CURRENT_USER\Control Panel\Desktop\LowLevelHooksTimeout` (typically 200–1000ms), **Windows silently and permanently unhooks the application without warning**.

#### Mandatory Hook Rules
1. **Dedicated Hook Thread:** The hook MUST run on its own dedicated Win32 thread hosting an active `GetMessageW` / `TranslateMessage` / `DispatchMessageW` loop. It must never run on the GUI main thread or a thread pool worker.
2. **Sub-100µs Execution:** The hook callback procedure (`LowLevelKeyboardProc`) must complete in $< 100\,\mu\text{s}$.
3. **Atomic Offloading:** The callback must not perform audio processing, file I/O, or network requests. It must simply record timestamped virtual-key events and push them into an atomic CAS queue or bounded crossbeam channel:
   ```rust
   // Inside hook procedure: execute fast, offload work
   let event = RawKeyEvent { vk_code, scan_code, is_key_up, timestamp: Instant::now() };
   let _ = EVENT_SENDER.try_send(event);
   return CallNextHookEx(None, n_code, w_param, l_param);
   ```

### 3.3 250ms Single-Threshold Push-to-Talk State Machine
To deliver a natural user experience, Yap supports dual-action operation on a single key (Caps Lock):
- **Tap (< 250ms):** Toggles standard Caps Lock behavior (synthesizing a real Caps Lock keypress to preserve native keyboard capability).
- **Hold (≥ 250ms):** Activates speech dictation mode, swallowing key events so that unwanted uppercase typing does not occur.

```mermaid
stateDiagram-v2
    [*] --> Released : Idle

    Released --> KeyDown : Physical Key Press
    KeyDown --> HeldDictation : Hold >= 250ms (Start Audio Capture)
    KeyDown --> QuickTap : Key Released < 250ms

    QuickTap --> Released : Synthesize Native Caps Lock Toggle
    HeldDictation --> FinalizeDictation : Key Released (Stop Audio Capture)
    FinalizeDictation --> Released : Inject Normalized Text
```

---

## 4. Input Injection Standards: Direct Unicode vs. Clipboard

### 4.1 Primary Injection: Win32 Direct Unicode `SendInput`
Yap enforces direct Unicode synthetic input dispatch as the primary injection method for all transcribed speech:

$$\text{Time per character} \approx 0.01\,\text{ms} \quad \implies \quad \text{Total injection time for 100 characters} < 2\,\text{ms}$$

#### Implementation Contract
- Each UTF-16 code unit requires two `INPUT` events: `KEYEVENTF_UNICODE` (down) and `KEYEVENTF_UNICODE | KEYEVENTF_KEYUP` (up).
- The `wScan` field contains the UTF-16 code unit, while `wVk` is set to 0.
- All events tag `dwExtraInfo` with `YAP_EXTRA_INFO = 0x59415031` (`"YAP1"`), allowing low-level hooks to identify and ignore self-generated input events:
  ```rust
  pub const YAP_EXTRA_INFO: usize = 0x59415031; // "YAP1"
  ```

### 4.2 Fallback Injection: Safe Isolated Clipboard Swap
For exceptionally large text blocks ($\ge 200$ characters) in applications that process synthetic keystrokes slowly, Yap provides a safe clipboard paste fallback:
1. **Preserve Original Clipboard:** Queries `GetClipboardData(CF_UNICODETEXT)` and caches existing user clipboard contents in memory.
2. **Prevent History Pollution:** Sets the Windows 10/11 clipboard exclusion format:
   ```rust
   let exclude_format = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
   SetClipboardData(exclude_format, HANDLE(0));
   ```
3. **Execute Paste:** Synthesizes `Ctrl + V` via `SendInput`.
4. **Restore Original Content:** After a safety cooldown (35–50ms), restores the cached clipboard content so the user's clipboard remains intact.

### 4.3 Modifier Release Verification (`GetAsyncKeyState`)
Before synthesizing keystrokes or paste combinations, the injection engine MUST verify that physical modifier keys (Ctrl, Shift, Alt, Windows) have been physically released by the user. If the user's finger is still pressing physical `Alt` when `Ctrl+V` is synthesized, the target application receives `Ctrl+Alt+V`, triggering unexpected IDE commands or system shortcuts.

```rust
/// Waits up to 100ms for physical modifiers to release before injection.
pub fn ensure_modifiers_released() {
    let modifiers = [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN];
    for &mod_key in &modifiers {
        for _ in 0..20 {
            if unsafe { (GetAsyncKeyState(mod_key.0 as i32) as u16 & 0x8000) == 0 } {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}
```

---

## 5. TypeScript & Frontend Architecture Standards

The frontend layer is built with React 19, Tailwind CSS v4, and Microsoft Edge WebView2, adhering to strict enterprise standards:

### 5.1 Strict Type System
- All frontend source code MUST enable TypeScript strict mode:
  ```json
  {
    "compilerOptions": {
      "strict": true,
      "noImplicitAny": true,
      "strictNullChecks": true,
      "noUnusedLocals": true,
      "noUnusedParameters": true
    }
  }
  ```
- **Strictly Ban `any` Types:** All IPC event payloads, props, state objects, and callbacks must declare exhaustive type definitions.

### 5.2 Deterministic HUD State Machine
The UI state transitions are governed by a pure, decoupled state machine (`HudStateMachine`):
- States: `IDLE`, `LISTENING`, `PROCESSING`, `PASTING`, `SUCCESS`, `ERROR`.
- UI components are pure views that subscribe to the state machine context and emit deterministic actions.
- The state machine supports transparent fallback to browser mock mode when running outside Tauri (`isTauriEnvironment() === false`), enabling rapid developer iteration without building native binaries.

### 5.3 High-Performance Compositing & Visuals
- **Waveform Canvas:** Audio waveforms are rendered to an HTML5 `<canvas>` using `CanvasRenderingContext2D` driven by `requestAnimationFrame`, completely decoupled from React component re-render lifecycles.
- **Glassmorphism CSS:** Uses hardware-accelerated CSS properties (`backdrop-filter: blur(16px)`, `transform: translateZ(0)`, `will-change: transform`) to maintain silky smooth 120 FPS animations on high-refresh displays.

---

## 6. Code Safety, Ergonomics & Quality Mandates

### 6.1 Rust Safety & Unsafe Hygiene
- All Rust crates enforce strict linting:
  ```rust
  #![deny(unsafe_op_in_unsafe_fn)]
  #![warn(missing_docs)]
  ```
- Every single `unsafe` block MUST be preceded by a detailed `// SAFETY:` explanation justifying the correctness of pointer dereferences, Win32 API contracts, and memory boundaries.

### 6.2 Deterministic Normalizer Testing
The Tier 1 normalizer must be accompanied by comprehensive unit test suites covering edge cases:
- Spoken punctuation mapping (`period`, `comma`, `question mark`, `new line`).
- Filler word stripping (`um`, `uh`, `er`, `ah`).
- Stutter deduplication (`the the`, `I I think`).
- Currency and numerical formatting (`twenty five dollars`, `five thirty pm`).
- Case boundary preservation across newlines.

### 6.3 Benchmarking & Profiling
Every commit affecting the critical path must run the automated test and benchmark suite (`cargo test --workspace`) to verify that all unit and benchmark tests pass and the non-neural normalizer and pipeline latency budgets remain strictly under 25ms.

---

## 7. Local-First Privacy, Storage & Toolchain Rules

### 7.1 Zero-Cloud & Strictly-Loopback Network Policy
- No cloud telemetry, analytics, or remote LLM/STT endpoints may be added to Yap.
- Optional local SLM endpoints configured via `Settings.local_llm_url` / `LocalSlmConfig` MUST pass `resolve_loopback_addr()` validation rejecting any non-loopback host/IP before opening a TCP socket, and must degrade immediately to `LocalCommandEngine` deterministic rules on timeout or error.

### 7.2 Sensitive Field & Process Guardrails
- `ActiveWindowDetector::capture_current()` + `SENSITIVE_PROCESS_DENYLIST` and UIA `UIA_IsPasswordPropertyId` / `CurrentIsPassword()` checks MUST abort dictation and skip history storage whenever focus targets a password field or credential manager.
- UIA controls explicitly marked disabled or read-only (`is_editable == false`) skip blind `SendInput` paste dispatch while reporting status cleanly.

### 7.3 SQLite WAL ACID Storage & Incremental Vacuum
- Persistent state (`history`, `dictionary`, `settings`, `notes`) lives in `%LOCALAPPDATA%\Yap\yap.sqlite` with `PRAGMA journal_mode = WAL`, `PRAGMA synchronous = NORMAL`, and `PRAGMA auto_vacuum = INCREMENTAL`.
- History pruning (`retention_days`, `MAX_UNSTARRED_HISTORY_ITEMS`) and `clear_history()` MUST execute `PRAGMA incremental_vacuum` to reclaim freed pages without whole-file rewrites, while honoring `Settings.zero_retention`.

### 7.4 Windows `whisper-rs-sys` Bindgen Build Environment
- Building `crates/yap-core` / `src-tauri` on Windows requires `LIBCLANG_PATH`, `CMAKE_GENERATOR="Visual Studio 17 2022"`, and `BINDGEN_EXTRA_CLANG_ARGS` formatted with **forward slashes (`/`) and DOS 8.3 short paths** so bindgen's POSIX option parser resolves MSVC and Windows SDK headers reliably. Both `run.ps1` and `test.bat` auto-populate these variables when unset.
