//! # Model Management Command Handlers & Adapters
//!
//! Exposes Tauri IPC command handlers for local Whisper speech-to-text models:
//! - Polling system status and availability across disk and runtime.
//! - Streaming chunked downloads with progress reporting.
//! - Cooperative cancellation of active downloads.
//! - Model artifact deletion and cleanup.

use crate::model_manager::{ModelManager, ModelSystemStatus};

/// Tauri Command: Retrieves detailed status and local availability of all supported speech models.
///
/// Returns registry metadata, download state, active model selection, and memory usage.
///
/// # Arguments
/// * `state` - Managed Tauri state containing the singleton [`ModelManager`].
///
/// # Returns
/// * `Ok(ModelSystemStatus)` describing the current model fleet.
/// * `Err(String)` if status retrieval fails.
#[tauri::command]
pub fn get_model_status(
    state: tauri::State<ModelManager>,
) -> Result<ModelSystemStatus, String> {
    state.get_status()
}

/// Tauri Command: Initiates asynchronous streaming download of the specified Whisper model.
///
/// Spawns a background task that streams model weights to a temporary `.part` file,
/// emitting `yap://model-progress` events at throttled intervals, and atomically moves
/// the file to its destination upon checksum / size validation.
///
/// # Arguments
/// * `app` - Tauri application handle used to dispatch download progress events.
/// * `state` - Managed Tauri state containing [`ModelManager`].
/// * `model_id` - Optional model identifier (defaults to standard base model if omitted).
///
/// # Returns
/// * `Ok(())` if the download was successfully initiated.
/// * `Err(String)` if a download is already in progress or initialization fails.
#[tauri::command]
pub fn start_model_download(
    app: tauri::AppHandle,
    state: tauri::State<ModelManager>,
    model_id: Option<String>,
) -> Result<(), String> {
    state.start_download(app, model_id.as_deref())
}

/// Tauri Command: Signals cancellation for any in-flight model download.
///
/// Cooperatively sets the atomic cancellation flag, prompting the streaming worker
/// to terminate early and clean up incomplete partial download files.
///
/// # Arguments
/// * `state` - Managed Tauri state containing [`ModelManager`].
///
/// # Returns
/// * `Ok(true)` if a download was actively running and cancellation was signaled.
/// * `Ok(false)` if no download was in progress.
#[tauri::command]
pub fn cancel_model_download(state: tauri::State<ModelManager>) -> Result<bool, String> {
    Ok(state.cancel_download())
}

/// Tauri Command: Removes a model file and its partial temporary artifacts from local storage.
///
/// # Arguments
/// * `state` - Managed Tauri state containing [`ModelManager`].
/// * `model_id` - Identifier of the model to purge from local storage.
///
/// # Returns
/// * `Ok(())` on successful deletion.
/// * `Err(String)` if the model is active, downloading, or deletion fails.
#[tauri::command]
pub fn delete_model(
    state: tauri::State<ModelManager>,
    model_id: String,
) -> Result<(), String> {
    state.delete_model(&model_id)
}

/// Tauri Command: Sets the active Whisper speech-to-text model identifier.
///
/// # Arguments
/// * `state` - Managed Tauri state containing [`ModelManager`].
/// * `model_id` - Identifier of the model to select (e.g. "base.en", "tiny.en").
///
/// # Returns
/// * `Ok(())` on successful selection.
/// * `Err(String)` if model identifier is invalid.
#[tauri::command]
pub fn set_active_model(
    state: tauri::State<ModelManager>,
    coordinator: tauri::State<crate::DictationCoordinator>,
    model_id: String,
) -> Result<(), String> {
    state.set_active_model(&model_id)?;
    if let Ok(Some(path)) = state.get_active_model_path() {
        let _ = coordinator.reload_model(&path);
    }
    Ok(())
}
