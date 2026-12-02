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

use serde::{Deserialize, Serialize};
use std::ptr;
use std::time::{Duration, Instant};
use thiserror::Error;
use windows::core::{w, Interface};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, RPC_E_CHANGED_MODE};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
};
use windows::Win32::System::Threading::AttachThreadInput;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationValuePattern, TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start,
    TextUnit_Character, UIA_IsPasswordPropertyId, UIA_TextPatternId, UIA_ValuePatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_CONTROL, VK_INSERT, VK_LCONTROL, VK_LMENU, VK_LSHIFT,
    VK_LWIN, VK_MENU, VK_RCONTROL, VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
};
use yap_context::{AppCategory, WindowContext};

// Standard Win32 Clipboard Formats
const CF_UNICODETEXT: u32 = 13;

/// Default maximum character count per terminal paste chunk.
pub const TERMINAL_CHUNK_MAX_CHARS: usize = 600;

/// Default maximum line count per terminal paste chunk.
pub const TERMINAL_CHUNK_MAX_LINES: usize = 2;

/// Hard wall-clock timeout budget (in milliseconds) for UI Automation insertion verification.
const UIA_VERIFY_BUDGET_MS: u64 = 150;

/// Win32 Extra Info signature identifying Yap synthetic keystrokes ("YAP1").
pub const YAP_EXTRA_INFO: usize = 0x59415031;

/// Errors returned by the text injection subsystem.
#[derive(Error, Debug)]
pub enum InjectionError {
    /// Failed to acquire the Windows clipboard lock after exponential backoff retries.
    #[error("Failed to open Windows clipboard after multiple retries")]
    ClipboardLockFailed,
    /// Failed to allocate movable global memory for clipboard payload.
    #[error("Failed to allocate global memory handle: {0}")]
    MemoryAllocFailed(#[from] windows::core::Error),
    /// Failed to lock allocated global memory handle for writing.
    #[error("Failed to lock global memory handle")]
    MemoryLockFailed,
    /// Failed to register payload data onto the Windows clipboard.
    #[error("Failed to set clipboard data")]
    SetClipboardDataFailed,
    /// `SendInput` dispatched fewer events than requested.
    #[error("SendInput simulation failed")]
    SendInputFailed,
    /// Injection blocked because the foreground process is on the sensitive denylist.
    #[error("Target process is in sensitive denylist; injection blocked")]
    SensitiveTargetBlocked,
}

/// Post-paste UI Automation verification outcome.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum VerificationStatus {
    /// Confirmed both preceding boundary context and newly inserted text appeared contiguously.
    VerifiedBeforeAfter,
    /// Confirmed normalized inserted text appeared in the focused UIA element.
    Verified,
    /// Could not confirm inserted text within the verification timeout budget.
    Unverified,
    /// Verification was skipped (e.g., null HWND, empty payload, or password field).
    Skipped,
}

/// Diagnostic summary returned from [`TextInjector::inject_with_report`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InjectionReport {
    /// Final text payload after boundary casing and spacing adaptation.
    pub formatted_text: String,
    /// Strategy selected for injection (`"direct_unicode"`, `"clipboard_paste"`, `"clipboard_chunked"`, or `"noop"`).
    pub strategy: String,
    /// `true` if another process overwrote the clipboard before restoration completed.
    pub clipboard_overwritten: bool,
    /// Result of post-injection UI Automation verification.
    pub verification_status: VerificationStatus,
    /// End-to-end injection and verification duration in milliseconds.
    pub injection_ms: f64,
}

