//! # Dictation Command Handlers & Adapters
//!
//! Provides Tauri command handlers for speech dictation lifecycle events,
//! engine status reporting, dictation mode synchronization, and direct
//! foreground text injection via Win32.

use crate::dictation_coordinator::DictationCoordinator;
use crate::model_manager::ModelManager;
use crate::storage_manager::StorageManager;
use tauri::Manager;
use yap_core::DictationMode;

/// Builds the engine status JSON payload from live coordinator and model state.
pub fn build_engine_status_payload(
    model_connected: bool,
    active_model_name: &str,
    active_model_id: &str,
) -> serde_json::Value {
    let stt_status = if model_connected { "ready" } else { "no_model" };
    serde_json::json!({
        "status": "ready",
        "stt_status": stt_status,
        "model_connected": model_connected,
        "hotkey": "Caps Lock (Hold >250ms)",
        "model": active_model_name,
        "active_model": active_model_id,
        "memory_tier": "Local-First Low-Latency",
        "window_mode": "WS_EX_NOACTIVATE | SW_SHOWNA",
        "pipeline": "WASAPI 16kHz PCM -> Whisper GGML -> Tier1 Normalizer -> Win32 SendInput",
        "vad_silence_threshold_ms": 250
    })
}

/// Tauri Command: Returns engine operational status and active configuration metadata.
///
/// Reports live Whisper GGML model connection status (`model_connected`),
/// active model name, configured hotkeys, and pipeline telemetry.
///
/// # Returns
/// * `Ok(serde_json::Value)` containing configuration and telemetry payload.
#[tauri::command]
pub fn get_engine_status(
    app: tauri::AppHandle,
    coordinator: tauri::State<DictationCoordinator>,
    model_manager: tauri::State<ModelManager>,
    storage: tauri::State<StorageManager>,
) -> Result<serde_json::Value, String> {
    let model_connected = coordinator.is_model_loaded();
    let active_id = model_manager.active_model_id();
    let active_model_name = coordinator
        .loaded_model_name()
        .or_else(|| {
            model_manager
                .find_model(&active_id)
                .map(|m| m.name.to_string())
        })
        .unwrap_or_else(|| "No Whisper model loaded".to_string());

    let settings = storage.get_settings();
    let mut payload = build_engine_status_payload(model_connected, &active_model_name, &active_id);
    let widget_visible = app
        .get_webview_window("widget")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    if let Some(obj) = payload.as_object_mut() {
        obj.insert("widget_visible".to_string(), serde_json::json!(widget_visible));
        obj.insert("hotkey".to_string(), serde_json::json!(settings.hotkey));
        obj.insert(
            "audio_device".to_string(),
            serde_json::json!(settings.audio_device),
        );
        obj.insert(
            "silence_threshold".to_string(),
            serde_json::json!(settings.silence_threshold),
        );
        obj.insert(
            "auto_paste".to_string(),
            serde_json::json!(settings.auto_paste),
        );
        obj.insert(
            "dropped_key_events".to_string(),
            serde_json::json!(yap_hotkey::global_dropped_events_count()),
        );
    }

    Ok(payload)
}

/// Tauri Command: Lists available WASAPI audio input device names on this machine.
#[tauri::command]
pub fn get_audio_devices() -> Result<Vec<String>, String> {
    Ok(yap_audio::enumerate_input_devices())
}

/// Tauri Command: Applies a 100% local Command/Transform operation (`LocalCommandEngine`)
/// to selected text or standalone dictated prompt (deterministic rules + optional loopback SLM only).
#[tauri::command]
pub fn run_command_transform(
    text: String,
    instruction: String,
    storage: tauri::State<StorageManager>,
) -> Result<serde_json::Value, String> {
    let settings = storage.get_settings();
    let slm_cfg = settings
        .local_llm_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|url| yap_postprocess::LocalSlmConfig {
            host_port: url
                .trim_start_matches("http://")
                .trim_start_matches("https://")
                .trim_end_matches('/')
                .to_string(),
            enabled: true,
            ..Default::default()
        })
        .unwrap_or_default();

    let engine = yap_postprocess::LocalCommandEngine::new(slm_cfg);
    let selected = if text.trim().is_empty() {
        None
    } else {
        Some(text.as_str())
    };
    let result = engine.execute(&instruction, selected, yap_postprocess::ContextProfile::General);
    Ok(serde_json::json!({
        "output": result.text,
        "usedLocalSlm": result.used_local_slm,
        "kind": format!("{:?}", result.kind),
    }))
}

