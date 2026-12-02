# Yap User & Developer Comprehensive Guide
## Operating Manual, Desktop Workflows, Developer Setup & Troubleshooting Matrix

---

## 1. User Guide: Getting Started with Yap

**Yap** is an ambient, local-first voice dictation assistant engineered for Windows 10 and Windows 11. It allows you to speak naturally anywhere on your desktop and have cleanly formatted, punctuated text instantly appear at your active cursor.

### 1.1 Quick Start
1. **Launch Yap:** Open Yap from your Start Menu, Desktop shortcut, or run `yap.exe`.
2. **System Tray:** Yap docks unobtrusively in your Windows Notification Area (System Tray) with a speech bubble icon.
3. **Open Studio Dashboard:** Left-click or right-click the system tray icon and select **Open Yap Studio**.

```
+─────────────────────────────────────────────────────────────────────────────+
|                               YAP DESKTOP ECOSYSTEM                         |
|                                                                             |
|  [ Main Studio Dashboard ]            [ Floating HUD Widget ]               |
|  - Dictation History & Logs           - Ambient non-activating overlay      |
|  - Mode Selector (Polish/Code/Raw)    - 60Hz live audio waveform            |
|  - Mic & Model Configurations         - Real-time state indicator           |
+─────────────────────────────────────────────────────────────────────────────+
```

---

## 2. Universal Dictation: How to Dictate into Any Application

Yap works across **every single Windows application**—including VS Code, Windows Terminal, Slack, Discord, Microsoft Word, Google Docs, Notion, Notepad, and Web Browsers.

### 2.1 The Push-to-Talk Workflow (Caps Lock)
By default, Yap binds **Caps Lock** as its intelligent Push-to-Talk trigger:

```mermaid
flowchart TD
    A["1. Place Cursor in Any App\n(e.g., VS Code, Notepad, Slack)"] --> B["2. Press & HOLD Caps Lock\n(Hold for > 250 milliseconds)"]
    B --> C["3. Speak Naturally\n('Meeting scheduled for 3pm period')"]
    C --> D["4. Release Caps Lock\n(Trigger ends dictation session)"]
    D --> E["5. Instant Formatted Text Appears!\n('Meeting scheduled for 3:00 PM.')"]
```

1. **Focus Your Target Window:** Click your text cursor into any text input area, code editor, or chat box.
2. **Press and Hold Caps Lock:** Keep the Caps Lock key held down while speaking. The floating HUD widget expands and displays a live cyan waveform tracking your voice.
3. **Speak Naturally:** Speak at your normal conversational pace. You can speak punctuation directly (e.g., *"period"*, *"comma"*, *"new line"*).
4. **Release Caps Lock:** Release the key when finished. The HUD briefly flashes an emerald checkmark and your formatted text is instantly typed into your cursor.

### 2.2 Using Normal Caps Lock Uppercase Mode
- **Quick Tap (< 250ms):** Tapping Caps Lock quickly toggles uppercase mode as normal. The physical keyboard indicator light synchronizes automatically.
- **Long Hold (≥ 250ms):** Holding the key activates voice dictation and automatically suppresses the uppercase toggle.

### 2.3 Alternative Triggers & Hands-Free / Command Modes
- **Double-Tap Hands-Free (`HF`):** Double-tap **Caps Lock** within `350 ms` to lock continuous hands-free dictation without holding any key. Tap once after speaking to finish and insert, or triple-tap rapidly to cancel.
- **Ctrl + Win Chord (Wispr-style Hold):** Select `Ctrl + Win (Hold to Dictate)` in Settings to hold Ctrl+Win for instant dictation while suppressing unwanted Start Menu popups.
- **Local Command / Transform Mode (`Ctrl + Shift + Space`):** Highlight text in any editor and press `Ctrl + Shift + Space` (or speak a transform prompt) to rewrite via `LocalCommandEngine` offline (`"make this concise"`, `"make this formal"`, `"turn this into bullet points"`, etc.).
- **HUD Click & Custom Hotkey:** Click the microphone icon on the Floating HUD Widget or pick `Right Alt`, `Right Ctrl`, or `Ctrl + Space (Toggle)` in Settings (applied live without restarting Yap).
- **Spoken Enter Execution:** End a phrase with `"press enter"` to inject the dictated text and dispatch `Enter` automatically in chat or terminal windows.

