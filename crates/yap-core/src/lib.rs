//! # Yap Core Engine & Subsystems
//!
//! Ambient, ultra-low latency voice dictation architecture for Windows:
//! - `audio`: WASAPI capture, circular pre-roll buffer, resampler, RMS/peak audio metering.
//! - `stt`: Fast speech-to-text transcriber engine with local recognition fallback.
//! - `normalizer`: Deterministic Tier 1 post-processing (disfluencies, spoken punctuation, capitalization).
//! - `context`: Foreground window inspection and application classification.
//! - `injector`: Win32 Unicode `SendInput` direct typing without clipboard touching.
//! - `hotkey`: Dedicated message pump Windows keyboard hook with Caps Lock hold-to-talk.
//! - `pipeline`: Unified straight-line dictation orchestrator.

pub mod audio;
pub mod context;
pub mod hotkey;
pub mod injector;
pub mod normalizer;
pub mod pipeline;
pub mod stt;

// Top-level convenient re-exports
pub use audio::{
    calculate_audio_level, enumerate_input_devices, stereo_to_mono, stereo_to_mono_scalar,
    vad, AudioCaptureEngine, AudioLevel, AudioPreRollBuffer, AudioSessionRecorder, ChimePlayer,
    FinalizedAudioBuffer, ProAudioThreadGuard, ZeroAllocPreRollBuffer, DEFAULT_PRE_ROLL_MS,
    DEFAULT_SAMPLE_RATE,
};
pub use context::{ActiveWindowDetector, AppCategory, CaretContext, WindowContext};
pub use hotkey::{
    global_dropped_events_count, synthesize_caps_lock_toggle, synthesize_key_toggle,
    GlobalHookManager, HotkeyMode, HotkeyStateMachine, RawKeyEvent, SessionAction,
    CAPS_LOCK_HOLD_THRESHOLD_MS,
};
pub use injector::{ClipboardGuard, InjectionReport, TextInjector, VerificationStatus};
pub use normalizer::Tier1Normalizer;
pub use pipeline::{PipelineLatencyBreakdown, PipelineOutput, YapPipeline};
pub use stt::{DictationMode, SpeechToTextEngine, TranscriptionResult};
