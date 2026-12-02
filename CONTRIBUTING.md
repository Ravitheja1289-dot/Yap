# Contributing to Yap

Thanks for taking the time to contribute to **Yap**! Whether you're reporting a bug, suggesting an improvement, improving documentation, or opening a pull request, your help is genuinely appreciated.

---

## Ways to Contribute

- **Report Bugs:** Open an issue with your Windows version, Yap version, steps to reproduce, and any error message you saw.
- **Suggest Features:** Share the problem you're trying to solve and how you'd expect it to behave.
- **Improve Docs & UI:** Clearer copy, accessibility polish, and UX fixes are always welcome.
- **Submit Code:** Fix bugs, optimize performance, or add new capabilities via a Pull Request.

---

## Local Development Setup

### Prerequisites (Windows 10 / 11, 64-bit)

1. **Node.js 20+** — [nodejs.org](https://nodejs.org)
2. **Rust (stable)** — [rustup.rs](https://rustup.rs)
3. **Visual Studio 2022 Build Tools** — *Desktop development with C++* workload
4. **LLVM (`libclang.dll`)** — needed by `whisper-rs-sys`:
   ```powershell
   winget install LLVM.LLVM
   ```

### Getting the Code Running

1. **Fork and clone** the repository:
   ```powershell
   git clone https://github.com/Ravitheja1289-dot/Yap.git
   cd Yap
   ```

2. **Install UI dependencies:**
   ```powershell
   npm --prefix ui install
   ```

3. **Run Yap locally:**
   - **Full desktop app (recommended):**
     ```powershell
     npm run tauri:dev
     ```
   - **Frontend-only browser preview (fast UI iteration):**
     ```powershell
     npm run dev
     ```

---

## Where Things Live

```text
Yap/
├── ui/          # React + TypeScript + Tailwind UI (HUD pill, Studio, Settings, Hub)
├── src-tauri/   # Tauri desktop shell, commands, model downloads, SQLite storage, OTA updater
├── crates/      # Focused Rust crates (audio, context, hotkey, injector, postprocess, core)
└── docs/        # Extended technical documentation
```

---

## Pull Request Workflow

1. **Create a branch** from `main`:
   ```powershell
   git checkout -b fix/short-description
   ```
2. **Keep changes focused** — smaller, single-purpose PRs are much easier to review and merge quickly.
3. **Verify before pushing:**
   ```powershell
   npm --prefix ui run build
   cargo fmt --check
   cargo test --workspace
   ```
4. **Open a Pull Request** explaining:
   - What changed and why
   - How you tested it
   - Screenshots or a short recording if your change affects the UI

---

## Community Guidelines

Please be respectful, constructive, and welcoming in all issues, discussions, and code reviews.
