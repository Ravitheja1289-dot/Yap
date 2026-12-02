# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- **Windows App Registration, Single-Instance & Auto-Updater**:
  - Added `tauri-plugin-single-instance` in `src-tauri/src/lib.rs` so launching a second instance focuses the existing Studio window instead of spawning duplicate processes.
  - Added `tauri-plugin-autostart` in `src-tauri/src/lib.rs` and `src-tauri/src/commands/storage.rs` to sync the `launch_on_startup` setting with Windows Startup registration.
  - Added first-run detection in `src-tauri/src/lib.rs` to open Yap Studio automatically on initial launch.
  - Added `tauri-plugin-updater` (`src-tauri/src/commands/updater.rs`) configured against GitHub Releases (`latest.json`), emitting `yap://update_available` to display an interactive **"Install & Restart"** banner in `YapStudio.tsx`.
- **Automated GitHub Releases CI & Bootstrapper Improvements**:
  - Added `.github/workflows/release.yml` using `tauri-apps/tauri-action@v0` to build, sign, and publish Windows NSIS/MSI installers and `latest.json` on `v*` tags.
  - Enhanced `run.ps1` and `run.bat` with pre-flight checks for `%USERPROFILE%\.cargo\bin`, Node.js, Rust/Cargo, and Visual Studio C++ Build Tools (`vswhere.exe` / `link.exe`), with optional `winget` installation prompts, full installer bundling in build mode, and automatic Windows `LIBCLANG_PATH` / 8.3 MSVC & SDK include discovery.
- **Repository-Wide Performance Optimization & Unified `/frontend-design` UI Overhaul**:
  - **Backend Inference, Audio, Post-Processing & Storage Speedups**:
    - Cached reusable `WhisperState` across utterances (`crates/yap-core/src/stt.rs`) and tuned `FullParams` (`temperature_inc(0.0)`, blank suppression, 2–8 thread auto-scaling).
    - Precomputed `LazyLock` Goertzel filterbank coefficients and single-pass Hann window stack buffers (`crates/yap-audio`), removing thousands of per-frame trig calls.
    - Added ASCII keyword fast paths in `crates/yap-postprocess` lowering Gold Benchmark latency to **0.251 ms avg / 0.657 ms P99** (`35/35` passing).
    - Streamlined `DictationCoordinator` (`src-tauri/src/dictation_coordinator.rs`) to emit a single typed `AudioFrameEvent<'a>` on `yap://audio-frame`, pre-allocate 15s PCM buffers, and warm up post-processor regexes asynchronously at startup.
    - Enforced startup `retention_days` pruning and unstarred cap preservation (`MAX_UNSTARRED_HISTORY_ITEMS = 2000`) in SQLite WAL persistence (`src-tauri/src/storage_manager.rs`).
  - **Frontend Cold-Start Splitting & Render Performance (`ui/`)**:
    - Removed render-blocking remote Google Fonts links and fixed the global `* !important` font override so monospace telemetry renders in crisp `Cascadia Code` / `JetBrains Mono` with `.tabular-nums`.
    - Split `YapStudio`, `YapHubWindow`, and `OnboardingWizard` into `React.lazy()` chunks plus separated `vendor-react`, `vendor-icons`, and `vendor-tauri` bundles (`vite.config.ts`).
    - Upgraded `DotMatrixWaveform.tsx` with precomputed `Float32Array` lookup tables and `document.hidden` animation pausing; memoized feed rows and metrics with `React.memo` and `useMemo`.
  - **Unified Yap Hardware Aesthetic (`/frontend-design`)**:
    - Unified all screens under **Obsidian Ink / Studio Graphite / Paper Mist** tokens with **Signal Mint (`#2DD4BF` / `#0D9488`)** voice accent, removing all legacy `wf-*`, `slate-*`, cartoon placeholders, and template copy while preserving the Wispr-style hover-reveal floating HUD pill.