/// Tauri Command: Synchronizes the active dictation formatting mode from the UI
/// to [`DictationCoordinator`] and persists it to [`StorageManager`].
///
/// # Arguments
/// * `mode` - Mode string (`"AUTO_POLISH"`, `"RAW"`, `"CODE"`, or `"FORMAL"`).
/// * `coordinator` - Managed [`DictationCoordinator`].
/// * `storage` - Managed [`StorageManager`].
#[tauri::command]
pub fn set_dictation_mode(
    mode: String,
    coordinator: tauri::State<DictationCoordinator>,
    storage: tauri::State<StorageManager>,
) -> Result<(), String> {
    let parsed = DictationMode::from_str(&mode);
    coordinator.set_mode(parsed);

    let normalized_str = match parsed {
        DictationMode::AutoPolish => "AUTO_POLISH",
        DictationMode::Raw => "RAW",
        DictationMode::Code => "CODE",
        DictationMode::Formal => "FORMAL",
    };

    let mut settings = storage.get_settings();
    settings.active_mode = normalized_str.to_string();
    storage.save_settings(settings);

    Ok(())
}

/// Tauri Command: Directly injects text into the foreground window using Win32 SendInput or isolated clipboard.
///
/// Detects active window context to select the optimal text synthesis pathway:
/// - Fast SendInput with native Unicode key events for standard text areas.
/// - Context-aware clipboard fallback for terminals or virtual machine windows.
///
/// # Arguments
/// * `text` - The normalized transcription string to inject.
///
/// # Returns
/// * `Ok(())` on successful key injection.
/// * `Err(String)` if injection fails.
#[tauri::command]
pub fn inject_text(text: String) -> Result<(), String> {
    if let Ok(ctx) = yap_context::ActiveWindowDetector::capture_current() {
        yap_injector::TextInjector::inject(&text, &ctx).map_err(|e| e.to_string())
    } else {
        yap_injector::TextInjector::inject_direct_unicode(&text).map_err(|e| e.to_string())
    }
}

/// Tauri Command: Signals dictation recording start.
///
/// Dispatches `yap://pipeline-state` event indicating `listening` state.
///
/// # Arguments
/// * `app` - Tauri application handle used to broadcast IPC events.
/// * `coordinator` - Managed [`DictationCoordinator`].
#[tauri::command]
pub fn start_dictation(
    app: tauri::AppHandle,
    coordinator: tauri::State<DictationCoordinator>,
) -> Result<(), String> {
    coordinator.trigger_start(&app);
    Ok(())
}

/// Tauri Command: Signals dictation recording stop and processing.
///
/// Dispatches `yap://pipeline-state` event indicating `processing` state.
///
/// # Arguments
/// * `app` - Tauri application handle used to broadcast IPC events.
/// * `coordinator` - Managed [`DictationCoordinator`].
#[tauri::command]
pub fn stop_dictation(
    app: tauri::AppHandle,
    coordinator: tauri::State<DictationCoordinator>,
) -> Result<(), String> {
    coordinator.trigger_stop(&app);
    Ok(())
}

/// Tauri Command: Toggles dictation state.
///
/// Dispatches `yap://toggle-dictation` event.
///
/// # Arguments
/// * `app` - Tauri application handle used to broadcast IPC events.
/// * `coordinator` - Managed [`DictationCoordinator`].
#[tauri::command]
pub fn toggle_dictation(
    app: tauri::AppHandle,
    coordinator: tauri::State<DictationCoordinator>,
) -> Result<(), String> {
    coordinator.trigger_toggle(&app);
    Ok(())
}

/// Tauri Command: Completes speech inference and initiates text injection.
///
/// Dispatches postprocessing and text injection into the preserved target window context.
///
/// # Arguments
/// * `app` - Tauri application handle used to broadcast IPC events.
/// * `coordinator` - Managed [`DictationCoordinator`].
/// * `raw_text` - The raw transcribed text produced by the speech-to-text inference engine.
#[tauri::command]
pub fn complete_transcription(
    app: tauri::AppHandle,
    coordinator: tauri::State<DictationCoordinator>,
    raw_text: String,
) -> Result<(), String> {
    coordinator.complete_transcription(&app, raw_text);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_engine_status_payload() {
        let status = build_engine_status_payload(true, "Whisper Tiny (English)", "tiny.en");
        assert_eq!(status["status"], "ready");
        assert_eq!(status["stt_status"], "ready");
        assert_eq!(status["model_connected"], true);
        assert_eq!(status["model"], "Whisper Tiny (English)");
        assert_eq!(status["active_model"], "tiny.en");
        assert_eq!(status["hotkey"], "Caps Lock (Hold >250ms)");
        assert_eq!(status["memory_tier"], "Local-First Low-Latency");

        let disconnected = build_engine_status_payload(false, "No Whisper model loaded", "base.en");
        assert_eq!(disconnected["stt_status"], "no_model");
        assert_eq!(disconnected["model_connected"], false);
    }
}
