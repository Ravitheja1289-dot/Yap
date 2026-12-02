//! # Window Command Handlers & Adapters
//!
//! Provides Tauri command handlers and low-level Win32 window style manipulations
//! for non-activating topmost HUD overlays, active monitor positioning, subclassed
//! mouse activation interception, and window state management (minimize, maximize,
//! fullscreen, close, and widget toggling).

#[cfg(target_os = "windows")]
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HWND, LPARAM, LRESULT, RECT, WPARAM};
#[cfg(target_os = "windows")]
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
#[cfg(target_os = "windows")]
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};
#[cfg(target_os = "windows")]
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST, SW_HIDE, SW_SHOWNA, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WM_MOUSEACTIVATE, WS_EX_APPWINDOW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};

use tauri::Manager;

/// Subclass identifier for the HUD non-activating mouse interceptor.
#[cfg(target_os = "windows")]
const HUD_SUBCLASS_ID: usize = 0x594150; // "YAP"

/// Win32 window subclass procedure intercepting `WM_MOUSEACTIVATE` on the HUD HWND.
///
/// Returning `LRESULT(3)` (`MA_NOACTIVATE`) guarantees that clicking any button,
/// drag handle, or interactive control inside the HUD NEVER steals keyboard focus
/// from active foreground code editors or word processors.
#[cfg(target_os = "windows")]
unsafe extern "system" fn hud_mouse_activate_subclass_proc(
    hwnd: HWND,
    umsg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uidsubclass: usize,
    _dwrefdata: usize,
) -> LRESULT {
    if umsg == WM_MOUSEACTIVATE {
        // 3 == MA_NOACTIVATE: Do not activate the window, and do not discard the mouse message
        return LRESULT(3);
    }
    DefSubclassProc(hwnd, umsg, wparam, lparam)
}

/// Applies Win32 extended window styles `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` (plus
/// `WS_EX_TOPMOST` when `always_on_top` is `true`, otherwise masking it out),
/// masks out `WS_EX_APPWINDOW` to eliminate taskbar presence, triggers `SWP_FRAMECHANGED` to
/// immediately refresh the DWM window frame, and installs the `WM_MOUSEACTIVATE` subclass.
///
/// # Arguments
/// * `hwnd` - Native Win32 window handle (`HWND`) of the HUD or widget window.
/// * `always_on_top` - Whether the window should carry `WS_EX_TOPMOST` and `HWND_TOPMOST` z-order.
///
/// # Safety
/// Calls Win32 API functions `GetWindowLongPtrW`, `SetWindowLongPtrW`, `SetWindowPos`,
/// and `SetWindowSubclass`. The caller must ensure `hwnd` represents a valid live window.
#[cfg(target_os = "windows")]
pub fn apply_noactivate_styles(hwnd: HWND, always_on_top: bool) {
    unsafe {
        let current_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        // Mask out WS_EX_APPWINDOW so window stays out of the taskbar, and add non-activating styles
        let base_style = (current_style & !(WS_EX_APPWINDOW.0 as isize))
            | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize;
        let new_style = if always_on_top {
            base_style | (WS_EX_TOPMOST.0 as isize)
        } else {
            base_style & !(WS_EX_TOPMOST.0 as isize)
        };
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_style);

        let z_order = if always_on_top {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };

        // Notify DWM of frame change to enforce extended styles immediately
        let _ = SetWindowPos(
            hwnd,
            z_order,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );

        // Install window subclass to intercept WM_MOUSEACTIVATE and return MA_NOACTIVATE
        let _ = SetWindowSubclass(
            hwnd,
            Some(hud_mouse_activate_subclass_proc),
            HUD_SUBCLASS_ID,
            0,
        );
    }
}

/// Fallback no-op for non-Windows platforms.
#[cfg(not(target_os = "windows"))]
pub fn apply_noactivate_styles(_hwnd: (), _always_on_top: bool) {}