- **Local-First Wispr-Flow Parity & Optimization Upgrade**:
  - **SQLite WAL Persistence (`src-tauri/src/storage_manager.rs`)**: Added `rusqlite` (`bundled`) storage in `%LOCALAPPDATA%\Yap\yap.sqlite` (`journal_mode=WAL`, `auto_vacuum=INCREMENTAL`) with `history`, `dictionary`, `settings`, `notes`, and `metadata` tables, automatic one-time `.json` -> `.json.migrated` import, `has_reverted_ai` raw/polished toggle, dictionary `source`/`frequency_used`/`last_used` tracking, and `NoteItem` CRUD commands (`get_notes`, `save_note`, `delete_note`).
  - **Always-Warm MMCSS Audio Pre-Roll & Dual-Feature VAD (`crates/yap-audio`, `src-tauri/src/dictation_coordinator.rs`)**: Added `ProAudioThreadGuard::enable()`, `enumerate_input_devices()`, `AudioCaptureEngine::new_with_device`, `VoiceActivityDetector` (`vad.rs`: adaptive RMS + Goertzel vocal-formant ratio + ZCR + `trim_silence`), continuous 350 ms `ZeroAllocPreRollBuffer` pre-roll service, live sliding-window Whisper partial emissions (`yap://transcription_stream`), real token-probability confidence & language detection in `crates/yap-core/src/stt.rs`, and live `ChimePlayer` sound-effect playback.
  - **Hands-Free, Command Mode & Chord Hotkeys (`crates/yap-hotkey`)**: Added `HotkeyMode::HybridHoldOrDoubleTap` (Hold PTT, Double-tap Hands-Free lock `SessionAction::LockHandsFree`, Triple-tap cancel), `HotkeyMode::ChordWithVariants` (`Ctrl + Win` with Start Menu suppression), `SessionAction::StartCommandMode` (`Ctrl + Shift + Space`), stale-key sweep (`sweep_stale_keys`), `EventQueue::dropped_events_count()`, and live hook reconfiguration via `GlobalHookManager::update_mode()`.
  - **UIA Caret Context, Verified Injection & Auto-Learning (`crates/yap-context`, `crates/yap-injector`, `crates/yap-postprocess`)**: Extended `WindowContext`/`CaretContext` with `after_text`, `is_editable`, `focused_element_hash`, `read_focused_text_snapshot()`, and an expanded `SENSITIVE_PROCESS_DENYLIST`; added boundary-aware `match_casing_and_spacing()`, chunked terminal pasting (`split_terminal_chunks()`), `TextInjector::inject_with_report()`, `verify_insertion_via_uia()`, `send_enter_key()`, longest-first Unicode `RegexSet` dictionary + punctuation-stripped snippet fast paths, generalized list/email formatting, 100% local `LocalCommandEngine` (loopback-validated optional SLM + offline transforms), and post-paste `"USER_EDITS"` dictionary auto-learning (`edit_learner.rs`).
  - **UI & Workspace Consolidation (`ui/`, `Cargo.toml`, `crates/yap-core`, `crates/yap-vertical-slice`)**: Surfaced live WASAPI microphone enumeration (`get_audio_devices`), `Ctrl + Win` trigger option, `HF`/`Cmd` capsule pills in `FloatingHudPill.tsx`, real latency breakdown + UIA verification badge + raw/polished `hasRevertedAi` toggle in `HistoryFeed.tsx`, `"Auto-learned"` badge in `StudioSubViews.tsx`, `jiti` test execution (`npm --prefix ui test`), workspace consolidation for `crates/yap-core`, and `trigger.rs` updates for `LockHandsFree`/`StartCommandMode`.
- **100% Local Storage & Persistence Layer (`%LOCALAPPDATA%\Yap`)**:
  - Implemented `StorageManager` (`src-tauri/src/storage_manager.rs`) providing thread-safe, lock-free concurrent reads and atomic file writes for all application state:
    - `history.json`: Complete transcription history with raw transcripts, polished text, timestamps, word count, duration, target app, and star/favorite flags.
    - `dictionary.json`: Custom vocabulary words and snippet macro expansion dictionary, pre-seeded with default technical vocabulary.
    - `settings.json`: User configuration settings including active mode, hotkey config, silence threshold, launch on startup, and widget topmost state.
  - Added 10 new Tauri command handlers in `src-tauri/src/commands/storage.rs` registered in Tauri runtime.
  - Hydrated frontend state on startup in `hudStateMachine.initTauriIpc()` and bound immediate disk persistence to state transitions.
