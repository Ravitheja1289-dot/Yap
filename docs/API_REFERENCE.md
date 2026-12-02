# Yap Complete API Reference Specification
## Comprehensive API Reference for Tauri IPC Commands, Events, Rust Crates & Frontend State

---

## 1. Overview & IPC Protocol Architecture

**Yap** communicates between its high-performance native Rust core and Microsoft Edge WebView2 frontend using Tauri v2 Inter-Process Communication (IPC). The architecture enforces strictly typed commands and event streams:

```
+────────────────────────────────────────────────────────────────────────────────────────────+
|                               TAURI v2 IPC CONTRACT ARCHITECTURE                           |
|                                                                                            |
|   Frontend (TypeScript / React)                                Rust Core (Host Engine)     |
|   invoke('command_name', { ... })   ───[ Command Dispatch ]───►  #[tauri::command]         |
|   listen('yap://event-name', cb)    ◄───[ Event Emission ]────  app.emit('yap://event', ..)|
+────────────────────────────────────────────────────────────────────────────────────────────+
```

All IPC payloads use JSON serialization for management commands and typed channels for high-frequency streaming (e.g. 60Hz audio waveform energy).

---

## 2. Tauri IPC Commands Reference

### 2.1 `start_dictation`
Initiates audio capture on the active WASAPI input device and transitions the Floating HUD Widget into the `LISTENING` state.

- **Rust Signature:**
  ```rust
  #[tauri::command]
  pub fn start_dictation(state: tauri::State<'_, Arc<AppState>>) -> Result<(), String>;
  ```
- **TypeScript Invocation:**
  ```typescript
  import { invoke } from '@tauri-apps/api/core';

  await invoke('start_dictation');
  ```
- **Parameters:** None.
- **Return Type:** `Promise<void>`
- **Errors:** Returns an error string if the audio device fails to initialize, if the capture stream is already active, or if microphone permissions are denied.

---

### 2.2 `stop_dictation`
Finalizes audio capture, executes the neural speech-to-text inference and Tier 1 normalization pipeline, and automatically injects the formatted text into the active foreground window.

- **Rust Signature:**
  ```rust
  #[tauri::command]
  pub async fn stop_dictation(
      state: tauri::State<'_, Arc<AppState>>
  ) -> Result<TranscriptionResult, String>;
  ```
- **TypeScript Invocation:**
  ```typescript
  const result = await invoke<TranscriptionResult>('stop_dictation');
  console.log('Injected text:', result.text, 'Latency:', result.latency_ms);
  ```
- **Return Payload Schema (`TranscriptionResult`):**
  ```typescript
  export interface TranscriptionResult {
    /** Final normalized text injected into the foreground application */
    text: string;
    /** Raw, unformatted acoustic transcription from Whisper */
    raw_transcript: string;
    /** Title of the target foreground application */
    target_window: string;
    /** Process image name of the target application (e.g. "Code.exe") */
    target_process: string;
    /** Total pipeline latency in milliseconds (t0 to t3) */
    latency_ms: number;
    /** Word count of the output */
    word_count: number;
  }
  ```
- **Errors:** Returns an error string if no speech was detected, or if inference timed out.

---

### 2.3 `toggle_widget`
Toggles the visibility of the floating HUD widget without transferring keyboard focus from the active foreground application.

- **Rust Signature:**
  ```rust
  #[tauri::command]
  pub fn toggle_widget(app: tauri::AppHandle) -> Result<bool, String>;
  ```
- **TypeScript Invocation:**
  ```typescript
  const isVisible = await invoke<boolean>('toggle_widget');
  ```
- **Return Type:** `Promise<boolean>` (returns `true` if widget is now visible, `false` if hidden).
- **Behavior:** Invokes Win32 `ShowWindow(hwnd, SW_SHOWNA)` to display or `ShowWindow(hwnd, SW_HIDE)` to hide.

---

### 2.4 `test_inject`
Test harness utility command that injects a provided string directly into the active foreground window using Win32 `SendInput` with `KEYEVENTF_UNICODE`.

- **Rust Signature:**
  ```rust
  #[tauri::command]
  pub fn test_inject(text: String) -> Result<f64, String>;
  ```
