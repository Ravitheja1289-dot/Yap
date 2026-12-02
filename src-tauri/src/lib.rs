//! # Yap Desktop Application Shell
//!
//! Clean architecture composition root for Yap Tauri desktop runtime:
//! - Configures managed states including [`model_manager::ModelManager`] and [`storage_manager::StorageManager`].
//! - Initializes window lifecycle hooks and native Win32 `WS_EX_NOACTIVATE` overlays.
//! - Hosts native system tray icon eliminating ghost background process state.
//! - Registers decoupled command ports and adapters.

pub mod commands;
pub mod dictation_coordinator;
pub mod model_manager;
pub mod storage_manager;
pub mod tray;

pub use commands::window::{apply_noactivate_styles, position_hud_on_active_monitor};
pub use dictation_coordinator::DictationCoordinator;
pub use model_manager::ModelManager;
pub use storage_manager::StorageManager;

use tauri::{Emitter, Manager};
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;
use tauri_plugin_updater::UpdaterExt;

const SINGLE_INSTANCE_MUTEX_NAME: &str = "Local\\YapVoiceDictationSingleInstanceMutex";

/// RAII guard holding the OS-level single-instance mutex for the lifetime of the app.
#[cfg(target_os = "windows")]
struct SingleInstanceGuard(windows::Win32::Foundation::HANDLE);

#[cfg(target_os = "windows")]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
struct SingleInstanceGuard;

/// Attempts to acquire a named OS-level single-instance mutex.
///
/// Returns `Ok(guard)` if this is the primary instance, or `Err(())` if another
/// instance of Yap already holds the mutex.
#[cfg(target_os = "windows")]
fn try_acquire_single_instance_guard(mutex_name: &str) -> Result<SingleInstanceGuard, ()> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;

    let wide: Vec<u16> = mutex_name.encode_utf16().chain(std::iter::once(0)).collect();
    let handle = unsafe { CreateMutexW(None, false, PCWSTR(wide.as_ptr())) };
    match handle {
        Ok(h) => {
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                unsafe {
                    let _ = CloseHandle(h);
                }
                Err(())
            } else {
                Ok(SingleInstanceGuard(h))
            }
        }
        Err(_) => Ok(SingleInstanceGuard(windows::Win32::Foundation::HANDLE::default())),
    }
}

#[cfg(not(target_os = "windows"))]
fn try_acquire_single_instance_guard(_mutex_name: &str) -> Result<SingleInstanceGuard, ()> {
    Ok(SingleInstanceGuard)
}

/// Displays a native warning dialog when the user launches Yap while an instance is already running.
#[cfg(target_os = "windows")]
fn show_already_running_warning() {
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST,
    };

    unsafe {
        MessageBoxW(
            None,
            w!("Yap is already running in the background (check your system tray or floating widget).\n\nThis new launch was stopped to prevent duplicate widgets."),
            w!("Yap Already Running"),
            MB_OK | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND,
        );
    }
}

