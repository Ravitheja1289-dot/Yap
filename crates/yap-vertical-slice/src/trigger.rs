//! # Configurable Trigger Subsystem
//!
//! Provides global keyboard Push-to-Talk detection via Windows low-level hooks
//! alongside programmatic mock triggers for automated testing and benchmarking.

use crossbeam::channel::{unbounded, Receiver, Sender};
use std::time::Instant;
use yap_hotkey::{GlobalHookManager, HotkeyMode, HotkeyStateMachine, SessionAction};

pub const DEFAULT_HOTKEY_VK: u32 = 0x14; // VK_CAPITAL (Caps Lock)

/// High-level trigger events marking the beginning and end of a dictation session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerEvent {
    Pressed { timestamp: Instant },
    Released { timestamp: Instant },
    Cancelled { timestamp: Instant },
}

/// Abstract interface for trigger sources.
pub trait TriggerSource: Send {
    fn receiver(&self) -> &Receiver<TriggerEvent>;
}

/// Real Windows low-level keyboard hook trigger for Push-to-Talk.
pub struct HotkeyTrigger {
    _hook_manager: GlobalHookManager,
    event_rx: Receiver<TriggerEvent>,
    _worker_thread: std::thread::JoinHandle<()>,
}

impl HotkeyTrigger {
    pub fn new(vk_code: u32, suppress_key: bool) -> Result<Self, Box<dyn std::error::Error>> {
        let hook_mode = HotkeyMode::PushToTalk {
            vk_code,
            suppress_key,
        };
        let hook_manager = GlobalHookManager::start(hook_mode)?;
        let raw_rx = hook_manager.receiver().clone();

        let (tx, rx) = unbounded::<TriggerEvent>();

        let worker = std::thread::Builder::new()
            .name("yap-trigger-eval".into())
            .spawn(move || {
                let mut state_machine = HotkeyStateMachine::new(hook_mode);
                while let Ok(raw_event) = raw_rx.recv() {
                    let now = Instant::now();
                    if let Some(action) = state_machine.evaluate(&raw_event) {
                        let event = match action {
                            SessionAction::StartRecording
                            | SessionAction::LockHandsFree
                            | SessionAction::StartCommandMode => {
                                TriggerEvent::Pressed { timestamp: now }
                            }
                            SessionAction::StopRecordingAndTranscribe => {
                                TriggerEvent::Released { timestamp: now }
                            }
                            SessionAction::CancelRecording => {
                                TriggerEvent::Cancelled { timestamp: now }
                            }
                        };
                        let _ = tx.send(event);
                    }
                }
            })?;

        Ok(Self {
            _hook_manager: hook_manager,
            event_rx: rx,
            _worker_thread: worker,
        })
    }
}

impl TriggerSource for HotkeyTrigger {
    fn receiver(&self) -> &Receiver<TriggerEvent> {
        &self.event_rx
    }
}

/// Programmatic mock trigger for headless benchmark runner and unit tests.
pub struct MockTrigger {
    tx: Sender<TriggerEvent>,
    rx: Receiver<TriggerEvent>,
}

impl MockTrigger {
    pub fn new() -> Self {
        let (tx, rx) = unbounded();
        Self { tx, rx }
    }

    /// Simulates key press event.
    pub fn press(&self) -> Instant {
        let now = Instant::now();
        let _ = self.tx.send(TriggerEvent::Pressed { timestamp: now });
        now
    }

    /// Simulates key release event.
    pub fn release(&self) -> Instant {
        let now = Instant::now();
        let _ = self.tx.send(TriggerEvent::Released { timestamp: now });
        now
    }

    /// Simulates key cancel (ESC).
    pub fn cancel(&self) -> Instant {
        let now = Instant::now();
        let _ = self.tx.send(TriggerEvent::Cancelled { timestamp: now });
        now
    }
}

impl Default for MockTrigger {
    fn default() -> Self {
        Self::new()
    }
}

impl TriggerSource for MockTrigger {
    fn receiver(&self) -> &Receiver<TriggerEvent> {
        &self.rx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mock_trigger_workflow() {
        let trigger = MockTrigger::new();
        let t_press = trigger.press();
        let ev1 = trigger.receiver().recv().unwrap();
        match ev1 {
            TriggerEvent::Pressed { timestamp } => assert_eq!(timestamp, t_press),
            _ => panic!("Expected Pressed event"),
        }

        let t_rel = trigger.release();
        let ev2 = trigger.receiver().recv().unwrap();
        match ev2 {
            TriggerEvent::Released { timestamp } => assert_eq!(timestamp, t_rel),
            _ => panic!("Expected Released event"),
        }
    }
}