- **TypeScript Invocation:**
  ```typescript
  const injectionDurationMs = await invoke<f64>('test_inject', {
    text: "Hello from Yap! Testing direct Unicode SendInput."
  });
  ```
- **Parameters:**
  - `text` (`string`, required): The text to inject.
- **Return Type:** `Promise<number>` (duration of the injection operation in milliseconds).
- **Errors:** Returns an error string if `SendInput` failed or modifier release verification timed out.

---

### 2.5 `get_engine_status`
Queries the operational readiness, loaded Whisper model, active audio hardware, and window configuration metadata.

- **Rust Signature:**
  ```rust
  #[tauri::command]
  pub fn get_engine_status() -> Result<EngineStatus, String>;
  ```
- **TypeScript Invocation:**
  ```typescript
  const status = await invoke<EngineStatus>('get_engine_status');
  ```
- **Return Payload Schema (`EngineStatus`):**
  ```typescript
  export interface EngineStatus {
    /** Engine operational state ("ready" | "busy" | "error") */
    status: string;
    /** Configured Push-to-Talk hotkey string description */
    hotkey: string;
    /** Active neural speech model name and compute backend */
    model: string;
    /** Memory optimization profile tier */
    memory_tier: string;
    /** Win32 extended window styles applied to the overlay */
    window_mode: string;
    /** Current audio input device friendly name */
    audio_device?: string;
  }
  ```

---

### 2.6 `set_dictation_mode`
Switches the active post-processing mode governing normalization and formatting rules.

- **Rust Signature:**
  ```rust
  #[tauri::command]
  pub fn set_dictation_mode(mode: String) -> Result<(), String>;
  ```
- **TypeScript Invocation:**
  ```typescript
  await invoke('set_dictation_mode', { mode: 'AUTO_POLISH' });
  ```
- **Parameters:**
  - `mode` (`string`, required): One of `"AUTO_POLISH"`, `"RAW"`, `"CODE"`, `"FORMAL"`.

---

### 2.7 `set_hotkey`
Configures the Push-to-Talk virtual key code and hold duration threshold.

- **Rust Signature:**
  ```rust
  #[tauri::command]
  pub fn set_hotkey(vk_code: u32, threshold_ms: u32) -> Result<(), String>;
  ```
- **TypeScript Invocation:**
  ```typescript
  // Set Caps Lock (VK 0x14) with 250ms hold threshold
  await invoke('set_hotkey', { vk_code: 0x14, threshold_ms: 250 });
  ```
- **Parameters:**
  - `vk_code` (`number`, required): Win32 Virtual Key code (e.g. `0x14` for Caps Lock, `0xA2` for Left Ctrl).
  - `threshold_ms` (`number`, required): Minimum hold duration in milliseconds required to declare speech session (default: 250).

---

### 2.8 `show_hud_noactivate` & `hide_hud`
Low-level Win32 window display controls ensuring non-activating behavior.

- **Rust Signature:**
  ```rust
  #[tauri::command]
  pub fn show_hud_noactivate(window: tauri::WebviewWindow) -> Result<(), String>;

  #[tauri::command]
  pub fn hide_hud(window: tauri::WebviewWindow) -> Result<(), String>;
  ```
- **TypeScript Invocation:**
  ```typescript
  await invoke('show_hud_noactivate');
  await invoke('hide_hud');
  ```

---

### 2.9 `get_model_status`
Retrieves local availability, installation directory, active model configuration, and real-time download status for all supported speech models.

- **Rust Signature:**
  ```rust
  #[tauri::command]
  pub fn get_model_status(state: tauri::State<ModelManager>) -> Result<ModelSystemStatus, String>;
  ```
- **TypeScript Invocation:**
  ```typescript
  const status = await invoke<ModelSystemStatus>('get_model_status');
  console.log('Active model:', status.active_model, 'Models:', status.models);
  ```
- **Return Type:**
  ```typescript
  interface ModelSystemStatus {
    model_dir: string;
    active_model: string;
    models: Array<{
      id: string;
      name: string;
      filename: string;
      size_mb: number;
      installed: boolean;
      path: string;
    }>;
    is_downloading: boolean;
    downloading_model: string | null;
  }
  ```

---

### 2.10 `start_model_download`
Initiates an asynchronous, streaming chunk-by-chunk download of the specified Whisper model from Hugging Face into a temporary `.part` file, emitting throttled progress telemetry.

