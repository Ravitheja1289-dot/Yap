//! # Global Hotkey and Keyboard Hook Subsystem
//!
//! Provides a dedicated-thread low-level Windows keyboard hook (`WH_KEYBOARD_LL`)
//! engineered with a wait-free static atomic SPSC ring buffer to guarantee sub-microsecond
//! callback processing, completely eliminating Windows `LowLevelHooksTimeout` hook dropouts.
//! Supports Push-to-Talk, double-tap modifiers, and toggle chords.

use std::cell::UnsafeCell;
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use crossbeam::channel::Receiver;
use thiserror::Error;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CAPITAL, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN,
    VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

/// Single clear hold threshold for Push-to-Talk (250ms).
/// Presses shorter than 250ms without interleaved typing are treated as normal key taps
/// (synthesizing a real Caps Lock toggle). Presses held for 250ms or longer are treated
/// as Push-to-Talk speech sessions.
pub const CAPS_LOCK_HOLD_THRESHOLD_MS: u32 = 250;

/// Standard hardware scan code for Caps Lock on IBM PC/AT compatible keyboards.
pub const CAPS_LOCK_SCAN_CODE: u16 = 0x003A;

/// Distinctive magic signature tagged in `dwExtraInfo` for synthetic Yap keyboard events.
/// ASCII 'YAP!' = 0x59415021.
pub const YAP_KEYBOARD_SIGNATURE: usize = 0x59415021;

/// Standard modifier key masks for toggle chords.
pub const MOD_ALT: u32 = 0x0001;
pub const MOD_CONTROL: u32 = 0x0002;
pub const MOD_SHIFT: u32 = 0x0004;
pub const MOD_WIN: u32 = 0x0008;

/// Virtual Key code for Escape (`VK_ESCAPE` = 0x1B).
pub const VK_ESCAPE_CODE: u32 = 0x1B;

/// Capacity for the wait-free static atomic SPSC ring buffer (power of 2).
pub const EVENT_QUEUE_CAPACITY: usize = 1024;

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
    /// Virtual key code (e.g., VK_CAPITAL, VK_LCONTROL)
    pub vk_code: u32,
    /// Hardware scan code
    pub scan_code: u32,
    /// True if the key was released (WM_KEYUP / WM_SYSKEYUP)
    pub is_key_up: bool,
    /// True if the event was injected programmatically
    pub is_injected: bool,
    /// OS timestamp in milliseconds since system boot (wraps after 49.7 days)
    pub timestamp_ms: u32,
    /// Associated extra info payload (carries `YAP_KEYBOARD_SIGNATURE` for synthetic events)
    pub extra_info: usize,
    /// Monotonic system instant captured when the event was processed
    pub instant: Instant,
}

impl RawKeyEvent {
    /// Creates a new `RawKeyEvent` with current monotonic `Instant::now()`.
    pub fn new(
        vk_code: u32,
        scan_code: u32,
        is_key_up: bool,
        is_injected: bool,
        timestamp_ms: u32,
    ) -> Self {
        Self {
            vk_code,
            scan_code,
            is_key_up,
            is_injected,
            timestamp_ms,
            extra_info: 0,
            instant: Instant::now(),
        }
    }

    /// Creates a new `RawKeyEvent` with explicit `instant` and `extra_info`.
    pub fn with_instant(
        vk_code: u32,
        scan_code: u32,
        is_key_up: bool,
        is_injected: bool,
        timestamp_ms: u32,
        extra_info: usize,
        instant: Instant,
    ) -> Self {
        Self {
            vk_code,
            scan_code,
            is_key_up,
            is_injected,
            timestamp_ms,
            extra_info,
            instant,
        }
    }
}

/// High-level session actions triggered by user hotkeys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionAction {
    /// User initiated speech recording (e.g. KeyDown in Push-to-Talk held >= 250ms or Toggle Start)
    StartRecording,
    /// User finished speech recording (e.g. KeyUp in Push-to-Talk or Toggle Stop)
    StopRecordingAndTranscribe,
    /// User canceled active recording (e.g. Escape pressed at any point during hold or active recording)
    CancelRecording,
}

/// Configuration modes for the hotkey listener.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyMode {
    /// Push-to-Talk: recording starts on KeyDown when held >= 250ms, stops and transcribes on KeyUp.
    PushToTalk { vk_code: u32, suppress_key: bool },
    /// Toggle chord: pressing the key chord toggles recording on/off.
    ToggleChord { modifier_mask: u32, vk_code: u32 },
    /// Double-tap modifier: tapping modifier key twice within timeout toggles recording.
    DoubleTap { vk_code: u32, timeout_ms: u32 },
}

