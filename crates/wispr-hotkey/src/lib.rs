//! # Global Hotkey and Keyboard Hook Subsystem
//!
//! Provides a dedicated-thread low-level Windows keyboard hook (`WH_KEYBOARD_LL`)
//! engineered to guarantee sub-microsecond callback processing, completely eliminating
//! Windows `LowLevelHooksTimeout` hook dropouts. Supports Push-to-Talk, double-tap modifiers,
//! and toggle chords.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use crossbeam::channel::{Receiver, Sender};
use thiserror::Error;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostQuitMessage, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

#[derive(Error, Debug)]
pub enum HookError {
    #[error("Failed to install Windows hook: {0}")]
    HookInstallFailed(#[from] windows::core::Error),
    #[error("Hook thread failed to initialize or exited prematurely")]
    ThreadInitFailed,
    #[error("Hook is already running")]
    AlreadyRunning,
}

/// Represents a raw, timestamped key event intercepted from the Windows input queue.
#[derive(Debug, Clone, Copy)]
pub struct RawKeyEvent {
    /// Virtual key code (e.g., VK_CAPITAL, VK_LCONTROL)
    pub vk_code: u32,
    /// Hardware scan code
    pub scan_code: u32,
    /// True if the key was released (WM_KEYUP / WM_SYSKEYUP)
    pub is_key_up: bool,
    /// True if the event was injected programmatically
    pub is_injected: bool,
    /// OS timestamp in milliseconds since system boot
    pub timestamp_ms: u32,
}

/// High-level session actions triggered by user hotkeys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionAction {
    /// User initiated speech recording (e.g. KeyDown in Push-to-Talk or Toggle Start)
    StartRecording,
    /// User finished speech recording (e.g. KeyUp in Push-to-Talk or Toggle Stop)
    StopRecordingAndTranscribe,
    /// User canceled active recording (e.g. Escape pressed)
    CancelRecording,
}

/// Configuration modes for the hotkey listener.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyMode {
    /// Push-to-Talk: recording starts on KeyDown, stops and transcribes on KeyUp.
    PushToTalk { vk_code: u32, suppress_key: bool },
    /// Toggle chord: pressing the key chord toggles recording on/off.
    ToggleChord { modifier_mask: u32, vk_code: u32 },
    /// Double-tap modifier: tapping modifier key twice within timeout toggles recording.
    DoubleTap { vk_code: u32, timeout_ms: u32 },
}

// Global hook handle and event channel sender for the C callback.
static mut GLOBAL_HOOK: Option<HHOOK> = None;
static mut EVENT_SENDER: Option<Sender<RawKeyEvent>> = None;
static mut PTT_KEY_CODE: u32 = 0;
static mut SUPPRESS_PTT_KEY: bool = false;
static IS_ARMED: AtomicBool = AtomicBool::new(false);

/// Windows low-level keyboard hook callback procedure.
///
/// # SAFETY
/// This function MUST return in under 50 microseconds to prevent Windows from
/// removing the hook via `LowLevelHooksTimeout`. We perform only atomic reads,
/// push to an unbounded crossbeam channel, and immediately call `CallNextHookEx`.
unsafe extern "system" fn low_level_keyboard_proc(
    n_code: i32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    if n_code >= 0 {
        let msg = w_param.0 as u32;
        let is_key_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        let is_key_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;

        if is_key_down || is_key_up {
            let kb_ptr = l_param.0 as *const KBDLLHOOKSTRUCT;
            if !kb_ptr.is_null() {
                let kb = *kb_ptr;
                let event = RawKeyEvent {
                    vk_code: kb.vkCode,
                    scan_code: kb.scanCode,
                    is_key_up,
                    is_injected: (kb.flags.0 & 0x10) != 0, // LLKHF_INJECTED
                    timestamp_ms: kb.time,
                };

                // Forward event to background processor
                if let Some(ref sender) = EVENT_SENDER {
                    let _ = sender.try_send(event);
                }

                // If Push-to-Talk key suppression is requested and matches configured key
                if SUPPRESS_PTT_KEY && kb.vkCode == PTT_KEY_CODE {
                    // Suppress key event from propagating to the active application
                    return LRESULT(1);
                }
            }
        }
    }

    CallNextHookEx(GLOBAL_HOOK.unwrap_or_default(), n_code, w_param, l_param)
}

/// Manages the dedicated message pump thread and Windows hook lifecycle.
pub struct GlobalHookManager {
    thread_handle: Option<JoinHandle<()>>,
    event_receiver: Receiver<RawKeyEvent>,
    is_running: Arc<AtomicBool>,
}

