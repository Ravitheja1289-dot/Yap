//! # System Tray Management
//!
//! Native Tauri v2 system tray icon setup with desktop controls:
//! - Toggle HUD visibility
//! - Open main Studio window
//! - Dictation mode selection submenu
//! - Pause/resume keyboard hotkeys
//! - Graceful application termination

use tauri::{
    menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager,
};

pub fn setup_tray(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let toggle_hud = MenuItemBuilder::with_id("toggle_hud", "Toggle HUD").build(app)?;
    let open_studio = MenuItemBuilder::with_id("open_studio", "Open Studio").build(app)?;

    let mode_auto = MenuItemBuilder::with_id("mode_auto", "Auto Polish").build(app)?;
    let mode_code = MenuItemBuilder::with_id("mode_code", "Code").build(app)?;
    let mode_formal = MenuItemBuilder::with_id("mode_formal", "Formal").build(app)?;
    let mode_raw = MenuItemBuilder::with_id("mode_raw", "Raw").build(app)?;

    let mode_submenu = SubmenuBuilder::new(app, "Dictation Mode")
        .item(&mode_auto)
        .item(&mode_code)
        .item(&mode_formal)
        .item(&mode_raw)
        .build()?;

    let pause_hotkeys = MenuItemBuilder::with_id("pause_hotkeys", "Pause Hotkeys").build(app)?;
    let pause_hotkeys_item = pause_hotkeys.clone();
    let quit = MenuItemBuilder::with_id("quit", "Quit Yap").build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&toggle_hud)
        .item(&open_studio)
        .separator()
        .item(&mode_submenu)
        .item(&pause_hotkeys)
        .separator()
        .item(&quit)
        .build()?;

    let mut tray_builder = TrayIconBuilder::new()
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("Yap Voice Dictation")
        .on_menu_event(move |app, event| {
            match event.id().as_ref() {
                "toggle_hud" => {
                    let _ = crate::commands::window::toggle_widget(app.clone());
                }
                "open_studio" => {
                    let _ = crate::commands::window::open_main_window(app.clone());
                }
                "mode_auto" => {
                    apply_tray_mode(app, yap_core::DictationMode::AutoPolish, "AUTO_POLISH");
                }
                "mode_code" => {
                    apply_tray_mode(app, yap_core::DictationMode::Code, "CODE");
                }
                "mode_formal" => {
                    apply_tray_mode(app, yap_core::DictationMode::Formal, "FORMAL");
                }
                "mode_raw" => {
                    apply_tray_mode(app, yap_core::DictationMode::Raw, "RAW");
                }
                "pause_hotkeys" => {
                    // Toggle hotkey coordinator state
                    if let Some(coordinator) = app.try_state::<crate::DictationCoordinator>() {
                        let next_paused = !coordinator.is_paused();
                        coordinator.set_paused(next_paused);
                        let _ = pause_hotkeys_item.set_text(if next_paused {
                            "Resume Hotkeys"
                        } else {
                            "Pause Hotkeys"
                        });
                        let _ = app.emit(
                            "yap://engine-status",
                            serde_json::json!({
                                "isPaused": next_paused,
                                "is_paused": next_paused,
                                "status": if next_paused {
                                    "paused"
                                } else if coordinator.is_model_loaded() {
                                    "ready"
                                } else {
                                    "no_model"
                                },
                            }),
                        );
                    }
                }
                "quit" => {
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                let _ = crate::commands::window::toggle_widget(app.clone());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        tray_builder = tray_builder.icon(icon.clone());
    }

    let _tray = tray_builder.build(app)?;

    Ok(())
}

fn apply_tray_mode(app: &AppHandle, mode: yap_core::DictationMode, mode_str: &str) {
    if let Some(coordinator) = app.try_state::<crate::DictationCoordinator>() {
        coordinator.set_mode(mode);
    }
    if let Some(storage) = app.try_state::<crate::StorageManager>() {
        let mut settings = storage.get_settings();
        settings.active_mode = mode_str.to_string();
        storage.save_settings(settings);
    }
    let _ = app.emit(
        "yap://hud_event",
        serde_json::json!({
            "type": "SET_MODE",
            "mode": mode_str
        }),
    );
}
