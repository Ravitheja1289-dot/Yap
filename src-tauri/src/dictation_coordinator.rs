//! # Native Dictation Coordinator Module
//!
//! Bridges low-level OS keyboard hooks (`yap-hotkey`), always-warm MMCSS `"Pro Audio"`
//! WASAPI capture + 350ms zero-alloc pre-roll & 8-band spectral metering (`yap-core::audio`),
//! live streaming Whisper partial preview + final STT inference (`yap-core::stt`), concurrent
//! foreground window + UIA caret inspection (`yap-context`), deterministic Tier 1/2
//! postprocessing + local Command mode (`yap-postprocess`), verified Win32/UIA text injection
//! (`yap-injector`), post-paste edit auto-learning, and SQLite WAL persistence.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use crossbeam::channel::{Receiver, Sender};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use yap_context::{is_sensitive_process, ActiveWindowDetector, CaretContext, WindowContext};
use yap_core::audio::AudioResampler;
use yap_core::{
    calculate_audio_level, AudioCaptureEngine, ChimePlayer, DictationMode, ProAudioThreadGuard,
    SpeechToTextEngine, ZeroAllocPreRollBuffer, DEFAULT_PRE_ROLL_MS, DEFAULT_SAMPLE_RATE,
};
use yap_hotkey::{GlobalHookManager, HotkeyMode, HotkeyStateMachine, SessionAction};
use yap_postprocess::{
    extract_auto_learn_candidates, ContextProfile, LocalCommandEngine, LocalSlmConfig,
    YapPostProcessor,
};

/// Active foreground application context alias matching `yap_context`.
pub type ActiveAppContext = WindowContext;

/// Compact, zero-allocation metering event serialized directly onto `yap://audio-frame`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AudioFrameEvent<'a> {
    rms: f32,
    peak: f32,
    level: f32,
    frequency_bands: &'a [f32],
}

/// Internal commands sent to the persistent `"yap-audio-preroll"` worker thread.
enum AudioServiceCmd {
    StartSession {
        reply_tx: Sender<Result<(), String>>,
    },
    StopSession {
        reply_tx: Sender<(Vec<f32>, f64)>,
    },
    CancelSession,
    Reconfigure {
        device_name: Option<String>,
        paused: bool,
    },
}

/// Helper to carry concurrent UIA caret probe across active capture lifetime.
struct ActiveSessionHandles {
    caret_rx: Receiver<CaretContext>,
}

/// Mutable runtime state tracked by the dictation coordinator.
pub struct CoordinatorState {
    /// Whether an active audio recording session is underway.
    pub is_recording: bool,
    /// Whether audio is currently being processed/transcribed.
    pub is_processing: bool,
    /// Whether the hotkey listener and pre-roll service are paused.
    pub is_paused: bool,
    /// Whether the active session is locked hands-free (`Popo` double-tap mode).
    pub is_hands_free: bool,
    /// Whether the active session is in local Command / Transform mode.
    pub is_command_mode: bool,
    /// Configured dictation post-processing mode.
    pub active_mode: DictationMode,
    /// Monotonic timestamp when current speech session commenced.
    pub session_start: Option<Instant>,
    /// Preserved duration of the recording session in seconds.
    pub session_duration: Option<f64>,
    /// Active window context captured at hotkey depression (preserved across phases).
    pub target_context: Option<ActiveAppContext>,
    /// Interim or pending transcribed text awaiting release injection (used by manual/test overrides).
    pub pending_text: Option<String>,
    /// Concurrent UIA caret probe & audio completion handle for the active session.
    active_session: Option<ActiveSessionHandles>,
}

impl std::fmt::Debug for CoordinatorState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CoordinatorState")
            .field("is_recording", &self.is_recording)
            .field("is_processing", &self.is_processing)
            .field("is_paused", &self.is_paused)
            .field("is_hands_free", &self.is_hands_free)
            .field("is_command_mode", &self.is_command_mode)
            .field("active_mode", &self.active_mode)
            .field("session_start", &self.session_start)
            .field("session_duration", &self.session_duration)
            .field("target_context", &self.target_context)
            .field("pending_text", &self.pending_text)
            .field("has_active_session", &self.active_session.is_some())
            .finish()
    }
}

/// Extracted context and telemetry snapshot returned by [`DictationCoordinator::extract_for_completion`].
struct CompletionContext {
    target_ctx: Option<ActiveAppContext>,
    duration_sec: f64,
    mode: DictationMode,
    is_command_mode: bool,
    audio_prep_ms: f64,
    stt_ms: f64,
    was_pre_processed: bool,
}

/// Thread-safe coordinator managing system-wide dictation sessions.
#[derive(Clone)]
pub struct DictationCoordinator {
    state: Arc<Mutex<CoordinatorState>>,
    post_processor: Arc<RwLock<YapPostProcessor>>,
    post_processor_dict_version: Arc<AtomicU64>,
    stt_engine: Arc<RwLock<SpeechToTextEngine>>,
    hotkey_reload_tx: Arc<Mutex<Option<Sender<HotkeyMode>>>>,
    audio_cmd_tx: Arc<Mutex<Option<Sender<AudioServiceCmd>>>>,
    sound_effects_enabled: Arc<AtomicBool>,
    auto_paste_enabled: Arc<AtomicBool>,
    chime_tx: Arc<Mutex<Option<Sender<bool>>>>,
    configured_device: Arc<Mutex<Option<String>>>,
    initial_hotkey_mode: Arc<Mutex<HotkeyMode>>,
}

impl Default for DictationCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

/// Standalone entrypoint to create and spawn the dictation coordinator on a background worker thread.
pub fn start(app: AppHandle) -> DictationCoordinator {
    let coordinator = DictationCoordinator::new();
    coordinator.start(app);
    coordinator
}

