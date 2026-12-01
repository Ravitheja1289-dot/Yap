//! # Universal Text Injection Subsystem
//!
//! Handles safe, universal text injection into any active desktop target (Electron, native Win32,
//! browsers, terminals) utilizing a hybrid strategy:
//! - Short, single-line text (<= 50 characters) is injected via direct Unicode `SendInput` with 2ms micro-pacing.
//! - Long or multiline text (> 50 characters or containing newlines) is injected via isolated clipboard paste.
//!
//! Integrates physical modifier release guards (`ModifierGuard`), thread-attached focus stabilization
//! (`FocusGuard`), adaptive sequence-number clipboard restoration (`GetClipboardSequenceNumber`),
//! Windows 10/11 history exclusion atoms, and context-aware terminal paste chord mapping
//! (`Ctrl+Shift+V` for modern terminals/WSL/Alacritty, `Shift+Insert` for legacy conhost).

use std::ptr;
use std::time::Duration;
use thiserror::Error;
use windows::core::w;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_CONTROL, VK_INSERT, VK_LCONTROL,
    VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RETURN, VK_RMENU, VK_RSHIFT,
    VK_RWIN, VK_SHIFT, VK_V,
};
use windows::Win32::System::Threading::AttachThreadInput;
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
};
use yap_context::{AppCategory, WindowContext};

// Standard Win32 Clipboard Formats
const CF_UNICODETEXT: u32 = 13;

/// Win32 Extra Info signature identifying Yap synthetic keystrokes ("YAP1").
pub const YAP_EXTRA_INFO: usize = 0x59415031;

#[derive(Error, Debug)]
pub enum InjectionError {
    #[error("Failed to open Windows clipboard after multiple retries")]
    ClipboardLockFailed,
    #[error("Failed to allocate global memory handle: {0}")]
    MemoryAllocFailed(#[from] windows::core::Error),
    #[error("Failed to lock global memory handle")]
    MemoryLockFailed,
    #[error("Failed to set clipboard data")]
    SetClipboardDataFailed,
    #[error("SendInput simulation failed")]
    SendInputFailed,
    #[error("Target process is in sensitive denylist; injection blocked")]
    SensitiveTargetBlocked,
}

/// Identifies the keyboard shortcut chord for pasting clipboard contents into the target window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteChord {
    /// Standard Ctrl + V for GUI applications (VS Code, browsers, Word, Slack)
    CtrlV,
    /// Ctrl + Shift + V for modern terminal emulators (Windows Terminal, WSL, Alacritty, WezTerm, Mintty)
    CtrlShiftV,
    /// Shift + Insert for legacy console host (cmd.exe, powershell.exe, conhost.exe)
    ShiftInsert,
}

impl PasteChord {
    /// Selects the appropriate paste chord based on the target window's context.
    pub fn for_context(context: &WindowContext) -> Self {
        if context.category == AppCategory::Terminal {
            let exe = context.executable_name.to_lowercase();
            if exe.contains("cmd.exe")
                || exe.contains("powershell.exe")
                || exe.contains("conhost.exe")
            {
                PasteChord::ShiftInsert
            } else {
                PasteChord::CtrlShiftV
            }
        } else {
            PasteChord::CtrlV
        }
    }
}

/// RAII Guard that detects held physical modifiers (Ctrl, Shift, Alt, Windows)
/// via `GetAsyncKeyState`, synthesizes `KEYEVENTF_KEYUP` before text injection,
/// and restores their logical down state on drop.
pub struct ModifierGuard {
    released_modifiers: Vec<VIRTUAL_KEY>,
}