### 2.4 Developer Toolchain Auto-Configuration on Windows
When building or running `cargo test --workspace` from source on Windows, `whisper-rs-sys` requires `LIBCLANG_PATH`, `CMAKE_GENERATOR="Visual Studio 17 2022"`, and forward-slash DOS 8.3 short paths in `BINDGEN_EXTRA_CLANG_ARGS` for MSVC and Windows SDK headers. Both `.\run.ps1` and `test.bat` automatically discover Python `libclang.dll` and MSVC/Windows SDK include directories when those variables are unset. Use `.\run.ps1 -Mode test` or `test.bat` for full Rust + TypeScript (`tsc && vite build`) + voice pipeline (`npm --prefix ui test` via `jiti`) verification.

---

## 3. The Main Studio Dashboard

The Main Studio window (`studio`) provides comprehensive control over Yap:

```
+─────────────────────────────────────────────────────────────────────────────+
|  YAP STUDIO DASHBOARD                                             [─] [□] [✕] |
|                                                                             |
|  ● Engine Status: READY (Whisper-Base.en | Vulkan GPU Accelerated)          |
|                                                                             |
|  [ DICTATION MODES ]                                                        |
|  [★ Auto-Polish]   [ Raw Transcript ]   [ Code / Dev ]   [ Formal Executive ]|
|                                                                             |
|  [ AUDIO INPUT DEVICE ]                                                     |
|  Microphone: [ Realtek High Definition Audio (Default) ▼ ]                  |
|  Input Level: [████████████░░░░░░░░] -18 dB                                 |
|                                                                             |
|  [ RECENT TRANSCRIPTIONS ]                                                  |
|  • "Please review the pull request on GitHub."   VS Code   2.4ms   Just now |
|  • "Meeting moved to 4:30 PM tomorrow."          Slack     1.9ms   2m ago   |
|  • "git commit -m 'feat: update hud styles'"     Terminal  1.4ms   5m ago   |
+─────────────────────────────────────────────────────────────────────────────+
```

### 3.1 Dictation Modes
- **Auto-Polish (Recommended):** Strips hesitation words (*"um"*, *"uh"*, *"er"*), eliminates stutters (*"the the"* $\to$ *"the"*), formats numbers and currency (*"twenty five dollars"* $\to$ *"$25"*), and inserts clean punctuation.
- **Raw:** Injects exact verbatim acoustic output without altering words or stripping disfluencies.
- **Code / Dev:** Formats speech into programming conventions:
  - *"camel case user profile"* $\to$ `userProfile`
  - *"snake case get user by id"* $\to$ `get_user_by_id`
  - Spoken brackets: *"open brace"*, *"close paren"*, *"arrow"* $\to$ `->`.
- **Formal Executive:** Elevates conversational phrasing into polished business prose with strict grammatical capitalization.

---

## 4. Spoken Commands & Punctuation Cheat Sheet

Yap's deterministic Tier 1 normalizer automatically converts spoken commands into typography in $< 2\,\text{ms}$:

| Say | Yap Injects | Category |
| :--- | :---: | :--- |
| *"period"* or *"full stop"* | `.` | Punctuation |
| *"comma"* | `,` | Punctuation |
| *"question mark"* | `?` | Punctuation |
| *"exclamation mark"* | `!` | Punctuation |
| *"colon"* | `:` | Punctuation |
| *"semicolon"* | `;` | Punctuation |
| *"new line"* or *"enter"* | `\n` (Enter key) | Layout |
| *"new paragraph"* | `\n\n` (Double Enter) | Layout |
| *"open quote"* / *"close quote"* | `"` | Quotes |
| *"open paren"* / *"close paren"* | `(` / `)` | Parentheses |
| *"dash"* or *"hyphen"* | `-` | Symbols |
| *"twenty five dollars"* | `$25` | Currency |
| *"four thirty p m"* | `4:30 PM` | Time |
| *"November twenty first"* | `November 21st` | Dates |

---

## 5. Developer Guide: Building & Contributing

### 5.1 Prerequisites & Toolchain Setup
To build and run Yap from source, ensure your Windows workstation has:
1. **Windows 10 (Build 19041+) or Windows 11 (x64)**.
2. **Rust 1.80+:**
   ```powershell
   rustup default stable-x86_64-pc-windows-msvc
   ```
3. **Node.js 20+ & npm:**
   ```powershell
   node -v # Should report v20.x or higher
   ```
4. **Visual Studio 2022 C++ Build Tools:**
   Ensure the *Desktop development with C++* workload is installed (includes MSVC C++ compiler and Windows 10/11 SDK).
5. **WebView2 Runtime:**
   Pre-installed on Windows 10 and 11. (Verify via `Get-AppxPackage *Edge*`).

---

### 5.2 Standalone Vite Browser Dev Mode
For rapid frontend iteration without compiling native Rust crates, run the UI in standalone browser mock mode:

