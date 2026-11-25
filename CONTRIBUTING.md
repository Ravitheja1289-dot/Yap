# Contributing to Yap

Thank you for your interest in contributing to **Yap**! Yap is an open-source, local-first ambient voice dictation application designed for low-latency desktop typing on Windows.

## Code of Conduct

We are committed to providing an open, welcoming, and harassment-free environment for everyone. Please be respectful and constructive in all discussions, issues, and code reviews.

## Getting Started

### Prerequisites

* **Rust**: `1.80.0` or higher (`rustup default stable`)
* **Node.js**: `18.0.0` or higher (`node -v`)
* **OS**: Windows 10 or Windows 11 (64-bit)

### Repository Setup

1. Fork and clone the repository:
   ```bash
   git clone https://github.com/your-username/Yap.git
   cd Yap
   ```

2. Install UI dependencies:
   ```bash
   cd ui
   npm install
   cd ..
   ```

3. Run verification tests:
   ```bash
   cargo test --workspace
   ```

4. Launch development environment:
   * **Browser Preview (Fast UI iteration)**:
     ```bash
     npm run dev
     ```
   * **Desktop App (Tauri dev mode with global hooks)**:
     ```bash
     npm run tauri:dev
     ```
   * **Or use the 1-click launcher**:
     Double click `run.bat` or execute `.\run.ps1`.

## Architectural Guidelines

When contributing code, please follow these principles:

1. **Straight-Line Workflow**:
   Audio -> Speech-to-Text -> Tier 1 Normalizer -> Active Context -> Win32 SendInput.
   Avoid adding detached mock abstractions or unnecessary inter-process boundaries.
2. **Zero-Allocation Audio Loops**:
   Audio buffer callbacks run at high priority. Do not perform heap allocations, locks, or blocking system calls on the audio capture thread.
3. **Non-Activating Window Styles**:
   Any overlay window must use `WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW` and `SW_SHOWNA` to prevent stealing focus from active foreground applications.
4. **Direct Unicode Injection**:
   Text injection must use Win32 `SendInput` with `KEYEVENTF_UNICODE`. Never overwrite or corrupt the user's system clipboard without explicit consent.
5. **No External Cloud Dependencies**:
   Yap is 100% private and runs on-device. Features should never transmit user speech or typed text to external cloud servers.

## Submitting Pull Requests

1. Create a feature branch:
   ```bash
   git checkout -b feature/my-enhancement
   ```
2. Commit your changes with clear, descriptive commit messages.
3. Verify all tests pass before opening a PR:
   ```bash
   npm test
   ```
4. Open a Pull Request describing the motivation, implementation details, and screenshots if applicable.
