# WhisperFlow Onboarding Flow Specification

## 1. Onboarding Design Philosophy & Architecture

The onboarding experience for **WhisperFlow** is designed around a single guiding principle: **"Time to First Magic" (TTFM)**.

The user must experience the magical core loop—pressing a key, speaking casually with disfluencies, and watching clean, punctuated text magically appear at their cursor—in **under 90 seconds** from launching the executable.

### Core Metrics & Success Criteria
- **Completion Rate**: > 92% of users reaching Step 6.
- **Time to First Dictation**: < 75 seconds.
- **Zero Friction Permissions**: 100% automated detection without requiring manual app restarts.
- **Cognitive Load**: Progressive disclosure; one single decision per screen.

---

## 2. Six-Step Onboarding Architecture & Flow Diagram

```mermaid
flowchart TD
    Start([App First Launch]) --> Step1[Step 1: Welcome & Value Prop]
    Step1 --> Step2[Step 2: System Permissions Check]
    
    Step2 -->|Permissions Granted| Step3[Step 3: Model Download & Setup]
    Step2 -->|Permissions Pending| Step2_Poll[Poll OS API every 500ms]
    Step2_Poll --> Step2
    
    Step3 -->|Download & Hash Verified| Step4[Step 4: Hotkey Configuration]
    Step3 -->|Download Error| Step3_Retry[Show Mirror Fallback / Retry]
    Step3_Retry --> Step3
    
    Step4 --> Step5[Step 5: Interactive Dictation Playground]
    
    Step5 -->|Successful Test Dictation| Step6[Step 6: Completion & System Tray]
    Step5 -->|User Skips Test| Step6
    
    Step6 --> End([Background Daemon Active in System Tray])
```

---

## 3. Screen-by-Screen Detailed UX & Technical Specification

```
================================================================================
WINDOW SPECIFICATIONS (Steps 1 to 6)
- Dimensions: 880px width x 620px height (Centered on primary monitor)
- Style: Frameless modern window, rounded corners (16px radius), subtle drop shadow
- Backdrop: Deep dark theme (#0F1117 background, #1E2230 card panels)
- Progress Indicator: Stepper header showing current step (e.g., Step 2 of 6)
================================================================================
```

---

### STEP 1: Welcome & Value Proposition

#### Wireframe
```
+--------------------------------------------------------------------------------+
|  [Logo Icon] WhisperFlow                                              [ _ ][ X ]|
+--------------------------------------------------------------------------------+
|                                                                                |
|                           Type at the Speed of Thought                         |
|      Speak naturally anywhere on your computer. WhisperFlow strips filler      |
|           words, formats punctuation, and pastes text instantly.               |
|                                                                                |
|         +------------------------------------------------------------+         |
|         |             [ ANIMATED VECTOR HERO INTERACTION ]           |         |
|         |  (Illustrates floating pill expanding in VS Code & Slack,  |         |
|         |    transcribing voice wave, and typing in clean text)      |         |
|         +------------------------------------------------------------+         |
|                                                                                |
|     +--------------------+  +--------------------+  +--------------------+     |
|     |  ⚡ 3x Faster      |  |  🔒 100% Private   |  |  🌐 Universal App  |     |
|     |  150 WPM voice vs  |  |  All AI runs on    |  |  Works in Slack,   |     |
|     |  40 WPM keyboard   |  |  your local CPU/GPU|  |  Notion, IDEs, Web |     |
|     +--------------------+  +--------------------+  +--------------------+     |
|                                                                                |
|                         [   Get Started  ->   ]                                |
|                        (or press Enter to proceed)                             |
|                                                                                |
+--------------------------------------------------------------------------------+
```

#### Copy Deck
- **Header**: "Type at the Speed of Thought"
- **Sub-header**: "Speak naturally anywhere on your computer. WhisperFlow strips filler words, formats punctuation, and pastes text instantly."
- **Feature Cards**:
  - *Card 1*: **⚡ 3x Faster**: "Humans speak at 150 words per minute but type at 40. Unlock your natural speed."
  - *Card 2*: **🔒 100% Private**: "Zero audio or keystrokes ever leave your device. Fully offline local intelligence."
  - *Card 3*: **🌐 Universal Integration**: "Works instantly in Slack, Visual Studio Code, Word, WhatsApp, Terminal, and everywhere you type."
- **Action Button**: Primary CTA `Get Started ->` (Keyboard shortcut: `Enter`).

---

### STEP 2: System Permissions Check

Voice dictation requires two critical operating system permissions:
1. **Audio Recording (Microphone)**: To capture input speech.
2. **Accessibility / Input Injection**: To simulate keyboard paste events directly into target windows.