- **Native Dictation Coordinator & Low-Level Windows OS Integration**:
  - Implemented `DictationCoordinator` (`src-tauri/src/dictation_coordinator.rs`) bridging low-level keyboard hooks, window context detection, text postprocessing, and text injection:
    - Hosts low-level Windows keyboard hook (`WH_KEYBOARD_LL`) on a dedicated thread via `yap_hotkey::GlobalHookManager`.
    - Detects system-wide Push-to-Talk CapsLock holds (>250ms) without focus stealing (`commands::window::show_hud_noactivate`).
    - Detects active foreground window metadata via `yap_context::ActiveWindowDetector`.
    - Executes Tier 1 postprocessing via `yap_postprocess::YapPostProcessor`.
    - Directly injects text at the active caret position via `yap_injector::TextInjector::inject`.
- **Yap Pixel-Perfect HUD Widget Alignment**:
  - Refined `FloatingHudPill.tsx` and `DotMatrixWaveform.tsx` to precisely match Yap's 3 visual states:
    - **Idle State**: `[⋮⋮] (🎙) Press & Hold CapsLock ⚙ ⤡` featuring 6-dot drag handle, circular mic button, clean prompt typography, settings gear icon, and minimize toggle.
    - **Active Recording State**: `[⋮⋮] (🔴 glowing red dot) •••••••••••••••••••••••• 0:00 [✨ Auto Polish]` featuring crisp white outer pill border, pulsing red recording dot with radial glow, 60 FPS Canvas dot-matrix audio visualizer, digital timer, and Auto Polish capsule button.
    - **Compact Capsule Dock Mode**: `[ 🎙 ] (◎ 🟢) [ ✻ ]` featuring oblong mic capsule, circular status target ring with mint-green badge dot, and vibrant royal blue mode/action button.

### Changed
- **Frontend Clean Architecture & Ports/Adapters Layering (React / TypeScript)**:
  - Decoupled `ui/src/` according to Clean Architecture / Hexagonal principles:
    - `ui/src/core/entities/`: Defined domain entities for dictation states (`dictation.ts`), model systems (`models.ts`), and transcript history (`transcription.ts`).
    - `ui/src/core/ports/`: Established framework-agnostic interfaces for audio capture (`IAudioEngine`), live speech recognition and VAD (`ISpeechRecognizer`), and desktop IPC operations (`ITauriIpc`).
    - `ui/src/infrastructure/`: Created concrete adapters encapsulating platform implementations:
      - `audio/WebAudioEngine.ts`: Manages `AudioContext`, `AnalyserNode` FFT energy extraction, and frequency binning.
      - `speech/WebSpeechRecognitionAdapter.ts`: Manages browser `webkitSpeechRecognition`, real-time interim token streaming, and 1.4s silence VAD trigger.
      - `tauri/TauriIpcClient.ts`: Encapsulates Tauri v2 `@tauri-apps/api` calls with fallback mock drivers for browser environments.
    - `ui/src/state/hudStateMachine.ts`: Refactored to support dependency injection of audio, speech, and IPC adapters while retaining 100% backward compatibility for existing components.
    - Added comprehensive integration test suite `ui/src/state/test_clean_architecture.ts`.
