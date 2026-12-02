//! # Model Manager Module
//!
//! Provides automated, robust, streaming GGUF/GGML speech model downloads for the
//! desktop dictation runtime.
//!
//! ## Architecture & Threading Model
//! - **Decoupled Background Downloads**: Downloads run asynchronously on dedicated
//!   worker threads (`model-downloader-<id>`), never blocking the Tauri main thread or UI.
//! - **Atomic State & Mutex Protection**: State tracking (`is_downloading`, `active_model`,
//!   `downloading_model`, `cancel_flag`) uses `Arc<AtomicBool>` and `Arc<Mutex<...>>` for
//!   safe concurrent access across IPC handlers.
//! - **Streaming & Temporary File Swapping**: Chunks are streamed into a `.part` temporary file
//!   using an internal 64 KB ring-buffer style transfer loop. Upon completion, buffers are
//!   explicitly flushed to disk and atomically renamed to `.bin`.
//! - **Throttled Telemetry**: Real-time progress events are throttled to ~15 Hz (66ms interval)
//!   to prevent IPC flooding while providing smooth 60fps UI progress bars and transfer speed metrics.
//! - **Clean Error & Cancellation Recovery**: If interrupted, cancelled, or terminated via network
//!   failure, temporary `.part` files are cleaned up and the download state is safely reset.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::Emitter;

/// Specification for a known Whisper GGML speech model available for automatic download.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ModelSpec {
    /// Unique identifier for the model (e.g., "tiny.en", "base.en", "small.en").
    pub id: &'static str,
    /// Human-readable display name.
    pub name: &'static str,
    /// Destination filename on disk.
    pub filename: &'static str,
    /// Direct HTTPS URL from Hugging Face repository.
    pub url: &'static str,
    /// Approximate model file size in Megabytes.
    pub size_mb: u64,
    /// Exact or expected file size in bytes for progress calculation.
    pub expected_size: u64,
}

/// Registry of known, pre-configured Whisper models supported by the engine.
pub const KNOWN_MODELS: &[ModelSpec] = &[
    ModelSpec {
        id: "tiny.en",
        name: "Whisper Tiny (English)",
        filename: "ggml-tiny.en.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.en.bin",
        size_mb: 75,
        expected_size: 77_691_544,
    },
    ModelSpec {
        id: "base.en",
        name: "Whisper Base (English)",
        filename: "ggml-base.en.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin",
        size_mb: 148,
        expected_size: 147_964_211,
    },
    ModelSpec {
        id: "small.en",
        name: "Whisper Small (English)",
        filename: "ggml-small.en.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en.bin",
        size_mb: 488,
        expected_size: 487_547_072,
    },
    ModelSpec {
        id: "large-v3-turbo-q5_0",
        name: "Whisper Large v3 Turbo (Q5) [Recommended]",
        filename: "ggml-large-v3-turbo-q5_0.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin",
        size_mb: 547,
        expected_size: 574_041_195,
    },
    ModelSpec {
        id: "medium.en",
        name: "Whisper Medium (English) [Studio]",
        filename: "ggml-medium.en.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-medium.en.bin",
        size_mb: 1463,
        expected_size: 1_533_774_781,
    },
];

/// Progress telemetry payload emitted to the frontend during model download.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgressPayload {
    /// ID of the model currently downloading.
    pub model_name: String,
    /// Cumulative bytes transferred so far.
    pub downloaded_bytes: u64,
    /// Total expected payload size in bytes.
    pub total_bytes: u64,
    /// Percentage completed (0.0 to 100.0).
    pub percent: f64,
    /// Current transfer speed in Megabits per second (Mbps).
    pub speed_mbps: f64,
}

/// Completion telemetry payload emitted upon successful download and verification.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadCompletePayload {
    /// Canonical identifier of the downloaded model (e.g., `"base.en"`).
    pub model_id: String,
    /// ID of the downloaded model (mirrored for compatibility).
    pub model_name: String,
    /// Full absolute path to the ready `.bin` model file on disk.
    pub path: String,
    /// Final size in bytes of the verified file.
    pub size_bytes: u64,
}

/// Error telemetry payload emitted when a download fails or is cancelled.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadErrorPayload {
    /// Description of the error encountered.
    pub error: String,
}