#### Wireframe
```
+--------------------------------------------------------------------------------+
|  < Back             STEP 2 OF 6: SYSTEM PERMISSIONS                  [ _ ][ X ]|
+--------------------------------------------------------------------------------+
|                                                                                |
|                          Enable Required Permissions                           |
|       WhisperFlow needs your permission to listen to speech and inject         |
|                 transcribed text directly into your apps.                      |
|                                                                                |
|   +------------------------------------------------------------------------+   |
|   |  [Mic Icon]  Microphone Access                                         |   |
|   |  Allows WhisperFlow to record your voice when you hold the hotkey.     |   |
|   |                                                                        |   |
|   |  Status: [● GRANTED] Realtek High Definition Audio (Default)           |   |
|   +------------------------------------------------------------------------+   |
|                                                                                |
|   +------------------------------------------------------------------------+   |
|   |  [Key Icon]  Accessibility & Input Simulation                          |   |
|   |  Allows WhisperFlow to paste clean text directly at your cursor.       |   |
|   |                                                                        |   |
|   |  Status: [!] ACTION REQUIRED                 [ Grant Permission -> ]   |   |
|   +------------------------------------------------------------------------+   |
|                                                                                |
|   [i] WhisperFlow never monitors keystrokes outside your chosen dictation key. |
|                                                                                |
|                         [ Continue to Model Setup -> ]                         |
|                     (Disabled until all permissions granted)                   |
+--------------------------------------------------------------------------------+
```

#### Technical Permission Strategy
- **Windows Implementation**:
  - *Microphone*: Query `Windows.Media.Capture.MediaCapture` initialization. If denied, trigger deep link URI: `Start-Process "ms-settings:privacy-microphone"`.
  - *Accessibility / Synthetic Input*: On Windows, standard `SendInput` works out-of-the-box for non-elevated processes. For elevated target apps (e.g. Admin Command Prompt), WhisperFlow registers a UIAccess-enabled manifest or falls back cleanly to the OS clipboard.
- **macOS Implementation**:
  - *Microphone*: Call `AVCaptureDevice.requestAccess(for: .audio)`.
  - *Accessibility*: Call `AXIsProcessTrustedWithOptions(kAXTrustedCheckOptionPrompt: true)`. Opens macOS System Settings -> Privacy & Security -> Accessibility.
- **Reactive Polling**:
  - The wizard spawns a lightweight 500ms ticker checking permissions in the background. As soon as the user flips the toggle in OS Settings, the button instantly turns into an emerald green `[✓ GRANTED]` checkmark with smooth spring scale animation. No app restart required.

---

### STEP 3: Model Setup & Local Download

WhisperFlow packages pre-quantized GGML neural weights for Whisper.cpp. Users select their preferred tier based on their hardware profile.

#### Wireframe
```
+--------------------------------------------------------------------------------+
|  < Back              STEP 3 OF 6: SPEECH RECOGNITION ENGINE           [ _ ][ X ]|
+--------------------------------------------------------------------------------+
|                                                                                |
|                       Select & Download Speech Model                           |
|          All models run completely locally on your hardware.                   |
|                                                                                |
|   +------------------------------------------------------------------------+   |
|   | ( ) FAST (Base)              ~75 MB             Latency: ~120ms        |   |
|   |     Ultra-lightweight. Best for older hardware or maximum speed.       |   |
|   +------------------------------------------------------------------------+   |
|   | (*) BALANCED (Small) [Recommended]   ~240 MB    Latency: ~220ms        |   |
|   |     Optimal accuracy and speed. Best for everyday dictation.           |   |
|   +------------------------------------------------------------------------+   |
|   | ( ) TURBO (Large-v3-Turbo)   ~750 MB            Latency: ~380ms        |   |
|   |     State-of-the-art accuracy. Handles heavy accents & jargon.         |   |
|   +------------------------------------------------------------------------+   |
|                                                                                |
|   DOWNLOAD PROGRESS:                                                           |
|   [===============================>--------------------] 62%                   |
|   Downloading: ggml-model-small-q5_1.bin (148.8 MB / 240.0 MB)                 |
|   Speed: 18.4 MB/s | Time Remaining: 5s | SHA-256 Verified                     |
|                                                                                |
|                       [   Downloading Engine...   ]                            |
+--------------------------------------------------------------------------------+
```

#### Cryptographic Integrity Verification & Hash Manifest
To prevent corrupted downloads or malicious man-in-the-middle tampering, every binary weight download is stream-hashed and validated against hardcoded SHA-256 signatures:

