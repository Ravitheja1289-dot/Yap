//! # WhisperFlow Core Library
//!
//! Ultra-low-latency local speech-to-text pipeline primitives:
//! - Lock-free SPSC Ring Buffer
//! - Silero VAD v5 session & state machine
//! - Zero-copy Whisper STT wrapper
//! - Tier 2 SLM disfluency cleaner

pub mod ring_buffer;
pub mod vad;
pub mod stt;
pub mod slm;

pub use ring_buffer::AudioSpscRingBuffer;
pub use vad::{SileroVadSession, VadConfig, VadEvent};
pub use stt::WhisperTranscriber;
pub use slm::SlmPostProcessor;
