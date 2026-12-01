//! # Auto-Updater Command Handlers
//!
//! Checks GitHub Releases (`latest.json`) via `tauri-plugin-updater` and lets
//! the user explicitly trigger download, installation, and restart.

use serde::Serialize;
use tauri_plugin_updater::UpdaterExt;

/// Metadata about an available application update.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    /// SemVer version string of the new release.
    pub version: String,
    /// Optional release notes from GitHub Releases.
    pub body: Option<String>,
}

/// Tauri Command: Checks whether a newer release is available.
#[tauri::command]
pub async fn check_for_update(app: tauri::AppHandle) -> Result<Option<UpdateInfo>, String> {
    let updater = app
        .updater()
        .map_err(|e| format!("Updater unavailable: {e}"))?;

    match updater.check().await {
        Ok(Some(update)) => Ok(Some(UpdateInfo {
            version: update.version,
            body: update.body,
        })),
        Ok(None) => Ok(None),
        Err(e) => Err(format!("Failed to check for updates: {e}")),
    }
}

/// Tauri Command: Downloads, installs, and restarts into the latest release.
#[tauri::command]
pub async fn install_update(app: tauri::AppHandle) -> Result<(), String> {
    let updater = app
        .updater()
        .map_err(|e| format!("Updater unavailable: {e}"))?;

    let update = updater
        .check()
        .await
        .map_err(|e| format!("Failed to check for updates: {e}"))?
        .ok_or_else(|| "No update available".to_string())?;

    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| format!("Failed to install update: {e}"))?;

    app.restart();
}