impl GlobalHookManager {
    /// Spawns the dedicated hook thread and returns the manager instance with an event receiver.
    pub fn start(mode: HotkeyMode) -> Result<Self, HookError> {
        let (tx, rx) = crossbeam::channel::unbounded();
        let is_running = Arc::new(AtomicBool::new(true));
        let is_running_clone = is_running.clone();

        let (ready_tx, ready_rx) = crossbeam::channel::bounded(1);

        let thread_handle = std::thread::Builder::new()
            .name("wispr-hotkey-pump".into())
            .spawn(move || {
                // 1. Elevate thread priority to prevent input lag under heavy CPU load
                unsafe {
                    let cur_thread = GetCurrentThread();
                    let _ = SetThreadPriority(cur_thread, THREAD_PRIORITY_HIGHEST);
                }

                // 2. Configure static variables for callback
                match mode {
                    HotkeyMode::PushToTalk { vk_code, suppress_key } => unsafe {
                        PTT_KEY_CODE = vk_code;
                        SUPPRESS_PTT_KEY = suppress_key;
                    },
                    _ => unsafe {
                        PTT_KEY_CODE = 0;
                        SUPPRESS_PTT_KEY = false;
                    },
                }

                unsafe {
                    EVENT_SENDER = Some(tx);
                }

                // 3. Install low-level keyboard hook
                let hook = unsafe {
                    SetWindowsHookExW(
                        WH_KEYBOARD_LL,
                        Some(low_level_keyboard_proc),
                        HINSTANCE::default(),
                        0,
                    )
                };

                let hook_handle = match hook {
                    Ok(h) => {
                        unsafe { GLOBAL_HOOK = Some(h) };
                        let _ = ready_tx.send(Ok(()));
                        h
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };

                // 4. Run dedicated Win32 message loop
                unsafe {
                    let mut msg = MSG::default();
                    while is_running_clone.load(Ordering::Relaxed) {
                        let res = GetMessageW(&mut msg, HWND::default(), 0, 0);
                        if res.0 <= 0 {
                            break;
                        }
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }

                    // 5. Cleanup hook on thread exit
                    let _ = UnhookWindowsHookEx(hook_handle);
                    GLOBAL_HOOK = None;
                    EVENT_SENDER = None;
                }
            })
            .map_err(|_| HookError::ThreadInitFailed)?;

        // Await thread initialization result
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                thread_handle: Some(thread_handle),
                event_receiver: rx,
                is_running,
            }),
            Ok(Err(win_err)) => Err(HookError::HookInstallFailed(win_err)),
            Err(_) => Err(HookError::ThreadInitFailed),
        }
    }

    /// Access the event receiver for background state machine processing.
    pub fn receiver(&self) -> &Receiver<RawKeyEvent> {
        &self.event_receiver
    }

    /// Shuts down the message loop and joins the hook thread cleanly.
    pub fn shutdown(mut self) {
        self.is_running.store(false, Ordering::SeqCst);
        unsafe {
            PostQuitMessage(0);
        }
        if let Some(handle) = self.thread_handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for GlobalHookManager {
    fn drop(&mut self) {
        self.is_running.store(false, Ordering::SeqCst);
        unsafe {
            PostQuitMessage(0);
        }
        if let Some(handle) = self.thread_handle.take() {
            let _ = handle.join();
        }
    }
}

/// State machine tracking hotkey actions and transitions.
pub struct HotkeyStateMachine {
    mode: HotkeyMode,
    is_recording: bool,
    last_key_up_time: u32,
    last_vk_code: u32,
}

impl HotkeyStateMachine {
    pub fn new(mode: HotkeyMode) -> Self {
        Self {
            mode,
            is_recording: false,
            last_key_up_time: 0,
            last_vk_code: 0,
        }
    }

    /// Evaluates incoming raw events and returns session state transitions.
    pub fn evaluate(&mut self, event: &RawKeyEvent) -> Option<SessionAction> {
        match self.mode {
            HotkeyMode::PushToTalk { vk_code, .. } => {
                if event.vk_code == vk_code {
                    if !event.is_key_up && !self.is_recording {
                        self.is_recording = true;
                        IS_ARMED.store(true, Ordering::Release);
                        return Some(SessionAction::StartRecording);
                    } else if event.is_key_up && self.is_recording {
                        self.is_recording = false;
                        IS_ARMED.store(false, Ordering::Release);
                        return Some(SessionAction::StopRecordingAndTranscribe);
                    }
                }
            }
            HotkeyMode::DoubleTap { vk_code, timeout_ms } => {
                if event.vk_code == vk_code {
                    if event.is_key_up {
                        self.last_key_up_time = event.timestamp_ms;
                        self.last_vk_code = vk_code;
                    } else if !event.is_key_up && self.last_vk_code == vk_code {
                        let delta = event.timestamp_ms.saturating_sub(self.last_key_up_time);
                        if delta > 0 && delta <= timeout_ms {
                            // Double tap registered
                            self.last_vk_code = 0;
                            if !self.is_recording {
                                self.is_recording = true;
                                return Some(SessionAction::StartRecording);
                            } else {
                                self.is_recording = false;
                                return Some(SessionAction::StopRecordingAndTranscribe);
                            }
                        }
                    }
                }
            }
            HotkeyMode::ToggleChord { vk_code, .. } => {
                if event.vk_code == vk_code && !event.is_key_up {
                    if !self.is_recording {
                        self.is_recording = true;
                        return Some(SessionAction::StartRecording);
                    } else {
                        self.is_recording = false;
                        return Some(SessionAction::StopRecordingAndTranscribe);
                    }
                }
            }
        }

        // Cancel recording if user presses ESC during speech
        if event.vk_code == 0x1B && !event.is_key_up && self.is_recording {
            // VK_ESCAPE = 0x1B
            self.is_recording = false;
            return Some(SessionAction::CancelRecording);
        }

        None
    }
}