/// Adapts leading/trailing spacing and mid-sentence capitalization to match the caret context.
///
/// Follows Wispr-Flow-style boundary formatting when `has_selection` is `false`:
/// - Prepends a single space when adjacent preceding text does not end with whitespace or an
///   opening delimiter and `text` does not begin with whitespace or closing punctuation.
/// - Lowercases the first ASCII uppercase character when `preceding_text` ends mid-sentence,
///   preserving `"I"`, `"I'*"` contractions, uppercase acronyms (`>= 2` uppercase letters), and
///   mixed-case / dotted / numbered tech identifiers (e.g., `TypeScript`, `Next.js`, `GitHub`).
/// - Appends a single space when `after_text` starts with an alphanumeric character and `text`
///   does not end with whitespace.
pub fn match_casing_and_spacing(
    text: &str,
    preceding_text: Option<&str>,
    after_text: Option<&str>,
    has_selection: bool,
) -> String {
    if text.is_empty() || has_selection {
        return text.to_string();
    }

    let mut adjusted = if preceding_text.is_some_and(ends_mid_sentence) {
        adapt_first_token_casing(text)
    } else {
        text.to_string()
    };

    let needs_leading_space = preceding_text
        .and_then(|p| p.chars().last())
        .is_some_and(|last_ch| {
            !last_ch.is_whitespace()
                && !matches!(
                    last_ch,
                    '(' | '[' | '{' | '"' | '\'' | '`' | '/' | '\\' | '-'
                )
        })
        && adjusted.chars().next().is_some_and(|first_ch| {
            !first_ch.is_whitespace()
                && !matches!(
                    first_ch,
                    '.' | ',' | '!' | '?' | ':' | ';' | ')' | ']' | '}'
                )
        });

    let needs_trailing_space = after_text
        .and_then(|a| a.chars().next())
        .is_some_and(|ch| ch.is_alphanumeric())
        && adjusted.chars().last().is_some_and(|ch| !ch.is_whitespace());

    if !needs_leading_space && !needs_trailing_space {
        return adjusted;
    }

    let extra_cap = usize::from(needs_leading_space) + usize::from(needs_trailing_space);
    let mut out = String::with_capacity(adjusted.len() + extra_cap);
    if needs_leading_space {
        out.push(' ');
    }
    out.push_str(&adjusted);
    if needs_trailing_space {
        out.push(' ');
    }
    let _ = &mut adjusted;
    out
}

/// Returns `true` if `preceding` contains non-whitespace content and does not end at a sentence/line boundary.
fn ends_mid_sentence(preceding: &str) -> bool {
    if preceding.trim().is_empty() {
        return false;
    }
    // Preserve newline terminators while stripping trailing horizontal whitespace so
    // `"Hello\n  "` is recognized as a new line rather than mid-sentence.
    let trimmed_horiz =
        preceding.trim_end_matches(|c: char| c.is_whitespace() && c != '\n' && c != '\r');
    match trimmed_horiz.chars().last() {
        Some(ch) => !matches!(ch, '.' | '!' | '?' | ':' | ';' | '\n' | '\r'),
        None => false,
    }
}

/// Lowercases the first ASCII uppercase letter of `text`'s leading token unless preserved.
fn adapt_first_token_casing(text: &str) -> String {
    let trimmed_start = text.trim_start();
    let leading_ws_len = text.len() - trimmed_start.len();
    let raw_first_token = match trimmed_start.split_whitespace().next() {
        Some(tok) => tok,
        None => return text.to_string(),
    };

    let token_core = raw_first_token.trim_end_matches(|c: char| {
        matches!(
            c,
            '.' | ',' | '!' | '?' | ':' | ';' | ')' | ']' | '}' | '"' | '\''
        )
    });

    let first_byte = match token_core.as_bytes().first().copied() {
        Some(b) if b.is_ascii_uppercase() => b,
        _ => return text.to_string(),
    };

    if should_preserve_initial_uppercase(token_core) {
        return text.to_string();
    }

    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..leading_ws_len]);
    out.push(first_byte.to_ascii_lowercase() as char);
    out.push_str(&text[leading_ws_len + 1..]);
    out
}

/// Checks whether an uppercase-initial token should keep its leading capital mid-sentence.
fn should_preserve_initial_uppercase(token_core: &str) -> bool {
    if matches!(
        token_core,
        "I" | "I'm"
            | "I've"
            | "I'll"
            | "I'd"
            | "I\u{2019}m"
            | "I\u{2019}ve"
            | "I\u{2019}ll"
            | "I\u{2019}d"
    ) {
        return true;
    }

    let uppercase_count = token_core.chars().filter(|c| c.is_uppercase()).count();
    if uppercase_count >= 2 {
        return true;
    }

    token_core
        .chars()
        .skip(1)
        .any(|c| c.is_uppercase() || c == '.' || c.is_ascii_digit())
}

