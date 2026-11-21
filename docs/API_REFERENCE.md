# API Reference & Data Contracts
## Wispr Flow Clone: Rust Core & Frontend IPC Specification

---

## 1. Tauri v2 IPC Command & Channel Specification

### 1.1 Audio Visualizer Streaming Channel

#### `stream_waveform_channel`
Establishes a high-frequency, low-latency streaming channel between the native audio capture thread and the frontend reactive canvas visualizer.

- **Signature (Rust):**
  ```rust
  #[tauri::command]
  pub async fn stream_waveform_channel(
      channel: tauri::ipc::Channel<VisualizerFrame>,
      state: tauri::State<'_, Arc<AppState>>
  ) -> Result<(), String>
  ```
- **Payload Schema (`VisualizerFrame`):**
  ```typescript
  interface VisualizerFrame {
    /** Root Mean Square energy normalized between 0.0 and 1.0 */
    rms: number;
    /** Instantaneous decibel level, clamped [-60.0, 0.0] */
    decibels: number;
    /** 8-band frequency energy bins for multi-bar visualizer */
    frequencyBands: number[]; // length: 8, values: 0.0 - 1.0
    /** Timestamp in milliseconds from recording start */
    timestampMs: number;
  }
  ```

---

### 1.2 Transcription Token Streaming Channel

#### `stream_transcription_channel`
Streams intermediate partial speech tokens in real-time as the neural acoustic model generates them.

- **Signature (Rust):**
  ```rust
  #[tauri::command]
  pub async fn stream_transcription_channel(
      channel: tauri::ipc::Channel<TranscriptionToken>,
      state: tauri::State<'_, Arc<AppState>>
  ) -> Result<(), String>
  ```
- **Payload Schema (`TranscriptionToken`):**
  ```typescript
  interface TranscriptionToken {
    /** Token text segment */
    text: string;
    /** Probability confidence score [0.0 - 1.0] */
    confidence: number;
    /** Is this token finalized or speculative */
    isFinal: boolean;
  }
  ```

---

### 1.3 Dictation Control Commands

#### `start_recording`
Manually triggers the audio engine into the `Listening` state.

```rust
#[tauri::command]
pub fn start_recording(state: tauri::State<'_, Arc<AppState>>) -> Result<(), String>;
```

#### `stop_recording`
Stops audio capture, triggers full Whisper inference on accumulated speech buffers, and initiates keystroke simulation into the active window.

```rust
#[tauri::command]
pub async fn stop_recording(
    state: tauri::State<'_, Arc<AppState>>
) -> Result<TranscriptionResult, String>;
```

#### `cancel_recording`
Immediately drops current audio buffers, cancels pending inference tasks, and returns the HUD to `Idle` without typing.

```rust
#[tauri::command]
pub fn cancel_recording(state: tauri::State<'_, Arc<AppState>>) -> Result<(), String>;
```

#### `get_settings` / `update_settings`
Fetches and persists user configuration (hotkeys, selected microphone, Whisper model size, DirectML device index).

```rust
#[tauri::command]
pub fn get_settings(state: tauri::State<'_, Arc<AppState>>) -> Result<AppSettings, String>;

#[tauri::command]
pub fn update_settings(
    settings: AppSettings,
    state: tauri::State<'_, Arc<AppState>>
) -> Result<(), String>;
```

---

## 2. Core Rust Engine Structs & Trait Definitions

### 2.1 Audio Subsystem (`crate::audio::capture`)

```rust
/// Manages high-priority WASAPI audio capture and ring buffering.
pub struct AudioCaptureManager {
    device_id: String,
    sample_rate: u32,       // Normalized to 16000 Hz
    channels: u16,          // Normalized to 1 (mono)
    ring_buffer_producer: rtrb::Producer<f32>,
    is_capturing: Arc<AtomicBool>,
}

impl AudioCaptureManager {
    /// Initializes WASAPI shared capture stream with MMCSS `Pro Audio` priority.
    pub fn new(ring_buffer_producer: rtrb::Producer<f32>) -> Result<Self, AudioError>;
    
    /// Starts capturing audio samples to the ring buffer.
    pub fn start(&self) -> Result<(), AudioError>;
    
    /// Pauses audio capture and flushes hardware buffers.
    pub fn stop(&self) -> Result<(), AudioError>;
    
    /// Queries all available audio input devices on Windows.
    pub fn list_input_devices() -> Vec<AudioDeviceDescriptor>;
}
```