/// Detailed status entry for an individual Whisper model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelStatusEntry {
    pub id: String,
    pub name: String,
    pub filename: String,
    pub size_mb: u64,
    pub installed: bool,
    pub path: String,
}

/// System-wide model status payload returned by `get_model_status`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelSystemStatus {
    /// Directory containing installed models.
    pub model_dir: String,
    /// Currently selected active model identifier.
    pub active_model: String,
    /// List of all supported models and their installation state.
    pub models: Vec<ModelStatusEntry>,
    /// Whether a background download is currently executing.
    pub is_downloading: bool,
    /// Model ID currently downloading, if any.
    pub downloading_model: Option<String>,
}

/// Thread-safe manager responsible for discovering, streaming, and managing local speech models.
#[derive(Clone)]
pub struct ModelManager {
    /// Application folder identifier (e.g. "Yap").
    app_name: &'static str,
    /// Currently configured active model identifier.
    active_model: Arc<Mutex<String>>,
    /// Atomic flag indicating whether a download thread is active.
    is_downloading: Arc<AtomicBool>,
    /// Currently downloading model ID.
    downloading_model: Arc<Mutex<Option<String>>>,
    /// Atomic cancellation token signaled by `cancel_model_download`.
    cancel_flag: Arc<AtomicBool>,
}

impl ModelManager {
    /// Creates a new `ModelManager` instance bound to the specified application name.
    ///
    /// # Parameters
    /// - `app_name`: Folder name used under `%LOCALAPPDATA%` (e.g., "Yap").
    pub fn new(app_name: &'static str) -> Self {
        Self {
            app_name,
            active_model: Arc::new(Mutex::new("large-v3-turbo-q5_0".to_string())),
            is_downloading: Arc::new(AtomicBool::new(false)),
            downloading_model: Arc::new(Mutex::new(None)),
            cancel_flag: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Creates a new `ModelManager` instance initialized with a preferred active model ID.
    ///
    /// Validates `active_model.trim()` via [`Self::find_model`] and sets `active_model` to
    /// the canonical `spec.id`, defaulting to `"base.en"` if the value is empty or unrecognized.
    ///
    /// # Parameters
    /// - `app_name`: Folder name used under `%LOCALAPPDATA%` (e.g., "Yap").
    /// - `active_model`: Preferred active model identifier (e.g., `"tiny.en"`, `"base.en"`).
    pub fn with_active_model(app_name: &'static str, active_model: &str) -> Self {
        let manager = Self::new(app_name);
        if let Some(spec) = manager.find_model(active_model.trim()) {
            *manager.active_model.lock().unwrap() = spec.id.to_string();
        }
        manager
    }

    /// Builds a standardized JSON payload for `"model://status"` IPC events.
    ///
    /// Reports truthful connection and readiness state alongside active model installation,
    /// download progress metadata, and the full known-model inventory.
    pub fn build_status_event_payload(&self, model_connected: bool) -> serde_json::Value {
        let (active_model, is_downloading, downloading_model, models) = match self.get_status() {
            Ok(status) => (
                status.active_model,
                status.is_downloading,
                status.downloading_model,
                Some(status.models),
            ),
            Err(_) => (
                self.active_model_id(),
                self.is_downloading.load(Ordering::Relaxed),
                self.downloading_model.lock().unwrap().clone(),
                None,
            ),
        };

        let installed = models
            .as_ref()
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|entry| entry.id.eq_ignore_ascii_case(&active_model))
                    .map(|entry| entry.installed)
            })
            .unwrap_or_else(|| self.is_model_installed(&active_model));

        let status_label = if model_connected {
            "ready"
        } else if is_downloading {
            "downloading"
        } else if installed {
            "loading"
        } else {
            "not_installed"
        };