- **Rust Signature:**
  ```rust
  #[tauri::command]
  pub fn start_model_download(
      app: tauri::AppHandle,
      state: tauri::State<ModelManager>,
      model_id: Option<String>,
  ) -> Result<(), String>;
  ```
- **TypeScript Invocation:**
  ```typescript
  await invoke('start_model_download', { modelId: 'base.en' });
  ```
- **Parameters:** `model_id` (optional string, defaults to `"base.en"`).
- **Return Type:** `Promise<void>`

---

### 2.11 `cancel_model_download`
Signals cancellation for the currently active background model download thread, flushing buffers and safely deleting `.part` files.

- **Rust Signature:**
  ```rust
  #[tauri::command]
  pub fn cancel_model_download(state: tauri::State<ModelManager>) -> Result<bool, String>;
  ```
- **TypeScript Invocation:**
  ```typescript
  const wasCancelled = await invoke<boolean>('cancel_model_download');
  ```
- **Return Type:** `Promise<boolean>`

---

### 2.12 `delete_model`
Removes an installed model `.bin` file and any dangling temporary `.part` files from the local filesystem.

- **Rust Signature:**
  ```rust
  #[tauri::command]
  pub fn delete_model(state: tauri::State<ModelManager>, model_id: String) -> Result<(), String>;
  ```
- **TypeScript Invocation:**
  ```typescript
  await invoke('delete_model', { modelId: 'tiny.en' });
  ```
- **Parameters:** `model_id` (string).
- **Return Type:** `Promise<void>`


---

## 3. Tauri Event Contracts Reference

Yap streams real-time status and acoustic telemetry over Tauri event channels under the `yap://` namespace.

### 3.1 `yap://audio-level`
High-frequency audio energy stream emitted at 60Hz from the WASAPI capture thread to power the interactive HUD waveform canvas.

- **Payload Schema:**
  ```typescript
  export interface AudioLevelPayload {
    /** Root Mean Square (RMS) amplitude normalized between 0.0 and 1.0 */
    rms: number;
    /** Instantaneous decibel measurement clamped [-60.0, 0.0] */
    decibels: number;
    /** 8-band frequency energy spectrum for multi-bar visualizer [0.0 - 1.0] */
    frequencyBands: number[];
  }
  ```
- **TypeScript Listener:**
  ```typescript
  import { listen } from '@tauri-apps/api/event';

  const unlisten = await listen<AudioLevelPayload>('yap://audio-level', (event) => {
    updateWaveform(event.payload.rms, event.payload.frequencyBands);
  });
  ```

---

### 3.2 `yap://pipeline-state`
Emitted immediately whenever the engine transitions between operational states.

- **Payload Schema:**
  ```typescript
  export type PipelineState = 'IDLE' | 'LISTENING' | 'PROCESSING' | 'PASTING' | 'SUCCESS' | 'ERROR';

  export interface PipelineStatePayload {
    /** Current engine state */
    state: PipelineState;
    /** Friendly name of the target application currently in focus */
    targetApp?: string;
    /** Optional error details if state === 'ERROR' */
    errorMessage?: string;
  }
  ```
- **TypeScript Listener:**
  ```typescript
  const unlisten = await listen<PipelineStatePayload>('yap://pipeline-state', (event) => {
    hudStateMachine.transition({
      type: event.payload.state === 'LISTENING' ? 'START_RECORDING' : 'RESET',
      targetApp: event.payload.targetApp,
    });
  });
  ```

---

### 3.3 `yap://transcription-completed`
Emitted upon the completion of a dictation session, providing full audit details, transcribed text, and latency breakdown.

- **Payload Schema:**
  ```typescript
  export interface TranscriptionCompletedPayload {
    /** Final normalized text injected into the foreground application */
    text: string;
    /** Latency in milliseconds from keyup to SendInput completion */
    latencyMs: number;
    /** Target process name */
    targetProcess: string;
    /** Formatter mode applied */
    mode: string;
  }
  ```

---

### 3.4 `model://download-progress`
Emitted at ~15 Hz (throttled to 66ms) from the background model downloader worker thread to provide real-time UI progress bars and bandwidth metrics without flooding the IPC bus.

