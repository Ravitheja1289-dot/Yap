//! # Yap Vertical Slice Test Harness
//!
//! An integrated end-to-end subsystem connecting:
//! - Configurable triggers (PTT hotkeys and programmatic mocks)
//! - Audio capture with pre-roll circular ring buffer
//! - Deterministic Tier 1 normalization (< 2ms regex and rule engine)
//! - Active foreground window detection (`yap-context`)
//! - Direct Unicode `SendInput` text injection (`yap-injector`)
//! - Microsecond-resolution timestamp profiling ($t_0, t_1, t_2, t_3$) and p50/p95/p99 benchmarking

pub mod audio_buffer;
pub mod metrics;
pub mod normalizer;
pub mod pipeline;
pub mod trigger;

pub use audio_buffer::{
    AudioPreRollBuffer, AudioSessionRecorder, FinalizedAudioBuffer, DEFAULT_PRE_ROLL_MS,
    DEFAULT_SAMPLE_RATE,
};
pub use metrics::{BenchmarkReport, LatencySummary, PipelineBreakdownMs, PipelineTimestamps, TrialResult};
pub use normalizer::Tier1Normalizer;
pub use pipeline::VerticalSlicePipeline;
pub use trigger::{HotkeyTrigger, MockTrigger, TriggerEvent, TriggerSource, DEFAULT_HOTKEY_VK};