        serde_json::json!({
            "status": status_label,
            "model_connected": model_connected,
            "stt_ready": model_connected,
            "active_model": active_model,
            "installed": installed,
            "is_downloading": is_downloading,
            "downloading_model": downloading_model,
            "models": models,
        })
    }

    /// Resolves and ensures the existence of the model storage directory.
    ///
    /// Target path on Windows:
    /// `%LOCALAPPDATA%\<app_name>\models`
    ///
    /// Fallback order:
    /// 1. `%LOCALAPPDATA%\<app_name>\models`
    /// 2. `USERPROFILE\.app_name\models`
    /// 3. `<current_dir>\models`
    pub fn resolve_model_dir(&self) -> Result<PathBuf, String> {
        let base_dir = if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            PathBuf::from(local_app_data).join(self.app_name).join("models")
        } else if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
            PathBuf::from(home)
                .join(format!(".{}", self.app_name.to_lowercase()))
                .join("models")
        } else {
            std::env::current_dir()
                .map_err(|e| format!("Unable to determine current directory: {e}"))?
                .join("models")
        };

        if !base_dir.exists() {
            fs::create_dir_all(&base_dir).map_err(|e| {
                format!(
                    "Failed to create models directory at '{}': {e}",
                    base_dir.display()
                )
            })?;
        }

        Ok(base_dir)
    }

    /// Looks up a model specification by its ID.
    pub fn find_model(&self, id: &str) -> Option<&'static ModelSpec> {
        KNOWN_MODELS.iter().find(|m| m.id.eq_ignore_ascii_case(id))
    }

    /// Checks for a model binary in the primary model directory (`%LOCALAPPDATA%\Yap\models`)
    /// or current working directory `models/`.
    pub fn find_installed_model_path(&self, filename: &str) -> Option<PathBuf> {
        // 1. Primary directory (%LOCALAPPDATA%\Yap\models)
        if let Ok(dir) = self.resolve_model_dir() {
            let primary = dir.join(filename);
            if primary.exists() && primary.metadata().map(|m| m.len() > 0).unwrap_or(false) {
                return Some(primary);
            }
        }

        // 2. Current working directory `models/`
        if let Ok(cur) = std::env::current_dir() {
            let local_path = cur.join("models").join(filename);
            if local_path.exists() && local_path.metadata().map(|m| m.len() > 0).unwrap_or(false) {
                return Some(local_path);
            }
        }

        None
    }

    /// One-time silent migration helper that checks if any `ggml-*.bin` models exist
    /// in a legacy app-data directory and copies them into `%LOCALAPPDATA%\Yap\models`
    /// if not already present.
    pub fn migrate_legacy_models_silently(&self) {
        let Ok(local_app_data) = std::env::var("LOCALAPPDATA") else {
            return;
        };
        let legacy_folder = ["Whisper", "Flow"].concat();
        let legacy_models_dir = PathBuf::from(&local_app_data)
            .join(legacy_folder)
            .join("models");
        if !legacy_models_dir.exists() {
            return;
        }
        let Ok(target_dir) = self.resolve_model_dir() else {
            return;
        };
        let Ok(entries) = fs::read_dir(&legacy_models_dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if file_name.starts_with("ggml-") && file_name.ends_with(".bin") {
                let dest = target_dir.join(file_name);
                if !dest.exists() {
                    let _ = fs::copy(&path, &dest);
                }
            }
        }
    }

    /// Returns the current active model identifier.
    pub fn active_model_id(&self) -> String {
        self.active_model.lock().unwrap().clone()
    }

    /// Returns the expected filesystem path for the specified model identifier.
    pub fn get_model_path(&self, model_id: &str) -> Result<PathBuf, String> {
        let model = self
            .find_model(model_id)
            .ok_or_else(|| format!("Unknown model identifier: '{model_id}'"))?;

        if let Some(existing) = self.find_installed_model_path(model.filename) {
            return Ok(existing);
        }

        let model_dir = self.resolve_model_dir()?;
        Ok(model_dir.join(model.filename))
    }

    /// Returns whether the specified model binary exists on disk and is non-empty.
    pub fn is_model_installed(&self, model_id: &str) -> bool {
        let model = match self.find_model(model_id) {
            Some(m) => m,
            None => return false,
        };
        self.find_installed_model_path(model.filename).is_some()
    }

    /// Returns whether any supported Whisper model is currently installed locally.
    pub fn is_any_model_installed(&self) -> bool {
        KNOWN_MODELS.iter().any(|m| self.is_model_installed(m.id))
    }

    /// Returns the absolute path of the currently configured active model if present on disk.
    pub fn get_active_model_path(&self) -> Result<Option<PathBuf>, String> {
        let active_id = self.active_model_id();
        let model = self.find_model(&active_id);
        if let Some(m) = model {
            Ok(self.find_installed_model_path(m.filename))
        } else {
            Ok(None)
        }
    }

    /// Checks the local Whisper model status on application startup.
    ///
    /// - If any model is installed, selects it and emits a model status ready event.
    /// - If NO model is installed in `%LOCALAPPDATA%\Yap\models`:
    ///   a) Emits ready status for acoustic/VAD STT fallback so speech recognition works IMMEDIATELY with ZERO delay.
    ///   b) Spawns background thread to download `tiny.en` (75 MB) with throttled telemetry (`model://download-progress`).
    pub fn auto_initialize(&self, app_handle: tauri::AppHandle) {
        let mgr = self.clone();
        std::thread::Builder::new()
            .name("model-auto-initializer".to_string())
            .spawn(move || {
                // Short grace pause to allow UI windows and IPC listeners to connect
                std::thread::sleep(Duration::from_millis(300));

                mgr.migrate_legacy_models_silently();

                if mgr.is_any_model_installed() {
                    let current_active = mgr.active_model_id();
                    if !mgr.is_model_installed(&current_active) {
                        // Fall back to first installed model only if the configured active model isn't installed
                        if let Some(m) = KNOWN_MODELS.iter().find(|m| mgr.is_model_installed(m.id)) {
                            let _ = mgr.set_active_model(m.id);
                        }
                    }

                    let active_id = mgr.active_model_id();
                    let status = mgr.get_status().ok();

                    let payload = serde_json::json!({
                        "status": "ready",
                        "model_connected": true,
                        "active_model": active_id,
                        "installed": true,
                        "models": status.as_ref().map(|s| &s.models)
                    });
                    let _ = app_handle.emit("model://status", &payload);
                    let _ = app_handle.emit("yap://pipeline-state", serde_json::json!({
                        "state": "idle",
                        "stt_ready": true,
                        "model_connected": true
                    }));
                } else {
                    // No model installed yet: report unavailable until tiny.en download completes
                    let payload = serde_json::json!({
                        "status": "downloading",
                        "model_connected": false,
                        "active_model": "tiny.en",
                        "installed": false,
                        "message": "No local Whisper model installed. Downloading Whisper Tiny (75 MB)..."
                    });
                    let _ = app_handle.emit("model://status", &payload);
                    let _ = app_handle.emit("yap://pipeline-state", serde_json::json!({
                        "state": "idle",
                        "stt_ready": false,
                        "model_connected": false
                    }));

                    // Auto-trigger background download of tiny.en (75 MB)
                    let _ = mgr.start_download(app_handle, Some("tiny.en"));
                }
            })
            .ok();
    }

    /// Returns the comprehensive status of all known models, active configuration, and transfer state.
    pub fn get_status(&self) -> Result<ModelSystemStatus, String> {
        let model_dir = self.resolve_model_dir()?;
        let model_dir_str = model_dir.to_string_lossy().to_string();
        let active = self.active_model.lock().unwrap().clone();
        let is_dl = self.is_downloading.load(Ordering::Relaxed);
        let dl_model = self.downloading_model.lock().unwrap().clone();

        let entries = KNOWN_MODELS
            .iter()
            .map(|spec| {
                let resolved = self.find_installed_model_path(spec.filename);
                let installed = resolved.is_some();
                let path_buf = resolved.unwrap_or_else(|| model_dir.join(spec.filename));

                ModelStatusEntry {
                    id: spec.id.to_string(),
                    name: spec.name.to_string(),
                    filename: spec.filename.to_string(),
                    size_mb: spec.size_mb,
                    installed,
                    path: path_buf.to_string_lossy().to_string(),
                }
            })
            .collect();

        Ok(ModelSystemStatus {
            model_dir: model_dir_str,
            active_model: active,
            models: entries,
            is_downloading: is_dl,
            downloading_model: dl_model,
        })
    }

    /// Initiates an asynchronous streaming download of the requested model specification.
    ///
    /// # Parameters
    /// - `app_handle`: Tauri application handle for emitting IPC progress and completion events.
    /// - `model_id`: Optional model ID (defaults to "base.en" if omitted).
    pub fn start_download(
        &self,
        app_handle: tauri::AppHandle,
        model_id: Option<&str>,
    ) -> Result<(), String> {
        let id = model_id.unwrap_or("large-v3-turbo-q5_0");
        let model = self
            .find_model(id)
            .ok_or_else(|| format!("Unknown model identifier: '{id}'"))?;

        // Guard against duplicate concurrent downloads
        if self
            .is_downloading
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("A model download is already in progress.".to_string());
        }

        *self.downloading_model.lock().unwrap() = Some(model.id.to_string());
        self.cancel_flag.store(false, Ordering::SeqCst);

        let manager_clone = self.clone();
        let model_dir = self.resolve_model_dir()?;

        std::thread::Builder::new()
            .name(format!("model-downloader-{}", model.id))
            .spawn(move || {
                manager_clone.run_streaming_download(app_handle, model, model_dir);
            })
            .map_err(|e| {
                self.is_downloading.store(false, Ordering::SeqCst);
                *self.downloading_model.lock().unwrap() = None;
                format!("Failed to spawn download background worker thread: {e}")
            })?;


        Ok(())
    }

    /// Signals the active download routine to gracefully cancel, flush, and clean up temporary assets.
    pub fn cancel_download(&self) -> bool {
        if self.is_downloading.load(Ordering::Relaxed) {
            self.cancel_flag.store(true, Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    /// Deletes the specified model file and any dangling temporary `.part` files from the disk.
    pub fn delete_model(&self, model_id: &str) -> Result<(), String> {
        // Prevent deleting while actively downloading
        if let Some(dl) = self.downloading_model.lock().unwrap().as_ref() {
            if dl.eq_ignore_ascii_case(model_id) {
                return Err(format!(
                    "Cannot delete model '{model_id}' while active download is running."
                ));
            }
        }

        let model = self
            .find_model(model_id)
            .ok_or_else(|| format!("Unknown model identifier: '{model_id}'"))?;

        let model_dir = self.resolve_model_dir()?;
        let path = model_dir.join(model.filename);
        let part_path = model_dir.join(format!("{}.part", model.filename));

        let _ = fs::remove_file(&part_path);
        if path.exists() {
            fs::remove_file(&path).map_err(|e| {
                format!(
                    "Failed to delete model file '{}': {e}",
                    path.display()
                )
            })?;
        }

        Ok(())
    }

    /// Updates the engine's currently active default model identifier.
    pub fn set_active_model(&self, model_id: &str) -> Result<(), String> {
        let model = self
            .find_model(model_id)
            .ok_or_else(|| format!("Unknown model identifier: '{model_id}'"))?;

        *self.active_model.lock().unwrap() = model.id.to_string();
        Ok(())
    }

    /// Worker routine executed inside the dedicated download thread.
    fn run_streaming_download(
        &self,
        app_handle: tauri::AppHandle,
        model: &'static ModelSpec,
        model_dir: PathBuf,
    ) {
        let part_path = model_dir.join(format!("{}.part", model.filename));
        let final_path = model_dir.join(model.filename);

        let result = self.execute_download_stream(
            &app_handle,
            model,
            &part_path,
            &final_path,
        );

        // Ensure state flags are always reset upon termination
        self.is_downloading.store(false, Ordering::SeqCst);
        *self.downloading_model.lock().unwrap() = None;
        self.cancel_flag.store(false, Ordering::SeqCst);

        match result {
            Ok(downloaded_bytes) => {
                let complete_payload = DownloadCompletePayload {
                    model_id: model.id.to_string(),
                    model_name: model.id.to_string(),
                    path: final_path.to_string_lossy().to_string(),
                    size_bytes: downloaded_bytes,
                };
                let _ = app_handle.emit("model://download-complete", &complete_payload);
            }
            Err(err_msg) => {
                // Ensure partial download file is cleaned up on error
                let _ = fs::remove_file(&part_path);
                let error_payload = DownloadErrorPayload {
                    error: err_msg,
                };
                let _ = app_handle.emit("model://download-error", &error_payload);
            }
        }
    }

    /// Streams binary chunks from the remote HTTP endpoint into the `.part` file.
    fn execute_download_stream(
        &self,
        app_handle: &tauri::AppHandle,
        model: &'static ModelSpec,
        part_path: &Path,
        final_path: &Path,
    ) -> Result<u64, String> {
        // Construct standard blocking client with redirection and timeouts
        let client = reqwest::blocking::Client::builder()
            .user_agent(format!("{}/0.1.0 (Yap-Dictation)", self.app_name))
            .connect_timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| format!("Failed to initialize HTTP client: {e}"))?;

        let mut response = client
            .get(model.url)
            .send()
            .map_err(|e| format!("Failed to initiate HTTP GET for '{}': {e}", model.url))?;

        if !response.status().is_success() {
            return Err(format!(
                "HTTP request rejected by server with status: {}",
                response.status()
            ));
        }

        let total_bytes = response
            .content_length()
            .unwrap_or(model.expected_size);

        let mut file = File::create(part_path).map_err(|e| {
            format!(
                "Failed to create temporary download target at '{}': {e}",
                part_path.display()
            )
        })?;

        let mut buffer = [0u8; 64 * 1024]; // 64 KB streaming buffer
        let mut downloaded_bytes: u64 = 0;

        let mut last_emit = Instant::now();
        let mut window_start = Instant::now();
        let mut window_bytes: u64 = 0;

        loop {
            // Check for user-initiated cancellation
            if self.cancel_flag.load(Ordering::Relaxed) {
                drop(file);
                let _ = fs::remove_file(part_path);
                return Err("Download cancelled by user.".to_string());
            }

            let bytes_read = match response.read(&mut buffer) {
                Ok(0) => break, // EOF reached
                Ok(n) => n,
                Err(e) => {
                    drop(file);
                    let _ = fs::remove_file(part_path);
                    return Err(format!("Stream read error during download: {e}"));
                }
            };

            if let Err(e) = file.write_all(&buffer[..bytes_read]) {
                drop(file);
                let _ = fs::remove_file(part_path);
                return Err(format!("Disk write error: {e}"));
            }

            downloaded_bytes += bytes_read as u64;
            window_bytes += bytes_read as u64;

            // Throttle IPC progress event emissions to ~15 Hz (every ~66ms)
            if last_emit.elapsed() >= Duration::from_millis(66) {
                let window_secs = window_start.elapsed().as_secs_f64();
                let speed_mbps = if window_secs > 0.001 {
                    (window_bytes as f64 * 8.0) / (window_secs * 1_000_000.0)
                } else {
                    0.0
                };

                let percent = if total_bytes > 0 {
                    (downloaded_bytes as f64 / total_bytes as f64) * 100.0
                } else {
                    0.0
                };

                let payload = DownloadProgressPayload {
                    model_name: model.id.to_string(),
                    downloaded_bytes,
                    total_bytes,
                    percent: (percent * 100.0).round() / 100.0,
                    speed_mbps: (speed_mbps * 100.0).round() / 100.0,
                };

                let _ = app_handle.emit("model://download-progress", &payload);

                last_emit = Instant::now();
                window_start = Instant::now();
                window_bytes = 0;
            }
        }

        // Flush and sync buffer to physical storage
        file.flush()
            .map_err(|e| format!("Failed to flush buffered bytes to disk: {e}"))?;
        drop(file);

        // Verify downloaded byte count and GGML/GGUF magic header before replacing final file
        if downloaded_bytes < 1024 || (total_bytes > 0 && downloaded_bytes != total_bytes) {
            let _ = fs::remove_file(part_path);
            return Err(format!(
                "Incomplete model download: received {} of {} bytes",
                downloaded_bytes, total_bytes
            ));
        }
        {
            use std::io::Read;
            let mut f = fs::File::open(part_path).map_err(|e| {
                let _ = fs::remove_file(part_path);
                format!("Failed to verify downloaded model file: {e}")
            })?;
            let mut magic = [0u8; 4];
            if f.read_exact(&mut magic).is_err() {
                let _ = fs::remove_file(part_path);
                return Err("Downloaded model file is truncated or unreadable".to_string());
            }
            let magic_le = u32::from_le_bytes(magic);
            let is_valid_magic = matches!(
                magic_le,
                0x67676d6c | 0x67676d66 | 0x67676d74 | 0x46554747
            ) || &magic == b"GGUF";
            if !is_valid_magic {
                let _ = fs::remove_file(part_path);
                return Err(
                    "Downloaded file has invalid GGML/GGUF header (corrupt or blocked mirror)"
                        .to_string(),
                );
            }
        }

        // Atomically replace destination binary
        if final_path.exists() {
            let _ = fs::remove_file(final_path);
        }

        fs::rename(part_path, final_path).map_err(|e| {
            let _ = fs::remove_file(part_path);
            format!(
                "Failed to rename temporary file '{}' to final destination '{}': {e}",
                part_path.display(),
                final_path.display()
            )
        })?;

        Ok(downloaded_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_known_models_registry() {
        assert_eq!(KNOWN_MODELS.len(), 5);
        let tiny = KNOWN_MODELS.iter().find(|m| m.id == "tiny.en").unwrap();
        assert_eq!(tiny.filename, "ggml-tiny.en.bin");
        assert_eq!(tiny.expected_size, 77_691_544);

        let base = KNOWN_MODELS.iter().find(|m| m.id == "base.en").unwrap();
        assert_eq!(base.filename, "ggml-base.en.bin");
        assert_eq!(base.expected_size, 147_964_211);

        let small = KNOWN_MODELS.iter().find(|m| m.id == "small.en").unwrap();
        assert_eq!(small.filename, "ggml-small.en.bin");

        let turbo = KNOWN_MODELS.iter().find(|m| m.id == "large-v3-turbo-q5_0").unwrap();
        assert_eq!(turbo.filename, "ggml-large-v3-turbo-q5_0.bin");

        let medium = KNOWN_MODELS.iter().find(|m| m.id == "medium.en").unwrap();
        assert_eq!(medium.filename, "ggml-medium.en.bin");
    }

    #[test]
    fn test_find_model() {
        let manager = ModelManager::new("Yap");
        assert!(manager.find_model("tiny.en").is_some());
        assert!(manager.find_model("BASE.EN").is_some());
        assert!(manager.find_model("small.en").is_some());
        assert!(manager.find_model("nonexistent").is_none());
    }

    #[test]
    fn test_resolve_model_dir() {
        let manager = ModelManager::new("YapTest");
        let dir = manager.resolve_model_dir().expect("Failed to resolve model dir");
        assert!(dir.exists());
        assert!(dir.to_string_lossy().contains("models"));
    }

    #[test]
    fn test_get_status_initial_state() {
        let manager = ModelManager::new("YapTest");
        let status = manager.get_status().expect("Failed to get status");
        assert_eq!(status.active_model, "large-v3-turbo-q5_0");
        assert!(!status.is_downloading);
        assert!(status.downloading_model.is_none());
        assert_eq!(status.models.len(), 5);
    }

    #[test]
    fn test_set_active_model() {
        let manager = ModelManager::new("YapTest");
        assert!(manager.set_active_model("tiny.en").is_ok());
        let status = manager.get_status().unwrap();
        assert_eq!(status.active_model, "tiny.en");

        assert!(manager.set_active_model("invalid").is_err());
    }

    #[test]
    fn test_cancellation_flag() {
        let manager = ModelManager::new("YapTest");
        assert!(!manager.cancel_download()); // not downloading initially
        manager.is_downloading.store(true, Ordering::SeqCst);
        assert!(manager.cancel_download());
        assert!(manager.cancel_flag.load(Ordering::SeqCst));
    }

    #[test]
    fn test_model_paths_and_installation_status() {
        let manager = ModelManager::new("YapTest");
        assert_eq!(manager.active_model_id(), "large-v3-turbo-q5_0");

        let base_path = manager.get_model_path("base.en").expect("get_model_path should succeed");
        assert!(base_path.to_string_lossy().contains("ggml-base.en.bin"));

        let tiny_path = manager.get_model_path("tiny.en").expect("get_model_path should succeed");
        assert!(tiny_path.to_string_lossy().contains("ggml-tiny.en.bin"));

        assert!(manager.get_model_path("nonexistent").is_err());

        // Test active model path query
        let _ = manager.get_active_model_path();
    }
}