- **Payload Schema:**
  ```typescript
  export interface DownloadProgressPayload {
    /** Model ID being downloaded (e.g., "base.en") */
    model_name: string;
    /** Transferred bytes so far */
    downloaded_bytes: number;
    /** Total expected file size in bytes */
    total_bytes: number;
    /** Percentage complete [0.0 - 100.0] */
    percent: number;
    /** Instantaneous transfer speed in Megabits per second (Mbps) */
    speed_mbps: number;
  }
  ```
- **TypeScript Listener:**
  ```typescript
  import { listen } from '@tauri-apps/api/event';

  const unlisten = await listen<DownloadProgressPayload>('model://download-progress', (event) => {
    updateDownloadBar(event.payload.percent, event.payload.speed_mbps);
  });
  ```

---

### 3.5 `model://download-complete`
Emitted immediately after a model download finishes, file buffers are synced to disk, and the temporary `.part` file is atomically renamed to `.bin`.

- **Payload Schema:**
  ```typescript
  export interface DownloadCompletePayload {
    /** Model identifier (e.g. "base.en") */
    model_name: string;
    /** Absolute filesystem path to the ready-to-use model file */
    path: string;
    /** Verified total bytes on disk */
    size_bytes: number;
  }
  ```

---

### 3.6 `model://download-error`
Emitted if a network failure, server rejection, disk IO error, or user cancellation occurs during model download.

- **Payload Schema:**
  ```typescript
  export interface DownloadErrorPayload {
    /** Descriptive error message explaining the failure or cancellation */
    error: string;
  }
  ```

---

## 4. Rust Crates & Subsystem Module Reference


The native workspace is unified into the high-performance `yap-core` library in `crates/yap-core`:

```
crates/yap-core/src/
├── audio.rs       # Real-time WASAPI capture, SPSC ring buffer, pre-roll & audio metering
├── stt.rs         # Fast Speech-to-Text transcriber engine with local recognition fallback
├── normalizer.rs  # Tier 1 deterministic normalizer (disfluencies, spoken punct, capitalization)
├── context.rs     # Active foreground window inspection & UI Automation
├── hotkey.rs      # Low-level WH_KEYBOARD_LL hook & Caps Lock Push-to-Talk state machine
├── injector.rs    # Direct Win32 Unicode SendInput & clipboard safety guard
└── pipeline.rs    # Unified straight-line orchestrator: Audio -> STT -> Normalizer -> Context -> Inject
```

---

### 4.1 Module `yap_core::audio`
Handles audio hardware device enumeration, WASAPI stream lifecycle, pre-roll buffering, and real-time audio metering.

#### Key Types & Functions
- `pub const DEFAULT_SAMPLE_RATE: u32 = 16000;`
  Standard sample rate expected by speech recognition models.
- `pub const DEFAULT_PRE_ROLL_MS: u32 = 500;`
  Continuous pre-roll duration stored in circular ring buffer.
- `pub struct AudioCaptureEngine`
  The primary capture coordinator built on top of WASAPI.
  - `pub fn new(loopback: bool) -> Result<Self, AudioError>`: Initializes default capture device or WASAPI loopback.
  - `pub fn start_stream(&mut self, capacity_seconds: f32) -> Result<rtrb::Consumer<f32>, AudioError>`: Begins streaming audio into lock-free ring buffer.
  - `pub fn stop_stream(&mut self)`: Halts audio capture.
- `pub fn calculate_audio_level(samples: &[f32]) -> AudioLevel`: Computes RMS, peak amplitude, and 8-band frequency energy distribution.
- `pub struct AudioSessionRecorder`: Manages ambient pre-roll buffer and active speech recording sessions.

---

### 4.2 Module `yap_core::stt`
Provides fast Speech-to-Text transcription with Voice Activity Detection (VAD) and resilient local speech recognition fallback.

#### Key Types & Functions
- `pub struct SpeechToTextEngine`: Low-latency speech transcriber.
  - `pub fn new() -> Self`: Constructs STT engine.
  - `pub fn transcribe(&self, samples: &[f32], sample_rate: u32, prompt: Option<&str>) -> Result<TranscriptionResult, SttError>`: Transcribes audio samples into text.
  - `pub fn set_mode(&mut self, mode: DictationMode)`: Updates mode (`AutoPolish`, `Raw`, `Code`, `Formal`).

