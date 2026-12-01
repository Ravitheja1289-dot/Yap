# Yap: Ambient Voice Dictation Engine for Windows

[![Build Status](https://img.shields.io/badge/build-passing-brightgreen.svg)]()
[![Rust Workspace](https://img.shields.io/badge/Rust-1.78%2B-orange.svg)]()
[![Tauri v2](https://img.shields.io/badge/Tauri-v2.0-blue.svg)]()
[![Frontend](https://img.shields.io/badge/React-18%20%7C%20TypeScript-61dafb.svg)]()
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0078d7.svg)]()
[![License](https://img.shields.io/badge/license-MIT-green.svg)]()

> **Yap** is a privacy-first, ultra-low-latency desktop voice dictation engine engineered for Windows. It provides ambient, distraction-free voice typing directly at your caret across every desktop application—without ever stealing window focus.

---

## Highlights

- **Sleek Floating Line Widget**: In idle mode, rests as an unobtrusive 8px horizontal sliver. Hovering smoothly expands the widget to reveal essential controls; speaking triggers a full 60 FPS audio waveform visualizer that automatically collapses when finished.
- **Non-Activating Window Overlay**: Utilizes Win32 extended styles (`WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW`) and `ShowWindow(SW_SHOWNA)` so the HUD never interrupts active focus in your code editor, document, or terminal.
- **Local-First Privacy**: Speech processing, acoustic analysis, and text post-processing run on-device with zero cloud telemetry or audio recording retention.
- **Two-Tier Smart Post-Processing**:
  - *Tier 1 Deterministic Engine (<0.5ms)*: Spoken punctuation translation, filler and disfluency suppression, numbers/dates/currency formatting, and custom dictionary snippet expansion.
  - *Tier 2 Contextual Cleanup*: Retraction and self-correction resolution.
- **Direct Keystroke Injection**: Seamlessly delivers text into any foreground application using Win32 `SendInput` Unicode typing.
- **Decoupled Architecture**: Clean separation between native systems crates, the Tauri v2 shell, and the frontend web layer.

---

## System Architecture

```mermaid
flowchart TD
    subgraph OS["Windows Desktop"]
        MIC["Microphone Audio Stream"]
        ACTIVE["Active Foreground Application"]
    end

    subgraph Native["Native Host Engine (Rust Multi-Crate Workspace)"]
        CORE["yap-core: Domain Models & Logic"]
        AUDIO["yap-audio: Audio Processing & Buffers"]
        HOTKEY["yap-hotkey: Global Keyboard Shortcuts"]
        POST["yap-postprocess: Two-Tier Formatting"]
        INJECT["yap-injector: Win32 Keystroke Injection"]
    end

    subgraph Shell["Tauri v2 Application Shell"]
        CMD["Command Adapters: Window, Model, Dictation"]
        MGR["Model Manager: Local Weights & Fallback"]
    end

    subgraph UI["Ambient HUD Overlay (React + Vite)"]
        STATE["Hexagonal State Machine"]
        PILL["Floating Minimal Line Widget"]
        WAVE["Dynamic Audio Waveform Canvas"]
    end

    MIC --> AUDIO
    AUDIO --> CORE
    HOTKEY --> CORE
    CORE --> POST
    POST --> INJECT
    INJECT --> ACTIVE

    CORE <--> CMD
    MGR <--> CMD
    CMD <--> STATE
    STATE --> PILL
    STATE --> WAVE
```

---

## Workspace Structure

The project is structured as a modular multi-crate workspace:

```text
├── crates/
│   ├── yap-core/             # Core domain models, transcription types, and business rules
│   ├── yap-audio/            # Audio capture, resamplers, and circular buffers
│   ├── yap-context/          # Foreground window and application context detection
│   ├── yap-hotkey/           # Global shortcuts and hotkey state machines
│   ├── yap-injector/         # Win32 SendInput and clipboard text injection
│   ├── yap-postprocess/      # Tier 1 regex engine, punctuation, and dictionary rules
│   └── yap-vertical-slice/   # End-to-end integrated dictation pipeline
│
├── src-tauri/                 # Tauri v2 desktop shell
│   ├── src/
│   │   ├── commands/         # Hexagonal command handlers (dictation, model, window)
│   │   ├── model_manager.rs  # Model storage, verification, and streaming downloads
│   │   ├── lib.rs            # Application composition root
│   │   └── main.rs           # Desktop entrypoint
│   └── tauri.conf.json       # Window styling, permissions, and security profiles
│
├── ui/                       # Modern React 18 + Vite frontend
│   └── src/
│       ├── core/             # Framework-agnostic entities, types, and ports
│       ├── infrastructure/   # Adapters for WebAudio, Speech Recognition, and Tauri IPC
│       ├── components/       # HUD overlay pill, Studio dashboard, and Hub views
│       ├── state/            # Reactive state machines and audio coordinators
│       └── styles/           # Glassmorphism tokens and Tailwind styles
│
├── docs/                     # Comprehensive engineering documentation suite
│   ├── ARCHITECTURE.md       # High-level architecture and concurrency models
│   ├── API_REFERENCE.md      # Public APIs and IPC channel specifications
│   ├── BENCHMARKS_AND_OPTIMIZATION.md # Latency metrics and performance analysis
│   ├── STANDARDS_AND_RULES.md# Coding standards and design conventions
│   └── USER_AND_DEV_GUIDE.md # Setup, testing, and troubleshooting workflows
│
├── run.bat                   # Interactive launcher for desktop app, dev mode, and builds
└── test.bat                  # Automated workspace verification script
```

---

## Quickstart

### Prerequisites

- **Windows 10 / 11** (64-bit)
- **Rust 1.78+** ([rustup.rs](https://rustup.rs))
- **Node.js 18+** ([nodejs.org](https://nodejs.org))
- **Visual Studio Build Tools** (with C++ development workload)

### 1-Click Launch

Simply run the interactive launcher script from the repository root (`run.bat` or `.\run.ps1` in PowerShell). Both scripts check for **Node.js**, **Rust/Cargo** (including `%USERPROFILE%\.cargo\bin`), and **Visual Studio C++ Build Tools** before building:

```cmd
run.bat
```

Select from the menu options:
1. **Launch Standalone Desktop App**: Starts the compiled offline desktop application.
2. **Launch Live Dev Mode**: Runs the full desktop app with Vite hot-reloading.
3. **Launch Browser Preview**: Starts the standalone web interface in your browser (no C++ Build Tools required).
4. **Build Standalone Release Executable & Installers**: Compiles `Yap.exe` and Windows NSIS/MSI installers (`target/release/bundle/`).
5. **Run Workspace Test Suite**: Executes all unit, integration, and UI test suites.

### Manual Commands

#### Run Backend Workspace Tests
```bash
cargo test --workspace
```

#### Build Frontend Assets
```bash
npm --prefix ui run build
```

#### Start Tauri Development Shell
```bash
npx --prefix ui tauri dev
```

---

## Documentation Suite

For comprehensive deep dives into each subsystem, refer to the [`docs/`](docs/) directory:

- [**Architecture & Concurrency**](docs/ARCHITECTURE.md): Thread decoupling, audio buffers, and system topology.
- [**API Reference**](docs/API_REFERENCE.md): Detailed IPC command catalog, data contracts, and Rust crate APIs.
- [**Benchmarks & Optimization**](docs/BENCHMARKS_AND_OPTIMIZATION.md): Latency budgets, profiling data, and performance comparisons.
- [**Standards & Architectural Rules**](docs/STANDARDS_AND_RULES.md): Coding rules, safety guidelines, and conventions.
- [**User & Developer Guide**](docs/USER_AND_DEV_GUIDE.md): Development environment setup and troubleshooting steps.

---

## Contributing & License

Contributions, issues, and feature requests are welcome. Feel free to submit an issue or open a pull request.

Distributed under the MIT License.
