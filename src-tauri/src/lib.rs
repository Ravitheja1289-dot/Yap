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

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let model_manager = ModelManager::new("Yap");
    let model_manager_setup = model_manager.clone();
    let storage_manager = StorageManager::new("Yap");
    let dictation_coordinator = DictationCoordinator::new();
    let coordinator_setup = dictation_coordinator.clone();

    tauri::Builder::default()
        .manage(model_manager)
        .manage(storage_manager)
        .manage(dictation_coordinator)
        .setup(move |app| {
            // 1. Initialize native system tray icon and menu
            if let Err(e) = tray::setup_tray(&app.handle().clone()) {
                eprintln!("[Tray] Failed to setup system tray icon: {e}");
            }

            // 2. Configure the widget overlay window with non-activating topmost styles and active monitor positioning
            if let Some(widget) = app.get_webview_window("widget") {
                #[cfg(target_os = "windows")]
                {
                    if let Ok(tauri_hwnd) = widget.hwnd() {
                        let hwnd = windows::Win32::Foundation::HWND(tauri_hwnd.0 as *mut _);
                        commands::window::apply_noactivate_styles(hwnd);
                        commands::window::position_hud_on_active_monitor(hwnd);
                    }
                }
                if let Some(icon) = app.default_window_icon() {
                    let _ = widget.set_icon(icon.clone());
                }
                // Show the sleek Yap floating widget immediately upon startup without stealing focus
                let _ = commands::window::show_hud_noactivate(widget);
            }

            // 3. Main Studio window remains hidden on startup until opened from widget settings or tray
            if let Some(main_win) = app.get_webview_window("main") {
                if let Some(icon) = app.default_window_icon() {
                    let _ = main_win.set_icon(icon.clone());
                }
                let _ = main_win.hide();
            }

            // 4. Connect and auto-initialize the STT model & acoustic fallback
            model_manager_setup.auto_initialize(app.handle().clone());

            // 5. Start native low-level Windows keyboard hook coordinator
            coordinator_setup.start(app.handle().clone());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::dictation::get_engine_status,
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
            commands::storage::clear_history,
            commands::storage::get_dictionary,
            commands::storage::save_dictionary_word,
            commands::storage::delete_dictionary_word,
            commands::storage::get_settings,
            commands::storage::save_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running yap application");
}