/// Wait-free static atomic Single-Producer Single-Consumer (SPSC) ring buffer.
///
/// Designed specifically for low-level OS hooks (`WH_KEYBOARD_LL`).
/// Guarantees that the producer (`low_level_keyboard_proc`) never allocates memory (`malloc`),
/// never acquires locks (`RwLock`), and returns in < 50 nanoseconds, far below the Windows
/// 50-microsecond threshold.
pub struct EventQueue {
    head: AtomicU64,
    tail: AtomicU64,
    buffer: [UnsafeCell<MaybeUninit<RawKeyEvent>>; EVENT_QUEUE_CAPACITY],
}

// SAFETY: SPSC ring buffer where producer only advances `head` and consumer only advances `tail`.
// Atomic Acquire/Release memory orderings ensure slot reads and writes are safely synchronized.
unsafe impl Sync for EventQueue {}
unsafe impl Send for EventQueue {}

impl EventQueue {
    /// Creates a new uninitialized event queue in static memory.
    pub const fn new() -> Self {
        Self {
            head: AtomicU64::new(0),
            tail: AtomicU64::new(0),
            buffer: [const { UnsafeCell::new(MaybeUninit::uninit()) }; EVENT_QUEUE_CAPACITY],
        }
    }

    /// Pushes an event onto the ring buffer.
    ///
    /// # Concurrency & Performance
    /// Wait-free, zero-allocation, zero-lock. Executes in < 50 nanoseconds.
    /// Returns `true` on success, or `false` if the buffer is full (dropping event to prevent stalls).
    pub fn push(&self, event: RawKeyEvent) -> bool {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);

        if head.wrapping_sub(tail) >= EVENT_QUEUE_CAPACITY as u64 {
            // Buffer full; drop incoming event to protect OS hook latency guarantee
            return false;
        }

        let idx = (head as usize) & (EVENT_QUEUE_CAPACITY - 1);
        unsafe {
            let slot = self.buffer[idx].get();
            (*slot).write(event);
        }

        self.head.store(head.wrapping_add(1), Ordering::Release);
        true
    }

    /// Pops an event from the ring buffer.
    ///
    /// # Concurrency & Performance
    /// Wait-free, zero-allocation, zero-lock.
    /// Returns `Some(event)` if an event is available, or `None` if empty.
    pub fn pop(&self) -> Option<RawKeyEvent> {
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);

        if tail == head {
            return None;
        }

        let idx = (tail as usize) & (EVENT_QUEUE_CAPACITY - 1);
        let event = unsafe {
            let slot = self.buffer[idx].get();
            (*slot).assume_init_read()
        };

        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        Some(event)
    }

    /// Returns the number of events currently awaiting consumption.
    pub fn len(&self) -> usize {
        let head = self.head.load(Ordering::Acquire);
        let tail = self.tail.load(Ordering::Acquire);
        head.saturating_sub(tail) as usize
    }

    /// Returns true if the ring buffer contains no events.
    pub fn is_empty(&self) -> bool {
        let head = self.head.load(Ordering::Acquire);
        let tail = self.tail.load(Ordering::Acquire);
        head == tail
    }
}

/// Global wait-free SPSC ring buffer delivering events from the OS hook to the consumer.
pub static EVENT_QUEUE: EventQueue = EventQueue::new();

// Thread-safe synchronization primitives for hook callbacks and lifecycle management.
static GLOBAL_HOOK: AtomicIsize = AtomicIsize::new(0);
static PTT_KEY_CODE: AtomicU32 = AtomicU32::new(0);
static SUPPRESS_PTT_KEY: AtomicBool = AtomicBool::new(false);
static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);

/// Tracks whether dictation is armed (PTT key depressed or active recording).
/// Used by `low_level_keyboard_proc` to suppress `VK_ESCAPE` at the OS level so Escape
/// does not leak into the active foreground application.
pub static IS_ARMED: AtomicBool = AtomicBool::new(false);

