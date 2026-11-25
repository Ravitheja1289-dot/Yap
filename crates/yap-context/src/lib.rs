//! # Active Window Detection and Context Awareness Subsystem
//!
//! Inspects the foreground OS window handle (`GetForegroundWindow`), resolves process binary
//! paths and window titles, classifies target applications into semantic categories (Code, Terminal,
//! Chat, Document), determines token elevation status, enforces sensitive application denylisting
//! (password managers, authentication brokers), and asynchronously queries Windows UI Automation
//! (`IUIAutomationTextPattern`) to distinguish active selection from preceding caret context
//! while strictly guarding against password fields.

use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;
use windows::core::{Interface, Result as WinResult, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern,
    TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start, TextUnit_Character,
    UIA_IsPasswordPropertyId, UIA_TextPatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, SendMessageTimeoutW, SMTO_ABORTIFHUNG,
    WM_GETTEXT, WM_GETTEXTLENGTH,
};

/// Denylist of sensitive credential managers, vaults, and OS authentication dialogs.
/// When any of these executables has foreground focus, text injection and context
/// extraction MUST be completely disabled to prevent credential leakage.
pub const SENSITIVE_PROCESS_DENYLIST: &[&str] = &[
    "1password.exe",
    "bitwarden.exe",
    "keepass.exe",
    "credentialuibroker.exe",
];

/// Checks if an executable name or path matches any binary in the sensitive denylist.
/// Matching is strictly case-insensitive and operates on the file name component.
pub fn is_sensitive_process(exe_name: &str) -> bool {
    let lower = exe_name.to_lowercase();
    let file_name = Path::new(&lower)
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or(&lower);

    SENSITIVE_PROCESS_DENYLIST
        .iter()
        .any(|&denied| file_name == denied || lower.ends_with(&format!("\\{}", denied)))
}

/// RAII wrapper for Win32 OS process or token `HANDLE` to guarantee `CloseHandle()` on drop.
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
    #[error("Target process is a sensitive credential manager or vault")]
    SensitiveProcessBlocked,
    #[error("Failed to query process handle: {0}")]
    ProcessQueryFailed(#[from] windows::core::Error),
    #[error("UI Automation extraction timed out or failed")]
    UiaFailed,
}

/// Semantic category of the active target application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AppCategory {
    CodeEditor,
    Terminal,
    ChatCollaboration,
    DocumentEmail,
    Browser,
    #[default]
    Generic,
}

/// Complete captured metadata snapshot of the active window.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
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

impl WindowContext {
    /// Merges caret inspection results into this window context snapshot.
    pub fn with_caret_context(mut self, caret: CaretContext) -> Self {
        self.preceding_text = caret.preceding_text;
        self.selected_text = caret.selected_text;
        self.has_selection = caret.has_selection;
        self
    }
}

/// Context extracted from the active focus / caret via Windows UI Automation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaretContext {
    pub preceding_text: Option<String>,
    pub selected_text: Option<String>,
    pub has_selection: bool,
    pub is_password: bool,
}

pub struct ActiveWindowDetector;

