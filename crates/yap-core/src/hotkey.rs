//! # Global Keyboard Hook and Caps Lock Push-to-Talk Subsystem
//!
//! Provides a dedicated-thread low-level Windows keyboard hook (`WH_KEYBOARD_LL`)
//! engineered to guarantee sub-microsecond callback processing.
//! Implements Caps Lock Hold-to-Talk (> 250ms) and Tap-to-Toggle (< 250ms) synchronization.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use crossbeam::channel::{Receiver, Sender};
use thiserror::Error;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_CAPITAL,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostQuitMessage, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

/// Hold threshold for Push-to-Talk (250ms).
/// Presses shorter than 250ms are treated as normal key taps (synthesizing real Caps Lock toggle).
/// Presses held for 250ms or longer are treated as Push-to-Talk speech sessions.
pub const CAPS_LOCK_HOLD_THRESHOLD_MS: u32 = 250;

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawKeyEvent {
    pub vk_code: u32,
    pub scan_code: u32,
    pub is_key_up: bool,
    pub is_injected: bool,
    pub timestamp_ms: u32,
}

/// High-level session actions triggered by user hotkeys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionAction {
    /// User initiated speech recording (held >= 250ms)
    StartRecording,
    /// User finished speech recording (released after hold >= 250ms)
    StopRecordingAndTranscribe,
    /// User canceled active recording (e.g. Escape pressed)
    CancelRecording,
}

static mut GLOBAL_HOOK: Option<HHOOK> = None;
static mut EVENT_SENDER: Option<Sender<RawKeyEvent>> = None;
static mut PTT_KEY_CODE: u32 = 0x14; // VK_CAPITAL
static mut SUPPRESS_PTT_KEY: bool = true;

/// Synthesizes a real Caps Lock toggle (key down then key up) via SendInput.
pub fn synthesize_caps_lock_toggle() {
    synthesize_key_toggle(VK_CAPITAL.0);
}

/// Synthesizes key down followed by key up for the specified virtual key code.
pub fn synthesize_key_toggle(vk_code: u16) {
    unsafe {
        let inputs = [
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(vk_code),
                        wScan: 0,
                        dwFlags: KEYBD_EVENT_FLAGS(0),
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(vk_code),
                        wScan: 0,
                        dwFlags: KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            },
        ];
        let sent = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        if sent != inputs.len() as u32 {
            tracing::warn!("Failed to synthesize key toggle for vk_code 0x{:X}", vk_code);
        }
    }
}

/// Windows low-level keyboard hook callback procedure.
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
                let is_injected = (kb.flags.0 & 0x10) != 0; // LLKHF_INJECTED
                let event = RawKeyEvent {
                    vk_code: kb.vkCode,
                    scan_code: kb.scanCode,
                    is_key_up,
                    is_injected,
                    timestamp_ms: kb.time,
                };

                if let Some(ref sender) = EVENT_SENDER {
                    let _ = sender.try_send(event);
                }

                // If PTT key suppression is active and matches configured key:
                // Swallow user's physical keystrokes, but NEVER swallow synthetic/injected keystrokes!
                if SUPPRESS_PTT_KEY && kb.vkCode == PTT_KEY_CODE && !is_injected {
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
    pub fn start(target_vk_code: u32) -> Result<Self, HookError> {
        let (tx, rx) = crossbeam::channel::unbounded();
        let is_running = Arc::new(AtomicBool::new(true));
        let is_running_clone = is_running.clone();

        let (ready_tx, ready_rx) = crossbeam::channel::bounded(1);

        let thread_handle = std::thread::Builder::new()
            .name("yap-hotkey-pump".into())
            .spawn(move || {
                // Elevate thread priority to eliminate input latency under CPU load
                unsafe {
                    let cur_thread = GetCurrentThread();
                    let _ = SetThreadPriority(cur_thread, THREAD_PRIORITY_HIGHEST);
                    PTT_KEY_CODE = target_vk_code;
                    SUPPRESS_PTT_KEY = true;
                    EVENT_SENDER = Some(tx);
                }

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

                // Dedicated Win32 message loop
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

                    let _ = UnhookWindowsHookEx(hook_handle);
                    GLOBAL_HOOK = None;
                    EVENT_SENDER = None;
                }
            })
            .map_err(|_| HookError::ThreadInitFailed)?;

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

/// State machine tracking Push-to-Talk actions and hold timings.
pub struct HotkeyStateMachine {
    target_vk_code: u32,
    is_recording: bool,
    ptt_pressed: bool,
    ptt_press_time: Option<std::time::Instant>,
}

impl HotkeyStateMachine {
    pub fn new(target_vk_code: u32) -> Self {
        Self {
            target_vk_code,
            is_recording: false,
            ptt_pressed: false,
            ptt_press_time: None,
        }
    }

    pub fn is_recording(&self) -> bool {
        self.is_recording
    }

    pub fn is_ptt_pressed(&self) -> bool {
        self.ptt_pressed
    }

    /// Checks if active hold duration has reached the 250ms threshold.
    pub fn check_hold_timeout(&mut self) -> Option<SessionAction> {
        if self.ptt_pressed && !self.is_recording {
            if let Some(press_time) = self.ptt_press_time {
                if press_time.elapsed() >= std::time::Duration::from_millis(CAPS_LOCK_HOLD_THRESHOLD_MS as u64) {
                    self.is_recording = true;
                    return Some(SessionAction::StartRecording);
                }
            }
        }
        None
    }

    /// Evaluates incoming raw events and returns session state transitions.
    pub fn evaluate(&mut self, event: &RawKeyEvent) -> Option<SessionAction> {
        // Cancel recording if user presses ESC during speech
        if event.vk_code == 0x1B && !event.is_key_up && self.is_recording {
            self.is_recording = false;
            self.ptt_pressed = false;
            self.ptt_press_time = None;
            return Some(SessionAction::CancelRecording);
        }

        // Ignore synthetic/injected events matching target key
        if event.is_injected && event.vk_code == self.target_vk_code {
            return None;
        }

        if event.vk_code == self.target_vk_code {
            if !event.is_key_up {
                // KeyDown
                if !self.ptt_pressed {
                    self.ptt_pressed = true;
                    self.ptt_press_time = Some(std::time::Instant::now());
                } else if !self.is_recording {
                    if let Some(press_time) = self.ptt_press_time {
                        if press_time.elapsed() >= std::time::Duration::from_millis(CAPS_LOCK_HOLD_THRESHOLD_MS as u64) {
                            self.is_recording = true;
                            return Some(SessionAction::StartRecording);
                        }
                    }
                }
            } else {
                // KeyUp
                if self.ptt_pressed {
                    self.ptt_pressed = false;
                    let held_duration = self.ptt_press_time.take().map(|t| t.elapsed()).unwrap_or_default();

                    if held_duration >= std::time::Duration::from_millis(CAPS_LOCK_HOLD_THRESHOLD_MS as u64) || self.is_recording {
                        // Held duration >= 250ms: It was Push-to-Talk!
                        self.is_recording = false;
                        return Some(SessionAction::StopRecordingAndTranscribe);
                    } else {
                        // Held duration < 250ms: It was a normal tap!
                        // Synthesize real Caps Lock toggle so keyboard LED and OS state synchronize cleanly.
                        if self.target_vk_code == VK_CAPITAL.0 as u32 {
                            synthesize_caps_lock_toggle();
                        } else {
                            synthesize_key_toggle(self.target_vk_code as u16);
                        }
                        return None;
                    }
                }
            }
        }

        None
    }
}
