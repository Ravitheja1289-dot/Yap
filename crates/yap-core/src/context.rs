//! # Active Window Detection and Context Awareness Subsystem
//!
//! Inspects the foreground OS window handle (`GetForegroundWindow`), resolves process binary
//! paths and window titles, classifies target applications into semantic categories (Code, Terminal,
//! Chat, Document), and provides context awareness for speech formatting.

use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;
use windows::core::{Interface, Result as WinResult, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern,
    UIA_TextPatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
};

/// RAII wrapper for Win32 OS process `HANDLE` to guarantee `CloseHandle()` on drop.
struct AutoHandle(HANDLE);

impl Drop for AutoHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[derive(Error, Debug)]
pub enum ContextError {
    #[error("No active foreground window detected")]
    NoActiveWindow,
    #[error("Failed to query process handle: {0}")]
    ProcessQueryFailed(#[from] windows::core::Error),
    #[error("UI Automation extraction timed out or failed")]
    UiaFailed,
}

/// Semantic category of the active target application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppCategory {
    CodeEditor,
    Terminal,
    ChatCollaboration,
    DocumentEmail,
    Browser,
    Generic,
}

/// Complete captured metadata snapshot of the active window.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowContext {
    pub hwnd: usize,
    pub process_id: u32,
    pub executable_name: String,
    pub full_binary_path: String,
    pub window_title: String,
    pub category: AppCategory,
    pub preceding_text: Option<String>,
    pub selected_text: Option<String>,
    pub has_selection: bool,
    pub is_elevated: bool,
}

pub struct ActiveWindowDetector;