```json
{
  "models": {
    "whisper-base-q5_1": {
      "file": "ggml-base-q5_1.bin",
      "size_bytes": 78643200,
      "sha256": "4a7b95d038e833fb3a4d9c490a6c0b4313f8d9b626490802c0df2f36b66236b2",
      "cdn_url": "https://models.whisperflow.local/weights/ggml-base-q5_1.bin"
    },
    "whisper-small-q5_1": {
      "file": "ggml-small-q5_1.bin",
      "size_bytes": 251658240,
      "sha256": "8f2e1a3bc89456729a1b02c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3",
      "cdn_url": "https://models.whisperflow.local/weights/ggml-small-q5_1.bin"
    },
    "whisper-large-v3-turbo-q8_0": {
      "file": "ggml-large-v3-turbo-q8_0.bin",
      "size_bytes": 786432000,
      "sha256": "c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4",
      "cdn_url": "https://models.whisperflow.local/weights/ggml-large-v3-turbo-q8_0.bin"
    }
  }
}
```

#### Inference Engine Cache Warm-up
Immediately following download and integrity verification, the engine performs a **Warm-up Pass**:
1. Initializes `whisper_context` in memory.
2. Allocates hardware tensor buffers (DirectML / CUDA / Metal).
3. Executes a silent 500ms zero-audio dummy inference slice.
4. Ensures subsequent first user dictation experiences zero JIT compilation stutter.

---

### STEP 4: Hotkey Selection & Configuration

Configures the physical trigger mechanism that will invoke WhisperFlow anywhere in the OS.

#### Wireframe
```
+--------------------------------------------------------------------------------+
|  < Back              STEP 4 OF 6: ACTIVATION SHORTCUT                 [ _ ][ X ]|
+--------------------------------------------------------------------------------+
|                                                                                |
|                        Choose Your Dictation Trigger                           |
|       Select how you want to activate WhisperFlow across your computer.        |
|                                                                                |
|   ACTIVATION STYLE:                                                            |
|   (*) Push-to-Talk (Recommended)              ( ) Toggle Mode                  |
|       Hold key to speak, release to paste.        Press to start, press to end.|
|                                                                                |
|   TRIGGER KEY PRESETS:                                                         |
|   +------------------------------------------------------------------------+   |
|   | [*] Caps Lock (Recommended)                                            |   |
|   |     Easiest to reach. Double-tap still activates uppercase lock.       |   |
|   +------------------------------------------------------------------------+   |
|   | [ ] Fn (Function Key)                                                  |   |
|   |     Great for laptops and Mac-style keyboards.                         |   |
|   +------------------------------------------------------------------------+   |
|   | [ ] Ctrl + Space                                                       |   |
|   |     Standard multi-key shortcut.                                       |   |
|   +------------------------------------------------------------------------+   |
|   | [ ] Custom Shortcut ............................... [ Press Keys... ]  |   |
|   +------------------------------------------------------------------------+   |
|                                                                                |
|   [✓] No shortcut conflicts detected.                                          |
|                                                                                |
|                           [ Save & Test Shortcut -> ]                          |
+--------------------------------------------------------------------------------+
```

#### Caps Lock Preservation Logic
- Because `Caps Lock` is the most ergonomic key on standard QWERTY keyboards, WhisperFlow adopts the industry-standard smart interceptor:
  - **Single Hold (>250ms)**: Intercepts `WM_KEYDOWN`, suppresses `VK_CAPITAL` toggle, starts audio recording.
  - **Quick Double Tap (<300ms)**: Passes the standard `VK_CAPITAL` toggle through to Windows/macOS, toggling standard uppercase lock on/off as normal.

---

### STEP 5: Interactive Dictation Playground

This is the psychological **peak moment** of onboarding. The user proves to themselves that the software works instantly and removes filler words.

#### Wireframe
```
+--------------------------------------------------------------------------------+
|  < Back              STEP 5 OF 6: TRY IT OUT LIVE                     [ _ ][ X ]|
+--------------------------------------------------------------------------------+
|                                                                                |
|                        Your First Flow Dictation                               |
|        Test your hotkey right now inside this interactive playground.          |
|                                                                                |
|   CHALLENGE PROMPT:                                                            |
|   Hold down [ Caps Lock ] and read the following sentence out loud:            |
|                                                                                |
|   +------------------------------------------------------------------------+   |
|   |  "Hello world, um let me see if this works, right now."                |   |
|   +------------------------------------------------------------------------+   |
|                                                                                |
|   PLAYGROUND TEXTBOX:                                                          |
|   +------------------------------------------------------------------------+   |
|   |                                                                        |   |
|   |  Hello world, let me see if this works right now.|                      |   |
|   |                                                                        |   |
|   +------------------------------------------------------------------------+   |
|                                                                                |
|   HUD SIMULATION PREVIEW (Docks above box during speech):                      |
|         +----------------------------------------------------------+           |
|         |  (o) REC  |||||||||||||||||||||||||||          00:02.8   |           |
|         +----------------------------------------------------------+           |
|                                                                                |
|   [✓] Magic Verified! Notice how "um" was removed and punctuation added!       |
|   Speed: 184ms inference latency | Accuracy: 100%                              |
|                                                                                |
|                           [ Finish & Launch -> ]                               |
+--------------------------------------------------------------------------------+
```