---

### 4.3 Module `yap_core::normalizer`
Deterministic Tier 1 post-processing engine executing in sub-millisecond time.

#### Key Types & Functions
- `pub struct Tier1Normalizer`: Rule and pattern engine.
  - `pub fn new() -> Self`: Initializes pre-compiled patterns.
  - `pub fn normalize(&self, raw: &str) -> (String, Duration)`: Transforms spoken punctuation, removes disfluencies ("um", "uh"), suppresses stutters, and formats sentences.

---

### 4.4 Module `yap_core::context`
Inspects the active foreground desktop window and extracts target application metadata.

#### Key Types & Functions
- `pub struct ActiveWindowDetector`
  Queries Win32 foreground window state.
  - `pub fn capture_current() -> Result<WindowContext, ContextError>`: Inspects `GetForegroundWindow()`, queries process ID, extracts executable path, and resolves semantic category.
- `pub struct WindowContext`: Snapshot with `hwnd`, `process_id`, `executable_name`, `full_binary_path`, `window_title`, `category`.
- `pub enum AppCategory`: `CodeEditor`, `Terminal`, `ChatCollaboration`, `DocumentEmail`, `Browser`, `Generic`.

---

### 4.5 Module `yap_core::hotkey`
Low-level keyboard hook implementation guaranteeing sub-microsecond callback times.

#### Key Types & Functions
- `pub const CAPS_LOCK_HOLD_THRESHOLD_MS: u32 = 250;`
  Distinguishes a normal Caps Lock tap (< 250ms) from a push-to-talk speech hold (>= 250ms).
- `pub struct GlobalHookManager`: Dedicated thread message pump with `THREAD_PRIORITY_HIGHEST`.
- `pub struct HotkeyStateMachine`: Evaluates key events and hold durations.

---

### 4.6 Module `yap_core::injector`
High-speed synthetic keystroke and text injection engine.

#### Key Types & Functions
- `pub struct TextInjector`:
  - `pub fn inject_direct_unicode(text: &str) -> Result<(), InjectionError>`: Iterates UTF-16 code units, constructs Win32 `INPUT` structures with `KEYEVENTF_UNICODE`, and invokes `SendInput` without touching clipboard.
  - `pub fn inject(text: &str, context: Option<&WindowContext>) -> Result<(), InjectionError>`: Context-aware injection.

---

### 4.7 Module `yap_core::pipeline`
Unified straight-line dictation orchestrator.

#### Key Types & Functions
- `pub struct YapPipeline`: End-to-end execution orchestrator:
  - `pub fn start_recording(&mut self)`: Begins active recording.
  - `pub fn feed_audio(&mut self, samples: &[f32])`: Streams audio frames.
  - `pub fn stop_and_transcribe(&mut self, do_inject: bool) -> Result<PipelineOutput, PipelineError>`: Executes full pipeline cycle with microsecond timestamp telemetry.
  - `pub fn normalize(&self, raw_text: &str) -> (String, Duration)`: Transforms raw tokens into punctuated, formatted text in $< 2\,\text{ms}$.
- `pub struct AudioPreRollBuffer`
  Circular buffer maintaining 250ms of audio history.

---

## 5. Frontend State Machine & Interfaces

Located in `ui/src/state/hudStateMachine.ts`:

### 5.1 `HudStateMachine` Methods
- `getContext(): HudContext`: Returns an immutable snapshot of state, mode, RMS, duration, and target app.
- `subscribe(listener: (ctx: HudContext) => void): () => void`: Registers reactive view updates.
- `transition(event: HudEvent): void`: Dispatches pure state transitions.
- `initTauriIpc(): Promise<() => void>`: Binds native Tauri event listeners.
- `startBrowserMock(): void`: Launches interactive mock cycle for Vite local dev.

### 5.2 TypeScript Interfaces
```typescript
export type HudState = 'IDLE' | 'LISTENING' | 'PROCESSING' | 'PASTING' | 'SUCCESS' | 'ERROR';

export type DictationMode = 'AUTO_POLISH' | 'RAW' | 'CODE' | 'FORMAL';

export interface HudContext {
  state: HudState;
  mode: DictationMode;
  audioDurationSeconds: number;
  transcriptionStream: string;
  finalText: string;
  targetApp: string;
  errorMessage?: string;
  rmsAmplitude: number;
  frequencyBands: number[];
  isHandsFree?: boolean;
  isCommandMode?: boolean;
}
```