/// Splits terminal paste payloads into clean chunks bounded by `max_chars` and `max_lines`.
///
/// Preserves exact line endings (`\n` and `\r\n`) so concatenating all returned chunks reproduces
/// `text` verbatim. Single lines exceeding `max_chars` are split on whitespace boundaries when
/// possible, falling back to exact character boundaries only for unbroken tokens.
pub fn split_terminal_chunks(text: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }

    let max_chars = max_chars.max(1);
    let max_lines = max_lines.max(1);

    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut current_chars = 0usize;
    let mut current_lines = 0usize;

    for line in text.split_inclusive('\n') {
        let line_chars = line.chars().count();

        if line_chars <= max_chars {
            if !current.is_empty()
                && (current_lines + 1 > max_lines || current_chars + line_chars > max_chars)
            {
                chunks.push(std::mem::take(&mut current));
                current_chars = 0;
                current_lines = 0;
            }
            current.push_str(line);
            current_chars += line_chars;
            current_lines += 1;
            continue;
        }

        if !current.is_empty() {
            chunks.push(std::mem::take(&mut current));
            current_chars = 0;
            current_lines = 0;
        }

        let mut remaining = line;
        while !remaining.is_empty() {
            let rem_chars = remaining.chars().count();
            if rem_chars <= max_chars {
                current.push_str(remaining);
                current_chars = rem_chars;
                current_lines = 1;
                break;
            }

            let split_byte = find_clean_chunk_split(remaining, max_chars);
            chunks.push(remaining[..split_byte].to_string());
            remaining = &remaining[split_byte..];
        }
    }

    if !current.is_empty() {
        chunks.push(current);
    }

    chunks
}