#### Playground Validation Logic
- The text box binds directly to the active system keyboard injection pipeline.
- When the user releases the hotkey, the actual WhisperFlow backend:
  1. Decodes the audio slice.
  2. Runs disfluency cleanup (stripping `"um"`).
  3. Sends synthetic `Ctrl+V` (or `Cmd+V`) into the focused playground text box.
- The playground inspects the pasted text against the challenge string using fuzzy string matching (Levenshtein distance > 85%).
- When validated:
  - The border glows emerald green (`#10B981`).
  - A celebratory chime plays.
  - A metric tag appears: *"Transcribed locally in 184ms"*.
  - The `Finish & Launch ->` CTA pulses to invite progression.

---

### STEP 6: Completion & System Tray Minimized State

#### Wireframe
```
+--------------------------------------------------------------------------------+
|                      STEP 6 OF 6: YOU'RE ALL SET!                     [ _ ][ X ]|
+--------------------------------------------------------------------------------+
|                                                                                |
|                             You're Ready to Flow!                              |
|               WhisperFlow is now silently running in the background.           |
|                                                                                |
|         +------------------------------------------------------------+         |
|         |                   [ CELEBRATION BADGE ]                    |         |
|         |                  [✓] Setup 100% Complete                   |         |
|         +------------------------------------------------------------+         |
|                                                                                |
|   QUICK CHEAT SHEET:                                                           |
|   • Speak Anywhere: Hold [ Caps Lock ], speak, and release to paste.           |
|   • Open Settings: Right-click the [W] icon in your system tray or press Ctrl+,|
|   • Toggle Uppercase: Double-tap [ Caps Lock ] quickly anytime.                |
|   • Custom Jargon: Add acronyms & teammate names in Custom Dictionary.         |
|                                                                                |
|   SYSTEM TRAY PREVIEW:                                                         |
|   [Taskbar Icons] ... [ (W) WhisperFlow Active ] [ 19:30 PM ]                  |
|                                                                                |
|                      [   Start Using WhisperFlow   ]                           |
+--------------------------------------------------------------------------------+
```

#### Transition to Background Daemon
1. When the user clicks `Start Using WhisperFlow`:
   - The onboarding window smoothly scales down and fades out towards the system tray notification area (Windows Notification Area / macOS Menu Bar).
   - A native OS balloon notification appears:
     > *"WhisperFlow is running in the background. Press Caps Lock anywhere to dictate."*
   - The application memory profile drops into idle background state (<45MB RAM when waiting).
   - Global keyboard hook remains actively listening on the low-level event loop.

---

## 4. Onboarding Error Handling & Edge Cases

| Step | Potential Error | UX Recovery Flow |
| :--- | :--- | :--- |
| **Step 2: Permissions** | User denies microphone prompt. | Status updates to red badge: `Permission Denied`. Displays animated GIF showing how to enable in Windows Settings, alongside a 1-click button: `Open Microphone Settings`. |
| **Step 3: Model Download** | Internet drops mid-download (socket closed). | Automatically attempts 3 exponential backoff retries. If persistent, displays `Connection Interrupted` card with `[ Resume Download ]` button and alternate mirror CDN dropdown. |
| **Step 3: Hash Failure** | Corrupted download file (SHA-256 mismatch). | Deletes corrupt file from disk immediately. Shows alert: *"Integrity check failed. Re-downloading clean copy..."* and restarts cleanly. |
| **Step 4: Hotkey Collision** | User attempts to bind `Ctrl+C` or `Alt+F4`. | Input field flashes warning: *"This key is reserved by Windows. Please select an alternate key or use Caps Lock."* |
| **Step 5: Playground Silence** | User presses hotkey but says nothing. | Audio level detector notices zero speech; HUD displays gentle shake with tooltip: *"No voice detected. Please check your microphone volume and speak clearly."* |
| **Step 5: Skip Option** | User is in a quiet office and cannot speak right now. | Secondary ghost button: `Skip Test & Finish` allows immediate progression without blocking completion. |
