<div align="center">

# Yap

**Fast, private, local voice dictation for Windows — speak anywhere, type instantly.**

[Download Latest Release](https://github.com/Ravitheja1289-dot/Yap/releases) · [Report a Bug](https://github.com/Ravitheja1289-dot/Yap/issues/new) · [Request a Feature](https://github.com/Ravitheja1289-dot/Yap/issues/new) · [Contributing](CONTRIBUTING.md)

[![Release](https://img.shields.io/github/v/release/Ravitheja1289-dot/Yap?include_prereleases&style=flat-square)](https://github.com/Ravitheja1289-dot/Yap/releases)
[![Build Status](https://img.shields.io/github/actions/workflow/status/Ravitheja1289-dot/Yap/release.yml?style=flat-square)](https://github.com/Ravitheja1289-dot/Yap/actions)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%2F%2011-0078d7?style=flat-square)](https://github.com/Ravitheja1289-dot/Yap/releases)
[![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8DB?style=flat-square)](https://v2.tauri.app/)
[![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-green?style=flat-square)](#license)

</div>

---

## What Yap Does

**Yap** turns your voice into clean, ready-to-use text inside any Windows application—your code editor, browser, Slack, terminal, or email client—without leaving your keyboard or sending audio to the cloud.

- **Speak Anywhere:** Hold `Caps Lock` (or your chosen shortcut) to dictate directly into whichever window you're already typing in.
- **100% Local & Private:** Speech recognition runs entirely on your device using Whisper GGML models. No cloud APIs, no account required, and zero audio tracking.
- **4 Smart Dictation Modes:**
  - **Auto-Polish** — Removes filler words and cleans up punctuation automatically.
  - **Code** — Formats spoken text cleanly for technical terms and developer workflows.
  - **Formal** — Polishes phrasing for emails, notes, and documents.
  - **Raw** — Outputs verbatim speech as transcribed.
- **Floating HUD + Studio:** A lightweight, non-intrusive floating pill for live dictation, paired with **Yap Studio** for transcription history, custom dictionary snippets, voice notes, and model management.
- **Automatic OTA Updates:** Check for and install signed updates directly inside **Settings → Software Updates**.

---

## Install (For Users)

1. Download the latest Windows installer (`*-setup.exe` or `.msi`) from the **[Releases Page](https://github.com/Ravitheja1289-dot/Yap/releases)**.
2. Run the installer.
   > **Windows SmartScreen note:** Because the installer is currently unsigned, Windows may show *"Windows protected your PC"*. Click **More info → Run anyway** to proceed.
3. Launch **Yap** from the Start Menu. On first launch, Yap will download the default speech model (`large-v3-turbo-q5_0`, ~547 MB) to your local machine.

### Basic Controls

| Action | Shortcut |
| :--- | :--- |
| **Push-to-Talk** | Hold `Caps Lock` (>250ms), speak, then release |
| **Hands-Free Lock** | Double-tap `Caps Lock` (tap again to finish) |
| **Cancel Dictation** | Press `Esc` |
| **Normal Caps Lock Toggle** | Quick single tap `Caps Lock` (<250ms) |

*(You can customize your trigger key anytime in **Settings → Trigger & Dictation**.)*

---

## Available Speech Models

You can switch or download models anytime in **Settings** or **Yap Model Hub**:

| Model ID | Size | Best For |
| :--- | :--- | :--- |
| `large-v3-turbo-q5_0` *(Default)* | 547 MB | Best accuracy, accents, technical terms, and fast speech |
| `base.en` | 148 MB | Balanced speed and everyday English accuracy |
| `tiny.en` | 75 MB | Ultra-fast dictation on low-RAM machines |
| `small.en` | 488 MB | High-precision English dictation |
| `medium.en` | 1,463 MB | Studio-grade English accuracy (3.5+ GB RAM recommended) |

---

## Local Development (For Contributors)

### Prerequisites (Windows 10 / 11, 64-bit)

- **Node.js 20+** — [nodejs.org](https://nodejs.org)
- **Rust (stable)** — [rustup.rs](https://rustup.rs)
- **Visual Studio 2022 Build Tools** (Desktop development with C++)
- **LLVM (`libclang.dll`)** — Required by `whisper-rs-sys`:
  ```powershell
  winget install LLVM.LLVM
  ```

### Setup & Run

```powershell
# 1. Clone the repository
git clone https://github.com/Ravitheja1289-dot/Yap.git
cd Yap

# 2. Install frontend dependencies
npm --prefix ui install

# 3. Start the desktop app in development mode (hot-reload)
npm run tauri:dev
```

### Useful Commands

```powershell
# Build the React frontend only
npm --prefix ui run build

# Build the production Windows installers (.msi & -setup.exe)
npm run tauri:build

# Run Rust workspace tests
cargo test --workspace
```

### Project Layout

```text
Yap/
├── ui/          # React + TypeScript + Tailwind frontend
├── src-tauri/   # Tauri v2 desktop app, tray, updater, model & storage managers
├── crates/      # Core Rust modules (audio, hotkey, context, injector, postprocess)
└── docs/        # Extended developer documentation
```

---

## Documentation & Contributing

- Want to help improve Yap? Read **[CONTRIBUTING.md](CONTRIBUTING.md)** to get started.
- Looking for deeper technical docs? Check out [`docs/`](docs/).

---

## License

Dual-licensed under **MIT** or **Apache-2.0**.
