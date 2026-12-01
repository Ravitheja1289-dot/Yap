//! # Native Dictation Coordinator Module
//!
//! Bridges low-level OS keyboard hooks (`yap-hotkey`), real-time WASAPI audio
//! capture & 8-band spectral metering (`yap-core::audio`), local Whisper STT
//! inference (`yap-core::stt`), foreground window context detection (`yap-context`),
//! text postprocessing (`yap-postprocess`), universal injection (`yap-injector`),
//! and the Tauri UI shell:
//! - Hosts the low-level Windows keyboard hook (`WH_KEYBOARD_LL`) on a dedicated thread.
//! - Captures Push-to-Talk Caps Lock holds (>250ms) system-wide without stealing focus.
//! - Streams real 16 kHz mono PCM from the user's microphone and emits live 8-band
//!   spectral energy (`yap://audio-frame` / `yap://audio-level`) at ~40 Hz.
//! - Runs `SpeechToTextEngine::transcribe` on a background worker thread using the
//!   active Whisper GGML model.
//! - Coordinates Tier 1 normalization (with user dictionary), synthetic clipboard
//!   injection, and history persistence.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};
use yap_context::{ActiveWindowDetector, WindowContext};
use yap_core::audio::AudioResampler;
use yap_core::{
    calculate_audio_level, AudioCaptureEngine, DictationMode, SpeechToTextEngine,
    DEFAULT_SAMPLE_RATE,
};
use yap_hotkey::{GlobalHookManager, HotkeyMode, HotkeyStateMachine, SessionAction};
use yap_postprocess::{ContextProfile, YapPostProcessor};

/// Active foreground application context alias matching `yap_context`.
pub type ActiveAppContext = WindowContext;

/// Handle to an active microphone capture session thread.
struct AudioSessionHandle {
    stop_flag: Arc<AtomicBool>,
    join_handle: JoinHandle<Vec<f32>>,
}

/// Mutable runtime state tracked by the dictation coordinator.
pub struct CoordinatorState {
    /// Whether an active audio recording session is underway.
    pub is_recording: bool,
    /// Whether audio is currently being processed/transcribed.
    pub is_processing: bool,
    /// Whether the hotkey listener is paused by the user.
    pub is_paused: bool,
    /// Configured dictation post-processing mode.
    pub active_mode: DictationMode,
    /// Monotonic timestamp when current speech session commenced.
    pub session_start: Option<Instant>,
    /// Preserved duration of the recording session in seconds (persisted from Phase 1 to Phase 2).
    pub session_duration: Option<f64>,
    /// Active window context captured at hotkey depression (preserved across phases).
    pub target_context: Option<ActiveAppContext>,
    /// Interim or pending transcribed text awaiting release injection (used by manual/test overrides).
    pub pending_text: Option<String>,
    /// Active microphone capture worker handle, if recording.
    audio_session: Option<AudioSessionHandle>,
}

impl std::fmt::Debug for CoordinatorState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CoordinatorState")
            .field("is_recording", &self.is_recording)
            .field("is_processing", &self.is_processing)
            .field("is_paused", &self.is_paused)
            .field("active_mode", &self.active_mode)
            .field("session_start", &self.session_start)
            .field("session_duration", &self.session_duration)
            .field("target_context", &self.target_context)
            .field("pending_text", &self.pending_text)
            .field("has_audio_session", &self.audio_session.is_some())
            .finish()
    }
}