### 2.2 Voice Activity Detection (`crate::ai::vad`)

```rust
/// Silero VAD v5 ONNX engine running 30ms window evaluations.
pub struct VadEngine {
    session: ort::Session,
    h_state: ndarray::Array3<f32>,
    c_state: ndarray::Array3<f32>,
    threshold_start: f32, // Default: 0.65
    threshold_end: f32,   // Default: 0.35
    hangover_frames: u32, // Default: 16 (~480ms)
}

impl VadEngine {
    /// Instantiates Silero VAD v5 using ONNX Runtime.
    pub fn new(model_bytes: &[u8]) -> Result<Self, VadError>;
    
    /// Evaluates a 480-sample (30ms @ 16kHz) audio slice.
    /// Returns speech probability [0.0 - 1.0].
    pub fn predict_chunk(&mut self, chunk: &[f32; 480]) -> Result<f32, VadError>;
    
    /// Resets recurrent cell hidden states (invoked at end of utterance).
    pub fn reset_states(&mut self);
}
```

### 2.3 Speech Recognition Engine (`crate::ai::whisper`)

```rust
/// Whisper neural inference engine supporting DirectML acceleration.
pub struct WhisperEngine {
    session: ort::Session,
    tokenizer: WhisperTokenizer,
    model_type: WhisperModelType, // Tiny, Base, Small, Medium
}

impl WhisperEngine {
    /// Loads Whisper encoder-decoder ONNX models with DirectML execution provider.
    pub fn new_directml(model_dir: &Path, device_id: i32) -> Result<Self, InferenceError>;
    
    /// Transcribes a contiguous 16kHz mono audio slice into UTF-8 text.
    pub fn transcribe(
        &self, 
        audio: &[f32], 
        params: &TranscriptionParams
    ) -> Result<TranscriptionResult, InferenceError>;
}
```

### 2.4 Keystroke Injector (`crate::os::injector`)

```rust
/// Injects synthetic keystrokes into the active foreground HWND.
pub struct KeystrokeInjector;

impl KeystrokeInjector {
    /// Injects a string of UTF-8 characters via Win32 `SendInput` (KEYEVENTF_UNICODE).
    pub fn type_text(text: &str, delay_between_keystrokes_ms: u64) -> Result<(), InjectError>;
    
    /// Fallback for fast injection: copies to clipboard and simulates `Ctrl + V`.
    pub fn paste_clipboard(text: &str) -> Result<(), InjectError>;
}
```

---

## 3. HUD Reactive UI State Machine

The floating pill component transitions between five distinct states:

```typescript
type HudState = 
  | { type: 'IDLE' }
  | { type: 'LISTENING'; durationMs: number; isPushToTalk: boolean }
  | { type: 'TRANSCRIBING'; partialText?: string }
  | { type: 'OUTPUT'; injectedText: string }
  | { type: 'SETTINGS'; activeTab: 'general' | 'audio' | 'ai' };
```

```
+────────────────────────────────────────────────────────────────────────────+
| State 1: IDLE                                                             |
| - HUD Window is hidden (`ShowWindow(SW_SHOWNA)` false).                   |
| - Private working set trimmed via `put_MemoryUsageTargetLevel(LOW)`.       |
+────────────────────────────────────────────────────────────────────────────+
| State 2: LISTENING                                                        |
| - Window shown via `SW_SHOWNA` (48px pill expands to 240px spring).       |
| - Canvas renders dynamic reactive audio waveform at 60/120 FPS.           |
+────────────────────────────────────────────────────────────────────────────+
| State 3: TRANSCRIBING                                                     |
| - Waveform morphs to glowing amber/cyan gradient shimmer.                  |
| - Partial transcription tokens stream in typewriter animation.            |
+────────────────────────────────────────────────────────────────────────────+
| State 4: OUTPUT                                                           |
| - Pill transitions to compact green checkmark pill (120px).               |
| - Text injected into active foreground application.                       |
| - Auto-dismisses and hides after 800ms.                                   |
+────────────────────────────────────────────────────────────────────────────+
| State 5: SETTINGS                                                         |
| - Pill expands to a 420x520px translucent glassmorphic popover card.      |
| - Configures audio devices, hotkeys, local AI models, and shortcuts.      |
+────────────────────────────────────────────────────────────────────────────+
```