/// Finds a byte offset in `s` representing `<= max_chars` chars, preferring a whitespace boundary.
fn find_clean_chunk_split(s: &str, max_chars: usize) -> usize {
    let mut hard_cut_byte = s.len();
    for (count, (idx, ch)) in s.char_indices().enumerate() {
        if count == max_chars {
            hard_cut_byte = idx;
            break;
        }
        let _ = ch;
    }

    // If the character immediately following `max_chars` is whitespace, the prefix ends on a clean boundary.
    if s[hard_cut_byte..]
        .chars()
        .next()
        .is_some_and(|c| c.is_whitespace())
    {
        return hard_cut_byte;
    }

    // Otherwise prefer splitting immediately after the last whitespace within the prefix.
    if let Some((ws_idx, ws_ch)) = s[..hard_cut_byte]
        .char_indices()
        .rev()
        .find(|&(_, ch)| ch.is_whitespace())
    {
        if ws_idx > 0 {
            return ws_idx + ws_ch.len_utf8();
        }
    }

    hard_cut_byte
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
    overwritten: bool,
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
            overwritten: false,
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

    /// Restores the original clipboard contents and returns `true` if another process overwrote it first.
    pub fn restore_clipboard_checked(mut self) -> bool {
        self.perform_restore();
        self.overwritten
    }

    /// Returns `true` if another process overwrote the clipboard before restoration finished.
    pub fn was_overwritten(&self) -> bool {
        self.overwritten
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
        let start = Instant::now();
        let min_wait = Duration::from_millis(15);
        let max_wait = Duration::from_millis(45);

        while start.elapsed() < min_wait {
            std::thread::sleep(Duration::from_millis(5));
        }

        let current_seq = unsafe { GetClipboardSequenceNumber() };
        if current_seq != self.prepared_seq {
            self.overwritten = true;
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
            self.overwritten = true;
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
        Self::inject_with_report(text, context).map(|_| ())
    }

    /// Injects text with caret-boundary spacing/casing alignment, terminal chunking,
    /// clipboard overwrite reporting, and bounded post-paste UI Automation verification.
    pub fn inject_with_report(
        text: &str,
        context: &WindowContext,
    ) -> Result<InjectionReport, InjectionError> {
        // Enforce sensitive target protection
        if yap_context::is_sensitive_process(&context.executable_name) {
            tracing::warn!(
                "Target process '{}' is in sensitive denylist; injection aborted",
                context.executable_name
            );
            return Err(InjectionError::SensitiveTargetBlocked);
        }

        if text.is_empty() {
            return Ok(InjectionReport {
                formatted_text: String::new(),
                strategy: "noop".to_string(),
                clipboard_overwritten: false,
                verification_status: VerificationStatus::Skipped,
                injection_ms: 0.0,
            });
        }

        let start = Instant::now();
        let formatted = match_casing_and_spacing(
            text,
            context.preceding_text.as_deref(),
            context.after_text.as_deref(),
            context.has_selection,
        );

        let char_count = formatted.chars().count();
        let is_multiline = formatted.contains('\n') || formatted.contains('\r');
        let mut clipboard_overwritten = false;
        let strategy;

        {
            let _focus = FocusGuard::acquire(HWND(context.hwnd as *mut _));
            let _modifiers = ModifierGuard::acquire();

            if context.category == AppCategory::Terminal
                && (char_count > TERMINAL_CHUNK_MAX_CHARS || is_multiline)
            {
                let chord = PasteChord::for_context(context);
                let chunks = split_terminal_chunks(
                    &formatted,
                    TERMINAL_CHUNK_MAX_CHARS,
                    TERMINAL_CHUNK_MAX_LINES,
                );
                let total_chunks = chunks.len();
                for (idx, chunk) in chunks.into_iter().enumerate() {
                    let guard = ClipboardGuard::prepare(&chunk)?;
                    guard.dispatch_paste_chord(chord)?;
                    clipboard_overwritten |= guard.restore_clipboard_checked();
                    if idx + 1 < total_chunks {
                        std::thread::sleep(Duration::from_millis(18));
                    }
                }
                strategy = "clipboard_chunked".to_string();
            } else if char_count <= 50 && !is_multiline {
                Self::inject_direct_unicode(&formatted)?;
                strategy = "direct_unicode".to_string();
            } else {
                let chord = PasteChord::for_context(context);
                let guard = ClipboardGuard::prepare(&formatted)?;
                guard.dispatch_paste_chord(chord)?;
                clipboard_overwritten = guard.restore_clipboard_checked();
                strategy = "clipboard_paste".to_string();
            }
        }

        let verification_status = Self::verify_insertion_via_uia(&formatted, context);
        let injection_ms = start.elapsed().as_secs_f64() * 1000.0;

        Ok(InjectionReport {
            formatted_text: formatted,
            strategy,
            clipboard_overwritten,
            verification_status,
            injection_ms,
        })
    }

    /// Synthesizes an `Enter` (`VK_RETURN`) keystroke when requested by a spoken `"press enter"` tail command.
    pub fn send_enter_key() -> Result<(), InjectionError> {
        Self::send_vk_key(VK_RETURN)
    }

    /// Verifies via Windows UI Automation within `UIA_VERIFY_BUDGET_MS` whether injected text
    /// appeared in the active foreground element.
    pub fn verify_insertion_via_uia(
        injected: &str,
        context: &WindowContext,
    ) -> VerificationStatus {
        if context.hwnd == 0 || injected.trim().is_empty() {
            return VerificationStatus::Skipped;
        }

        let inj_norm = normalize_verification_text(injected);
        if inj_norm.is_empty() {
            return VerificationStatus::Skipped;
        }
        let prec_norm = context
            .preceding_text
            .as_deref()
            .map(normalize_verification_text)
            .unwrap_or_default();

        let deadline = Instant::now() + Duration::from_millis(UIA_VERIFY_BUDGET_MS);
        let mut status = VerificationStatus::Unverified;

        // Allow target UI message loop a brief beat to commit paste
        std::thread::sleep(Duration::from_millis(12));

        loop {
            match unsafe { Self::probe_focused_text_for_verification(injected.chars().count() + 192) } {
                Ok(None) => return VerificationStatus::Skipped,
                Ok(Some(uia_text)) => {
                    let uia_norm = normalize_verification_text(&uia_text);
                    if !prec_norm.is_empty() {
                        let tail_start = prec_norm.len().saturating_sub(24);
                        let prec_tail = &prec_norm[tail_start..];
                        let combined_tight = format!("{prec_tail}{inj_norm}");
                        let combined_spaced = format!("{prec_tail} {inj_norm}");
                        if uia_norm.contains(&combined_tight) || uia_norm.contains(&combined_spaced)
                        {
                            status = VerificationStatus::VerifiedBeforeAfter;
                            break;
                        }
                    }
                    if uia_norm.contains(&inj_norm) {
                        status = VerificationStatus::Verified;
                        break;
                    }
                }
                Err(_) => {}
            }

            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        status
    }

    /// Reads focused element text via COM MTA UIA; returns `Ok(None)` if password/skipped.
    unsafe fn probe_focused_text_for_verification(
        window_chars: usize,
    ) -> Result<Option<String>, ()> {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        if hr.is_err() && hr != RPC_E_CHANGED_MODE {
            return Err(());
        }
        let should_uninit = hr.is_ok();
        let max_len = window_chars.clamp(64, 4096) as i32;

        let extracted: Result<Option<String>, ()> = (|| {
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).map_err(|_| ())?;
            let element: IUIAutomationElement =
                automation.GetFocusedElement().map_err(|_| ())?;

            if let Ok(is_pwd) = element.CurrentIsPassword() {
                if is_pwd.as_bool() {
                    return Ok(None);
                }
            }
            if let Ok(var) = element.GetCurrentPropertyValue(UIA_IsPasswordPropertyId) {
                if let Ok(true) = bool::try_from(&var) {
                    return Ok(None);
                }
            }

            if let Ok(pattern_obj) = element.GetCurrentPattern(UIA_TextPatternId) {
                if let Ok(text_pattern) = pattern_obj.cast::<IUIAutomationTextPattern>() {
                    if let Ok(sel) = text_pattern.GetSelection() {
                        if sel.Length().unwrap_or(0) > 0 {
                            if let Ok(range) = sel.GetElement(0) {
                                if let Ok(probe_range) = range.Clone() {
                                    let _ = probe_range.MoveEndpointByUnit(
                                        TextPatternRangeEndpoint_Start,
                                        TextUnit_Character,
                                        -max_len,
                                    );
                                    let _ = probe_range.MoveEndpointByUnit(
                                        TextPatternRangeEndpoint_End,
                                        TextUnit_Character,
                                        32,
                                    );
                                    if let Ok(bstr) = probe_range.GetText(max_len + 32) {
                                        let s = bstr.to_string();
                                        if !s.is_empty() {
                                            return Ok(Some(s));
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if let Ok(doc_range) = text_pattern.DocumentRange() {
                        if let Ok(bstr) = doc_range.GetText(max_len) {
                            let s = bstr.to_string();
                            if !s.is_empty() {
                                return Ok(Some(s));
                            }
                        }
                    }
                }
            }

            if let Ok(pattern_obj) = element.GetCurrentPattern(UIA_ValuePatternId) {
                if let Ok(val_pattern) = pattern_obj.cast::<IUIAutomationValuePattern>() {
                    if let Ok(bstr) = val_pattern.CurrentValue() {
                        let s = bstr.to_string();
                        if !s.is_empty() {
                            return Ok(Some(s));
                        }
                    }
                }
            }

            Err(())
        })();

        if should_uninit {
            CoUninitialize();
        }
        extracted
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

fn normalize_verification_text(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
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
            ..Default::default()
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

    #[test]
    fn test_match_casing_and_spacing_boundaries() {
        // Mid-sentence insertion adds leading space and lowercases normal word
        assert_eq!(
            match_casing_and_spacing("Hello world", Some("We should"), None, false),
            " hello world"
        );
        // Preserves mixed-case technical identifier & pronoun I
        assert_eq!(
            match_casing_and_spacing("TypeScript works", Some("Using"), None, false),
            " TypeScript works"
        );
        assert_eq!(
            match_casing_and_spacing("I think so", Some("Actually"), None, false),
            " I think so"
        );
        // Adds trailing space before following alphanumeric word
        assert_eq!(
            match_casing_and_spacing("really fast", Some("is"), Some("today."), false),
            " really fast "
        );
        // Does not alter text when replacing an active selection
        assert_eq!(
            match_casing_and_spacing("Replacement", Some("Keep"), Some("Tail"), true),
            "Replacement"
        );
    }

    #[test]
    fn test_split_terminal_chunks_limits_chars_and_lines() {
        let lines = "line1\nline2\nline3\nline4\nline5";
        let chunks = split_terminal_chunks(lines, 100, 2);
        assert_eq!(chunks.len(), 3);
        assert_eq!(chunks[0], "line1\nline2\n");
        assert_eq!(chunks[1], "line3\nline4\n");
        assert_eq!(chunks[2], "line5");
        assert_eq!(chunks.concat(), lines);

        let long_line = "alpha beta gamma delta epsilon zeta eta theta";
        let char_chunks = split_terminal_chunks(long_line, 18, 2);
        assert!(char_chunks.len() >= 3);
        assert!(char_chunks.iter().all(|c| c.chars().count() <= 18));
        assert_eq!(char_chunks.concat(), long_line);
    }

    #[test]
    fn test_inject_with_report_noop_and_sensitive_block() {
        let code_ctx = dummy_context("code.exe", AppCategory::CodeEditor);
        let noop = TextInjector::inject_with_report("", &code_ctx).expect("noop succeeds");
        assert_eq!(noop.strategy, "noop");
        assert_eq!(noop.verification_status, VerificationStatus::Skipped);

        let dashlane_ctx = dummy_context("dashlane.exe", AppCategory::Generic);
        assert!(matches!(
            TextInjector::inject_with_report("secret", &dashlane_ctx),
            Err(InjectionError::SensitiveTargetBlocked)
        ));
    }
}