---

## 6. Extended Local-First Tauri Commands, Events & Rust APIs

### 6.1 Additional Tauri Commands (`src-tauri/src/commands/`)
| Command | Signature | Purpose |
| :--- | :--- | :--- |
| `get_audio_devices` | `() -> Result<Vec<String>, String>` | Enumerates live WASAPI input microphones via `yap_audio::enumerate_input_devices()`. |
| `toggle_revert_ai_history_item` | `(id: String) -> Result<bool, String>` | Toggles `has_reverted_ai` in SQLite (`history` table) for raw vs. polished transcript inspection. |
| `run_command_transform` | `(text: String, instruction: String) -> Result<Value, String>` | Runs `LocalCommandEngine` offline transforms (plus optional loopback SLM) returning `{ output, usedLocalSlm, kind }`. |
| `get_notes` | `() -> Result<Vec<NoteItem>, String>` | Retrieves local quick notes from SQLite `notes` table ordered pinned-first. |
| `save_note` | `(note: NoteItem) -> Result<NoteItem, String>` | Upserts a local Voice Note into SQLite WAL. |
| `delete_note` | `(id: String) -> Result<(), String>` | Removes a Voice Note by ID from SQLite. |

- `get_engine_status()` now includes `hotkey`, `audio_device`, `silence_threshold`, `auto_paste`, and `dropped_key_events` alongside model status.
- `save_settings(settings)` persists to SQLite and triggers live updates (`DictationCoordinator::apply_settings`, `window::apply_always_on_top`, `window::apply_launch_on_startup`).

### 6.2 Extended Event Payloads
- `yap://pipeline-state`: Adds optional `handsFree?: boolean` and `commandMode?: boolean`.
- `yap://transcription_stream`: Emits intermediate sliding-window Whisper hypotheses (`{ text, isFinal }`) every ~750 ms during recording when `SpeechToTextEngine::transcribe_streaming_preview` produces voiced output.
- `yap://transcription-added`: Includes `rawText`, `verificationStatus` (`VerifiedBeforeAfter`, `Verified`, `Unverified`, `Skipped`, `SkippedNonEditable`, `Failed`), and populated `latency: { audioMs, sttMs, normalizationMs, injectionMs, totalMs }`.

### 6.3 Extended Workspace Crate Symbols
- **`yap-audio::vad`**: `VadConfig`, `VadFrameDecision`, `VoiceActivityDetector` (`process_frame`, `has_speech`, `trim_silence`).
- **`yap-audio`**: `ProAudioThreadGuard::enable()`, `enumerate_input_devices()`, `AudioCaptureEngine::new_with_device(loopback, device_name)`.
- **`yap-hotkey`**: `HotkeyMode::{HybridHoldOrDoubleTap, ChordWithVariants}` + `from_setting_str()`, `SessionAction::{LockHandsFree, StartCommandMode}`, `GlobalHookManager::update_mode()`, `HotkeyStateMachine::sweep_stale_keys()`, `global_dropped_events_count()`.
- **`yap-context`**: `WindowContext` / `CaretContext` fields `after_text`, `is_editable`, `focused_element_hash`; `ActiveWindowDetector::read_focused_text_snapshot(max_chars)`.
- **`yap-injector`**: `VerificationStatus`, `InjectionReport`, `match_casing_and_spacing()`, `split_terminal_chunks()`, `ClipboardGuard::was_overwritten()`, `TextInjector::inject_with_report()`, `TextInjector::verify_insertion_via_uia()`, `TextInjector::send_enter_key()`.
- **`yap-postprocess`**: `LocalCommandEngine`, `LocalSlmConfig`, `TransformKind`, `CommandExecutionResult`, `detect_voice_command()`, `extract_auto_learn_candidates()`, `compute_word_alignment()`, `YapPostProcessor::process_with_context()`.
- **`yap-core::stt`**: `TranscriptionResult::{detected_language, trimmed_speech_ms}`, `SpeechToTextEngine::{set_energy_threshold, set_language, set_n_threads, transcribe_streaming_preview}`.