- **Backend Architecture Decoupling (Rust / Tauri v2)**:
  - Refactored `src-tauri/src/lib.rs` from a monolithic file containing 17 inline command handlers into a Clean Architecture / Hexagonal Ports & Adapters structure:
    - `src-tauri/src/commands/mod.rs`: Module registry and re-exports for domain-specific adapters.
    - `src-tauri/src/commands/window.rs`: Encapsulated Win32 non-activating window styles (`apply_noactivate_styles` with `WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW`), non-activating HUD display (`SW_SHOWNA`), hide HUD (`SW_HIDE`), minimize, maximize, fullscreen toggle, window close, and floating HUD widget visibility toggling (`toggle_widget`).
    - `src-tauri/src/commands/model.rs`: Speech model lifecycle adapters including `get_model_status`, `start_model_download`, `cancel_model_download`, and `delete_model`.
    - `src-tauri/src/commands/dictation.rs`: Low-latency dictation lifecycle triggers (`start_dictation`, `stop_dictation`, `toggle_dictation`), `get_engine_status`, and direct Win32 Unicode `inject_text` handlers with unit tests.
    - `src-tauri/src/lib.rs`: Streamlined into a minimal composition root establishing state management, setup lifecycle hooks, and clean invocation dispatch via `tauri::generate_handler!`.

### Fixed
- **Transcription Activity Dropdown Menu Clipping**:
  - Replaced `overflow-hidden` on the transcript card with `relative` and explicit corner radius styling so context menus are never truncated by the card border.
  - Added smart vertical positioning: when an item is the last row or near the bottom, the dropdown opens upward (`bottom-full mb-1.5`) rather than downward.
  - Elevated active row `z-index` to `z-30` and menu to `z-50 shadow-2xl` to prevent z-fighting with adjacent list items.
  - Added document outside-click listener to cleanly dismiss the menu when clicking anywhere else.
  - Restored full visibility of the "Delete" action button and added a subtle horizontal divider.

### Added
- **Yap Style Minimalist Line Widget & Spring Hover Expansion**:
  - Transformed `FloatingHudPill.tsx` into a sleek horizontal line sliver (`130px` × `8px`, `rounded-full`) in idle state with `yap-sliver-panel` glassmorphism, soft white ambient glow, and border highlight.
  - Added fluid spring physics expansion (`transition: all 0.25s cubic-bezier(0.16, 1, 0.3, 1)`) on hover revealing **exactly two options**:
    - **Option 1 (Dictate)**: Circular mic trigger with subtle pulse and hover glow; clicking starts/stops voice dictation.
    - **Option 2 (Mode / Hub)**: Sparkles icon for Auto-Polish ✨; left-clicking opens the Hub / Studio and right-clicking cycles dictation modes (`AUTO_POLISH` -> `CODE` -> `FORMAL` -> `RAW`).
  - Implemented automatic morphing into the full active recording HUD (`330px` × `40px`) during speech (`LISTENING`):
    - Pulsing red recording dot with glow shadow.
    - Real-time `DynamicWaveformCanvas` rendering active frequency bands from real microphone input at 60/120 FPS.
    - Monospace audio duration timer (`0:01`, `0:02`...).
    - Live streaming transcript chip (`LIVE: <spoken words>`) rendered below the pill.
  - Added smooth post-injection auto-collapse: transitions from `PROCESSING` -> `PASTING` -> `SUCCESS` ("Inserted cleanly"), and after ~1.2s automatically snaps back into the sleek horizontal line sliver.
  - Maintained full draggable movement via native Tauri v2 window drag (`data-tauri-drag-region`) and standalone browser preview mouse drag, with drag protection (`data-no-drag="true"`, `WebkitAppRegion: 'no-drag'`) on interactive controls.
- **Local Speech Model Auto-Connection & Zero-Delay Voice Recognition**:
  - Implemented startup auto-initialization (`auto_initialize`) in `ModelManager`:
    - Automatically checks `%LOCALAPPDATA%\Yap\models` and `./models` for existing Whisper GGML binaries.
    - If present, immediately binds the model and emits `stt_ready: true, model_connected: true`.
    - If no model is installed, immediately engages the zero-delay acoustic VAD STT fallback in `yap-core` while initiating background streaming download of `tiny.en` (75 MB) with throttled 15 Hz telemetry and atomic `.part` -> `.bin` verification.
  - Connected live voice recognition pipeline: WebAudio FFT microphone capture, vocal onset detection, interim streaming preview, 1.4s silence VAD auto-stop, and Win32 Unicode `inject_text` to foreground applications.