/// Thread-safe coordinator managing system-wide dictation sessions.
#[derive(Clone)]
pub struct DictationCoordinator {
    state: Arc<Mutex<CoordinatorState>>,
    post_processor: Arc<YapPostProcessor>,
    stt_engine: Arc<Mutex<SpeechToTextEngine>>,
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
                active_mode: DictationMode::AutoPolish,
                session_start: None,
                session_duration: None,
                target_context: None,
                pending_text: None,
                audio_session: None,
            })),
            post_processor: Arc::new(YapPostProcessor::new()),
            stt_engine: Arc::new(Mutex::new(SpeechToTextEngine::new())),
        }
    }

    /// Returns `true` if a Whisper GGML model is currently loaded in the STT engine.
    pub fn is_model_loaded(&self) -> bool {
        self.stt_engine.lock().unwrap().is_model_loaded()
    }

    /// Returns the loaded Whisper model filename or path, if loaded.
    pub fn loaded_model_name(&self) -> Option<String> {
        self.stt_engine
            .lock()
            .unwrap()
            .model_path()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
    }

    /// Hot-reloads a Whisper GGML model from `path` into the STT engine.
    pub fn reload_model(&self, path: &std::path::Path) -> Result<(), String> {
        let mut engine = self.stt_engine.lock().unwrap();
        engine.load_model(path).map_err(|e| e.to_string())
    }

    /// Spawns the dedicated hook evaluation worker thread hosting the Windows keyboard hook,
    /// and pre-loads the active Whisper GGML model in the background.
    pub fn start(&self, app: AppHandle) {
        // Pre-load active Whisper model on startup so first dictation has zero load latency
        let stt_preload = self.stt_engine.clone();
        let app_preload = app.clone();
        std::thread::Builder::new()
            .name("yap-stt-preloader".into())
            .spawn(move || {
                // Poll briefly until ModelManager::auto_initialize resolves/migrates local models
                for _ in 0..10 {
                    if let Some((_id, model_path)) = resolve_active_model_path(&app_preload) {
                        let mut engine = stt_preload.lock().unwrap();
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

        let state_clone = self.state.clone();
        let app_clone = app.clone();
        let post_processor_clone = self.post_processor.clone();
        let stt_clone = self.stt_engine.clone();

        std::thread::Builder::new()
            .name("yap-dictation-coordinator".into())
            .spawn(move || {
                let hook_mode = HotkeyMode::PushToTalk {
                    vk_code: 0x14, // VK_CAPITAL (Caps Lock)
                    suppress_key: true,
                };

                let hook_manager = match GlobalHookManager::start(hook_mode) {
                    Ok(hm) => hm,
                    Err(e) => {
                        eprintln!("[Coordinator] Failed to install low-level keyboard hook: {e}");
                        return;
                    }
                };

                let mut sm = HotkeyStateMachine::new(hook_mode);
                let rx = hook_manager.receiver().clone();

                loop {
                    // Poll receiver with a 25ms timeout to evaluate hold duration >= 250ms
                    match rx.recv_timeout(Duration::from_millis(25)) {
                        Ok(event) => {
                            if let Some(action) = sm.evaluate(&event) {
                                Self::handle_action(
                                    &state_clone,
                                    &post_processor_clone,
                                    &stt_clone,
                                    &app_clone,
                                    action,
                                );
                            }
                        }
                        Err(crossbeam::channel::RecvTimeoutError::Timeout) => {
                            // Use monotonic Instant to prevent 49.7-day clock rollover
                            if let Some(action) = sm.check_hold_instant(Instant::now(), 0) {
                                Self::handle_action(
                                    &state_clone,
                                    &post_processor_clone,
                                    &stt_clone,
                                    &app_clone,
                                    action,
                                );
                            }
                        }
                        Err(crossbeam::channel::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
            .expect("failed to spawn coordinator thread");
    }

    /// Transitions coordinator state to processing during Phase 1 KeyUp.
    ///
    /// Preserves `target_context` and computes `session_duration` while setting
    /// `is_recording = false` and `is_processing = true`.
    /// Returns `true` if transition was valid, or `false` if not recording.
    pub fn transition_to_processing(state: &Arc<Mutex<CoordinatorState>>) -> bool {
        let mut s = state.lock().unwrap();
        if !s.is_recording {
            false
        } else {
            s.is_recording = false;
            s.is_processing = true;
            if let Some(start) = s.session_start {
                s.session_duration = Some(start.elapsed().as_secs_f64());
            }
            // CRITICAL: target_context is explicitly preserved here!
            true
        }
    }

    /// Extracts preserved context and metadata for completion during Phase 2.
    ///
    /// Resets `is_processing` and `is_recording` to false, taking `target_context`
    /// and `session_duration`.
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
        s.is_processing = false;
        Some((ctx, dur, mode))
    }

    /// Spawns the real-time WASAPI microphone capture and 8-band spectral metering thread.
    fn spawn_audio_capture(app: AppHandle) -> AudioSessionHandle {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_flag_worker = stop_flag.clone();

        let join_handle = std::thread::Builder::new()
            .name("yap-audio-capture".into())
            .spawn(move || -> Vec<f32> {
                let mut capture = match AudioCaptureEngine::new(false) {
                    Ok(engine) => engine,
                    Err(e) => {
                        eprintln!("[Audio] Failed to initialize microphone capture: {e}");
                        let _ = app.emit(
                            "yap://pipeline-state",
                            serde_json::json!({
                                "state": "error",
                                "error": format!("Microphone unavailable: {e}")
                            }),
                        );
                        return Vec::new();
                    }
                };

                let (hw_rate, hw_channels) = capture.hardware_config();
                let mut consumer = match capture.start_stream(4.0) {
                    Ok(c) => c,
                    Err(e) => {
                        eprintln!("[Audio] Failed to start WASAPI audio stream: {e}");
                        let _ = app.emit(
                            "yap://pipeline-state",
                            serde_json::json!({
                                "state": "error",
                                "error": format!("Failed to start audio stream: {e}")
                            }),
                        );
                        return Vec::new();
                    }
                };

                let needs_resample = hw_rate != DEFAULT_SAMPLE_RATE || hw_channels != 1;
                let mut resampler = if needs_resample {
                    match AudioResampler::new(hw_rate, hw_channels as usize, 1024) {
                        Ok(r) => Some(r),
                        Err(e) => {
                            eprintln!("[Audio] Failed to create resampler: {e}");
                            None
                        }
                    }
                } else {
                    None
                };

                // Pre-allocate for up to ~30 seconds of 16 kHz mono speech
                let mut captured_16k = Vec::with_capacity(DEFAULT_SAMPLE_RATE as usize * 30);
                let mut scratch_raw = Vec::with_capacity(4096);
                let mut metering_buf = Vec::with_capacity(2048);
                let mut last_meter_emit = Instant::now();
                let meter_interval = Duration::from_millis(25); // ~40 Hz HUD updates

                while !stop_flag_worker.load(Ordering::Relaxed) {
                    let available = consumer.slots();
                    if available > 0 {
                        if let Ok(chunk) = consumer.read_chunk(available) {
                            let (first, second) = chunk.as_slices();
                            scratch_raw.clear();
                            scratch_raw.extend_from_slice(first);
                            scratch_raw.extend_from_slice(second);
                            chunk.commit_all();

                            let prev_len = captured_16k.len();
                            if let Some(ref mut rs) = resampler {
                                if let Err(e) = rs.process_to_16k_mono(&scratch_raw, &mut captured_16k) {
                                    eprintln!("[Audio] Resample error: {e}");
                                }
                            } else {
                                captured_16k.extend_from_slice(&scratch_raw);
                            }

                            if captured_16k.len() > prev_len {
                                metering_buf.extend_from_slice(&captured_16k[prev_len..]);
                            }
                        }
                    }

                    if last_meter_emit.elapsed() >= meter_interval && metering_buf.len() >= 256 {
                        let window_start = metering_buf.len().saturating_sub(400);
                        let level = calculate_audio_level(&metering_buf[window_start..]);
                        let payload = serde_json::json!({
                            "rms": level.rms,
                            "peak": level.peak,
                            "level": level.rms,
                            "frequencyBands": level.frequency_bands,
                            "frequency_bands": level.frequency_bands,
                        });
                        let _ = app.emit("yap://audio-frame", &payload);
                        let _ = app.emit("yap://audio-level", &payload);
                        metering_buf.clear();
                        last_meter_emit = Instant::now();
                    }

                    std::thread::sleep(Duration::from_millis(10));
                }

                // Drain any remaining buffered samples on stop
                let remaining = consumer.slots();
                if remaining > 0 {
                    if let Ok(chunk) = consumer.read_chunk(remaining) {
                        let (first, second) = chunk.as_slices();
                        scratch_raw.clear();
                        scratch_raw.extend_from_slice(first);
                        scratch_raw.extend_from_slice(second);
                        chunk.commit_all();

                        if let Some(ref mut rs) = resampler {
                            let _ = rs.process_to_16k_mono(&scratch_raw, &mut captured_16k);
                        } else {
                            captured_16k.extend_from_slice(&scratch_raw);
                        }
                    }
                }

                capture.stop_stream();
                captured_16k
            })
            .expect("failed to spawn audio capture thread");

        AudioSessionHandle {
            stop_flag,
            join_handle,
        }
    }

    /// Handles discrete session actions triggered by the hotkey state machine.
    fn handle_action(
        state: &Arc<Mutex<CoordinatorState>>,
        post_processor: &Arc<YapPostProcessor>,
        stt_engine: &Arc<Mutex<SpeechToTextEngine>>,
        app: &AppHandle,
        action: SessionAction,
    ) {
        match action {
            SessionAction::StartRecording => {
                let is_paused = {
                    let s = state.lock().unwrap();
                    s.is_paused
                };
                if is_paused {
                    return;
                }

                // Stop any dangling previous audio session before starting a new one
                let old_session = {
                    let mut s = state.lock().unwrap();
                    s.audio_session.take()
                };
                if let Some(old) = old_session {
                    old.stop_flag.store(true, Ordering::SeqCst);
                    let _ = old.join_handle.join();
                }

                let ctx = ActiveWindowDetector::capture_current().ok();
                let app_name = ctx
                    .as_ref()
                    .map(|c| c.executable_name.clone())
                    .unwrap_or_else(|| "Active Window".to_string());

                let audio_session = Self::spawn_audio_capture(app.clone());

                let mode = {
                    let mut s = state.lock().unwrap();
                    s.is_recording = true;
                    s.is_processing = false;
                    s.session_start = Some(Instant::now());
                    s.session_duration = None;
                    s.target_context = ctx;
                    s.audio_session = Some(audio_session);
                    s.active_mode
                };

                // Show widget overlay without stealing focus or resetting user-dragged position
                if let Some(widget) = app.get_webview_window("widget") {
                    if !widget.is_visible().unwrap_or(false) {
                        let _ = crate::commands::window::show_hud_in_place(widget);
                    }
                }

                let mode_str = match mode {
                    DictationMode::AutoPolish => "AUTO_POLISH",
                    DictationMode::Raw => "RAW",
                    DictationMode::Code => "CODE",
                    DictationMode::Formal => "FORMAL",
                };

                let _ = app.emit(
                    "yap://pipeline-state",
                    serde_json::json!({
                        "state": "listening",
                        "mode": mode_str,
                        "target_app": app_name,
                        "targetApp": app_name,
                    }),
                );
            }
            SessionAction::StopRecordingAndTranscribe => {
                // Phase 1: KeyUp transitions state to `processing` and preserves `target_context`
                if !Self::transition_to_processing(state) {
                    return;
                }

                // 1. Emit processing state across UI windows
                let _ = app.emit(
                    "yap://pipeline-state",
                    serde_json::json!({
                        "state": "processing"
                    }),
                );

                // Extract pending_text override or live audio session handle
                let (pending, audio_session, active_mode) = {
                    let mut s = state.lock().unwrap();
                    (
                        s.pending_text.take(),
                        s.audio_session.take(),
                        s.active_mode,
                    )
                };

                if let Some(raw) = pending {
                    if let Some(session) = audio_session {
                        session.stop_flag.store(true, Ordering::SeqCst);
                        let _ = session.join_handle.join();
                    }
                    Self::complete_transcription_inner(state, post_processor, app, raw, 0.0);
                    return;
                }

                // Stop audio capture & run Whisper STT inference on background worker thread
                let state_handle = state.clone();
                let post_proc = post_processor.clone();
                let stt_handle = stt_engine.clone();
                let app_handle = app.clone();

                std::thread::Builder::new()
                    .name("yap-stt-worker".into())
                    .spawn(move || {
                        let samples_16k = if let Some(session) = audio_session {
                            session.stop_flag.store(true, Ordering::SeqCst);
                            session.join_handle.join().unwrap_or_default()
                        } else {
                            Vec::new()
                        };

                        if samples_16k.is_empty() {
                            Self::complete_transcription_inner(
                                &state_handle,
                                &post_proc,
                                &app_handle,
                                String::new(),
                                0.0,
                            );
                            return;
                        }

                        // Resolve active Whisper GGML model path
                        let resolved_model = resolve_active_model_path(&app_handle);

                        // Build optional initial_prompt from user's custom dictionary
                        let context_prompt = app_handle
                            .try_state::<crate::storage_manager::StorageManager>()
                            .map(|storage| {
                                let words: Vec<String> = storage
                                    .get_dictionary()
                                    .into_iter()
                                    .filter(|d| !d.is_snippet)
                                    .map(|d| d.replacement)
                                    .collect();
                                words.join(", ")
                            })
                            .filter(|s| !s.is_empty());

                        let transcribe_result = {
                            let mut engine = stt_handle.lock().unwrap();
                            engine.set_mode(active_mode);

                            if let Some((_, ref model_path)) = resolved_model {
                                let needs_load = engine.model_path() != Some(model_path.as_path());
                                if needs_load {
                                    if let Err(e) = engine.load_model(model_path) {
                                        eprintln!("[STT] Failed to load model '{}': {e}", model_path.display());
                                    }
                                }
                            }

                            engine.transcribe(
                                &samples_16k,
                                DEFAULT_SAMPLE_RATE,
                                context_prompt.as_deref(),
                            )
                        };

                        match transcribe_result {
                            Ok(res) => {
                                Self::complete_transcription_inner(
                                    &state_handle,
                                    &post_proc,
                                    &app_handle,
                                    res.text,
                                    res.latency_ms,
                                );
                            }
                            Err(e) => {
                                eprintln!("[STT] Transcription error: {e}");
                                // Reset state and notify UI of error
                                let _ = Self::extract_for_completion(&state_handle);
                                let _ = app_handle.emit(
                                    "yap://pipeline-state",
                                    serde_json::json!({
                                        "state": "error",
                                        "error": e.to_string(),
                                    }),
                                );
                                std::thread::sleep(Duration::from_millis(2000));
                                let s = state_handle.lock().unwrap();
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
                let audio_session = {
                    let mut s = state.lock().unwrap();
                    s.is_recording = false;
                    s.is_processing = false;
                    s.session_start = None;
                    s.session_duration = None;
                    s.target_context = None;
                    s.pending_text = None;
                    s.audio_session.take()
                };

                if let Some(session) = audio_session {
                    session.stop_flag.store(true, Ordering::SeqCst);
                    let _ = session.join_handle.join();
                }

                let _ = app.emit(
                    "yap://pipeline-state",
                    serde_json::json!({
                        "state": "idle"
                    }),
                );
            }
        }
    }

    /// Phase 2 Completion Handler: Called when STT engine speech inference finishes.
    ///
    /// Passes raw transcription to the post-processor, injects into the preserved
    /// `target_context` on a background threadpool, emits `success`, and resets to idle.
    pub fn complete_transcription(&self, app: &AppHandle, raw_text: String) {
        Self::complete_transcription_inner(&self.state, &self.post_processor, app, raw_text, 0.0);
    }

    /// Internal helper executing transcription completion on a background threadpool.
    fn complete_transcription_inner(
        state: &Arc<Mutex<CoordinatorState>>,
        post_processor: &Arc<YapPostProcessor>,
        app: &AppHandle,
        raw_text: String,
        stt_ms: f64,
    ) {
        let (target_ctx, duration, mode) = match Self::extract_for_completion(state) {
            Some(data) => data,
            None => {
                eprintln!("[Coordinator] complete_transcription called when neither recording nor processing");
                return;
            }
        };

        let app_handle = app.clone();
        let post_proc = post_processor.clone();
        let state_handle = state.clone();

        // Perform postprocessing, key injection, and history saving on background threadpool
        std::thread::Builder::new()
            .name("yap-complete-transcription".into())
            .spawn(move || {
                let app_name = target_ctx
                    .as_ref()
                    .map(|c| c.executable_name.clone())
                    .unwrap_or_else(|| "Active Window".to_string());

                // 1. Tier 1 postprocessing via yap_postprocess::YapPostProcessor + user dictionary
                let profile = match target_ctx.as_ref().map(|c| c.category) {
                    Some(yap_context::AppCategory::CodeEditor)
                    | Some(yap_context::AppCategory::Terminal) => ContextProfile::IdeCode,
                    Some(yap_context::AppCategory::ChatCollaboration) => ContextProfile::TeamChat,
                    Some(yap_context::AppCategory::DocumentEmail) => ContextProfile::DocumentsEmail,
                    _ => ContextProfile::General,
                };

                let norm_start = Instant::now();
                let processed_text = if raw_text.is_empty() {
                    String::new()
                } else if mode == DictationMode::Raw {
                    raw_text.clone()
                } else {
                    let mut local_proc = (*post_proc).clone();
                    if let Some(storage) =
                        app_handle.try_state::<crate::storage_manager::StorageManager>()
                    {
                        let dict = local_proc.tier1_mut().dictionary_mut();
                        for entry in storage.get_dictionary() {
                            if entry.is_snippet {
                                dict.add_snippet(&entry.word, &entry.replacement);
                            } else {
                                dict.add_dictionary_entry(&entry.word, &entry.replacement);
                            }
                        }
                    }
                    let post_res = local_proc.process(&raw_text, profile, "");
                    post_res.text
                };
                let normalization_ms = norm_start.elapsed().as_secs_f64() * 1000.0;

                let settings = app_handle
                    .try_state::<crate::storage_manager::StorageManager>()
                    .map(|s| s.get_settings())
                    .unwrap_or_default();

                // 2. Inject text into foreground window via yap_injector::TextInjector if auto_paste is enabled
                let inject_start = Instant::now();
                if !processed_text.is_empty() && settings.auto_paste {
                    let inject_res = if let Some(ref ctx) = target_ctx {
                        yap_injector::TextInjector::inject(&processed_text, ctx)
                    } else {
                        yap_injector::TextInjector::inject_direct_unicode(&processed_text)
                    };
                    if let Err(e) = inject_res {
                        eprintln!("[Coordinator] Text injection failed: {e}");
                        let _ = app_handle.emit(
                            "yap://pipeline-state",
                            serde_json::json!({
                                "state": "error",
                                "error": format!("Text injection failed: {e}"),
                            }),
                        );
                        return;
                    }
                }
                let injection_ms = inject_start.elapsed().as_secs_f64() * 1000.0;

                let audio_ms = duration * 1000.0;
                let latency_breakdown = crate::storage_manager::LatencyBreakdown {
                    audio_ms,
                    stt_ms,
                    normalization_ms,
                    injection_ms,
                    total_ms: stt_ms + normalization_ms + injection_ms,
                };

                // 3. Save transcription to local storage
                let id = format!(
                    "hist-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis()
                );

                let mode_str = match mode {
                    DictationMode::AutoPolish => "AUTO_POLISH",
                    DictationMode::Raw => "RAW",
                    DictationMode::Code => "CODE",
                    DictationMode::Formal => "FORMAL",
                };

                if !processed_text.is_empty() && !settings.zero_retention {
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
                            duration_seconds: duration,
                            word_count: processed_text.split_whitespace().count(),
                            target_app: app_name.clone(),
                            mode: mode_str.to_string(),
                            is_starred: false,
                            latency: Some(latency_breakdown.clone()),
                        };
                        storage.save_history_item(item);
                    }
                }

                // 4. Emit yap://transcription-added
                let _ = app_handle.emit(
                    "yap://transcription-added",
                    serde_json::json!({
                        "id": id,
                        "text": processed_text,
                        "raw_text": raw_text,
                        "duration": duration,
                        "targetApp": app_name,
                        "target_app": app_name,
                        "mode": mode_str,
                        "latency": latency_breakdown,
                    }),
                );

                // 5. Emit yap://pipeline-state success
                let _ = app_handle.emit(
                    "yap://pipeline-state",
                    serde_json::json!({
                        "state": "success"
                    }),
                );

                // 6. After 1.2s timeout, reset to idle if not actively recording
                std::thread::sleep(Duration::from_millis(1200));
                {
                    let mut s = state_handle.lock().unwrap();
                    if !s.is_recording && !s.is_processing {
                        s.session_start = None;
                        s.session_duration = None;
                        s.target_context = None;
                        let _ = app_handle.emit(
                            "yap://pipeline-state",
                            serde_json::json!({
                                "state": "idle"
                            }),
                        );
                    }
                }
            })
            .expect("failed to spawn transcription injector thread");
    }

    /// Programmatically triggers recording start from UI interactions.
    pub fn trigger_start(&self, app: &AppHandle) {
        Self::handle_action(
            &self.state,
            &self.post_processor,
            &self.stt_engine,
            app,
            SessionAction::StartRecording,
        );
    }

    /// Programmatically triggers recording stop and transitions to processing from UI interactions.
    pub fn trigger_stop(&self, app: &AppHandle) {
        Self::handle_action(
            &self.state,
            &self.post_processor,
            &self.stt_engine,
            app,
            SessionAction::StopRecordingAndTranscribe,
        );
    }

    /// Programmatically cancels the active recording session.
    pub fn trigger_cancel(&self, app: &AppHandle) {
        Self::handle_action(
            &self.state,
            &self.post_processor,
            &self.stt_engine,
            app,
            SessionAction::CancelRecording,
        );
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
            let mut s = self.state.lock().unwrap();
            s.active_mode = mode;
        }
        self.stt_engine.lock().unwrap().set_mode(mode);
    }

    /// Returns whether the dictation coordinator is currently paused.
    pub fn is_paused(&self) -> bool {
        self.state.lock().unwrap().is_paused
    }

    /// Sets whether the dictation coordinator is paused.
    pub fn set_paused(&self, paused: bool) {
        let audio_session = {
            let mut s = self.state.lock().unwrap();
            s.is_paused = paused;
            if paused && s.is_recording {
                s.is_recording = false;
                s.session_start = None;
                s.session_duration = None;
                s.target_context = None;
                s.audio_session.take()
            } else {
                None
            }
        };
        if let Some(session) = audio_session {
            session.stop_flag.store(true, Ordering::SeqCst);
            let _ = session.join_handle.join();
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

/// Resolves the active Whisper GGML model path on disk.
///
/// Checks `%LOCALAPPDATA%\Yap\models` first, then falls back to
/// `ModelManager::get_active_model_path`.
fn resolve_active_model_path(app: &AppHandle) -> Option<(String, PathBuf)> {
    let active_id = app
        .try_state::<crate::model_manager::ModelManager>()
        .map(|mm| mm.active_model_id())
        .unwrap_or_else(|| "base.en".to_string());

    let local_app_data = std::env::var("LOCALAPPDATA").ok().map(PathBuf::from);

    // Build candidate list: active model first, then any known model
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

    // 1. Check %LOCALAPPDATA%\Yap\models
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

    // 2. Fallback to ModelManager::get_active_model_path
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

        // 1. Simulate active recording with target context set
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
                preceding_text: None,
                selected_text: None,
                has_selection: false,
                is_elevated: false,
            });
        }
        assert!(coordinator.is_recording());
        assert!(!coordinator.is_processing());

        // 2. Phase 1 KeyUp transition: transition_to_processing
        let transitioned = DictationCoordinator::transition_to_processing(&state);
        assert!(transitioned);

        // State MUST be processing, NOT recording, and target_context MUST be preserved!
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

        // 3. Phase 2 Completion: extract_for_completion
        let extracted = DictationCoordinator::extract_for_completion(&state);
        assert!(extracted.is_some());
        let (ctx, dur, mode) = extracted.unwrap();
        assert!(ctx.is_some());
        assert_eq!(ctx.unwrap().executable_name, "Code.exe");
        assert!(dur >= 0.0);
        assert_eq!(mode, DictationMode::AutoPolish);

        // State is now fully extracted
        assert!(!coordinator.is_recording());
        assert!(!coordinator.is_processing());
        {
            let s = state.lock().unwrap();
            assert!(s.target_context.is_none());
            assert!(s.session_duration.is_none());
        }
    }
}
