//! # Universal Text Injection Subsystem
//!
//! Handles safe, universal text injection into any active desktop target (Electron, native Win32,
//! browsers, terminals) utilizing isolated clipboard paste with Windows 10/11 history exclusion
//! flags, automatic clipboard preservation/restoration, and fallback direct Unicode simulation.

use std::ptr;
use std::time::Duration;
use thiserror::Error;
use windows::core::w;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    VK_CONTROL, VK_INSERT, VK_SHIFT, VK_V,
};
use wispr_context::{AppCategory, WindowContext};

// Standard Win32 Clipboard Formats
const CF_UNICODETEXT: u32 = 13;

#[derive(Error, Debug)]
pub enum InjectionError {
    #[error("Failed to open Windows clipboard after multiple retries")]
    ClipboardLockFailed,
    #[error("Failed to allocate global memory handle: {0}")]
    MemoryAllocFailed(#[from] windows::core::Error),
    #[error("SendInput simulation failed")]
    SendInputFailed,
}

/// RAII Guard that isolates and restores system clipboard contents during injection.
pub struct ClipboardGuard {
    backup_text: Option<Vec<u16>>,
    is_restored: bool,
}

impl ClipboardGuard {
    /// Acquires the clipboard, backs up existing Unicode text, and prepares the new speech payload.
    pub fn prepare(payload: &str) -> Result<Self, InjectionError> {
        Self::acquire_clipboard_with_retry()?;

        // 1. Backup existing clipboard content
        let backup_text = unsafe {
            if IsClipboardFormatAvailable(CF_UNICODETEXT).is_ok() {
                let handle = GetClipboardData(CF_UNICODETEXT);
                if let Ok(h) = handle {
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
        unsafe {
            let _ = EmptyClipboard();

            // Encode payload to UTF-16 with null terminator
            let utf16: Vec<u16> = payload.encode_utf16().chain(std::iter::once(0)).collect();
            let size_bytes = utf16.len() * std::mem::size_of::<u16>();

            let h_mem = GlobalAlloc(GMEM_MOVEABLE, size_bytes).map_err(|e| InjectionError::MemoryAllocFailed(e))?;
            let ptr = GlobalLock(h_mem) as *mut u16;
            ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
            let _ = GlobalUnlock(h_mem);

            let _ = SetClipboardData(CF_UNICODETEXT, HANDLE(h_mem.0));

            // 3. Register and attach Windows 10/11 Clipboard History Exclusion formats
            Self::set_history_exclusion_flags();

            let _ = CloseClipboard();
        }

        Ok(Self {
            backup_text,
            is_restored: false,
        })
    }

    /// Sets Windows privacy atoms to prevent speech text from saving into Win + V history or cloud clipboard.
    unsafe fn set_history_exclusion_flags() {
        let cf_exclude = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        let cf_can_include = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        let cf_can_upload = RegisterClipboardFormatW(w!("CanUploadToCloudClipboard"));

        // Format: DWORD = 0
        if cf_can_include != 0 {
            if let Ok(h_zero) = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, std::mem::size_of::<u32>()) {
                let _ = SetClipboardData(cf_can_include, HANDLE(h_zero.0));
            }
        }

        if cf_can_upload != 0 {
            if let Ok(h_zero) = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, std::mem::size_of::<u32>()) {
                let _ = SetClipboardData(cf_can_upload, HANDLE(h_zero.0));
            }
        }

        if cf_exclude != 0 {
            if let Ok(h_dummy) = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, 1) {
                let _ = SetClipboardData(cf_exclude, HANDLE(h_dummy.0));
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
    pub fn dispatch_paste(&self, is_legacy_terminal: bool) -> Result<(), InjectionError> {
        if is_legacy_terminal {
            // Send Shift + Insert for legacy cmd/powershell console hosts
            Self::send_key_combination(VK_SHIFT.0, VK_INSERT.0)
        } else {
            // Send Ctrl + V for modern editors, browsers, and Windows Terminal
            Self::send_key_combination(VK_CONTROL.0, VK_V.0)
        }
    }

    /// Simulates a 2-key chord down and up via Win32 SendInput.
    fn send_key_combination(modifier_vk: u16, key_vk: u16) -> Result<(), InjectionError> {
        let inputs = [
            // Modifier Down
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(modifier_vk),
                        wScan: 0,
                        dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS(0),
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            },
            // Key Down
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(key_vk),
                        wScan: 0,
                        dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS(0),
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            },
            // Key Up
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(key_vk),
                        wScan: 0,
                        dwFlags: KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            },
            // Modifier Up
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(modifier_vk),
                        wScan: 0,
                        dwFlags: KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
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

    /// Restores the original clipboard contents after giving target app time to consume the paste.
    pub fn restore_clipboard(mut self) {
        self.perform_restore();
    }

    fn perform_restore(&mut self) {
        if self.is_restored {
            return;
        }
        self.is_restored = true;

        // Synchronized consumption delay: target app processes Ctrl+V from its message queue
        std::thread::sleep(Duration::from_millis(35));

        if let Some(ref backup) = self.backup_text {
            if Self::acquire_clipboard_with_retry().is_ok() {
                unsafe {
                    let _ = EmptyClipboard();
                    let size_bytes = backup.len() * std::mem::size_of::<u16>();
                    if let Ok(h_mem) = GlobalAlloc(GMEM_MOVEABLE, size_bytes) {
                        let ptr = GlobalLock(h_mem) as *mut u16;
                        if !ptr.is_null() {
                            ptr::copy_nonoverlapping(backup.as_ptr(), ptr, backup.len());
                            let _ = GlobalUnlock(h_mem);
                            let _ = SetClipboardData(CF_UNICODETEXT, HANDLE(h_mem.0));
                        }
                    }
                    let _ = CloseClipboard();
                }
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
    /// Injects finalized speech transcription into the target application.
    pub fn inject(text: &str, context: &WindowContext) -> Result<(), InjectionError> {
        let is_legacy_terminal = context.category == AppCategory::Terminal
            && (context.executable_name.contains("cmd.exe")
                || context.executable_name.contains("powershell.exe"));

        let guard = ClipboardGuard::prepare(text)?;
        guard.dispatch_paste(is_legacy_terminal)?;
        guard.restore_clipboard();

        Ok(())
    }

    /// Fallback direct Unicode keystroke simulation using SendInput without touching clipboard.
    pub fn inject_direct_unicode(text: &str) -> Result<(), InjectionError> {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let mut inputs = Vec::with_capacity(utf16.len() * 2);

        for char_code in utf16 {
            // Key Down (Unicode)
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(0),
                        wScan: char_code,
                        dwFlags: KEYEVENTF_UNICODE,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
            // Key Up (Unicode)
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(0),
                        wScan: char_code,
                        dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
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
}