#[cfg(not(target_os = "windows"))]
fn show_already_running_warning() {
    eprintln!("[SingleInstance] Yap is already running; aborting duplicate launch.");
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _instance_guard = match try_acquire_single_instance_guard(SINGLE_INSTANCE_MUTEX_NAME) {
        Ok(guard) => guard,
        Err(()) => {
            eprintln!("[SingleInstance] Yap is already running; showing warning and exiting.");
            show_already_running_warning();
            return;
        }
    };

    let storage_dir = StorageManager::resolve_storage_dir("Yap");
    let is_first_run =
        !storage_dir.join("yap.sqlite").exists() && !storage_dir.join("settings.json").exists();
    let storage_manager = StorageManager::with_dir(storage_dir);
    let initial_settings = storage_manager.get_settings();
    let initial_launch_on_startup = initial_settings.launch_on_startup;
    let model_manager = ModelManager::with_active_model("Yap", &initial_settings.ai_model);
    let model_manager_setup = model_manager.clone();
    let dictation_coordinator = DictationCoordinator::new();
    dictation_coordinator.set_mode(yap_core::DictationMode::from_str(&initial_settings.active_mode));
    let coordinator_setup = dictation_coordinator.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // Focus the existing Studio window if the user launches Yap a second time
            let _ = commands::window::open_main_window(app.clone());
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(model_manager)
        .manage(storage_manager)
        .manage(dictation_coordinator)
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .setup(move |app| {
            // 0. Sync Windows autostart registration with persisted user setting
            let autolaunch = app.autolaunch();
            if initial_launch_on_startup {
                if let Err(e) = autolaunch.enable() {
                    eprintln!("[Autostart] Failed to enable autostart: {e}");
                }
            } else if matches!(autolaunch.is_enabled(), Ok(true)) {
                if let Err(e) = autolaunch.disable() {
                    eprintln!("[Autostart] Failed to disable autostart: {e}");
                }
            }
            let initial_settings = app
                .try_state::<StorageManager>()
                .map(|s| s.get_settings())
                .unwrap_or_default();

            // 1. Initialize native system tray icon and menu
            if let Err(e) = tray::setup_tray(&app.handle().clone()) {
                eprintln!("[Tray] Failed to setup system tray icon: {e}");
            }

            // 2. Configure the widget overlay window with non-activating styles and active monitor positioning
            if let Some(widget) = app.get_webview_window("widget") {
                #[cfg(target_os = "windows")]
                {
                    if let Ok(tauri_hwnd) = widget.hwnd() {
                        let hwnd = windows::Win32::Foundation::HWND(tauri_hwnd.0 as *mut _);
                        commands::window::apply_noactivate_styles(hwnd, initial_settings.widget_always_on_top);
                        commands::window::position_hud_on_active_monitor(hwnd, initial_settings.widget_always_on_top);
                    }
                }
                if let Some(icon) = app.default_window_icon() {
                    let _ = widget.set_icon(icon.clone());
                }
                // Show the sleek Yap floating widget immediately upon startup without stealing focus
                let _ = commands::window::show_hud_noactivate(widget);
            }
            commands::window::apply_always_on_top(&app.handle().clone(), initial_settings.widget_always_on_top);

            // 3. Open Studio on first run so new users see onboarding; otherwise keep hidden in tray
            if let Some(main_win) = app.get_webview_window("main") {
                if let Some(icon) = app.default_window_icon() {
                    let _ = main_win.set_icon(icon.clone());
                }
                if is_first_run {
                    let _ = main_win.show();
                    let _ = main_win.set_focus();
                } else {
                    let _ = main_win.hide();
                }
            }

            // 4. Connect and auto-initialize the STT model & acoustic fallback
            model_manager_setup.auto_initialize(app.handle().clone());

            // 5. Start native low-level Windows keyboard hook coordinator with persisted settings
            coordinator_setup.apply_settings(&initial_settings);
            coordinator_setup.start(app.handle().clone());

            // 6. Check GitHub Releases for app updates in the background and notify UI
            let update_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Ok(updater) = update_handle.updater() {
                    match updater.check().await {
                        Ok(Some(update)) => {
                            let _ = update_handle.emit(
                                "yap://update_available",
                                commands::updater::UpdateInfo {
                                    version: update.version,
                                    body: update.body,
                                },
                            );
                        }
                        Ok(None) => {}
                        Err(e) => {
                            eprintln!("[Updater] Update check skipped/failed: {e}");
                        }
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::dictation::get_engine_status,
            commands::dictation::get_audio_devices,
            commands::dictation::run_command_transform,
            commands::window::show_hud_noactivate,
            commands::window::show_hud,
            commands::window::hide_hud,
            commands::window::position_hud,
            commands::window::minimize_window,
            commands::window::toggle_maximize_window,
            commands::window::toggle_fullscreen,
            commands::window::close_window,
            commands::window::open_main_window,
            commands::model::get_model_status,
            commands::model::start_model_download,
            commands::model::cancel_model_download,
            commands::model::delete_model,
            commands::model::set_active_model,
            commands::dictation::inject_text,
            commands::dictation::start_dictation,
            commands::dictation::stop_dictation,
            commands::dictation::toggle_dictation,
            commands::dictation::set_dictation_mode,
            commands::dictation::complete_transcription,
            commands::window::toggle_widget,
            commands::storage::get_history,
            commands::storage::save_history_item,
            commands::storage::delete_history_item,
            commands::storage::toggle_star_history_item,
            commands::storage::toggle_revert_ai_history_item,
            commands::storage::clear_history,
            commands::storage::get_dictionary,
            commands::storage::save_dictionary_word,
            commands::storage::delete_dictionary_word,
            commands::storage::get_settings,
            commands::storage::save_settings,
            commands::storage::get_notes,
            commands::storage::save_note,
            commands::storage::delete_note,
            commands::updater::check_for_update,
            commands::updater::install_update
        ])
        .run(tauri::generate_context!())
        .expect("error while running yap application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_single_instance_mutex_blocks_duplicate_until_dropped() {
        let name = format!("Local\\YapSingleInstanceUnitTest_{}", std::process::id());
        let first = try_acquire_single_instance_guard(&name);
        assert!(first.is_ok(), "Primary instance must acquire mutex");

        let second = try_acquire_single_instance_guard(&name);
        assert!(second.is_err(), "Duplicate instance must be rejected while held");

        drop(first);

        let third = try_acquire_single_instance_guard(&name);
        assert!(third.is_ok(), "Mutex must be re-acquirable after primary guard drops");
    }
}
