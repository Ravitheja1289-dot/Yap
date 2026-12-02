//! # Audio Capture, Pre-Roll & Telemetry Compatibility Module
//!
//! Re-exports the canonical workspace [`yap_audio`] subsystem (including dual-feature VAD,
//! MMCSS `"Pro Audio"` thread elevation, device enumeration, SIMD stereo-to-mono conversion,
//! zero-allocation circular pre-roll ring buffer, FFT resampler, and chime playback).

pub use yap_audio::*;