impl ActiveWindowDetector {
    /// Captures active foreground window metadata synchronously (< 2ms).
    /// Uses non-blocking `SendMessageTimeoutW` (15ms timeout) to query window titles safely
    /// without risking deadlocks on hung or unresponsive desktop windows.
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
        let is_elevated = Self::is_process_elevated(process_id);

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
            is_elevated,
        })
    }

    /// Determines whether the target process is running with administrative (elevated) token privileges.
    /// Safely opens the process token with `TOKEN_QUERY` and inspects `TokenElevation`.
    pub fn is_process_elevated(pid: u32) -> bool {
        unsafe {
            let raw_proc = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                Ok(h) => h,
                Err(_) => return false,
            };
            let _proc_handle = AutoHandle(raw_proc);

            let mut token_handle = HANDLE::default();
            if OpenProcessToken(raw_proc, TOKEN_QUERY, &mut token_handle).is_err() {
                return false;
            }
            let _token_guard = AutoHandle(token_handle);

            let mut elevation = TOKEN_ELEVATION::default();
            let mut return_length = 0u32;
            let success = GetTokenInformation(
                token_handle,
                TokenElevation,
                Some(&mut elevation as *mut _ as *mut _),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut return_length,
            );

            if success.is_ok() {
                elevation.TokenIsElevated != 0
            } else {
                false
            }
        }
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

    /// Queries the window text/title with a 15ms timeout to prevent hung window deadlocks.
    /// Direct `GetWindowTextW` blocks indefinitely if the target GUI thread is hung or modal.
    /// `SendMessageTimeoutW` with `SMTO_ABORTIFHUNG` and a 15ms timeout guarantees prompt return.
    pub fn query_window_title(hwnd: HWND) -> String {
        unsafe {
            let mut length: usize = 0;
            let res = SendMessageTimeoutW(
                hwnd,
                WM_GETTEXTLENGTH,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                15,
                Some(&mut length),
            );
            if res.0 == 0 || length == 0 {
                return String::new();
            }

            // Allocate buffer (length + 1 for null terminator)
            let mut buffer = vec![0u16; length + 1];
            let mut read_len: usize = 0;
            let res2 = SendMessageTimeoutW(
                hwnd,
                WM_GETTEXT,
                WPARAM(buffer.len()),
                LPARAM(buffer.as_mut_ptr() as isize),
                SMTO_ABORTIFHUNG,
                15,
                Some(&mut read_len),
            );

            if res2.0 != 0 && read_len > 0 {
                String::from_utf16_lossy(&buffer[..read_len])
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
            if title_lower.contains("github")
                || title_lower.contains("gitlab")
                || title_lower.contains("pull request")
            {
                return AppCategory::CodeEditor;
            }
            return AppCategory::Browser;
        }

        AppCategory::Generic
    }

    /// Checks whether the focused element is a password/credential entry field.
    /// Inspects both `CurrentIsPassword()` and the `UIA_IsPasswordPropertyId` property.
    pub fn is_focused_element_password(element: &IUIAutomationElement) -> bool {
        // 1. Check using CurrentIsPassword() method
        if let Ok(is_pwd) = unsafe { element.CurrentIsPassword() } {
            if is_pwd.as_bool() {
                return true;
            }
        }

        // 2. Fallback check using UIA_IsPasswordPropertyId property lookup
        if let Ok(var) = unsafe { element.GetCurrentPropertyValue(UIA_IsPasswordPropertyId) } {
            if let Ok(b) = bool::try_from(&var) {
                if b {
                    return true;
                }
            }
        }

        false
    }

    /// Asynchronously extracts caret and selection context via Windows UI Automation.
    /// Runs on a dedicated background thread with COM MTA initialization.
    /// Returns `CaretContext` distinguishing `selected_text` from `preceding_text`.
    pub fn extract_caret_context_async() -> crossbeam::channel::Receiver<CaretContext> {
        let (tx, rx) = crossbeam::channel::bounded(1);

        std::thread::Builder::new()
            .name("yap-uia-probe".into())
            .spawn(move || {
                let context = unsafe { Self::extract_uia_context_internal() };
                let _ = tx.send(context);
            })
            .ok();

        rx
    }

    /// Backwards-compatible preceding text extractor.
    pub fn extract_preceding_text_async() -> crossbeam::channel::Receiver<Option<String>> {
        let (tx, rx) = crossbeam::channel::bounded(1);

        std::thread::Builder::new()
            .name("yap-uia-preceding".into())
            .spawn(move || {
                let context = unsafe { Self::extract_uia_context_internal() };
                let _ = tx.send(context.preceding_text);
            })
            .ok();

        rx
    }

    /// Internal UI Automation query.
    ///
    /// # Safety and Resource Invariants
    /// Initializes COM MTA on this dedicated thread. All COM smart pointers
    /// (`automation`, `focused_element`, `pattern_obj`, `text_pattern`, ranges)
    /// MUST be scoped strictly within an inner block so they are released/dropped
    /// BEFORE `CoUninitialize()` is invoked, preventing access violations during teardown.
    unsafe fn extract_uia_context_internal() -> CaretContext {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return CaretContext::default();
        }

        let result = (|| {
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).ok()?;
            let focused_element: IUIAutomationElement = automation.GetFocusedElement().ok()?;

            // Check if focused element is a password field
            if Self::is_focused_element_password(&focused_element) {
                return Some(CaretContext {
                    preceding_text: None,
                    selected_text: None,
                    has_selection: false,
                    is_password: true,
                });
            }

            // Query text pattern
            let pattern_obj = focused_element.GetCurrentPattern(UIA_TextPatternId).ok()?;
            let text_pattern: IUIAutomationTextPattern = pattern_obj.cast().ok()?;

            let mut preceding_text = None;
            let mut selected_text = None;
            let mut has_selection = false;

            if let Ok(selection_ranges) = text_pattern.GetSelection() {
                let length = selection_ranges.Length().unwrap_or(0);
                if length > 0 {
                    if let Ok(range) = selection_ranges.GetElement(0) {
                        // Check if range endpoints differ (i.e. active selection vs collapsed caret)
                        let is_collapsed = range
                            .CompareEndpoints(
                                TextPatternRangeEndpoint_Start,
                                &range,
                                TextPatternRangeEndpoint_End,
                            )
                            .unwrap_or(0)
                            == 0;

                        if !is_collapsed {
                            // Text is actively selected by the user
                            if let Ok(bstr) = range.GetText(512) {
                                let s = bstr.to_string();
                                if !s.is_empty() {
                                    selected_text = Some(s);
                                    has_selection = true;
                                }
                            }

                            // Capture preceding context before the selection starts
                            if let Ok(preceding_range) = range.Clone() {
                                let _ = preceding_range.MoveEndpointByRange(
                                    TextPatternRangeEndpoint_End,
                                    &range,
                                    TextPatternRangeEndpoint_Start,
                                );
                                let _ = preceding_range.MoveEndpointByUnit(
                                    TextPatternRangeEndpoint_Start,
                                    TextUnit_Character,
                                    -128,
                                );
                                if let Ok(bstr) = preceding_range.GetText(128) {
                                    let s = bstr.to_string();
                                    if !s.is_empty() {
                                        preceding_text = Some(s);
                                    }
                                }
                            }
                        } else {
                            // Caret has no active selection (normal typing cursor).
                            // Clone range and move the start endpoint backwards to capture preceding text.
                            if let Ok(caret_range) = range.Clone() {
                                let _ = caret_range.MoveEndpointByUnit(
                                    TextPatternRangeEndpoint_Start,
                                    TextUnit_Character,
                                    -128,
                                );
                                if let Ok(bstr) = caret_range.GetText(128) {
                                    let s = bstr.to_string();
                                    if !s.is_empty() {
                                        preceding_text = Some(s);
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Fallback: document range if preceding text is still empty and no active selection
            if preceding_text.is_none() && !has_selection {
                if let Ok(doc_range) = text_pattern.DocumentRange() {
                    if let Ok(bstr) = doc_range.GetText(128) {
                        let s = bstr.to_string();
                        if !s.is_empty() {
                            preceding_text = Some(s);
                        }
                    }
                }
            }

            Some(CaretContext {
                preceding_text,
                selected_text,
                has_selection,
                is_password: false,
            })
        })();

        CoUninitialize();
        result.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_classification() {
        assert_eq!(
            ActiveWindowDetector::classify("code.exe", "main.rs - project"),
            AppCategory::CodeEditor
        );
        assert_eq!(
            ActiveWindowDetector::classify("WindowsTerminal.exe", "pwsh"),
            AppCategory::Terminal
        );
        assert_eq!(
            ActiveWindowDetector::classify("slack.exe", "engineering-team"),
            AppCategory::ChatCollaboration
        );
        assert_eq!(
            ActiveWindowDetector::classify("winword.exe", "Document1"),
            AppCategory::DocumentEmail
        );
        assert_eq!(
            ActiveWindowDetector::classify("chrome.exe", "Gmail - Inbox"),
            AppCategory::DocumentEmail
        );
        assert_eq!(
            ActiveWindowDetector::classify("chrome.exe", "Pull Request #42"),
            AppCategory::CodeEditor
        );
        assert_eq!(
            ActiveWindowDetector::classify("chrome.exe", "Google Search"),
            AppCategory::Browser
        );
        assert_eq!(
            ActiveWindowDetector::classify("unknown_app.exe", "Some Window"),
            AppCategory::Generic
        );
    }

    #[test]
    fn test_sensitive_process_denylist() {
        assert!(is_sensitive_process("1password.exe"));
        assert!(is_sensitive_process("bitwarden.exe"));
        assert!(is_sensitive_process("keepass.exe"));
        assert!(is_sensitive_process("credentialuibroker.exe"));

        // Case-insensitivity
        assert!(is_sensitive_process("1Password.exe"));
        assert!(is_sensitive_process("BITWARDEN.EXE"));
        assert!(is_sensitive_process("KeePass.EXE"));
        assert!(is_sensitive_process("CredentialUIBroker.exe"));

        // Full directory path resolution
        assert!(is_sensitive_process(r"C:\Program Files\1Password\1password.exe"));
        assert!(is_sensitive_process(r"C:\Users\User\AppData\Local\Bitwarden\bitwarden.exe"));
        assert!(is_sensitive_process(r"C:\Windows\System32\CredentialUIBroker.exe"));

        // Non-sensitive processes must return false
        assert!(!is_sensitive_process("code.exe"));
        assert!(!is_sensitive_process("chrome.exe"));
        assert!(!is_sensitive_process("notepad.exe"));
        assert!(!is_sensitive_process("slack.exe"));
    }

    #[test]
    fn test_caret_context_defaults() {
        let default_ctx = CaretContext::default();
        assert_eq!(default_ctx.preceding_text, None);
        assert_eq!(default_ctx.selected_text, None);
        assert!(!default_ctx.has_selection);
        assert!(!default_ctx.is_password);
    }

    #[test]
    fn test_window_context_with_caret_context() {
        let win = WindowContext {
            hwnd: 12345,
            process_id: 100,
            executable_name: "code.exe".into(),
            full_binary_path: "C:\\code.exe".into(),
            window_title: "main.rs".into(),
            category: AppCategory::CodeEditor,
            preceding_text: None,
            selected_text: None,
            has_selection: false,
            is_elevated: false,
        };

        let caret = CaretContext {
            preceding_text: Some("fn main() ".into()),
            selected_text: Some("selected code".into()),
            has_selection: true,
            is_password: false,
        };

        let enriched = win.with_caret_context(caret);
        assert_eq!(enriched.preceding_text, Some("fn main() ".into()));
        assert_eq!(enriched.selected_text, Some("selected code".into()));
        assert!(enriched.has_selection);
        assert!(!enriched.is_elevated);
    }

    #[test]
    fn test_is_process_elevated_on_current_process() {
        let current_pid = std::process::id();
        // Should execute cleanly without panicking or leaking handles
        let _elevated = ActiveWindowDetector::is_process_elevated(current_pid);
    }
}