- **Interactive Standalone Launcher (`run.bat` & `test.bat`)**:
  - Created production-ready `run.bat` with 6 interactive options:
    1. Launch Standalone Desktop App (checks for `Yap.exe` or launches Tauri host).
    2. Launch Live Dev Mode (Vite hot-reloading + Tauri desktop shell).
    3. Launch Web Preview (browser Vite preview).
    4. Build Standalone Release Executable (`tauri build --no-bundle`).
    5. Run Workspace Test Suite (`cargo test --workspace` + UI build + Voice Pipeline integration test).
    6. Exit.
  - Synchronized across `Yap`.
- **Automated Streaming Speech Model Downloader & Manager (`src-tauri/src/model_manager.rs`)**:
  - Implemented decoupled background model download worker threads with chunk-by-chunk streaming over HTTPS into `.part` temporary files.
  - Added atomic rename upon download completion and buffer sync to prevent partial corruption.
  - Throttled progress telemetry events (`model://download-progress`) to ~15 Hz (66ms interval) transmitting `downloaded_bytes`, `total_bytes`, `percent`, and instantaneous transfer speed in `speed_mbps`.
  - Added cancellation handling with `cancel_model_download` and `Arc<AtomicBool>` token, terminating active streams and removing partial files.
  - Added model deletion (`delete_model`) and status inspection (`get_model_status`) supporting Whisper `tiny.en` (75 MB), `base.en` (148 MB), and `small.en` (488 MB) from Hugging Face repositories.
  - Implemented automatic `%LOCALAPPDATA%\Yap\models` directory resolution with cross-platform fallbacks and recursive directory creation.
- **Draggable & Movable Floating HUD Widget**:

  - Implemented frameless native desktop window movement via `getCurrentWindow().startDragging()` from `@tauri-apps/api/window` and `data-tauri-drag-region`.
  - Added standalone browser preview drag fallback with hardware-accelerated `translate3d(x, y, 0)` and double-click re-centering.
  - Added visual grip handle (`GripVertical`) with `cursor-grab active:cursor-grabbing` states.
  - Isolated all interactive buttons (mic, mode switch, settings, minimize/close) with `WebkitAppRegion: 'no-drag'` and event propagation guards.
- **Automatic Full-Screen Desktop & Web Mode**:
  - Configured native window host (`tauri.conf.json`) with `"fullscreen": true` on the primary window to automatically open in full screen mode upon application launch.
  - Initialized `main_win.set_fullscreen(true)` in the Tauri native builder setup alongside the non-activating floating HUD overlay.
  - Implemented the `toggle_fullscreen` Tauri IPC command to allow seamless toggling between full-screen and windowed states.
  - Added global `F11` keyboard shortcut listener across both desktop (Tauri) and web environments to toggle full screen mode instantly.
  - Enhanced window top bar with a dedicated Full Screen toggle button (`Maximize2`) and tooltips.