impl DictationCoordinator {
    /// Creates a new `DictationCoordinator` instance with default idle state.
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(CoordinatorState {
                is_recording: false,
                is_processing: false,
                is_paused: false,
                is_hands_free: false,
                is_command_mode: false,
                active_mode: DictationMode::AutoPolish,
                session_start: None,
                session_duration: None,
                target_context: None,
                pending_text: None,
                active_session: None,
            })),
            post_processor: Arc::new(RwLock::new(YapPostProcessor::new())),
            post_processor_dict_version: Arc::new(AtomicU64::new(0)),
            stt_engine: Arc::new(RwLock::new(SpeechToTextEngine::new())),
            hotkey_reload_tx: Arc::new(Mutex::new(None)),
            audio_cmd_tx: Arc::new(Mutex::new(None)),
            sound_effects_enabled: Arc::new(AtomicBool::new(true)),
            auto_paste_enabled: Arc::new(AtomicBool::new(true)),
            chime_tx: Arc::new(Mutex::new(None)),
            configured_device: Arc::new(Mutex::new(None)),
            initial_hotkey_mode: Arc::new(Mutex::new(HotkeyMode::from_setting_str(
                "Caps Lock (Hold to Dictate)",
            ))),
        }
    }

    /// Returns `true` if a Whisper GGML model is currently loaded in the STT engine.
    pub fn is_model_loaded(&self) -> bool {
        self.stt_engine
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .is_model_loaded()
    }

    /// Returns the loaded Whisper model filename or path, if loaded.
    pub fn loaded_model_name(&self) -> Option<String> {
        self.stt_engine
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .model_path()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
    }

    /// Hot-reloads a Whisper GGML model from `path` into the STT engine.
    pub fn reload_model(&self, path: &std::path::Path) -> Result<(), String> {
        let mut engine = self
            .stt_engine
            .write()
            .unwrap_or_else(|e| e.into_inner());
        engine.load_model(path).map_err(|e| e.to_string())
    }

    /// Applies persisted or newly updated [`crate::storage_manager::Settings`] live across
    /// the STT engine, hotkey hook state machine, audio pre-roll device, chimes, and auto-paste.
    pub fn apply_settings(&self, settings: &crate::storage_manager::Settings) {
        let mode = DictationMode::from_str(&settings.active_mode);
        let parsed_hotkey = HotkeyMode::from_setting_str(&settings.hotkey);

        if let Ok(mut s) = self.state.lock() {
            s.active_mode = mode;
        }
        {
            let mut eng = self
                .stt_engine
                .write()
                .unwrap_or_else(|e| e.into_inner());
            eng.set_mode(mode);
            eng.set_energy_threshold((settings.silence_threshold as f32).clamp(0.0005, 0.25));
        }

        self.sound_effects_enabled
            .store(settings.sound_effects, Ordering::Release);
        self.auto_paste_enabled
            .store(settings.auto_paste, Ordering::Release);

        let dev_opt = normalize_device_choice(&settings.audio_device);
        let device_changed = {
            let mut guard = self.configured_device.lock().unwrap();
            let changed = *guard != dev_opt;
            *guard = dev_opt.clone();
            changed
        };

        *self.initial_hotkey_mode.lock().unwrap() = parsed_hotkey;
        if let Some(ref tx) = *self.hotkey_reload_tx.lock().unwrap() {
            let _ = tx.send(parsed_hotkey);
        }

        if device_changed {
            let paused = self.state.lock().map(|s| s.is_paused).unwrap_or(false);
            if let Some(ref tx) = *self.audio_cmd_tx.lock().unwrap() {
                let _ = tx.send(AudioServiceCmd::Reconfigure {
                    device_name: dev_opt,
                    paused,
                });
            }
        }
    }

    /// Spawns the Whisper preloader, always-warm MMCSS audio pre-roll service, and global keyboard hook loop.
    pub fn start(&self, app: AppHandle) {
        // 1. Pre-warm post-processor regexes/dictionary + active Whisper model in background
        let stt_preload = self.stt_engine.clone();
        let post_processor_preloader = self.post_processor.clone();
        let dict_version_preloader = self.post_processor_dict_version.clone();
        let app_preload = app.clone();
        std::thread::Builder::new()
            .name("yap-stt-preloader".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                if let Some(storage) =
                    app_preload.try_state::<crate::storage_manager::StorageManager>()
                {
                    Self::sync_post_processor_dictionary(
                        &post_processor_preloader,
                        &dict_version_preloader,
                        &storage,
                    );
                }
                {
                    let proc_guard = match post_processor_preloader.read() {
                        Ok(g) => g,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    let _ = proc_guard.process("warm up period", ContextProfile::General, "");
                }

                // Poll briefly until ModelManager::auto_initialize resolves/migrates local models
                for _ in 0..10 {
                    if let Some((_id, model_path)) = resolve_active_model_path(&app_preload) {
                        let mut engine = stt_preload
                            .write()
                            .unwrap_or_else(|e| e.into_inner());
                        if !engine.is_model_loaded() {
                            if let Err(e) = engine.load_model(&model_path) {
                                eprintln!("[STT] Startup model preload failed: {e}");
                            }
                        }
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
            })
            .ok();

        // 2. Always-warm WASAPI + MMCSS "Pro Audio" + 350ms ZeroAllocPreRollBuffer service
        let (audio_tx, audio_rx) = crossbeam::channel::unbounded::<AudioServiceCmd>();
        *self.audio_cmd_tx.lock().unwrap() = Some(audio_tx.clone());
        let initial_device = self.configured_device.lock().unwrap().clone();
        Self::spawn_warm_audio_service(
            app.clone(),
            audio_rx,
            self.stt_engine.clone(),
            initial_device,
        );

        // 2b. Dedicated !Send ChimePlayer thread so `DictationCoordinator` stays `Send + Sync`
        let (chime_tx, chime_rx) = crossbeam::channel::bounded::<bool>(8);
        *self.chime_tx.lock().unwrap() = Some(chime_tx);
        std::thread::Builder::new()
            .name("yap-chime-player".into())
            .spawn(move || {
                let mut player: Option<ChimePlayer> = None;
                while let Ok(is_start) = chime_rx.recv() {
                    if player.is_none() {
                        player = ChimePlayer::new().ok();
                    }
                    if let Some(ref p) = player {
                        if is_start {
                            p.play_start();
                        } else {
                            p.play_stop();
                        }
                    }
                }
            })
            .ok();

        // 3. Hook manager & hotkey state machine thread
        let (reload_tx, reload_rx) = crossbeam::channel::unbounded::<HotkeyMode>();
        *self.hotkey_reload_tx.lock().unwrap() = Some(reload_tx);

        let coordinator_ref = self.clone();
        let app_clone = app.clone();
        let initial_mode = *self.initial_hotkey_mode.lock().unwrap();

        std::thread::Builder::new()
            .name("yap-dictation-coordinator".into())
            .spawn(move || {
                let hook_manager = match GlobalHookManager::start(initial_mode) {
                    Ok(hm) => hm,
                    Err(e) => {
                        eprintln!("[Coordinator] Failed to install low-level keyboard hook: {e}");
                        return;
                    }
                };

                let mut sm = HotkeyStateMachine::new(initial_mode);
                let rx = hook_manager.receiver().clone();

                loop {
                    // Apply any pending live hotkey reconfigurations from Settings
                    while let Ok(new_mode) = reload_rx.try_recv() {
                        hook_manager.update_mode(new_mode);
                        sm.set_mode(new_mode);
                    }

                    match rx.recv_timeout(Duration::from_millis(25)) {
                        Ok(event) => {
                            if let Some(action) = sm.evaluate(&event) {
                                coordinator_ref.handle_action(&app_clone, action);
                            }
                            let now = Instant::now();
                            if let Some(action) = sm.check_hold_instant(now, 0) {
                                coordinator_ref.handle_action(&app_clone, action);
                            }
                        }
                        Err(crossbeam::channel::RecvTimeoutError::Timeout) => {
                            let now = Instant::now();
                            if let Some(action) = sm.check_hold_instant(now, 0) {
                                coordinator_ref.handle_action(&app_clone, action);
                            } else if let Some(action) = sm.sweep_stale_keys(now) {
                                coordinator_ref.handle_action(&app_clone, action);
                            }
                        }
                        Err(crossbeam::channel::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
            .expect("failed to spawn coordinator thread");
    }

    /// Always-warm audio service keeping a 350ms `ZeroAllocPreRollBuffer` fed on a
    /// MMCSS `"Pro Audio"` elevated thread, switching smoothly into active capture &
    /// periodic streaming STT preview emission without reopening WASAPI per keypress.
    fn spawn_warm_audio_service(
        app: AppHandle,
        cmd_rx: Receiver<AudioServiceCmd>,
        stt_engine: Arc<RwLock<SpeechToTextEngine>>,
        initial_device: Option<String>,
    ) {
        std::thread::Builder::new()
            .name("yap-audio-preroll".into())
            .spawn(move || {
                let _pro_audio = ProAudioThreadGuard::enable();

                let mut current_device = initial_device;
                let mut paused = false;
                let mut pre_roll = ZeroAllocPreRollBuffer::new(DEFAULT_PRE_ROLL_MS, DEFAULT_SAMPLE_RATE);
                let mut active_stream = open_warm_capture(current_device.as_deref());

                let mut in_session = false;
                let mut captured_16k = Vec::with_capacity(16_000 * 15);
                let mut scratch_raw = Vec::with_capacity(4096);
                let mut scratch_16k = Vec::with_capacity(4096);
                let mut metering_buf = Vec::with_capacity(2048);
                let mut last_meter_emit = Instant::now();
                let mut last_stream_stt = Instant::now();
                let preview_in_flight = Arc::new(AtomicBool::new(false));
                let mut last_reconnect_attempt = Instant::now();
                let meter_interval = Duration::from_millis(25);
                let stream_stt_interval = Duration::from_millis(750);

                loop {
                    while let Ok(cmd) = cmd_rx.try_recv() {
                        match cmd {
                            AudioServiceCmd::Reconfigure {
                                device_name,
                                paused: new_paused,
                            } => {
                                let need_reopen =
                                    current_device != device_name || paused != new_paused;
                                current_device = device_name;
                                paused = new_paused;
                                if need_reopen {
                                    if let Some(mut s) = active_stream.take() {
                                        s.capture.stop_stream();
                                    }
                                    pre_roll.clear();
                                    if !paused {
                                        active_stream =
                                            open_warm_capture(current_device.as_deref());
                                    }
                                }
                            }
                            AudioServiceCmd::StartSession { reply_tx } => {
                                if active_stream.is_none() && !paused {
                                    active_stream = open_warm_capture(current_device.as_deref());
                                }
                                if active_stream.is_none() {
                                    let _ = reply_tx.send(Err(
                                        "No active microphone device available".to_string(),
                                    ));
                                    in_session = false;
                                } else {
                                    captured_16k.clear();
                                    // Drain the pre-warmed 350ms ring buffer into the utterance start
                                    let pre_samples = pre_roll.extract();
                                    captured_16k.extend_from_slice(&pre_samples);
                                    pre_roll.clear();
                                    metering_buf.clear();
                                    last_meter_emit = Instant::now();
                                    last_stream_stt = Instant::now();
                                    in_session = true;
                                    let _ = reply_tx.send(Ok(()));
                                }
                            }
                            AudioServiceCmd::StopSession { reply_tx } => {
                                let stop_t0 = Instant::now();
                                in_session = false;
                                if let Some(ref mut ws) = active_stream {
                                    drain_warm_stream_into(
                                        ws,
                                        &mut scratch_raw,
                                        &mut scratch_16k,
                                        &mut captured_16k,
                                    );
                                }
                                let out = std::mem::take(&mut captured_16k);
                                captured_16k.reserve(16_000 * 15);
                                let prep_ms = stop_t0.elapsed().as_secs_f64() * 1000.0;
                                let _ = reply_tx.send((out, prep_ms));
                            }
                            AudioServiceCmd::CancelSession => {
                                in_session = false;
                                captured_16k.clear();
                                metering_buf.clear();
                                pre_roll.clear();
                            }
                        }
                    }

                    if !paused && active_stream.is_none() && last_reconnect_attempt.elapsed() >= Duration::from_secs(3) {
                        last_reconnect_attempt = Instant::now();
                        active_stream = open_warm_capture(current_device.as_deref());
                    }

                    if let Some(ref mut ws) = active_stream {
                        let available = ws.consumer.slots();
                        if available > 0 {
                            if let Ok(chunk) = ws.consumer.read_chunk(available) {
                                let (first, second) = chunk.as_slices();
                                scratch_raw.clear();
                                scratch_raw.extend_from_slice(first);
                                scratch_raw.extend_from_slice(second);
                                chunk.commit_all();

                                scratch_16k.clear();
                                if let Some(ref mut rs) = ws.resampler {
                                    if let Err(e) = rs.process_to_16k_mono(&scratch_raw, &mut scratch_16k) {
                                        eprintln!("[Audio] Resample error: {e}");
                                    }
                                } else {
                                    scratch_16k.extend_from_slice(&scratch_raw);
                                }

                                if !scratch_16k.is_empty() {
                                    if in_session {
                                        captured_16k.extend_from_slice(&scratch_16k);
                                        metering_buf.extend_from_slice(&scratch_16k);
                                    } else {
                                        pre_roll.push_samples(&scratch_16k);
                                    }
                                }
                            }
                        }

                        if in_session {
                            if last_meter_emit.elapsed() >= meter_interval && metering_buf.len() >= 256 {
                                let window_start = metering_buf.len().saturating_sub(400);
                                let level = calculate_audio_level(&metering_buf[window_start..]);
                                let payload = AudioFrameEvent {
                                    rms: level.rms,
                                    peak: level.peak,
                                    level: level.rms,
                                    frequency_bands: &level.frequency_bands,
                                };
                                let _ = app.emit("yap://audio-frame", &payload);
                                metering_buf.clear();
                                last_meter_emit = Instant::now();
                            }

                            if last_stream_stt.elapsed() >= stream_stt_interval
                                && captured_16k.len() >= 12_800
                                && !preview_in_flight.swap(true, Ordering::AcqRel)
                            {
                                last_stream_stt = Instant::now();
                                let tail_start = captured_16k.len().saturating_sub(16_000 * 6);
                                let tail_snapshot = captured_16k[tail_start..].to_vec();
                                let stt_ref = stt_engine.clone();
                                let app_stream = app.clone();
                                let in_flight_flag = preview_in_flight.clone();

                                std::thread::Builder::new()
                                    .name("yap-stt-stream".into())
                                    .stack_size(8 * 1024 * 1024)
                                    .spawn(move || {
                                        struct ResetGuard(Arc<AtomicBool>);
                                        impl Drop for ResetGuard {
                                            fn drop(&mut self) {
                                                self.0.store(false, Ordering::Release);
                                            }
                                        }
                                        let _guard = ResetGuard(in_flight_flag);

                                        let preview = if let Ok(eng) = stt_ref.try_read() {
                                            if eng.is_heavy_model() || !eng.is_model_loaded() {
                                                String::new()
                                            } else {
                                                eng.transcribe_streaming_preview(
                                                    &tail_snapshot,
                                                    DEFAULT_SAMPLE_RATE,
                                                    6.0,
                                                    None,
                                                )
                                                .unwrap_or_default()
                                            }
                                        } else {
                                            String::new()
                                        };
                                        if !preview.trim().is_empty() {
                                            let _ = app_stream.emit(
                                                "yap://transcription_stream",
                                                serde_json::json!({
                                                    "text": preview,
                                                    "isFinal": false,
                                                }),
                                            );
                                        }
                                    })
                                    .ok();
                            }
                        }
                    }

                    std::thread::sleep(Duration::from_millis(10));
                }
            })
            .expect("failed to spawn warm audio pre-roll service");
    }

    /// Transitions coordinator state to processing during Phase 1 KeyUp while preserving
    /// `target_context` and computing `session_duration`.
    pub fn transition_to_processing(state: &Arc<Mutex<CoordinatorState>>) -> bool {
        let mut s = state.lock().unwrap();
        if !s.is_recording {
            false
        } else {
            s.is_recording = false;
            s.is_hands_free = false;
            s.is_processing = true;
            if let Some(start) = s.session_start {
                s.session_duration = Some(start.elapsed().as_secs_f64());
            }
            true
        }
    }

    /// Extracts preserved context and metadata for completion during Phase 2.
    ///
    /// Returns `(target_context, duration_sec, active_mode)` matching existing callers.
    pub fn extract_for_completion(
        state: &Arc<Mutex<CoordinatorState>>,
    ) -> Option<(Option<ActiveAppContext>, f64, DictationMode)> {
        let mut s = state.lock().unwrap();
        if !s.is_processing && !s.is_recording {
            return None;
        }
        let ctx = s.target_context.take();
        let dur = s.session_duration.take().unwrap_or_else(|| {
            s.session_start
                .take()
                .map(|t| t.elapsed().as_secs_f64())
                .unwrap_or(0.0)
        });
        let mode = s.active_mode;
        s.is_recording = false;
        s.is_hands_free = false;
        s.is_command_mode = false;
        s.is_processing = false;
        Some((ctx, dur, mode))
    }

    /// Synchronizes the cached [`YapPostProcessor`] with [`crate::storage_manager::StorageManager`]
    /// if the dictionary version has changed.
    fn sync_post_processor_dictionary(
        post_processor: &Arc<RwLock<YapPostProcessor>>,
        cached_version: &Arc<AtomicU64>,
        storage: &crate::storage_manager::StorageManager,
    ) {
        let target_version = storage.dictionary_version();
        if cached_version.load(Ordering::Acquire) == target_version {
            return;
        }

        let mut proc_guard = match post_processor.write() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };

        let latest_version = storage.dictionary_version();
        if cached_version.load(Ordering::Acquire) == latest_version {
            return;
        }

        let entries = storage.get_dictionary();
        let mut fresh_proc = YapPostProcessor::new();
        {
            let dict = fresh_proc.tier1_mut().dictionary_mut();
            for entry in entries {
                if entry.is_snippet {
                    dict.add_snippet(&entry.word, &entry.replacement);
                } else {
                    dict.add_dictionary_entry(&entry.word, &entry.replacement);
                }
            }
        }

        *proc_guard = fresh_proc;
        cached_version.store(latest_version, Ordering::Release);
    }

    fn maybe_play_chime(&self, start: bool) {
        if !self.sound_effects_enabled.load(Ordering::Acquire) {
            return;
        }
        if let Ok(guard) = self.chime_tx.lock() {
            if let Some(ref tx) = *guard {
                let _ = tx.try_send(start);
            }
        }
    }

    /// Handles discrete session actions triggered by the hotkey state machine or UI buttons.
    fn handle_action(&self, app: &AppHandle, action: SessionAction) {
        match action {
            SessionAction::StartRecording
            | SessionAction::LockHandsFree
            | SessionAction::StartCommandMode => {
                let hands_free = matches!(action, SessionAction::LockHandsFree);
                let command_mode = matches!(action, SessionAction::StartCommandMode);

                {
                    let s = self.state.lock().unwrap();
                    if s.is_paused {
                        return;
                    }
                    // If already hands-free locked from an immediate hold -> ignore duplicate start
                    if s.is_recording && hands_free {
                        return;
                    }
                }

                // Capture foreground window metadata and kick off asynchronous UIA caret probe in parallel
                let ctx = ActiveWindowDetector::capture_current().ok();
                if let Some(ref c) = ctx {
                    if is_sensitive_process(&c.executable_name) {
                        let _ = app.emit(
                            "yap://pipeline-state",
                            serde_json::json!({
                                "state": "error",
                                "error": format!("Sensitive process '{}' is protected from dictation", c.executable_name)
                            }),
                        );
                        return;
                    }
                }
                let caret_rx = ActiveWindowDetector::extract_caret_context_async();

                // Start capture session via always-warm audio pre-roll service
                let started_audio = if let Some(ref tx) = *self.audio_cmd_tx.lock().unwrap() {
                    let (reply_tx, reply_rx) = crossbeam::channel::bounded(1);
                    let _ = tx.send(AudioServiceCmd::StartSession { reply_tx });
                    reply_rx.recv_timeout(Duration::from_millis(250)).ok()
                } else {
                    None
                };

                if let Some(Err(err_msg)) = started_audio {
                    let _ = app.emit(
                        "yap://pipeline-state",
                        serde_json::json!({
                            "state": "error",
                            "error": format!("Microphone unavailable: {err_msg}")
                        }),
                    );
                    return;
                }

                self.maybe_play_chime(true);

                let app_name = ctx
                    .as_ref()
                    .map(|c| c.executable_name.clone())
                    .unwrap_or_else(|| "Active Window".to_string());

                let mode = {
                    let mut s = self.state.lock().unwrap();
                    s.is_recording = true;
                    s.is_processing = false;
                    s.is_hands_free = hands_free;
                    s.is_command_mode = command_mode;
                    s.session_start = Some(Instant::now());
                    s.session_duration = None;
                    s.target_context = ctx;
                    s.active_session = Some(ActiveSessionHandles { caret_rx });
                    s.active_mode
                };

                // Show widget overlay without stealing focus or resetting user-dragged position
                if let Some(widget) = app.get_webview_window("widget") {
                    if !widget.is_visible().unwrap_or(false) {
                        let _ = crate::commands::window::show_hud_in_place(widget);
                    }
                }

                let mode_str = mode_to_str(mode);
                let _ = app.emit(
                    "yap://pipeline-state",
                    serde_json::json!({
                        "state": "listening",
                        "mode": mode_str,
                        "target_app": app_name,
                        "targetApp": app_name,
                        "handsFree": hands_free,
                        "commandMode": command_mode,
                    }),
                );
            }
            SessionAction::StopRecordingAndTranscribe => {
                let (pending, active_handles, active_mode, is_command_mode, mut target_ctx, duration_sec) = {
                    let mut s = self.state.lock().unwrap();
                    if !s.is_recording {
                        return;
                    }
                    s.is_recording = false;
                    s.is_hands_free = false;
                    s.is_processing = true;
                    let dur = s
                        .session_start
                        .map(|t| t.elapsed().as_secs_f64())
                        .unwrap_or(0.0);
                    s.session_duration = Some(dur);
                    let was_cmd = s.is_command_mode;
                    s.is_command_mode = false;
                    (
                        s.pending_text.take(),
                        s.active_session.take(),
                        s.active_mode,
                        was_cmd,
                        s.target_context.clone(),
                        dur,
                    )
                };

                self.maybe_play_chime(false);

                let _ = app.emit(
                    "yap://pipeline-state",
                    serde_json::json!({ "state": "processing" }),
                );

                // Merge concurrent UIA caret inspection result before STT/injection
                let mut is_password_field = false;
                if let Some(ref handles) = active_handles {
                    if let Ok(caret) = handles.caret_rx.recv_timeout(Duration::from_millis(60)) {
                        is_password_field = caret.is_password;
                        if let Some(win_ctx) = target_ctx.take() {
                            let enriched = win_ctx.with_caret_context(caret);
                            target_ctx = Some(enriched.clone());
                            if let Ok(mut s) = self.state.lock() {
                                s.target_context = Some(enriched);
                            }
                        }
                    }
                }

                if is_password_field {
                    let _ = Self::extract_for_completion(&self.state);
                    let _ = app.emit(
                        "yap://pipeline-state",
                        serde_json::json!({
                            "state": "error",
                            "error": "Password field protected — dictation aborted"
                        }),
                    );
                    if let Some(ref tx) = *self.audio_cmd_tx.lock().unwrap() {
                        let _ = tx.send(AudioServiceCmd::CancelSession);
                    }
                    return;
                }

                if let Some(raw) = pending {
                    if let Some(ref tx) = *self.audio_cmd_tx.lock().unwrap() {
                        let _ = tx.send(AudioServiceCmd::CancelSession);
                    }
                    self.complete_transcription_inner(
                        app,
                        raw,
                        CompletionContext {
                            target_ctx,
                            duration_sec,
                            mode: active_mode,
                            is_command_mode,
                            audio_prep_ms: 0.0,
                            stt_ms: 0.0,
                            was_pre_processed: false,
                        },
                    );
                    return;
                }

                let coordinator_ref = self.clone();
                let app_handle = app.clone();
                let audio_tx_opt = self.audio_cmd_tx.lock().unwrap().clone();

                std::thread::Builder::new()
                    .name("yap-stt-worker".into())
                    .stack_size(8 * 1024 * 1024)
                    .spawn(move || {
                        let (samples_16k, audio_prep_ms) = if let Some(tx) = audio_tx_opt {
                            let (reply_tx, reply_rx) = crossbeam::channel::bounded(1);
                            let _ = tx.send(AudioServiceCmd::StopSession { reply_tx });
                            reply_rx
                                .recv_timeout(Duration::from_millis(400))
                                .unwrap_or((Vec::new(), 0.0))
                        } else {
                            (Vec::new(), 0.0)
                        };

                        if samples_16k.is_empty() {
                            let _ = Self::extract_for_completion(&coordinator_ref.state);
                            let _ = app_handle.emit(
                                "yap://pipeline-state",
                                serde_json::json!({ "state": "idle" }),
                            );
                            return;
                        }

                        let resolved_model = resolve_active_model_path(&app_handle);
                        let context_prompt = app_handle
                            .try_state::<crate::storage_manager::StorageManager>()
                            .map(|storage| {
                                let mut prompt_terms: Vec<String> = storage
                                    .get_dictionary()
                                    .into_iter()
                                    .filter(|d| !d.is_snippet)
                                    .map(|d| d.replacement)
                                    .take(40)
                                    .collect();
                                if let Some(ref win_ctx) = target_ctx {
                                    if let Some(ref prec) = win_ctx.preceding_text {
                                        let tail: String = prec
                                            .chars()
                                            .rev()
                                            .take(60)
                                            .collect::<Vec<_>>()
                                            .into_iter()
                                            .rev()
                                            .collect();
                                        if !tail.trim().is_empty() {
                                            prompt_terms.push(tail.trim().to_string());
                                        }
                                    }
                                }
                                prompt_terms.join(", ")
                            })
                            .filter(|s| !s.is_empty());

                        let transcribe_result = {
                            {
                                let mut engine = coordinator_ref
                                    .stt_engine
                                    .write()
                                    .unwrap_or_else(|e| e.into_inner());
                                engine.set_mode(active_mode);
                                if let Some((_, ref model_path)) = resolved_model {
                                    if engine.model_path() != Some(model_path.as_path()) {
                                        if let Err(e) = engine.load_model(model_path) {
                                            eprintln!(
                                                "[STT] Failed to load model '{}': {e}",
                                                model_path.display()
                                            );
                                        }
                                    }
                                }
                            }
                            let engine = coordinator_ref
                                .stt_engine
                                .read()
                                .unwrap_or_else(|e| e.into_inner());
                            engine.transcribe(
                                &samples_16k,
                                DEFAULT_SAMPLE_RATE,
                                context_prompt.as_deref(),
                            )
                        };

                        match transcribe_result {
                            Ok(res) => {
                                coordinator_ref.complete_transcription_inner(
                                    &app_handle,
                                    res.raw_text,
                                    CompletionContext {
                                        target_ctx,
                                        duration_sec,
                                        mode: active_mode,
                                        is_command_mode,
                                        audio_prep_ms,
                                        stt_ms: res.latency_ms,
                                        was_pre_processed: false,
                                    },
                                );
                            }
                            Err(e) => {
                                eprintln!("[STT] Transcription error: {e}");
                                let _ = Self::extract_for_completion(&coordinator_ref.state);
                                let _ = app_handle.emit(
                                    "yap://pipeline-state",
                                    serde_json::json!({
                                        "state": "error",
                                        "error": e.to_string(),
                                    }),
                                );
                                std::thread::sleep(Duration::from_millis(2000));
                                let s = coordinator_ref.state.lock().unwrap();
                                if !s.is_recording && !s.is_processing {
                                    let _ = app_handle.emit(
                                        "yap://pipeline-state",
                                        serde_json::json!({ "state": "idle" }),
                                    );
                                }
                            }
                        }
                    })
                    .expect("failed to spawn STT worker thread");
            }
            SessionAction::CancelRecording => {
                {
                    let mut s = self.state.lock().unwrap();
                    s.is_recording = false;
                    s.is_processing = false;
                    s.is_hands_free = false;
                    s.is_command_mode = false;
                    s.session_start = None;
                    s.session_duration = None;
                    s.target_context = None;
                    s.pending_text = None;
                    s.active_session = None;
                }

                if let Some(ref tx) = *self.audio_cmd_tx.lock().unwrap() {
                    let _ = tx.send(AudioServiceCmd::CancelSession);
                }

                let _ = app.emit(
                    "yap://pipeline-state",
                    serde_json::json!({ "state": "idle" }),
                );
            }
        }
    }

    /// Phase 2 Completion Handler invoked by external commands (e.g. WebSpeech fallback).
    pub fn complete_transcription(&self, app: &AppHandle, raw_text: String) {
        let extracted = Self::extract_for_completion(&self.state);
        let (target_ctx, duration_sec, mode) = extracted.unwrap_or((None, 0.0, self.active_mode()));
        self.complete_transcription_inner(
            app,
            raw_text,
            CompletionContext {
                target_ctx,
                duration_sec,
                mode,
                is_command_mode: false,
                audio_prep_ms: 0.0,
                stt_ms: 0.0,
                was_pre_processed: false,
            },
        );
    }

    fn complete_transcription_inner(
        &self,
        app: &AppHandle,
        raw_text: String,
        meta: CompletionContext,
    ) {
        let _ = Self::extract_for_completion(&self.state);

        let app_handle = app.clone();
        let post_proc = self.post_processor.clone();
        let dict_version = self.post_processor_dict_version.clone();
        let state_handle = self.state.clone();
        let auto_paste_default = self.auto_paste_enabled.load(Ordering::Acquire);

        std::thread::Builder::new()
            .name("yap-complete-transcription".into())
            .spawn(move || {
                let total_start = Instant::now();
                let target_ctx = meta.target_ctx;
                let app_name = target_ctx
                    .as_ref()
                    .map(|c| c.executable_name.clone())
                    .unwrap_or_else(|| "Active Window".to_string());

                let profile = match target_ctx.as_ref().map(|c| c.category) {
                    Some(yap_context::AppCategory::CodeEditor)
                    | Some(yap_context::AppCategory::Terminal) => ContextProfile::IdeCode,
                    Some(yap_context::AppCategory::ChatCollaboration) => ContextProfile::TeamChat,
                    Some(yap_context::AppCategory::DocumentEmail) => ContextProfile::DocumentsEmail,
                    _ => ContextProfile::General,
                };

                let settings = app_handle
                    .try_state::<crate::storage_manager::StorageManager>()
                    .map(|s| s.get_settings());

                let norm_start = Instant::now();
                let (mut processed_text, should_press_enter) = if raw_text.trim().is_empty() {
                    (String::new(), false)
                } else if meta.is_command_mode {
                    let slm_cfg = settings
                        .as_ref()
                        .and_then(|st| st.local_llm_url.as_deref())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|url| LocalSlmConfig {
                            host_port: url
                                .trim_start_matches("http://")
                                .trim_start_matches("https://")
                                .trim_end_matches('/')
                                .to_string(),
                            enabled: true,
                            ..Default::default()
                        })
                        .unwrap_or_default();
                    let engine = LocalCommandEngine::new(slm_cfg);
                    let selected = target_ctx
                        .as_ref()
                        .and_then(|c| c.selected_text.as_deref());
                    let res = engine.execute(&raw_text, selected, profile);
                    (res.text, false)
                } else if meta.mode == DictationMode::Raw {
                    (raw_text.trim().to_string(), false)
                } else if meta.was_pre_processed {
                    (raw_text.clone(), false)
                } else {
                    if let Some(storage) =
                        app_handle.try_state::<crate::storage_manager::StorageManager>()
                    {
                        Self::sync_post_processor_dictionary(&post_proc, &dict_version, &storage);
                    }
                    let proc_guard = match post_proc.read() {
                        Ok(g) => g,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    let preceding = target_ctx
                        .as_ref()
                        .and_then(|c| c.preceding_text.as_deref());
                    let after = target_ctx.as_ref().and_then(|c| c.after_text.as_deref());
                    let out =
                        proc_guard.process_with_context(&raw_text, profile, "", preceding, after);
                    (out.text, out.should_press_enter)
                };
                let normalization_ms = norm_start.elapsed().as_secs_f64() * 1000.0;

                // Text Injection + UIA verification
                let do_auto_paste = settings
                    .as_ref()
                    .map(|s| s.auto_paste)
                    .unwrap_or(auto_paste_default);

                let mut injection_ms = 0.0;
                let mut verification_status: Option<String> = None;
                let mut injected_hwnd = 0usize;
                let mut injection_succeeded = false;

                if do_auto_paste && !processed_text.is_empty() {
                    if let Some(ref ctx) = target_ctx {
                        if !ctx.is_editable {
                            tracing::warn!(
                                "Target element in '{}' marked non-editable via UIA; skipping paste",
                                ctx.executable_name
                            );
                            verification_status = Some("SkippedNonEditable".to_string());
                        } else {
                            match yap_injector::TextInjector::inject_with_report(
                                &processed_text,
                                ctx,
                            ) {
                                Ok(report) => {
                                    processed_text = report.formatted_text;
                                    injection_ms = report.injection_ms;
                                    verification_status =
                                        Some(format!("{:?}", report.verification_status));
                                    injected_hwnd = ctx.hwnd;
                                    injection_succeeded = true;
                                    if should_press_enter {
                                        let _ = yap_injector::TextInjector::send_enter_key();
                                    }
                                }
                                Err(e) => {
                                    eprintln!("[Injector] Failed to inject text: {e}");
                                    verification_status = Some("Failed".to_string());
                                }
                            }
                        }
                    } else {
                        let inj_t0 = Instant::now();
                        if yap_injector::TextInjector::inject_direct_unicode(&processed_text).is_ok()
                        {
                            injection_succeeded = true;
                            if should_press_enter {
                                let _ = yap_injector::TextInjector::send_enter_key();
                            }
                        }
                        injection_ms = inj_t0.elapsed().as_secs_f64() * 1000.0;
                    }
                }

                let total_ms = meta.audio_prep_ms
                    + meta.stt_ms
                    + normalization_ms
                    + injection_ms
                    + total_start.elapsed().as_secs_f64() * 1000.0;

                let latency_breakdown = crate::storage_manager::LatencyBreakdown {
                    audio_ms: meta.audio_prep_ms,
                    stt_ms: meta.stt_ms,
                    normalization_ms,
                    injection_ms,
                    total_ms,
                };

                let id = format!(
                    "hist-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis()
                );

                let zero_retention = settings.as_ref().map(|s| s.zero_retention).unwrap_or(false);
                if !processed_text.is_empty() && !zero_retention {
                    if let Some(storage) =
                        app_handle.try_state::<crate::storage_manager::StorageManager>()
                    {
                        let item = crate::storage_manager::HistoryItem {
                            id: id.clone(),
                            text: processed_text.clone(),
                            raw_text: raw_text.clone(),
                            timestamp: std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_millis() as u64,
                            duration_seconds: meta.duration_sec,
                            word_count: processed_text.split_whitespace().count(),
                            target_app: app_name.clone(),
                            mode: mode_to_str(meta.mode).to_string(),
                            is_starred: false,
                            has_reverted_ai: false,
                            verification_status: verification_status.clone(),
                            latency: Some(latency_breakdown.clone()),
                        };
                        storage.save_history_item(item);
                    }
                }

                let _ = app_handle.emit(
                    "yap://transcription_stream",
                    serde_json::json!({
                        "text": processed_text,
                        "isFinal": true,
                    }),
                );

                let _ = app_handle.emit(
                    "yap://transcription-added",
                    serde_json::json!({
                        "id": id,
                        "text": processed_text,
                        "raw_text": raw_text.clone(),
                        "rawText": raw_text,
                        "duration": meta.duration_sec,
                        "targetApp": app_name,
                        "target_app": app_name,
                        "mode": mode_to_str(meta.mode),
                        "verificationStatus": verification_status,
                        "latency": latency_breakdown,
                    }),
                );

                // Post-paste local edit observation -> auto-learn custom vocabulary ("USER_EDITS")
                if injection_succeeded
                    && !zero_retention
                    && !meta.is_command_mode
                    && injected_hwnd != 0
                    && !processed_text.is_empty()
                {
                    let pasted_clone = processed_text.clone();
                    let prec_clone = target_ctx.and_then(|c| c.preceding_text);
                    let app_for_learn = app_handle.clone();
                    std::thread::Builder::new()
                        .name("yap-edit-learner".into())
                        .spawn(move || {
                            Self::observe_post_paste_edits(
                                app_for_learn,
                                injected_hwnd,
                                pasted_clone,
                                prec_clone,
                            );
                        })
                        .ok();
                }

                let _ = app_handle.emit(
                    "yap://pipeline-state",
                    serde_json::json!({ "state": "success" }),
                );

                std::thread::sleep(Duration::from_millis(1200));
                {
                    let mut s = state_handle.lock().unwrap();
                    if !s.is_recording && !s.is_processing {
                        s.session_start = None;
                        s.session_duration = None;
                        s.target_context = None;
                        let _ = app_handle.emit(
                            "yap://pipeline-state",
                            serde_json::json!({ "state": "idle" }),
                        );
                    }
                }
            })
            .expect("failed to spawn transcription injector thread");
    }

    /// Waits briefly after injection and compares the focused UIA text buffer against
    /// `pasted_text`, persisting up to 4 high-signal user edits as `"USER_EDITS"` dictionary items.
    fn observe_post_paste_edits(
        app: AppHandle,
        injected_hwnd: usize,
        pasted_text: String,
        preceding_text: Option<String>,
    ) {
        std::thread::sleep(Duration::from_millis(2500));

        let Ok(current_win) = ActiveWindowDetector::capture_current() else {
            return;
        };
        if current_win.hwnd != injected_hwnd || is_sensitive_process(&current_win.executable_name) {
            return;
        }

        let Some(snapshot) = ActiveWindowDetector::read_focused_text_snapshot(1024) else {
            return;
        };

        let Some(edited_span) =
            extract_edited_span(&pasted_text, &snapshot, preceding_text.as_deref())
        else {
            return;
        };

        let Some(storage) = app.try_state::<crate::storage_manager::StorageManager>() else {
            return;
        };

        let known_words: Vec<String> = storage
            .get_dictionary()
            .into_iter()
            .map(|d| d.replacement)
            .collect();

        let candidates = extract_auto_learn_candidates(pasted_text.trim(), &edited_span, &known_words);
        for cand in candidates {
            storage.save_dictionary_word_with_source(
                &cand.word,
                &cand.replacement,
                "USER_EDITS",
            );
        }
    }

    /// Programmatically triggers recording start from UI interactions.
    pub fn trigger_start(&self, app: &AppHandle) {
        self.handle_action(app, SessionAction::StartRecording);
    }

    /// Programmatically triggers recording stop and transitions to processing from UI interactions.
    pub fn trigger_stop(&self, app: &AppHandle) {
        self.handle_action(app, SessionAction::StopRecordingAndTranscribe);
    }

    /// Programmatically cancels the active recording session.
    pub fn trigger_cancel(&self, app: &AppHandle) {
        self.handle_action(app, SessionAction::CancelRecording);
    }

    /// Toggles active dictation state.
    pub fn trigger_toggle(&self, app: &AppHandle) {
        let is_recording = {
            let s = self.state.lock().unwrap();
            s.is_recording
        };
        if is_recording {
            self.trigger_stop(app);
        } else {
            self.trigger_start(app);
        }
    }

    /// Sets pending transcription text for the current or upcoming session.
    pub fn set_pending_text(&self, text: String) {
        let mut s = self.state.lock().unwrap();
        s.pending_text = Some(text);
    }

    /// Updates the active dictation mode.
    pub fn set_mode(&self, mode: DictationMode) {
        {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            s.active_mode = mode;
        }
        self.stt_engine
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .set_mode(mode);
    }

    /// Returns whether the dictation coordinator is currently paused.
    pub fn is_paused(&self) -> bool {
        self.state.lock().unwrap().is_paused
    }

    /// Sets whether the dictation coordinator is paused, stopping active capture/warm mic cleanly.
    pub fn set_paused(&self, paused: bool) {
        {
            let mut s = self.state.lock().unwrap();
            s.is_paused = paused;
            if paused && s.is_recording {
                s.is_recording = false;
                s.is_hands_free = false;
                s.is_command_mode = false;
                s.session_start = None;
                s.session_duration = None;
                s.target_context = None;
                s.active_session = None;
            }
        }
        let dev = self.configured_device.lock().unwrap().clone();
        if let Some(ref tx) = *self.audio_cmd_tx.lock().unwrap() {
            let _ = tx.send(AudioServiceCmd::Reconfigure {
                device_name: dev,
                paused,
            });
        }
    }

    /// Returns current recording state.
    pub fn is_recording(&self) -> bool {
        self.state.lock().unwrap().is_recording
    }

    /// Returns current processing state.
    pub fn is_processing(&self) -> bool {
        self.state.lock().unwrap().is_processing
    }

    /// Returns the active dictation mode.
    pub fn active_mode(&self) -> DictationMode {
        self.state.lock().unwrap().active_mode
    }

    /// Returns a clone of the inner coordinator state handle.
    pub fn state(&self) -> Arc<Mutex<CoordinatorState>> {
        self.state.clone()
    }
}

struct WarmCaptureHandle {
    capture: AudioCaptureEngine,
    consumer: rtrb::Consumer<f32>,
    resampler: Option<AudioResampler>,
}

fn open_warm_capture(device_name: Option<&str>) -> Option<WarmCaptureHandle> {
    let mut capture = AudioCaptureEngine::new_with_device(false, device_name).ok()?;
    let (hw_rate, hw_channels) = capture.hardware_config();
    let consumer = capture.start_stream(4.0).ok()?;
    let resampler = if hw_rate != DEFAULT_SAMPLE_RATE || hw_channels != 1 {
        AudioResampler::new(hw_rate, hw_channels as usize, 1024).ok()
    } else {
        None
    };
    Some(WarmCaptureHandle {
        capture,
        consumer,
        resampler,
    })
}

fn drain_warm_stream_into(
    ws: &mut WarmCaptureHandle,
    scratch_raw: &mut Vec<f32>,
    _scratch_16k: &mut Vec<f32>,
    out_16k: &mut Vec<f32>,
) {
    let available = ws.consumer.slots();
    if available > 0 {
        if let Ok(chunk) = ws.consumer.read_chunk(available) {
            let (first, second) = chunk.as_slices();
            scratch_raw.clear();
            scratch_raw.extend_from_slice(first);
            scratch_raw.extend_from_slice(second);
            chunk.commit_all();

            if let Some(ref mut rs) = ws.resampler {
                let _ = rs.process_to_16k_mono(scratch_raw, out_16k);
            } else {
                out_16k.extend_from_slice(scratch_raw);
            }
        }
    }
}

fn normalize_device_choice(choice: &str) -> Option<String> {
    let trimmed = choice.trim();
    if trimmed.is_empty() || trimmed.to_lowercase().starts_with("default mic") {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn mode_to_str(mode: DictationMode) -> &'static str {
    match mode {
        DictationMode::AutoPolish => "AUTO_POLISH",
        DictationMode::Raw => "RAW",
        DictationMode::Code => "CODE",
        DictationMode::Formal => "FORMAL",
    }
}

/// Extracts a bounded substring from `snapshot` corresponding to the inserted region
/// so document context outside the utterance does not trigger false auto-learn replacements.
fn extract_edited_span(
    pasted: &str,
    snapshot: &str,
    preceding_text: Option<&str>,
) -> Option<String> {
    let pasted_trim = pasted.trim();
    let snap_trim = snapshot.trim();
    if pasted_trim.is_empty() || snap_trim.is_empty() {
        return None;
    }

    if let Some(prec) = preceding_text {
        let prec_trim = prec.trim();
        let anchor: String = prec_trim
            .chars()
            .rev()
            .take(24)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if !anchor.is_empty() {
            if let Some(idx) = snap_trim.find(&anchor) {
                let after = snap_trim[idx + anchor.len()..].trim();
                let max_chars = pasted_trim.chars().count() + 64;
                let bounded: String = after.chars().take(max_chars).collect();
                if !bounded.is_empty() {
                    return Some(bounded);
                }
            }
        }
    }

    if snap_trim.chars().count() <= pasted_trim.chars().count() + 80 {
        return Some(snap_trim.to_string());
    }

    None
}

/// Resolves the active Whisper GGML model path on disk.
fn resolve_active_model_path(app: &AppHandle) -> Option<(String, PathBuf)> {
    let active_id = app
        .try_state::<crate::model_manager::ModelManager>()
        .map(|mm| mm.active_model_id())
        .unwrap_or_else(|| "large-v3-turbo-q5_0".to_string());

    let local_app_data = std::env::var("LOCALAPPDATA").ok().map(PathBuf::from);

    let mut candidates: Vec<&crate::model_manager::ModelSpec> = Vec::new();
    if let Some(active_spec) = crate::model_manager::KNOWN_MODELS
        .iter()
        .find(|m| m.id.eq_ignore_ascii_case(&active_id))
    {
        candidates.push(active_spec);
    }
    for spec in crate::model_manager::KNOWN_MODELS {
        if !spec.id.eq_ignore_ascii_case(&active_id) {
            candidates.push(spec);
        }
    }

    if let Some(ref base) = local_app_data {
        let models_dir = base.join("Yap").join("models");
        for spec in &candidates {
            let candidate = models_dir.join(spec.filename);
            if candidate.exists()
                && candidate.metadata().map(|m| m.len() > 0).unwrap_or(false)
            {
                return Some((spec.id.to_string(), candidate));
            }
        }
    }

    if let Some(mm) = app.try_state::<crate::model_manager::ModelManager>() {
        if let Ok(Some(path)) = mm.get_active_model_path() {
            return Some((active_id, path));
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_coordinator_initial_state() {
        let coordinator = DictationCoordinator::new();
        assert!(!coordinator.is_recording());
        assert!(!coordinator.is_processing());
        assert!(!coordinator.is_model_loaded());
        assert_eq!(coordinator.active_mode(), DictationMode::AutoPolish);

        let state = coordinator.state();
        let s = state.lock().unwrap();
        assert!(!s.is_recording);
        assert!(!s.is_processing);
        assert!(s.session_start.is_none());
        assert!(s.session_duration.is_none());
        assert!(s.target_context.is_none());
        assert!(s.pending_text.is_none());
    }

    #[test]
    fn test_coordinator_mode_and_pending_text() {
        let coordinator = DictationCoordinator::new();
        coordinator.set_mode(DictationMode::Code);
        assert_eq!(coordinator.active_mode(), DictationMode::Code);

        coordinator.set_pending_text("hello world".into());
        let state = coordinator.state();
        let s = state.lock().unwrap();
        assert_eq!(s.pending_text.as_deref(), Some("hello world"));
    }

    #[test]
    fn test_postprocessing_integration() {
        let post_processor = YapPostProcessor::new();
        let raw = "um hello world period";
        let out = post_processor.process(raw, ContextProfile::General, "");
        assert_eq!(out.text, "Hello world.");
    }

    #[test]
    fn test_coordinator_two_phase_handoff_preserves_target_context() {
        let coordinator = DictationCoordinator::new();
        let state = coordinator.state();

        {
            let mut s = state.lock().unwrap();
            s.is_recording = true;
            s.session_start = Some(Instant::now());
            s.target_context = Some(WindowContext {
                hwnd: 0x1234,
                process_id: 1234,
                executable_name: "Code.exe".to_string(),
                full_binary_path: "C:\\Program Files\\Microsoft VS Code\\Code.exe".to_string(),
                window_title: "test.rs - Visual Studio Code".to_string(),
                category: yap_context::AppCategory::CodeEditor,
                ..Default::default()
            });
        }

        assert!(coordinator.is_recording());
        assert!(!coordinator.is_processing());

        let transitioned = DictationCoordinator::transition_to_processing(&state);
        assert!(transitioned);

        assert!(!coordinator.is_recording());
        assert!(coordinator.is_processing());
        {
            let s = state.lock().unwrap();
            assert!(
                s.target_context.is_some(),
                "target_context must be preserved across Phase 1!"
            );
            let ctx = s.target_context.as_ref().unwrap();
            assert_eq!(ctx.executable_name, "Code.exe");
            assert!(s.session_duration.is_some());
        }

        let extracted = DictationCoordinator::extract_for_completion(&state);
        assert!(extracted.is_some());
        let (ctx, dur, mode) = extracted.unwrap();
        assert!(ctx.is_some());
        assert_eq!(ctx.unwrap().executable_name, "Code.exe");
        assert!(dur >= 0.0);
        assert_eq!(mode, DictationMode::AutoPolish);

        assert!(!coordinator.is_recording());
        assert!(!coordinator.is_processing());
        {
            let s = state.lock().unwrap();
            assert!(s.target_context.is_none());
            assert!(s.session_duration.is_none());
        }
    }

    #[test]
    fn test_audio_frame_event_serialization() {
        let bands = [0.1_f32, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8];
        let event = AudioFrameEvent {
            rms: 0.25,
            peak: 0.9,
            level: 0.25,
            frequency_bands: &bands,
        };

        let value = serde_json::to_value(&event).expect("AudioFrameEvent must serialize");
        let obj = value.as_object().expect("must serialize as JSON object");

        assert!(obj.contains_key("frequencyBands"));
        assert!(!obj.contains_key("frequency_bands"));
        assert_eq!(obj.len(), 4);
        assert!((obj["rms"].as_f64().unwrap() - 0.25).abs() < 1e-6);
        assert!((obj["peak"].as_f64().unwrap() - 0.9).abs() < 1e-6);
        assert!((obj["level"].as_f64().unwrap() - 0.25).abs() < 1e-6);

        let serialized_bands = obj["frequencyBands"].as_array().unwrap();
        assert_eq!(serialized_bands.len(), 8);
        for (i, expected) in bands.iter().enumerate() {
            assert!((serialized_bands[i].as_f64().unwrap() - (*expected as f64)).abs() < 1e-6);
        }
    }

    #[test]
    fn test_apply_settings_and_edit_span_extraction() {
        let coordinator = DictationCoordinator::new();
        let mut settings = crate::storage_manager::Settings::default();
        settings.active_mode = "CODE".to_string();
        settings.silence_threshold = 0.04;
        settings.sound_effects = false;
        settings.auto_paste = false;
        settings.hotkey = "Ctrl + Win (Hold to Dictate)".to_string();

        coordinator.apply_settings(&settings);
        assert_eq!(coordinator.active_mode(), DictationMode::Code);
        assert!(!coordinator.sound_effects_enabled.load(Ordering::Acquire));
        assert!(!coordinator.auto_paste_enabled.load(Ordering::Acquire));

        let span = extract_edited_span(
            "deploy kubernates now",
            "Intro paragraph here. Ready to deploy Kubernetes now thanks!",
            Some("Intro paragraph here. Ready to "),
        );
        assert_eq!(span.as_deref(), Some("deploy Kubernetes now thanks!"));
    }

    #[test]
    fn test_post_processor_warmup_and_dictionary_sync() {
        let unique_dir = std::env::temp_dir().join(format!(
            "yap_coord_sync_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&unique_dir);
        struct DirCleanup(PathBuf);
        impl Drop for DirCleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = DirCleanup(unique_dir.clone());

        let coordinator = DictationCoordinator::new();
        assert_eq!(
            coordinator.post_processor_dict_version.load(Ordering::Acquire),
            0
        );

        let storage = crate::storage_manager::StorageManager::with_dir(unique_dir);
        storage.save_dictionary_word("gql", "GraphQL");
        storage.save_dictionary_word("my signoff", "Best regards,\nThe Yap Team");
        assert_eq!(storage.dictionary_version(), 3);

        DictationCoordinator::sync_post_processor_dictionary(
            &coordinator.post_processor,
            &coordinator.post_processor_dict_version,
            &storage,
        );
        assert_eq!(
            coordinator.post_processor_dict_version.load(Ordering::Acquire),
            3
        );

        {
            let proc_guard = coordinator.post_processor.read().unwrap();
            let warmup = proc_guard.process("warm up period", ContextProfile::General, "");
            assert_eq!(warmup.text, "Warm up.");

            let out = proc_guard.process("use gql and my signoff", ContextProfile::General, "");
            assert!(
                out.text.contains("GraphQL"),
                "expected GraphQL in '{}'",
                out.text
            );
            assert!(
                out.text.contains("Best regards,\nThe Yap Team"),
                "expected expanded snippet in '{}'",
                out.text
            );
        }

        DictationCoordinator::sync_post_processor_dictionary(
            &coordinator.post_processor,
            &coordinator.post_processor_dict_version,
            &storage,
        );
        assert_eq!(
            coordinator.post_processor_dict_version.load(Ordering::Acquire),
            3
        );

        storage.delete_dictionary_word("gql");
        assert_eq!(storage.dictionary_version(), 4);

        DictationCoordinator::sync_post_processor_dictionary(
            &coordinator.post_processor,
            &coordinator.post_processor_dict_version,
            &storage,
        );
        assert_eq!(
            coordinator.post_processor_dict_version.load(Ordering::Acquire),
            4
        );

        {
            let proc_guard = coordinator.post_processor.read().unwrap();
            let out = proc_guard.process("use gql only", ContextProfile::General, "");
            assert!(
                !out.text.contains("GraphQL"),
                "deleted entry 'gql' should no longer expand to GraphQL in '{}'",
                out.text
            );
        }
    }
}