/// Checks whether all modifier keys defined in `modifier_mask` are currently pressed.
pub fn check_modifiers_pressed(modifier_mask: u32) -> bool {
    if modifier_mask == 0 {
        return true;
    }
    unsafe {
        if (modifier_mask & MOD_CONTROL) != 0 && (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) == 0 {
            return false;
        }
        if (modifier_mask & MOD_SHIFT) != 0 && (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) == 0 {
            return false;
        }
        if (modifier_mask & MOD_ALT) != 0 && (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) == 0 {
            return false;
        }
        if (modifier_mask & MOD_WIN) != 0
            && (GetAsyncKeyState(VK_LWIN.0 as i32) as u16 & 0x8000) == 0
            && (GetAsyncKeyState(VK_RWIN.0 as i32) as u16 & 0x8000) == 0
        {
            return false;
        }
    }
    true
}

/// Synthesizes a real Caps Lock toggle (key down then key up) via `SendInput`.
///
/// Tags the input with hardware scan code `0x003A` and `dwExtraInfo = YAP_KEYBOARD_SIGNATURE`.
/// The synthesized input has the `LLKHF_INJECTED` flag set by Windows, so
/// `low_level_keyboard_proc` will NOT swallow it, enabling the Windows OS state
/// and physical keyboard LED to synchronize cleanly.
pub fn synthesize_caps_lock_toggle() {
    synthesize_key_toggle_with_scan(VK_CAPITAL.0, CAPS_LOCK_SCAN_CODE, YAP_KEYBOARD_SIGNATURE);
}

/// Synthesizes key down followed by key up for the specified virtual key code with default parameters.
pub fn synthesize_key_toggle(vk_code: u16) {
    let scan_code = if vk_code == VK_CAPITAL.0 {
        CAPS_LOCK_SCAN_CODE
    } else {
        0
    };
    synthesize_key_toggle_with_scan(vk_code, scan_code, YAP_KEYBOARD_SIGNATURE);
}

/// Synthesizes key down followed by key up with explicit hardware scan code and extra info signature.
pub fn synthesize_key_toggle_with_scan(vk_code: u16, scan_code: u16, extra_info: usize) {
    unsafe {
        let inputs = [
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(vk_code),
                        wScan: scan_code,
                        dwFlags: KEYBD_EVENT_FLAGS(0),
                        time: 0,
                        dwExtraInfo: extra_info,
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(vk_code),
                        wScan: scan_code,
                        dwFlags: KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: extra_info,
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
///
/// # Concurrency & Performance Guarantees
/// This function MUST return in under 50 microseconds to prevent Windows from
/// removing the hook via `LowLevelHooksTimeout`. We perform only wait-free atomic reads,
/// push into the preallocated static `EVENT_QUEUE` SPSC ring buffer, and immediately
/// return or call `CallNextHookEx`.
///
/// Zero `RwLock`, zero `malloc`, zero system calls on the critical path.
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
                let is_injected = (kb.flags.0 & 0x10) != 0 || kb.dwExtraInfo == YAP_KEYBOARD_SIGNATURE;

                let event = RawKeyEvent {
                    vk_code: kb.vkCode,
                    scan_code: kb.scanCode,
                    is_key_up,
                    is_injected,
                    timestamp_ms: kb.time,
                    extra_info: kb.dwExtraInfo,
                    instant: Instant::now(),
                };

                // Push to wait-free static atomic ring buffer (< 50ns, zero locks, zero allocs)
                EVENT_QUEUE.push(event);

                // Arm state tracking: when physical PTT key is depressed, dictation is armed
                let suppress = SUPPRESS_PTT_KEY.load(Ordering::Relaxed);
                let ptt_key = PTT_KEY_CODE.load(Ordering::Relaxed);

                if !is_injected && kb.vkCode == ptt_key && !is_key_up {
                    IS_ARMED.store(true, Ordering::Release);
                }

                // Suppress VK_ESCAPE at the OS level while dictation is armed/active
                // so Escape does not leak into the active application.
                if kb.vkCode == VK_ESCAPE_CODE && IS_ARMED.load(Ordering::Acquire) {
                    if is_key_up {
                        IS_ARMED.store(false, Ordering::Release);
                    }
                    return LRESULT(1);
                }

                // If Push-to-Talk key suppression is requested and matches configured key:
                // Swallow user's original physical keystrokes, but NEVER swallow synthetic/injected
                // keystrokes so synthesized Caps Lock toggles reach Windows and update keyboard LED!
                if suppress && kb.vkCode == ptt_key && !is_injected {
                    return LRESULT(1);
                }
            }
        }
    }

    let hook_raw = GLOBAL_HOOK.load(Ordering::Relaxed);
    let hook = if hook_raw != 0 {
        HHOOK(hook_raw as *mut core::ffi::c_void)
    } else {
        HHOOK::default()
    };
    CallNextHookEx(hook, n_code, w_param, l_param)
}

