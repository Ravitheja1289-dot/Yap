//! # Storage Command Handlers & Adapters
//!
//! Exposes Tauri IPC command handlers for local persistence:
//! - Transcription history querying, storage, deletion, starring, and clearing.
//! - Custom vocabulary and snippet macro dictionary management.
//! - User settings configuration persistence.

use crate::storage_manager::{DictionaryItem, HistoryItem, Settings, StorageManager};

/// Tauri Command: Retrieves all saved transcription history records.
///
/// # Arguments
/// * `storage` - Managed Tauri state containing [`StorageManager`].
///
/// # Returns
/// * `Ok(Vec<HistoryItem>)` containing history items sorted newest first.
#[tauri::command]
pub fn get_history(
    storage: tauri::State<StorageManager>,
) -> Result<Vec<HistoryItem>, String> {
    Ok(storage.get_history())
}

/// Tauri Command: Persists a completed transcription item to local disk.
///
/// # Arguments
/// * `storage` - Managed Tauri state containing [`StorageManager`].
/// * `item` - The transcription item payload to save.
///
/// # Returns
/// * `Ok(())` on successful persistence.
#[tauri::command]
pub fn save_history_item(
    storage: tauri::State<StorageManager>,
    item: HistoryItem,
) -> Result<(), String> {
    storage.save_history_item(item);
    Ok(())
}

/// Tauri Command: Removes a transcription history item by ID.
///
/// # Arguments
/// * `storage` - Managed Tauri state containing [`StorageManager`].
/// * `id` - Unique identifier of the transcription item to remove.
///
/// # Returns
/// * `Ok(())` on successful deletion.
#[tauri::command]
pub fn delete_history_item(
    storage: tauri::State<StorageManager>,
    id: String,
) -> Result<(), String> {
    storage.delete_history_item(&id);
    Ok(())
}

/// Tauri Command: Toggles the starred/bookmarked status of a history item.
///
/// # Arguments
/// * `storage` - Managed Tauri state containing [`StorageManager`].
/// * `id` - Unique identifier of the transcription item to toggle.
///
/// # Returns
/// * `Ok(bool)` representing the updated starred state (`true` if starred).
#[tauri::command]
pub fn toggle_star_history_item(
    storage: tauri::State<StorageManager>,
    id: String,
) -> Result<bool, String> {
    Ok(storage.toggle_star_history_item(&id))
}

/// Tauri Command: Clears all transcription history items from memory and disk.
///
/// # Arguments
/// * `storage` - Managed Tauri state containing [`StorageManager`].
///
/// # Returns
/// * `Ok(())` on successful clearance.
#[tauri::command]
pub fn clear_history(
    storage: tauri::State<StorageManager>,
) -> Result<(), String> {
    storage.clear_history();
    Ok(())
}

/// Tauri Command: Retrieves custom vocabulary words and snippet macro expansions.
///
/// # Arguments
/// * `storage` - Managed Tauri state containing [`StorageManager`].
///
/// # Returns
/// * `Ok(Vec<DictionaryItem>)` containing dictionary entries.
#[tauri::command]
pub fn get_dictionary(
    storage: tauri::State<StorageManager>,
) -> Result<Vec<DictionaryItem>, String> {
    Ok(storage.get_dictionary())
}

/// Tauri Command: Adds or updates a custom vocabulary word or snippet expansion.
///
/// # Arguments
/// * `storage` - Managed Tauri state containing [`StorageManager`].
/// * `word` - Spoken word, trigger token, or phrase.
/// * `replacement` - Polished replacement or macro snippet expansion.
///
/// # Returns
/// * `Ok(())` on successful persistence.
#[tauri::command]
pub fn save_dictionary_word(
    storage: tauri::State<StorageManager>,
    word: String,
    replacement: String,
) -> Result<(), String> {
    storage.save_dictionary_word(&word, &replacement);
    Ok(())
}

/// Tauri Command: Removes a custom vocabulary word or snippet expansion.
///
/// # Arguments
/// * `storage` - Managed Tauri state containing [`StorageManager`].
/// * `word` - Word trigger or item ID to remove.
///
/// # Returns
/// * `Ok(())` on successful deletion.
#[tauri::command]
pub fn delete_dictionary_word(
    storage: tauri::State<StorageManager>,
    word: String,
) -> Result<(), String> {
    storage.delete_dictionary_word(&word);
    Ok(())
}

/// Tauri Command: Retrieves user configuration and preference settings.
///
/// # Arguments
/// * `storage` - Managed Tauri state containing [`StorageManager`].
///
/// # Returns
/// * `Ok(Settings)` describing user preferences.
#[tauri::command]
pub fn get_settings(
    storage: tauri::State<StorageManager>,
) -> Result<Settings, String> {
    Ok(storage.get_settings())
}

/// Tauri Command: Persists updated user configuration and preferences to disk.
///
/// # Arguments
/// * `storage` - Managed Tauri state containing [`StorageManager`].
/// * `settings` - Updated configuration payload.
///
/// # Returns
/// * `Ok(())` on successful persistence.
#[tauri::command]
pub fn save_settings(
    app: tauri::AppHandle,
    storage: tauri::State<StorageManager>,
    coordinator: tauri::State<crate::DictationCoordinator>,
    settings: Settings,
) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;

    let mode = yap_core::DictationMode::from_str(&settings.active_mode);
    coordinator.set_mode(mode);

    let autolaunch = app.autolaunch();
    let autostart_res = if settings.launch_on_startup {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };
    if let Err(e) = autostart_res {
        eprintln!("[Autostart] Failed to update startup registration: {e}");
    }

    storage.save_settings(settings);
    Ok(())
}
