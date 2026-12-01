//! # Tauri Command Handlers & Ports
//!
//! Organizes IPC endpoints into domain-specific hexagonal adapters:
//! - [`window`]: Floating HUD styling, window minimizing, maximizing, fullscreen, closing, and widget toggling.
//! - [`model`]: Whisper model discovery, streaming download, cancellation, and deletion.
//! - [`dictation`]: Low-latency audio dictation triggers and Win32 direct keyboard injection.

pub mod dictation;
pub mod model;
pub mod storage;
pub mod updater;
pub mod window;

pub use dictation::*;
pub use model::*;
pub use storage::*;
pub use updater::*;
pub use window::*;