- **Favicon & Desktop Icon Suite**:
  - Replaced temporary placeholder assets with the multi-resolution authentic icon suite in `src-tauri/icons/`:
    - `icon.ico` (multi-resolution 256x256, 128x128, 64x64, 48x48, 32x32, 16x16 embedded ICO).
    - `32x32.png`, `128x128.png`, `128x128@2x.png` (256x256), and `icon.png`.
  - Configured Vite web UI public distribution in `ui/public/`:
    - Linked `/favicon.ico`, `/favicon.png` (32x32), and `/icon-128.png` in [ui/index.html](file:///c:/Ravitheja%20Reddy/Github%20Projects%20Collab/Projects/Yap%20Flow%20Clone/ui/index.html).
    - Verified static asset bundling in `ui/dist/` with 0 build warnings.
- **`crates/yap-postprocess`**: Brand new production-grade, high-performance Rust crate implementing the complete two-tier post-processing pipeline:
  - **Tier 1 Deterministic Engine**: Pre-compiled regex automata and token-masking pipeline executing in <0.5ms ($P50 = 0.246\text{ms}, P99 = 0.452\text{ms}$).
    - Spoken punctuation translation with contextual period-guard words (`grace period`, `trial period`, `period of time`).
    - Spelled-out numerical, temporal, currency, and percentage formatting (dates, `$20`, `$0.50`, `€500`, `$10,000,000`, `5%`, `0.5%`, `4:30 PM`, `10:00`, `+1 800-555-0199`).
    - Disfluency filtering (`um`, `uh`, `ah`, `erm`, `hmm`, `like, uh`) and stutter repetition suppression (`the the` $\to$ `the`) with number word preservation.
    - Custom developer vocabulary substitutions (`kubectl`, `PostgreSQL`, `Next.js`, `TypeScript`) and voice macro snippet expansions.
    - Punctuation spacing, American typographical quotation formatting (`."`), and sentence / pronoun capitalization.
  - **Tier 2 Context & SLM Engine**:
    - Deterministic speech self-correction resolver (`actually`, `scratch that`, `cancel that`, `wait no`, `I mean`).
    - Token-ready few-shot prompt builder supporting Qwen ChatML (Qwen2.5-0.5B-Instruct), Llama 3 Header (Llama-3.2-1B-Instruct), and raw formats across application context profiles (`IDE_CODE`, `TEAM_CHAT`, `DOCUMENTS_EMAIL`, `GENERAL`).
  - **Benchmark Suite**: Ported all 35 test cases from `scratch/benchmark_dataset.json` with a 100% pass rate and sub-0.5ms execution.


### Consolidated & Grounded Documentation Suite
- **Consolidated into 4 Core Authoritative Documents**:
  - `docs/ARCHITECTURE.md`: High-level system topology, decoupled 6-thread concurrency architecture, Tauri v2 src-tauri layout, zero-allocation WASAPI audio capture, 250ms pre-roll cache, fixed 30s Whisper window reality (~350-450ms p50 latency), two-tier post-processing pipeline, floating glassmorphic HUD state machine, and IPC contracts.
  - `docs/HARDWARE_AND_BENCHMARKS.md`: Grounded benchmark profile measured on verified 12th Gen Intel Core i5-12450H (8 cores: 4P+4E, 12 threads), Intel UHD Graphics, 16GB RAM, Windows 11 Build 26300. Honest memory accounting (Private Working Set vs Private Working Set; ~38-46 MB unloaded idle vs ~225-435 MB model-loaded standby). Clarification of whisper.cpp hardware backends (Vulkan / CPU AVX2) and DirectML deprecation/maintenance reality. Objective framework evaluation explaining identical Win32 hook latency and Qt developer velocity trade-offs.
  - `docs/INJECTION_AND_OS_INTEGRATION.md`: Exhaustive per-application strategy matrix (Notepad, VS Code, Chrome, Slack, Word, Windows Terminal, RDP, UWP). Caps Lock 250ms single-threshold push-to-talk with event swallowing and synthetic re-toggle. Modifier release algorithm (`GetAsyncKeyState` verification before paste). Hybrid injection pipeline (`SendInput` Unicode for <200 chars, safe clipboard swap for >=200 chars). UIPI elevation boundaries and manifest configuration (`uiAccess=true`).
  - `docs/PRIVACY_AND_SECURITY.md`: Microsoft UI Automation `IsPassword` exclusion and adjacent text scrubbing. Hardcoded sensitive process denylist (1Password, Bitwarden, KeePass, banking portals). DPAPI encryption (`CryptProtectData`) for configs and credentials. Ephemeral volatile memory model and data retention TTL. AV/EDR false-positive mitigation and dual-track code signing plan (Azure Trusted Signing + local dev certs).
- **Clean-Room Standards**:
  - Established clean-room product identity as "yap" with independent schema definitions in `docs/schemas/`.
  - Safely archived and deleted 9 redundant, sprawling markdown documents.
  - Fixed mathematical and LaTeX formatting artifacts (e.g. `Q5_0` normalization).