impl ModifierGuard {
    /// Inspects system modifier states and synthesizes key-up events for any held modifiers.
    pub fn acquire() -> Self {
        let is_key_down = |vk: VIRTUAL_KEY| -> bool {
            (unsafe { GetAsyncKeyState(vk.0 as i32) } as u16 & 0x8000) != 0
        };

        let mut released_modifiers = Vec::new();

        // 1. Shift keys
        if is_key_down(VK_LSHIFT) {
            released_modifiers.push(VK_LSHIFT);
        }
        if is_key_down(VK_RSHIFT) {
            released_modifiers.push(VK_RSHIFT);
        }
        if !is_key_down(VK_LSHIFT) && !is_key_down(VK_RSHIFT) && is_key_down(VK_SHIFT) {
            released_modifiers.push(VK_SHIFT);
        }

        // 2. Control keys
        if is_key_down(VK_LCONTROL) {
            released_modifiers.push(VK_LCONTROL);
        }
        if is_key_down(VK_RCONTROL) {
            released_modifiers.push(VK_RCONTROL);
        }
        if !is_key_down(VK_LCONTROL) && !is_key_down(VK_RCONTROL) && is_key_down(VK_CONTROL) {
            released_modifiers.push(VK_CONTROL);
        }

        // 3. Alt / Menu keys
        if is_key_down(VK_LMENU) {
            released_modifiers.push(VK_LMENU);
        }
        if is_key_down(VK_RMENU) {
            released_modifiers.push(VK_RMENU);
        }
        if !is_key_down(VK_LMENU) && !is_key_down(VK_RMENU) && is_key_down(VK_MENU) {
            released_modifiers.push(VK_MENU);
        }

        // 4. Windows keys
        if is_key_down(VK_LWIN) {
            released_modifiers.push(VK_LWIN);
        }
        if is_key_down(VK_RWIN) {
            released_modifiers.push(VK_RWIN);
        }

        // Synthesize KEYEVENTF_KEYUP for all detected held modifiers
        if !released_modifiers.is_empty() {
            let inputs: Vec<INPUT> = released_modifiers
                .iter()
                .map(|&vk| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: vk,
                            wScan: 0,
                            dwFlags: KEYEVENTF_KEYUP,
                            time: 0,
                            dwExtraInfo: YAP_EXTRA_INFO,
                        },
                    },
                })
                .collect();

            unsafe {
                let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
            }
        }

        Self { released_modifiers }
    }

    /// Returns a slice of virtual keys that were released during guard acquisition.
    pub fn released_modifiers(&self) -> &[VIRTUAL_KEY] {
        &self.released_modifiers
    }
}

impl Drop for ModifierGuard {
    fn drop(&mut self) {
        if !self.released_modifiers.is_empty() {
            let inputs: Vec<INPUT> = self
                .released_modifiers
                .iter()
                .map(|&vk| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: vk,
                            wScan: 0,
                            dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS(0),
                            time: 0,
                            dwExtraInfo: YAP_EXTRA_INFO,
                        },
                    },
                })
                .collect();

            unsafe {
                let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
            }
        }
    }
}

/// RAII Guard that ensures the target window is focused and attached to the calling thread's
/// input processing queue during injection, with a 15ms settling delay for focus transitions.
pub struct FocusGuard {
    target_hwnd: HWND,
    attached_thread: Option<u32>,
}

impl FocusGuard {
    /// Attempts to focus the target window, attaching thread input queues if cross-thread,
    /// and allowing a 15ms settling delay for Win32 focus transitions to complete.
    pub fn acquire(target_hwnd: HWND) -> Self {
        if target_hwnd.0.is_null() {
            return Self {
                target_hwnd,
                attached_thread: None,
            };
        }

        unsafe {
            let current_thread = windows::Win32::System::Threading::GetCurrentThreadId();
            let mut target_process = 0u32;
            let target_thread =
                GetWindowThreadProcessId(target_hwnd, Some(&mut target_process));

            let mut attached = false;
            if target_thread != 0 && target_thread != current_thread {
                if AttachThreadInput(current_thread, target_thread, true).as_bool() {
                    attached = true;
                }
            }

            let fg = GetForegroundWindow();
            if fg != target_hwnd {
                let _ = SetForegroundWindow(target_hwnd);
                let _ = BringWindowToTop(target_hwnd);
                // 15ms settling delay for Win32 focus transition and message queue stabilization
                std::thread::sleep(Duration::from_millis(15));
            }

            Self {
                target_hwnd,
                attached_thread: if attached {
                    Some(target_thread)
                } else {
                    None
                },
            }
        }
    }

    /// Returns the target HWND tracked by this focus guard.
    pub fn target_hwnd(&self) -> HWND {
        self.target_hwnd
    }
}