/// Positions the HUD window dynamically on the active monitor (where the user's foreground
/// active window is located) centered horizontally above the taskbar in the usable `rcWork` area.
///
/// # Arguments
/// * `hwnd` - Native Win32 window handle (`HWND`) of the HUD.
/// * `always_on_top` - Whether `SetWindowPos` places the HUD in `HWND_TOPMOST` or `HWND_NOTOPMOST` z-order.
#[cfg(target_os = "windows")]
pub fn position_hud_on_active_monitor(hwnd: HWND, always_on_top: bool) {
    unsafe {
        // Query foreground window to determine the monitor the user is actively working on
        let fg_hwnd = GetForegroundWindow();
        let target_hwnd = if fg_hwnd.0 != std::ptr::null_mut() && fg_hwnd != hwnd {
            fg_hwnd
        } else {
            hwnd
        };

        // Locate monitor nearest to foreground window
        let hmon = MonitorFromWindow(target_hwnd, MONITOR_DEFAULTTONEAREST);
        if hmon.0 == std::ptr::null_mut() {
            return;
        }

        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT::default(),
            rcWork: RECT::default(),
            dwFlags: 0,
        };

        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let mut window_rect = RECT::default();
            let _ = GetWindowRect(hwnd, &mut window_rect);
            let mut hud_w = window_rect.right - window_rect.left;
            let mut hud_h = window_rect.bottom - window_rect.top;

            if hud_w <= 0 {
                hud_w = 340;
            }
            if hud_h <= 0 {
                hud_h = 92;
            }

            // Usable work area bounds (excluding taskbar)
            let work_w = mi.rcWork.right - mi.rcWork.left;
            let x = mi.rcWork.left + (work_w - hud_w) / 2;
            // Position 16px above taskbar or bottom of work area
            let y = mi.rcWork.bottom - hud_h - 16;

            let z_order = if always_on_top {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };

            let _ = SetWindowPos(
                hwnd,
                z_order,
                x,
                y,
                hud_w,
                hud_h,
                SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

/// Fallback no-op for non-Windows platforms.
#[cfg(not(target_os = "windows"))]
pub fn position_hud_on_active_monitor(_hwnd: (), _always_on_top: bool) {}

/// Resolves the persisted `widget_always_on_top` setting from managed [`crate::storage_manager::StorageManager`],
/// defaulting to `true` when settings state is not yet registered.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn resolve_widget_always_on_top(app: &tauri::AppHandle) -> bool {
    app.try_state::<crate::storage_manager::StorageManager>()
        .map(|s| s.get_settings().widget_always_on_top)
        .unwrap_or(true)
}

/// Tauri Command: Repositions the HUD window on the currently active monitor above the taskbar.
#[tauri::command]
pub fn position_hud(window: tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let tauri_hwnd = window.hwnd().map_err(|e| e.to_string())?;
        let hwnd = HWND(tauri_hwnd.0 as *mut _);
        let always_on_top = resolve_widget_always_on_top(window.app_handle());
        position_hud_on_active_monitor(hwnd, always_on_top);
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
        Ok(())
    }
}

/// Reveals the HUD window without stealing focus and without resetting its position.
pub fn show_hud_in_place(window: tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let tauri_hwnd = window.hwnd().map_err(|e| e.to_string())?;
        let hwnd = HWND(tauri_hwnd.0 as *mut _);
        let always_on_top = resolve_widget_always_on_top(window.app_handle());
        apply_noactivate_styles(hwnd, always_on_top);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNA);
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        window.show().map_err(|e| e.to_string())
    }
}

/// Tauri Command: Displays the HUD window using Win32 `ShowWindow(hwnd, SW_SHOWNA)`,
/// guaranteeing that the HUD never steals keyboard focus from the active foreground application.
///
/// # Arguments
/// * `window` - Target Tauri webview window.
///
/// # Returns
/// * `Ok(())` on successful window display.
/// * `Err(String)` if the window handle or display call fails.
#[tauri::command]
pub fn show_hud_noactivate(window: tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let tauri_hwnd = window.hwnd().map_err(|e| e.to_string())?;
        let hwnd = HWND(tauri_hwnd.0 as *mut _);
        let always_on_top = resolve_widget_always_on_top(window.app_handle());
        apply_noactivate_styles(hwnd, always_on_top);
        position_hud_on_active_monitor(hwnd, always_on_top);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNA);
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        window.show().map_err(|e| e.to_string())
    }
}

/// Tauri Command: Shows the HUD window (delegates to non-activating show on Windows).
///
/// # Arguments
/// * `window` - Target Tauri webview window.
#[tauri::command]
pub fn show_hud(window: tauri::WebviewWindow) -> Result<(), String> {
    show_hud_noactivate(window)
}

/// Tauri Command: Hides the HUD window safely without disturbing foreground focus.
///
/// # Arguments
/// * `window` - Target Tauri webview window.
#[tauri::command]
pub fn hide_hud(window: tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        if let Ok(tauri_hwnd) = window.hwnd() {
            let hwnd = HWND(tauri_hwnd.0 as *mut _);
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            return Ok(());
        }
    }
    window.hide().map_err(|e| e.to_string())
}

/// Tauri Command: Minimizes the target window.
///
/// # Arguments
/// * `window` - Target Tauri webview window.
#[tauri::command]
pub fn minimize_window(window: tauri::WebviewWindow) -> Result<(), String> {
    window.minimize().map_err(|e| e.to_string())
}

/// Tauri Command: Toggles maximize and restore for the target window.
///
/// # Arguments
/// * `window` - Target Tauri webview window.
///
/// # Returns
/// * `Ok(true)` if the window was maximized.
/// * `Ok(false)` if the window was restored/unmaximized.
#[tauri::command]
pub fn toggle_maximize_window(window: tauri::WebviewWindow) -> Result<bool, String> {
    let is_max = window.is_maximized().unwrap_or(false);
    if is_max {
        window.unmaximize().map_err(|e| e.to_string())?;
        Ok(false)
    } else {
        window.maximize().map_err(|e| e.to_string())?;
        Ok(true)
    }
}