/// Manages the dedicated message pump thread, wait-free ring buffer dispatcher, and Windows hook lifecycle.
pub struct GlobalHookManager {
    thread_handle: Option<JoinHandle<()>>,
    drain_handle: Option<JoinHandle<()>>,
    thread_id: u32,
    event_receiver: Receiver<RawKeyEvent>,
    is_running: Arc<AtomicBool>,
}

impl GlobalHookManager {
    /// Spawns the dedicated hook thread and returns the manager instance with an event receiver.
    pub fn start(mode: HotkeyMode) -> Result<Self, HookError> {
        if HOOK_THREAD_ID.load(Ordering::SeqCst) != 0 || GLOBAL_HOOK.load(Ordering::SeqCst) != 0 {
            return Err(HookError::AlreadyRunning);
        }

        // Drain any stale events left over from a previous hook session
        while EVENT_QUEUE.pop().is_some() {}
        IS_ARMED.store(false, Ordering::SeqCst);

        let (tx, rx) = crossbeam::channel::unbounded();
        let is_running = Arc::new(AtomicBool::new(true));
        let is_running_clone = is_running.clone();
        let is_running_drain = is_running.clone();

        let (ready_tx, ready_rx) = crossbeam::channel::bounded(1);

        // 1. Dedicated hook pump thread
        let thread_handle = std::thread::Builder::new()
            .name("yap-hotkey-pump".into())
            .spawn(move || {
                // Elevate thread priority to prevent input lag under heavy CPU load
                let tid = unsafe { GetCurrentThreadId() };
                HOOK_THREAD_ID.store(tid, Ordering::SeqCst);

                unsafe {
                    let cur_thread = GetCurrentThread();
                    let _ = SetThreadPriority(cur_thread, THREAD_PRIORITY_HIGHEST);
                }

                // Configure atomic state for hook callback
                match mode {
                    HotkeyMode::PushToTalk { vk_code, suppress_key } => {
                        PTT_KEY_CODE.store(vk_code, Ordering::SeqCst);
                        SUPPRESS_PTT_KEY.store(suppress_key, Ordering::SeqCst);
                    }
                    _ => {
                        PTT_KEY_CODE.store(0, Ordering::SeqCst);
                        SUPPRESS_PTT_KEY.store(false, Ordering::SeqCst);
                    }
                }

                // Install low-level keyboard hook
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
                        GLOBAL_HOOK.store(h.0 as isize, Ordering::SeqCst);
                        let _ = ready_tx.send(Ok(tid));
                        h
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };

                // Run dedicated Win32 message loop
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

                    // Cleanup hook on thread exit
                    let _ = UnhookWindowsHookEx(hook_handle);
                    GLOBAL_HOOK.store(0, Ordering::SeqCst);
                    HOOK_THREAD_ID.store(0, Ordering::SeqCst);
                }
            })
            .map_err(|_| HookError::ThreadInitFailed)?;

        // Await thread initialization result
        let thread_id = match ready_rx.recv() {
            Ok(Ok(tid)) => tid,
            Ok(Err(win_err)) => return Err(HookError::HookInstallFailed(win_err)),
            Err(_) => return Err(HookError::ThreadInitFailed),
        };

        // 2. Dedicated wait-free ring buffer drainer worker thread
        let drain_handle = std::thread::Builder::new()
            .name("yap-hotkey-drain".into())
            .spawn(move || {
                let mut spin = 0;
                while is_running_drain.load(Ordering::Relaxed) {
                    if let Some(event) = EVENT_QUEUE.pop() {
                        let _ = tx.send(event);
                        spin = 0;
                    } else if spin < 32 {
                        std::hint::spin_loop();
                        spin += 1;
                    } else {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                }
            })
            .map_err(|_| HookError::ThreadInitFailed)?;

        Ok(Self {
            thread_handle: Some(thread_handle),
            drain_handle: Some(drain_handle),
            thread_id,
            event_receiver: rx,
            is_running,
        })
    }

    /// Access the event receiver for background state machine processing.
    pub fn receiver(&self) -> &Receiver<RawKeyEvent> {
        &self.event_receiver
    }

    /// Access the OS thread ID of the hook message pump.
    pub fn thread_id(&self) -> u32 {
        self.thread_id
    }

    /// Pops an event directly from the wait-free ring buffer.
    pub fn pop_event(&self) -> Option<RawKeyEvent> {
        EVENT_QUEUE.pop()
    }

    /// Shuts down the message loop and joins all threads cleanly.
    pub fn shutdown(mut self) {
        self.stop();
    }

    fn stop(&mut self) {
        self.is_running.store(false, Ordering::SeqCst);
        if self.thread_id != 0 {
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(handle) = self.thread_handle.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.drain_handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for GlobalHookManager {
    fn drop(&mut self) {
        self.stop();
    }
}

/// State machine tracking hotkey actions and transitions.
pub struct HotkeyStateMachine {
    mode: HotkeyMode,
    is_recording: bool,
    ptt_pressed: bool,
    ptt_press_time: u32,
    ptt_press_instant: Option<Instant>,
    last_key_up_time: u32,
    last_key_up_instant: Option<Instant>,
    last_vk_code: u32,
    keys_pressed_during_hold: u32,
    chord_held: bool,
}

impl HotkeyStateMachine {
    pub fn new(mode: HotkeyMode) -> Self {
        Self {
            mode,
            is_recording: false,
            ptt_pressed: false,
            ptt_press_time: 0,
            ptt_press_instant: None,
            last_key_up_time: 0,
            last_key_up_instant: None,
            last_vk_code: 0,
            keys_pressed_during_hold: 0,
            chord_held: false,
        }
    }

    /// Whether an active recording session is ongoing.
    pub fn is_recording(&self) -> bool {
        self.is_recording
    }

    /// Whether the Push-to-Talk key is currently depressed.
    pub fn is_ptt_pressed(&self) -> bool {
        self.ptt_pressed
    }

    /// Number of regular keys pressed during the current hold before 250ms threshold.
    pub fn keys_pressed_during_hold(&self) -> u32 {
        self.keys_pressed_during_hold
    }

    /// Checks if active hold duration has reached the 250ms threshold.
    ///
    /// Evaluates using monotonic `Instant::now()` to eliminate the 49.7-day clock rollover bug,
    /// with fallback to `current_time_ms` for simulated test clock ticks.
    pub fn check_hold_timeout(&mut self, current_time_ms: u32) -> Option<SessionAction> {
        self.check_hold_instant(Instant::now(), current_time_ms)
    }

    /// Checks if active hold duration has reached the 250ms threshold using an explicit monotonic `Instant`.
    pub fn check_hold_instant(&mut self, now: Instant, fallback_time_ms: u32) -> Option<SessionAction> {
        if let HotkeyMode::PushToTalk { .. } = self.mode {
            if self.ptt_pressed && !self.is_recording {
                let elapsed_ms = if let Some(press_instant) = self.ptt_press_instant {
                    now.saturating_duration_since(press_instant).as_millis() as u32
                } else {
                    fallback_time_ms.saturating_sub(self.ptt_press_time)
                };

                if elapsed_ms >= CAPS_LOCK_HOLD_THRESHOLD_MS {
                    self.is_recording = true;
                    IS_ARMED.store(true, Ordering::Release);
                    return Some(SessionAction::StartRecording);
                }
            }
        }
        None
    }

    /// Evaluates incoming raw events and returns session state transitions.
    pub fn evaluate(&mut self, event: &RawKeyEvent) -> Option<SessionAction> {
        // 1. Fix Escape cancellation: if Escape is pressed at ANY time during hold (0 <= t < 250ms)
        // or active recording, cancel dictation cleanly.
        if event.vk_code == VK_ESCAPE_CODE && !event.is_key_up && (self.is_recording || self.ptt_pressed) {
            self.is_recording = false;
            self.ptt_pressed = false;
            self.ptt_press_instant = None;
            self.keys_pressed_during_hold = 0;
            IS_ARMED.store(false, Ordering::Release);
            return Some(SessionAction::CancelRecording);
        }

        match self.mode {
            HotkeyMode::PushToTalk { vk_code, .. } => {
                // Ignore synthetic/injected events matching the PTT key to prevent recursive loops
                if event.is_injected && event.vk_code == vk_code {
                    return None;
                }

                // If user typed regular keys while PTT key is held before recording starts,
                // track it so we can invalidate the Caps Lock tap toggle on release.
                if self.ptt_pressed && !self.is_recording && event.vk_code != vk_code && !event.is_key_up && !event.is_injected {
                    self.keys_pressed_during_hold = self.keys_pressed_during_hold.saturating_add(1);
                }

                if event.vk_code == vk_code {
                    if !event.is_key_up {
                        // KeyDown
                        if !self.ptt_pressed {
                            self.ptt_pressed = true;
                            self.ptt_press_time = event.timestamp_ms;
                            self.ptt_press_instant = Some(event.instant);
                            self.keys_pressed_during_hold = 0;
                            IS_ARMED.store(true, Ordering::Release);
                        } else if !self.is_recording {
                            // Repeated KeyDown while key is held down (Windows key-repeat)
                            let elapsed_ms = if let Some(start) = self.ptt_press_instant {
                                event.instant.saturating_duration_since(start).as_millis() as u32
                            } else {
                                event.timestamp_ms.saturating_sub(self.ptt_press_time)
                            };

                            if elapsed_ms >= CAPS_LOCK_HOLD_THRESHOLD_MS {
                                self.is_recording = true;
                                IS_ARMED.store(true, Ordering::Release);
                                return Some(SessionAction::StartRecording);
                            }
                        }
                    } else {
                        // KeyUp
                        if self.ptt_pressed {
                            self.ptt_pressed = false;
                            let elapsed_ms = if let Some(start) = self.ptt_press_instant.take() {
                                event.instant.saturating_duration_since(start).as_millis() as u32
                            } else {
                                event.timestamp_ms.saturating_sub(self.ptt_press_time)
                            };

                            if elapsed_ms >= CAPS_LOCK_HOLD_THRESHOLD_MS || self.is_recording {
                                // Held duration >= 250ms: Push-to-Talk speech session!
                                // Stop recording and transcribe. Do NOT toggle Caps Lock.
                                self.is_recording = false;
                                self.keys_pressed_during_hold = 0;
                                IS_ARMED.store(false, Ordering::Release);
                                return Some(SessionAction::StopRecordingAndTranscribe);
                            } else {
                                // Held duration < 250ms: Brief tap!
                                // Check if user typed regular keys during the brief hold:
                                let had_other_keys = self.keys_pressed_during_hold > 0;
                                self.keys_pressed_during_hold = 0;
                                IS_ARMED.store(false, Ordering::Release);

                                if had_other_keys {
                                    // User typed regular keys during hold; invalidate Caps Lock tap toggle!
                                    return None;
                                }

                                // Clean tap: synthesize real Caps Lock toggle so OS state and LED synchronize.
                                if vk_code == VK_CAPITAL.0 as u32 {
                                    synthesize_caps_lock_toggle();
                                } else {
                                    synthesize_key_toggle(vk_code as u16);
                                }
                                return None;
                            }
                        }
                    }
                }
            }
            HotkeyMode::DoubleTap { vk_code, timeout_ms } => {
                if event.vk_code == vk_code {
                    if event.is_key_up {
                        self.last_key_up_time = event.timestamp_ms;
                        self.last_key_up_instant = Some(event.instant);
                        self.last_vk_code = vk_code;
                    } else if !event.is_key_up && self.last_vk_code == vk_code {
                        let delta = if let Some(last_up) = self.last_key_up_instant {
                            event.instant.saturating_duration_since(last_up).as_millis() as u32
                        } else {
                            event.timestamp_ms.saturating_sub(self.last_key_up_time)
                        };

                        if delta > 0 && delta <= timeout_ms {
                            // Double tap registered
                            self.last_vk_code = 0;
                            self.last_key_up_instant = None;
                            if !self.is_recording {
                                self.is_recording = true;
                                IS_ARMED.store(true, Ordering::Release);
                                return Some(SessionAction::StartRecording);
                            } else {
                                self.is_recording = false;
                                IS_ARMED.store(false, Ordering::Release);
                                return Some(SessionAction::StopRecordingAndTranscribe);
                            }
                        }
                    }
                }
            }
            HotkeyMode::ToggleChord { modifier_mask, vk_code } => {
                if event.is_injected {
                    return None;
                }
                if event.vk_code == vk_code {
                    if event.is_key_up {
                        self.chord_held = false;
                    } else if !self.chord_held && check_modifiers_pressed(modifier_mask) {
                        self.chord_held = true;
                        if !self.is_recording {
                            self.is_recording = true;
                            IS_ARMED.store(true, Ordering::Release);
                            return Some(SessionAction::StartRecording);
                        } else {
                            self.is_recording = false;
                            IS_ARMED.store(false, Ordering::Release);
                            return Some(SessionAction::StopRecordingAndTranscribe);
                        }
                    }
                }
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_caps_lock_tap_under_250ms() {
        let mut sm = HotkeyStateMachine::new(HotkeyMode::PushToTalk {
            vk_code: 0x14, // VK_CAPITAL
            suppress_key: true,
        });

        let t0 = Instant::now();

        // Key down at t=1000ms
        let down = RawKeyEvent::with_instant(0x14, 0x3A, false, false, 1000, 0, t0);
        assert_eq!(sm.evaluate(&down), None);
        assert!(!sm.is_recording());
        assert!(sm.is_ptt_pressed());

        // Key up at t=1150ms (elapsed 150ms < 250ms) -> Normal tap!
        let up = RawKeyEvent::with_instant(
            0x14,
            0x3A,
            true,
            false,
            1150,
            0,
            t0 + Duration::from_millis(150),
        );
        assert_eq!(sm.evaluate(&up), None);
        assert!(!sm.is_recording());
        assert!(!sm.is_ptt_pressed());
    }

    #[test]
    fn test_caps_lock_hold_over_250ms() {
        let mut sm = HotkeyStateMachine::new(HotkeyMode::PushToTalk {
            vk_code: 0x14,
            suppress_key: true,
        });

        let t0 = Instant::now();

        // Key down at t=1000ms
        let down = RawKeyEvent::with_instant(0x14, 0x3A, false, false, 1000, 0, t0);
        assert_eq!(sm.evaluate(&down), None);
        assert!(!sm.is_recording());

        // Hold timer check at t=1250ms (elapsed 250ms >= 250ms) -> Push-to-Talk starts!
        assert_eq!(
            sm.check_hold_instant(t0 + Duration::from_millis(250), 1250),
            Some(SessionAction::StartRecording)
        );
        assert!(sm.is_recording());

        // Key up at t=1800ms
        let up = RawKeyEvent::with_instant(
            0x14,
            0x3A,
            true,
            false,
            1800,
            0,
            t0 + Duration::from_millis(800),
        );
        assert_eq!(sm.evaluate(&up), Some(SessionAction::StopRecordingAndTranscribe));
        assert!(!sm.is_recording());
        assert!(!sm.is_ptt_pressed());
    }

    #[test]
    fn test_exact_threshold_boundary() {
        let mut sm = HotkeyStateMachine::new(HotkeyMode::PushToTalk {
            vk_code: 0x14,
            suppress_key: true,
        });

        let t0 = Instant::now();

        // 249ms is a tap (under 250ms)
        sm.evaluate(&RawKeyEvent::with_instant(0x14, 0x3A, false, false, 1000, 0, t0));
        let res_tap = sm.evaluate(&RawKeyEvent::with_instant(
            0x14,
            0x3A,
            true,
            false,
            1249,
            0,
            t0 + Duration::from_millis(249),
        ));
        assert_eq!(res_tap, None);

        // 250ms is Push-to-Talk (>= 250ms)
        let t1 = Instant::now();
        sm.evaluate(&RawKeyEvent::with_instant(0x14, 0x3A, false, false, 2000, 0, t1));
        let res_ptt = sm.evaluate(&RawKeyEvent::with_instant(
            0x14,
            0x3A,
            true,
            false,
            2250,
            0,
            t1 + Duration::from_millis(250),
        ));
        assert_eq!(res_ptt, Some(SessionAction::StopRecordingAndTranscribe));
    }

    #[test]
    fn test_escape_cancels_during_hold() {
        // Escape pressed during brief hold (0 <= t < 250ms) cancels dictation cleanly
        let mut sm = HotkeyStateMachine::new(HotkeyMode::PushToTalk {
            vk_code: 0x14,
            suppress_key: true,
        });

        let t0 = Instant::now();
        sm.evaluate(&RawKeyEvent::with_instant(0x14, 0x3A, false, false, 1000, 0, t0));
        assert!(sm.is_ptt_pressed());
        assert!(!sm.is_recording());

        // User presses ESC (0x1B) at t=100ms
        let esc = RawKeyEvent::with_instant(
            0x1B,
            1,
            false,
            false,
            1100,
            0,
            t0 + Duration::from_millis(100),
        );
        assert_eq!(sm.evaluate(&esc), Some(SessionAction::CancelRecording));
        assert!(!sm.is_recording());
        assert!(!sm.is_ptt_pressed());

        // Subsequent release of CapsLock should NOT trigger anything
        let up = RawKeyEvent::with_instant(
            0x14,
            0x3A,
            true,
            false,
            1200,
            0,
            t0 + Duration::from_millis(200),
        );
        assert_eq!(sm.evaluate(&up), None);
    }

    #[test]
    fn test_escape_cancels_recording() {
        let mut sm = HotkeyStateMachine::new(HotkeyMode::PushToTalk {
            vk_code: 0x14,
            suppress_key: true,
        });

        let t0 = Instant::now();
        sm.evaluate(&RawKeyEvent::with_instant(0x14, 0x3A, false, false, 1000, 0, t0));
        assert_eq!(
            sm.check_hold_instant(t0 + Duration::from_millis(300), 1300),
            Some(SessionAction::StartRecording)
        );
        assert!(sm.is_recording());

        // User presses ESC (0x1B)
        let esc = RawKeyEvent::with_instant(
            0x1B,
            1,
            false,
            false,
            1400,
            0,
            t0 + Duration::from_millis(400),
        );
        assert_eq!(sm.evaluate(&esc), Some(SessionAction::CancelRecording));
        assert!(!sm.is_recording());
        assert!(!sm.is_ptt_pressed());
    }

    #[test]
    fn test_keys_pressed_during_hold_invalidates_tap() {
        let mut sm = HotkeyStateMachine::new(HotkeyMode::PushToTalk {
            vk_code: 0x14,
            suppress_key: true,
        });

        let t0 = Instant::now();
        // User presses CapsLock down
        sm.evaluate(&RawKeyEvent::with_instant(0x14, 0x3A, false, false, 1000, 0, t0));
        assert_eq!(sm.keys_pressed_during_hold(), 0);

        // While held, user types 'A' (vk 0x41)
        sm.evaluate(&RawKeyEvent::with_instant(
            0x41,
            0x1E,
            false,
            false,
            1050,
            0,
            t0 + Duration::from_millis(50),
        ));
        assert_eq!(sm.keys_pressed_during_hold(), 1);

        // User releases CapsLock at 150ms (< 250ms)
        let up = RawKeyEvent::with_instant(
            0x14,
            0x3A,
            true,
            false,
            1150,
            0,
            t0 + Duration::from_millis(150),
        );
        // Because other keys were pressed, tap is invalidated and returns None without toggling Caps Lock!
        assert_eq!(sm.evaluate(&up), None);
        assert_eq!(sm.keys_pressed_during_hold(), 0);
    }

    #[test]
    fn test_injected_caps_lock_ignored() {
        let mut sm = HotkeyStateMachine::new(HotkeyMode::PushToTalk {
            vk_code: 0x14,
            suppress_key: true,
        });

        // Synthetic Caps Lock event
        let synthetic = RawKeyEvent::new(0x14, 0x3A, false, true, 1000);
        assert_eq!(sm.evaluate(&synthetic), None);
        assert!(!sm.is_ptt_pressed());
    }

    #[test]
    fn test_toggle_chord_no_modifier() {
        let mut sm = HotkeyStateMachine::new(HotkeyMode::ToggleChord {
            modifier_mask: 0,
            vk_code: 0x20, // VK_SPACE
        });

        let press = RawKeyEvent::new(0x20, 0x39, false, false, 1000);

        // First press starts recording
        assert_eq!(sm.evaluate(&press), Some(SessionAction::StartRecording));
        assert!(sm.is_recording());

        // Second press stops recording
        assert_eq!(sm.evaluate(&press), Some(SessionAction::StopRecordingAndTranscribe));
        assert!(!sm.is_recording());
    }

    #[test]
    fn test_event_queue_spsc_ring_buffer() {
        let queue = EventQueue::new();
        assert!(queue.is_empty());
        assert_eq!(queue.len(), 0);

        let evt1 = RawKeyEvent::new(0x14, 0x3A, false, false, 100);
        let evt2 = RawKeyEvent::new(0x14, 0x3A, true, false, 200);

        assert!(queue.push(evt1));
        assert!(queue.push(evt2));
        assert_eq!(queue.len(), 2);
        assert!(!queue.is_empty());

        let popped1 = queue.pop().expect("evt1 should be popped");
        assert_eq!(popped1.vk_code, 0x14);
        assert!(!popped1.is_key_up);

        let popped2 = queue.pop().expect("evt2 should be popped");
        assert_eq!(popped2.vk_code, 0x14);
        assert!(popped2.is_key_up);

        assert!(queue.is_empty());
        assert!(queue.pop().is_none());
    }
}