```powershell
# Navigate to UI directory
cd ui

# Install dependencies
npm install

# Start Vite dev server
npm run dev
```

Open `http://localhost:5173` in your browser. The UI includes an embedded **Browser Dev Harness**:
- Click **Run Mock Dictation Cycle** to simulate a full: Listening $\to$ Live Waveform $\to$ Streaming Transcription $\to$ Pasting $\to$ Success cycle.
- Test dictation mode toggles and launch the **6-Step Onboarding Wizard**.

---

### 5.3 Running the Full Desktop Application in Dev Mode
To run the full Tauri desktop application connecting the native Rust host to the WebView2 frontend:

```powershell
# From project root:
cd ui
npm run tauri dev
```

This compiles `src-tauri` with the native Windows keyboard hook, WASAPI audio capture, and window management, launching both the Main Studio and the Floating HUD.

---

### 5.4 Automated Test Suite & Benchmark Runner
Yap includes comprehensive test suites and automated benchmark runners for verifying pipeline latency and correctness:

```powershell
# 1. Run All Rust Unit Tests (12 Subsystem Tests in yap-core):
cargo test --workspace

# 2. Run Rust Compilation and Verification Checks:
cargo check --workspace

# 3. Build Desktop Application Binary:
cargo build --manifest-path src-tauri/Cargo.toml

# 4. Run Empirical Normalizer & Benchmark Suite (Python runner):
python scratch/run_benchmarks.py
```

---

### 5.5 Building Production Release Binaries & Auto-Updates
To build an optimized, production-ready release binary and Windows installers (NSIS `.exe` and `.msi`):

```powershell
# Using the 1-click launcher (recommended; checks Node.js, Rust, and MSVC Build Tools):
.\run.ps1 -Mode build
# or:
run.bat --build
```

The resulting binaries are located in:
- Portable executable: `Yap.exe` (copied from `target/release/yap-app.exe`)
- Windows installers: `target/release/bundle/nsis/` (`*-setup.exe`) and `target/release/bundle/msi/` (`*.msi`)

#### GitHub Releases & In-App Auto-Updater
Yap uses `tauri-plugin-updater` configured in `src-tauri/tauri.conf.json` to check `https://github.com/Ravitheja1289-dot/Yap/releases/latest/download/latest.json` on startup and show a non-intrusive **"Install & Restart"** banner in Yap Studio when a new SemVer (`MAJOR.MINOR.PATCH`) release is available.

To publish a signed release via `.github/workflows/release.yml`:
1. Generate a signing keypair: `npx --prefix ui tauri signer generate -w "$env:USERPROFILE\.tauri\yap.key"`
2. Set the public key in `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`).
3. Add `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` to GitHub Repository Secrets.
4. Push a version tag (`git tag v0.1.0 && git push origin v0.1.0`).

---

## 6. Troubleshooting & FAQ Matrix

| Symptom / Issue | Root Cause | Solution |
| :--- | :--- | :--- |
| **No text injected into Command Prompt or Admin IDE** | **Windows UIPI (User Interface Privilege Isolation):** A standard user process cannot send synthetic `SendInput` keystrokes to an elevated Administrator window. | Launch Yap as Administrator, or sign the `yap.exe` binary and install into `C:\Program Files\Yap\` with `uiAccess="true"` in the application manifest. |
| **HUD steals focus when displayed** | Missing Win32 non-activating extended styles (`WS_EX_NOACTIVATE`) or calling `ShowWindow(SW_SHOW)`. | Ensure `apply_noactivate_styles` is called on the HUD HWND and use `ShowWindow(hwnd, SW_SHOWNA)`. |
| **Caps Lock stays permanently stuck in uppercase** | The physical key release event was interrupted or swallowed unexpectedly. | Press Caps Lock once quickly (< 250ms) to toggle the state back, or press `Escape` to cancel an active session. |
| **Microphone error: "No operational audio endpoint"** | Microphone access is disabled in Windows Privacy Settings, or no microphone is plugged in. | Open Windows Settings $\to$ *Privacy & Security* $\to$ *Microphone* $\to$ ensure *"Let desktop apps access your microphone"* is enabled. |
| **Windows SmartScreen / Antivirus warning** | Unsigned developer executable triggering standard heuristic warning. | Click *"More info"* $\to$ *"Run anyway"*, or self-sign the binary with a local development certificate using `New-SelfSignedCertificate` and `Set-AuthenticodeSignature`. |
| **Waveform visualizer does not animate** | Audio capture stream was not initialized or system loopback was selected instead of input microphone. | Open Yap Studio $\to$ verify that your physical microphone is selected as the default input device in Audio Settings. |