impl ActiveWindowDetector {
    /// Captures active foreground window metadata synchronously (< 2ms).
    pub fn capture_current() -> Result<WindowContext, ContextError> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return Err(ContextError::NoActiveWindow);
        }

        let mut process_id = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut process_id));
        }

        let (executable_name, full_binary_path) = Self::query_process_info(process_id)
            .unwrap_or_else(|_| ("unknown.exe".into(), "unknown".into()));

        let window_title = Self::query_window_title(hwnd);
        let category = Self::classify(&executable_name, &window_title);

        Ok(WindowContext {
            hwnd: hwnd.0 as usize,
            process_id,
            executable_name,
            full_binary_path,
            window_title,
            category,
            preceding_text: None,
            selected_text: None,
            has_selection: false,
            is_elevated: false,
        })
    }

    /// Queries the full executable path using limited query permissions (sandboxed-safe).
    /// Uses an RAII `AutoHandle` to ensure no OS process handles are leaked.
    fn query_process_info(pid: u32) -> WinResult<(String, String)> {
        unsafe {
            let raw_handle: HANDLE = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)?;
            let handle = AutoHandle(raw_handle);
            let mut buffer = [0u16; 1024];
            let mut size = buffer.len() as u32;

            QueryFullProcessImageNameW(
                handle.0,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &mut size,
            )?;

            let path_str = String::from_utf16_lossy(&buffer[..size as usize]);
            let exe_name = Path::new(&path_str)
                .file_name()
                .and_then(|f| f.to_str())
                .unwrap_or("unknown.exe")
                .to_lowercase();

            Ok((exe_name, path_str))
        }
    }

    /// Queries the window text/title.
    fn query_window_title(hwnd: HWND) -> String {
        unsafe {
            let length = GetWindowTextLengthW(hwnd);
            if length == 0 {
                return String::new();
            }

            let mut buffer = vec![0u16; (length + 1) as usize];
            let read_len = GetWindowTextW(hwnd, &mut buffer);
            if read_len > 0 {
                String::from_utf16_lossy(&buffer[..read_len as usize])
            } else {
                String::new()
            }
        }
    }

    /// Classifies executable and window title into target formatting categories.
    pub fn classify(exe_name: &str, window_title: &str) -> AppCategory {
        let exe_lower = exe_name.to_lowercase();
        let title_lower = window_title.to_lowercase();

        // 1. Code Editors & IDEs
        if exe_lower.contains("code.exe")
            || exe_lower.contains("cursor.exe")
            || exe_lower.contains("idea64.exe")
            || exe_lower.contains("pycharm64.exe")
            || exe_lower.contains("sublime_text.exe")
            || exe_lower.contains("devenv.exe")
            || exe_lower.contains("nvim")
        {
            return AppCategory::CodeEditor;
        }

        // 2. Terminals & Shells
        if exe_lower.contains("windowsterminal.exe")
            || exe_lower.contains("powershell.exe")
            || exe_lower.contains("cmd.exe")
            || exe_lower.contains("alacritty.exe")
            || exe_lower.contains("wezterm")
            || exe_lower.contains("mintty.exe")
            || exe_lower.contains("bash.exe")
        {
            return AppCategory::Terminal;
        }

        // 3. Chat & Messaging
        if exe_lower.contains("slack.exe")
            || exe_lower.contains("discord.exe")
            || exe_lower.contains("teams.exe")
            || exe_lower.contains("whatsapp.exe")
            || exe_lower.contains("telegram.exe")
            || exe_lower.contains("signal.exe")
        {
            return AppCategory::ChatCollaboration;
        }

        // 4. Documents & Emails
        if exe_lower.contains("winword.exe")
            || exe_lower.contains("outlook.exe")
            || exe_lower.contains("notion.exe")
            || exe_lower.contains("obsidian.exe")
            || exe_lower.contains("notepad.exe")
        {
            return AppCategory::DocumentEmail;
        }

        // 5. Web Browsers (Inspect title for sub-category heuristic)
        if exe_lower.contains("chrome.exe")
            || exe_lower.contains("msedge.exe")
            || exe_lower.contains("firefox.exe")
            || exe_lower.contains("brave.exe")
        {
            if title_lower.contains("gmail") || title_lower.contains("outlook") {
                return AppCategory::DocumentEmail;
            }
            if title_lower.contains("github") || title_lower.contains("gitlab") || title_lower.contains("pull request") {
                return AppCategory::CodeEditor;
            }
            return AppCategory::Browser;
        }

        AppCategory::Generic
    }

    /// Asynchronously extracts preceding caret text via Windows UI Automation.
    pub fn extract_caret_context_async() -> crossbeam::channel::Receiver<Option<String>> {
        let (tx, rx) = crossbeam::channel::bounded(1);

        std::thread::Builder::new()
            .name("yap-uia-probe".into())
            .spawn(move || {
                let context = unsafe { Self::extract_uia_text_internal() };
                let _ = tx.send(context);
            })
            .ok();

        rx
    }

    /// Internal UI Automation query.
    unsafe fn extract_uia_text_internal() -> Option<String> {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        let automation: IUIAutomation = match CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL) {
            Ok(a) => a,
            Err(_) => {
                CoUninitialize();
                return None;
            }
        };

        let focused_element: IUIAutomationElement = match automation.GetFocusedElement() {
            Ok(el) => el,
            Err(_) => {
                CoUninitialize();
                return None;
            }
        };

        let pattern_obj = match focused_element.GetCurrentPattern(UIA_TextPatternId) {
            Ok(p) => p,
            Err(_) => {
                CoUninitialize();
                return None;
            }
        };

        let text_pattern: IUIAutomationTextPattern = match pattern_obj.cast() {
            Ok(tp) => tp,
            Err(_) => {
                CoUninitialize();
                return None;
            }
        };

        let selection_ranges = match text_pattern.GetSelection() {
            Ok(r) => r,
            Err(_) => {
                CoUninitialize();
                return None;
            }
        };

        let length = selection_ranges.Length().unwrap_or(0);
        let mut result = None;

        if length > 0 {
            if let Ok(range) = selection_ranges.GetElement(0) {
                if let Ok(bstr) = range.GetText(128) {
                    let s = bstr.to_string();
                    if !s.is_empty() {
                        result = Some(s);
                    }
                }
            }
        }

        CoUninitialize();
        result
    }
}
