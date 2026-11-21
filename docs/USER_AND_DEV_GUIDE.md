# Developer & User Guide
## Wispr Flow Clone: Setup, Configuration & Troubleshooting Matrix

---

## 1. System Requirements & Developer Prerequisites

### 1.1 Host Environment
- **Operating System:** Windows 10 (version 1903+, build 18362+) or Windows 11 (22H2 / 23H2 / 24H2 recommended).
- **Architecture:** x64 or ARM64.
- **GPU/NPU:** DirectX 12 compatible GPU (AMD Radeon, Intel Iris Xe / Arc, NVIDIA GeForce) or Qualcomm Snapdragon X Elite NPU for DirectML acceleration.

### 1.2 Development Toolchain
1. **Rust:** Stable toolchain (`1.78.0+`) with `x86_64-pc-windows-msvc` target:
   ```pwsh
   rustup default stable-x86_64-pc-windows-msvc
   ```
2. **C++ Build Tools:** Visual Studio 2022 Community or Build Tools with:
   - "Desktop development with C++"
   - Windows 10/11 SDK (10.0.22621.0 or newer)
3. **Node.js & Package Manager:** Node.js 20+ LTS and `pnpm`:
   ```pwsh
   corepack enable
   corepack prepare pnpm@latest --activate
   ```
4. **WebView2 Runtime:** Pre-installed on Windows 11. On Windows 10, install Microsoft Edge WebView2 Evergreen Runtime.

---

## 2. Quickstart Development Workflow

```pwsh
# 1. Clone the repository
git clone https://github.com/example/wispr-flow-clone.git
cd "Wispr Flow Clone"

# 2. Install web dependencies
pnpm install

# 3. Download quantized ONNX models (Silero VAD v5 + Whisper Base DirectML)
pnpm run download-models

# 4. Run in development mode with hot-reloading
pnpm tauri dev
```

---

## 3. Input Controls & Hotkey Modes

| Action | Default Hotkey | Behavior |
| :--- | :--- | :--- |
| **Push-to-Talk** | Hold `Alt + Space` | Ingests audio while key is depressed; transcribes and injects upon key release. |
| **Toggle Dictation** | Double-tap `Ctrl` or `Win + Space` | First press opens HUD and begins listening; second press stops and injects. |
| **Cancel Dictation** | `Escape` | Immediately aborts recording, drops buffers, and hides HUD. |
| **Open Settings** | Right-click tray icon or Click HUD gear | Opens glassmorphic settings panel. |

---

## 4. Comprehensive Troubleshooting Matrix

| Problem / Symptom | Root Cause | Resolution / Engineering Fix |
| :--- | :--- | :--- |
| **Audio capture fails or is silent** | Windows Microphone Privacy settings blocking desktop app access. | Navigate to **Windows Settings > Privacy & Security > Microphone**. Toggle "Let desktop apps access your microphone" to **ON**. |
| **Hotkey does not trigger HUD** | Another application registered the hotkey exclusively via `RegisterHotKey`. | Wispr Flow Clone uses `WH_KEYBOARD_LL` (low-level hook), which bypasses `RegisterHotKey` locks. Ensure app is not blocked by antivirus heuristics. |
| **Keystrokes fail to type into elevated windows (Command Prompt, Task Manager, IDE run as Admin)** | Windows **UIPI (User Interface Privilege Isolation)** blocks standard processes from sending `SendInput` to elevated processes. | Run Wispr Flow Clone as Administrator, or sign the application binary with a trusted code-signing certificate and enable `uiAccess=true` in the application manifest. |
| **Transparent HUD renders with black rectangle or borders** | Windows DWM (Desktop Window Manager) hardware acceleration disabled, or outdated GPU driver. | Verify that Windows DWM composition is active. Ensure `transparent: true` is set in `tauri.conf.json` and CSS `html, body { background: transparent !important; }`. |
| **Whisper inference runs slow on CPU instead of GPU** | DirectML device index defaulted to CPU fallback. | In Settings > AI Engine, explicitly select your dedicated GPU (e.g. `Device 0: NVIDIA GeForce RTX` or `Device 1: Intel Arc Graphics`). |
| **Font appears blurry or has color fringing on translucent glass** | Chromium subpixel antialiasing conflicting with DWM alpha composition. | Enforce grayscale antialiasing in CSS: `-webkit-font-smoothing: antialiased; -moz-osx-font-smoothing: grayscale;`. |

---

## 5. Production Build & Installer Generation

To package the application into a production-ready Windows NSIS or MSI installer:

```pwsh
# Build optimized release binary
pnpm tauri build
```

Generated installer artifacts:
- NSIS Installer: `src-tauri/target/release/bundle/nsis/WisprFlowClone_x64-setup.exe`
- MSI Package: `src-tauri/target/release/bundle/msi/WisprFlowClone_x64.msi`