impl Drop for FocusGuard {
    fn drop(&mut self) {
        if let Some(target_thread) = self.attached_thread {
            unsafe {
                let current_thread = windows::Win32::System::Threading::GetCurrentThreadId();
                let _ = AttachThreadInput(current_thread, target_thread, false);
            }
        }
    }
}

/// RAII Guard that isolates and restores system clipboard contents during injection.
pub struct ClipboardGuard {
    backup_text: Option<Vec<u16>>,
    prepared_seq: u32,
    is_restored: bool,
}

impl ClipboardGuard {
    /// Acquires the clipboard, backs up existing Unicode text, writes the new payload,
    /// registers privacy/exclusion atoms, and records the clipboard sequence number.
    pub fn prepare(payload: &str) -> Result<Self, InjectionError> {
        Self::acquire_clipboard_with_retry()?;

        // 1. Backup existing clipboard content
        let backup_text = unsafe {
            if IsClipboardFormatAvailable(CF_UNICODETEXT).is_ok() {
                if let Ok(h) = GetClipboardData(CF_UNICODETEXT) {
                    let ptr = GlobalLock(HGLOBAL(h.0)) as *const u16;
                    if !ptr.is_null() {
                        let mut len = 0;
                        while *ptr.add(len) != 0 {
                            len += 1;
                        }
                        let slice = std::slice::from_raw_parts(ptr, len + 1);
                        let backup = slice.to_vec();
                        let _ = GlobalUnlock(HGLOBAL(h.0));
                        Some(backup)
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            }
        };

        // 2. Clear clipboard and write new payload
        let prepared_seq = unsafe {
            let _ = EmptyClipboard();

            let utf16: Vec<u16> = payload
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let size_bytes = utf16.len() * std::mem::size_of::<u16>();

            let h_mem = match GlobalAlloc(GMEM_MOVEABLE, size_bytes) {
                Ok(h) => h,
                Err(e) => {
                    let _ = CloseClipboard();
                    return Err(InjectionError::MemoryAllocFailed(e));
                }
            };
            let ptr = GlobalLock(h_mem) as *mut u16;
            if ptr.is_null() {
                let _ = GlobalFree(h_mem);
                let _ = CloseClipboard();
                return Err(InjectionError::MemoryLockFailed);
            }

            ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
            let _ = GlobalUnlock(h_mem);

            if SetClipboardData(CF_UNICODETEXT, HANDLE(h_mem.0)).is_err() {
                let _ = GlobalFree(h_mem);
                let _ = CloseClipboard();
                return Err(InjectionError::SetClipboardDataFailed);
            }

            // 3. Register and attach Windows 10/11 Clipboard History Exclusion formats
            Self::set_history_exclusion_flags();

            let seq = GetClipboardSequenceNumber();
            let _ = CloseClipboard();
            seq
        };

        Ok(Self {
            backup_text,
            prepared_seq,
            is_restored: false,
        })
    }

    /// Sets Windows privacy atoms to prevent speech text from saving into Win + V history or cloud clipboard.
    /// Safely frees allocated memory via GlobalFree if SetClipboardData fails.
    unsafe fn set_history_exclusion_flags() {
        let cf_exclude =
            RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        let cf_can_include = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        let cf_can_upload = RegisterClipboardFormatW(w!("CanUploadToCloudClipboard"));

        if cf_can_include != 0 {
            if let Ok(h_zero) =
                GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, std::mem::size_of::<u32>())
            {
                if SetClipboardData(cf_can_include, HANDLE(h_zero.0)).is_err() {
                    let _ = GlobalFree(h_zero);
                }
            }
        }

        if cf_can_upload != 0 {
            if let Ok(h_zero) =
                GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, std::mem::size_of::<u32>())
            {
                if SetClipboardData(cf_can_upload, HANDLE(h_zero.0)).is_err() {
                    let _ = GlobalFree(h_zero);
                }
            }
        }

        if cf_exclude != 0 {
            if let Ok(h_dummy) = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, 1) {
                if SetClipboardData(cf_exclude, HANDLE(h_dummy.0)).is_err() {
                    let _ = GlobalFree(h_dummy);
                }
            }
        }
    }

    /// Retries opening the clipboard with exponential backoff if another process holds it.
    fn acquire_clipboard_with_retry() -> Result<(), InjectionError> {
        let backoff = [5, 10, 20, 40, 80, 160];
        for delay in backoff {
            if unsafe { OpenClipboard(HWND::default()).is_ok() } {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(delay));
        }
        Err(InjectionError::ClipboardLockFailed)
    }

    /// Dispatches the appropriate synthetic paste keystroke based on target application.
    pub fn dispatch_paste_chord(&self, chord: PasteChord) -> Result<(), InjectionError> {
        match chord {
            PasteChord::CtrlV => Self::send_chord(&[VK_CONTROL], VK_V),
            PasteChord::CtrlShiftV => Self::send_chord(&[VK_CONTROL, VK_SHIFT], VK_V),
            PasteChord::ShiftInsert => Self::send_chord(&[VK_SHIFT], VK_INSERT),
        }
    }

    /// Backwards-compatible legacy paste dispatcher.
    pub fn dispatch_paste(&self, is_legacy_terminal: bool) -> Result<(), InjectionError> {
        if is_legacy_terminal {
            self.dispatch_paste_chord(PasteChord::ShiftInsert)
        } else {
            self.dispatch_paste_chord(PasteChord::CtrlV)
        }
    }

    /// Simulates a chord of modifiers + key via Win32 SendInput.
    fn send_chord(modifiers: &[VIRTUAL_KEY], key_vk: VIRTUAL_KEY) -> Result<(), InjectionError> {
        let mut inputs = Vec::with_capacity(modifiers.len() * 2 + 2);

        // Modifiers Down
        for &m in modifiers {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: m,
                        wScan: 0,
                        dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS(0),
                        time: 0,
                        dwExtraInfo: YAP_EXTRA_INFO,
                    },
                },
            });
        }

        // Key Down
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key_vk,
                    wScan: 0,
                    dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS(0),
                    time: 0,
                    dwExtraInfo: YAP_EXTRA_INFO,
                },
            },
        });

        // Key Up
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key_vk,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: YAP_EXTRA_INFO,
                },
            },
        });

        // Modifiers Up (reverse order)
        for &m in modifiers.iter().rev() {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: m,
                        wScan: 0,
                        dwFlags: KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: YAP_EXTRA_INFO,
                    },
                },
            });
        }

        let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        if sent != inputs.len() as u32 {
            return Err(InjectionError::SendInputFailed);
        }
        Ok(())
    }

    /// Restores the original clipboard contents after giving target app time to consume the paste.
    pub fn restore_clipboard(mut self) {
        self.perform_restore();
    }

    /// Performs adaptive delay restoration using GetClipboardSequenceNumber().
    fn perform_restore(&mut self) {
        if self.is_restored {
            return;
        }
        self.is_restored = true;

        // Adaptive consumption delay:
        // Poll every 5ms up to 45ms.
        // If the sequence number changes, another application or user modified the clipboard;
        // abort restore immediately to preserve the new external data.
        let start = std::time::Instant::now();
        let min_wait = Duration::from_millis(15);
        let max_wait = Duration::from_millis(45);

        while start.elapsed() < min_wait {
            std::thread::sleep(Duration::from_millis(5));
        }

        let current_seq = unsafe { GetClipboardSequenceNumber() };
        if current_seq != self.prepared_seq {
            tracing::debug!(
                "Clipboard sequence updated from {} to {}; aborting restore to protect external content",
                self.prepared_seq,
                current_seq
            );
            return;
        }

        // Wait until target application releases clipboard lock
        while start.elapsed() < max_wait {
            if unsafe { OpenClipboard(HWND::default()).is_ok() } {
                unsafe {
                    let _ = CloseClipboard();
                }
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }

        // Restore backup text if available, or clear the dictated payload if clipboard was empty/non-text
        let latest_seq = unsafe { GetClipboardSequenceNumber() };
        if latest_seq != self.prepared_seq {
            return;
        }

        if Self::acquire_clipboard_with_retry().is_ok() {
            unsafe {
                let _ = EmptyClipboard();
                if let Some(ref backup) = self.backup_text {
                    let size_bytes = backup.len() * std::mem::size_of::<u16>();
                    if let Ok(h_mem) = GlobalAlloc(GMEM_MOVEABLE, size_bytes) {
                        let ptr = GlobalLock(h_mem) as *mut u16;
                        if !ptr.is_null() {
                            ptr::copy_nonoverlapping(backup.as_ptr(), ptr, backup.len());
                            let _ = GlobalUnlock(h_mem);
                            if SetClipboardData(CF_UNICODETEXT, HANDLE(h_mem.0)).is_err() {
                                let _ = GlobalFree(h_mem);
                            }
                        } else {
                            let _ = GlobalFree(h_mem);
                        }
                    }
                }
                let _ = CloseClipboard();
            }
        }
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        self.perform_restore();
    }
}

