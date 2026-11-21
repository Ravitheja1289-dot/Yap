# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Complete Product Specification (`docs/PRODUCT_SPECIFICATION.md`) detailing Wispr Flow delight teardown, feature matrix, and failure modes.
- End-to-End Onboarding Specification (`docs/ONBOARDING_FLOW.md`) detailing 6-step setup flow, interactive playground, and permission validation.
- Floating HUD Overlay & State Machine Specification (`docs/HUD_OVERLAY_AND_STATE_MACHINE.md`) with 120 FPS audio waveform visualizer algorithms and DWM Mica/Acrylic styling.
- Smart Dictation & AI Post-Processing Engine (`docs/SMART_DICTATION_AND_POSTPROCESSING.md`) detailing two-tier normalization and persistent KV-cache SLM cleanup.
- Low-Latency Audio Pipeline Blueprint (`docs/LOW_LATENCY_AUDIO_PIPELINE.md`) with lock-free SPSC ring buffers, Silero VAD v5, and DirectML Whisper inference.
- Production-grade Rust Crates:
  - `crates/wispr-audio`: Event-driven WASAPI capture and lock-free SPSC audio streaming.
  - `crates/wispr-hotkey`: Dedicated Win32 message pump for `WH_KEYBOARD_LL` without `LowLevelHooksTimeout` drops.
  - `crates/wispr-context`: Foreground window inspection and UIA caret context awareness.
  - `crates/wispr-injector`: Windows 10/11 clipboard isolation formats preventing `Win + V` history pollution.
- Exhaustive Framework Benchmarking & Architecture Evaluation (`docs/BENCHMARKS_AND_OPTIMIZATION.md`) comparing Tauri v2, Flutter Desktop, Electron 30+, and Native/Qt6/PySide6.
- System Architecture Specification (`docs/ARCHITECTURE.md`) detailing the decoupled threading model and DirectML Whisper pipeline.
- Imported Engineering Standards & Rules (`docs/STANDARDS_AND_RULES.md`) from whisper.cpp, Tauri, Raycast, and Chromium Audio.
- Complete API Reference and IPC Specification (`docs/API_REFERENCE.md`).
- User and Developer Setup Guide with Troubleshooting Matrix (`docs/USER_AND_DEV_GUIDE.md`).