/// Tauri Command: Toggles fullscreen mode for the target window.
///
/// # Arguments
/// * `window` - Target Tauri webview window.
///
/// # Returns
/// * `Ok(bool)` representing the resulting fullscreen state.
#[tauri::command]
pub fn toggle_fullscreen(window: tauri::WebviewWindow) -> Result<bool, String> {
    let is_fullscreen = window.is_fullscreen().unwrap_or(false);
    window.set_fullscreen(!is_fullscreen).map_err(|e| e.to_string())?;
    Ok(!is_fullscreen)
}

/// Tauri Command: Opens and reveals the main Studio window.
///
/// # Arguments
/// * `app` - Tauri application handle.
#[tauri::command]
pub fn open_main_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.set_fullscreen(true);
        let _ = main_win.show();
        let _ = main_win.unminimize();
        let _ = main_win.set_focus();
        Ok(())
    } else {
        Err("Main window not found".to_string())
    }
}

/// Tauri Command: Closes or hides the target window. If 'main', hides it so ambient HUD remains alive.
///
/// # Arguments
/// * `window` - Target Tauri webview window.
#[tauri::command]
pub fn close_window(window: tauri::WebviewWindow) -> Result<(), String> {
    if window.label() == "main" {
        window.hide().map_err(|e| e.to_string())
    } else {
        window.close().map_err(|e| e.to_string())
    }
}

/// Tauri Command: Toggles visibility of the floating HUD widget window.
///
/// Queries the application handle for the webview window labeled `"widget"`. If currently visible,
/// it invokes [`hide_hud`]; otherwise, it applies non-activating styles and invokes [`show_hud`].
///
/// # Arguments
/// * `app` - Tauri application handle.
///
/// # Returns
/// * `Ok(true)` if widget is now visible.
/// * `Ok(false)` if widget is now hidden or not found.
#[tauri::command]
pub fn toggle_widget(app: tauri::AppHandle) -> Result<bool, String> {
    if let Some(widget) = app.get_webview_window("widget") {
        let is_visible = widget.is_visible().unwrap_or(false);
        if is_visible {
            let _ = hide_hud(widget);
            Ok(false)
        } else {
            let _ = show_hud(widget);
            Ok(true)
        }
    } else {
        Ok(false)
    }
}

/// Applies `always_on_top` (`WS_EX_TOPMOST` / `HWND_TOPMOST` or `HWND_NOTOPMOST`) to the widget HUD window.
pub fn apply_always_on_top(app: &tauri::AppHandle, always_on_top: bool) {
    if let Some(widget) = app.get_webview_window("widget") {
        let _ = widget.set_always_on_top(always_on_top);
        #[cfg(target_os = "windows")]
        if let Ok(tauri_hwnd) = widget.hwnd() {
            let hwnd = HWND(tauri_hwnd.0 as *mut _);
            unsafe {
                let current_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let new_style = if always_on_top {
                    current_style | (WS_EX_TOPMOST.0 as isize)
                } else {
                    current_style & !(WS_EX_TOPMOST.0 as isize)
                };
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_style);
                let z_order = if always_on_top {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                };
                let _ = SetWindowPos(
                    hwnd,
                    z_order,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }
}

/// Registers or removes Yap from Windows per-user auto-start (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
pub fn apply_launch_on_startup(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use windows::core::w;
        let mut hkey = HKEY::default();
        let subkey = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        let value_name = w!("YapVoiceDictation");

        let open_err =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_SET_VALUE, &mut hkey) };
        if open_err != ERROR_SUCCESS {
            return Err(format!("Failed to open startup registry key: {open_err:?}"));
        }

        struct KeyGuard(HKEY);
        impl Drop for KeyGuard {
            fn drop(&mut self) {
                unsafe {
                    let _ = RegCloseKey(self.0);
                }
            }
        }
        let _guard = KeyGuard(hkey);

        if enabled {
            let exe_path = std::env::current_exe()
                .map_err(|e| format!("Failed to resolve executable path: {e}"))?;
            let command_str = format!("\"{}\"", exe_path.display());
            let mut utf16_bytes = Vec::with_capacity((command_str.len() + 1) * 2);
            for unit in command_str.encode_utf16().chain(std::iter::once(0u16)) {
                utf16_bytes.extend_from_slice(&unit.to_le_bytes());
            }
            let set_err = unsafe { RegSetValueExW(hkey, value_name, 0, REG_SZ, Some(&utf16_bytes)) };
            if set_err != ERROR_SUCCESS {
                return Err(format!("Failed to write startup registry value: {set_err:?}"));
            }
        } else {
            let del_err = unsafe { RegDeleteValueW(hkey, value_name) };
            if del_err != ERROR_SUCCESS && del_err != ERROR_FILE_NOT_FOUND {
                return Err(format!("Failed to remove startup registry value: {del_err:?}"));
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = enabled;

    Ok(())
}