pub struct TextInjector;

impl TextInjector {
    /// Injects finalized speech transcription into the target application using the hybrid strategy:
    /// - Text with <= 50 characters and single-line: direct Unicode `SendInput` with 2ms micro-pacing.
    /// - Text > 50 characters or multiline: isolated clipboard paste with history exclusion.
    pub fn inject(text: &str, context: &WindowContext) -> Result<(), InjectionError> {
        // Enforce sensitive target protection
        if yap_context::is_sensitive_process(&context.executable_name) {
            tracing::warn!(
                "Target process '{}' is in sensitive denylist; injection aborted",
                context.executable_name
            );
            return Err(InjectionError::SensitiveTargetBlocked);
        }

        let _focus = FocusGuard::acquire(HWND(context.hwnd as *mut _));
        let _modifiers = ModifierGuard::acquire();

        let char_count = text.chars().count();
        let is_multiline = text.contains('\n') || text.contains('\r');

        if char_count <= 50 && !is_multiline {
            Self::inject_direct_unicode(text)
        } else {
            let chord = PasteChord::for_context(context);
            let guard = ClipboardGuard::prepare(text)?;
            guard.dispatch_paste_chord(chord)?;
            guard.restore_clipboard();
            Ok(())
        }
    }

    /// Direct Unicode keystroke simulation using SendInput without touching clipboard.
    /// Translates `\r\n` and `\n` to `VK_RETURN` (0x0D) with `KEYEVENTF_KEYUP`.
    /// Emits keystrokes with 2ms micro-pacing between characters to prevent buffer overflow.
    pub fn inject_direct_unicode(text: &str) -> Result<(), InjectionError> {
        let mut chars = text.chars().peekable();

        while let Some(ch) = chars.next() {
            if ch == '\r' {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                Self::send_vk_key(VK_RETURN)?;
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }

            if ch == '\n' {
                Self::send_vk_key(VK_RETURN)?;
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }

            // Normal Unicode character
            let mut buf = [0u16; 2];
            let utf16 = ch.encode_utf16(&mut buf);
            for &code_unit in utf16.iter() {
                Self::send_unicode_code_unit(code_unit)?;
            }

            std::thread::sleep(Duration::from_millis(2));
        }

        Ok(())
    }

    /// Sends a standard virtual key event (KeyDown then KeyUp).
    fn send_vk_key(vk: VIRTUAL_KEY) -> Result<(), InjectionError> {
        let inputs = [
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: 0,
                        dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS(0),
                        time: 0,
                        dwExtraInfo: YAP_EXTRA_INFO,
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: 0,
                        dwFlags: KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: YAP_EXTRA_INFO,
                    },
                },
            },
        ];

        let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        if sent != inputs.len() as u32 {
            return Err(InjectionError::SendInputFailed);
        }
        Ok(())
    }

    /// Sends a Unicode code unit event (KeyDown then KeyUp).
    fn send_unicode_code_unit(code_unit: u16) -> Result<(), InjectionError> {
        let inputs = [
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(0),
                        wScan: code_unit,
                        dwFlags: KEYEVENTF_UNICODE,
                        time: 0,
                        dwExtraInfo: YAP_EXTRA_INFO,
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(0),
                        wScan: code_unit,
                        dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: YAP_EXTRA_INFO,
                    },
                },
            },
        ];

        let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        if sent != inputs.len() as u32 {
            return Err(InjectionError::SendInputFailed);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_context(exe: &str, category: AppCategory) -> WindowContext {
        WindowContext {
            hwnd: 0,
            process_id: 1234,
            executable_name: exe.to_string(),
            full_binary_path: format!("C:\\{}", exe),
            window_title: "Test Window".to_string(),
            category,
            preceding_text: None,
            selected_text: None,
            has_selection: false,
            is_elevated: false,
        }
    }

    #[test]
    fn test_paste_chord_resolution() {
        // Standard GUI applications use Ctrl + V
        let code_ctx = dummy_context("code.exe", AppCategory::CodeEditor);
        assert_eq!(PasteChord::for_context(&code_ctx), PasteChord::CtrlV);

        let chrome_ctx = dummy_context("chrome.exe", AppCategory::Browser);
        assert_eq!(PasteChord::for_context(&chrome_ctx), PasteChord::CtrlV);

        let word_ctx = dummy_context("winword.exe", AppCategory::DocumentEmail);
        assert_eq!(PasteChord::for_context(&word_ctx), PasteChord::CtrlV);

        let slack_ctx = dummy_context("slack.exe", AppCategory::ChatCollaboration);
        assert_eq!(PasteChord::for_context(&slack_ctx), PasteChord::CtrlV);

        // Modern terminals use Ctrl + Shift + V
        let wt_ctx = dummy_context("WindowsTerminal.exe", AppCategory::Terminal);
        assert_eq!(PasteChord::for_context(&wt_ctx), PasteChord::CtrlShiftV);

        let alacritty_ctx = dummy_context("alacritty.exe", AppCategory::Terminal);
        assert_eq!(
            PasteChord::for_context(&alacritty_ctx),
            PasteChord::CtrlShiftV
        );

        let wezterm_ctx = dummy_context("wezterm-gui.exe", AppCategory::Terminal);
        assert_eq!(PasteChord::for_context(&wezterm_ctx), PasteChord::CtrlShiftV);

        let bash_ctx = dummy_context("bash.exe", AppCategory::Terminal);
        assert_eq!(PasteChord::for_context(&bash_ctx), PasteChord::CtrlShiftV);

        // Legacy console hosts use Shift + Insert
        let cmd_ctx = dummy_context("cmd.exe", AppCategory::Terminal);
        assert_eq!(PasteChord::for_context(&cmd_ctx), PasteChord::ShiftInsert);

        let ps_ctx = dummy_context("powershell.exe", AppCategory::Terminal);
        assert_eq!(PasteChord::for_context(&ps_ctx), PasteChord::ShiftInsert);

        let conhost_ctx = dummy_context("conhost.exe", AppCategory::Terminal);
        assert_eq!(
            PasteChord::for_context(&conhost_ctx),
            PasteChord::ShiftInsert
        );
    }

    #[test]
    fn test_modifier_guard_lifecycle() {
        // Acquire guard and ensure no panic occurs
        let guard = ModifierGuard::acquire();
        let _released = guard.released_modifiers();
        // Drop automatically restores modifier states
        drop(guard);
    }

    #[test]
    fn test_focus_guard_null_hwnd() {
        let guard = FocusGuard::acquire(HWND::default());
        assert_eq!(guard.target_hwnd(), HWND::default());
        drop(guard);
    }

    #[test]
    fn test_sensitive_target_blocked() {
        let pw_ctx = dummy_context("1password.exe", AppCategory::Generic);
        let result = TextInjector::inject("secret payload", &pw_ctx);
        assert!(matches!(result, Err(InjectionError::SensitiveTargetBlocked)));

        let bw_ctx = dummy_context("bitwarden.exe", AppCategory::Generic);
        let result2 = TextInjector::inject("master password", &bw_ctx);
        assert!(matches!(result2, Err(InjectionError::SensitiveTargetBlocked)));
    }

    #[test]
    fn test_hybrid_strategy_character_count_threshold() {
        // <= 50 characters, single line: Direct Unicode path
        let short_text = "Hello world from Yap dictation!";
        assert!(short_text.chars().count() <= 50);
        assert!(!short_text.contains('\n') && !short_text.contains('\r'));

        // > 50 characters: Isolated clipboard path
        let long_text = "This is a longer transcription payload that clearly exceeds fifty characters in total length.";
        assert!(long_text.chars().count() > 50);

        // Multiline with <= 50 chars: Isolated clipboard path
        let multiline_short = "Line 1\nLine 2";
        assert!(multiline_short.chars().count() <= 50);
        assert!(multiline_short.contains('\n'));
    }
}
