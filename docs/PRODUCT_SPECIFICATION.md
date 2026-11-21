# Wispr Flow Clone: Product Architecture & Specification

## 1. Executive Summary & Vision

The **Wispr Flow Clone** (internal codename: **Project WhisperFlow**) is a next-generation, privacy-first, desktop-native voice dictation and transcription assistant for Windows, macOS, and Linux. Built upon local neural speech-to-text inference (OpenAI Whisper / Whisper.cpp / Distil-Whisper) and small on-device or fast cloud LLM post-processing, it delivers an "invisible assistant" experience where voice feels faster, more natural, and more accurate than keyboard typing.

### Core Value Proposition
- **Invisible & Frictionless**: Operates purely in the background. Press a hotkey anywhere across the operating system (IDE, Slack, Word, Terminal, Browser, WhatsApp), speak naturally, release the key, and have cleanly formatted, punctuation-perfect, filler-free text instantly pasted into the active text caret.
- **Sub-500ms Perceived Latency**: Leverages pre-warmed audio ring buffers, dynamic voice activity detection (VAD), speculative streaming transcription, and direct OS input injection.
- **100% Privacy & Local-First**: Complete on-device model execution without sending audio or keystrokes to third-party servers (with optional high-performance cloud toggle for ultra-low-spec hardware).
- **Context-Aware Intelligence**: Strips disfluencies ("um", "uh", "you know"), auto-corrects slips of the tongue, formats code snippets, and dynamically matches the target tone (Slack casual vs. email formal).

---

## 2. Exhaustive Product Teardown of Wispr Flow

Wispr Flow has set a new benchmark in human-computer voice interaction. Understanding its psychological appeal and micro-interaction mechanics is essential to building an exceptional clone.

### 2.1 The Anatomy of "Delight": What Makes Wispr Flow Magical

```
+-------------------------------------------------------------------------+
|                  THE WISPR FLOW DELIGHT FLYWHEEL                        |
|                                                                         |
|      +---------------------+         +---------------------+            |
|      |  Invisible Presence | ------> | Haptic / Acoustic   |            |
|      |  (No clumsy window) |         | Micro-Feedback      |            |
|      +---------------------+         +---------------------+            |
|                 ^                               |                       |
|                 |                               v                       |
|      +---------------------+         +---------------------+            |
|      | Immediate Paste &   | <------ | Fluid Living HUD    |            |
|      | Zero Lag Perception |         | (Real-time wave)    |            |
|      +---------------------+         +---------------------+            |
+-------------------------------------------------------------------------+
```

1. **The "Invisible Assistant" Paradigm**:
   - Unlike legacy dictation tools (Dragon NaturallySpeaking, Apple Dictation window, Windows Speech Recognition), Wispr Flow does not demand dedicated screen real estate.
   - It acts as an ambient OS extension. Users do not "switch to an app"; they simply speak into whatever context they are already working in.
   - Zero cognitive context switching: The window never loses focus; the text caret never changes position.

2. **The Floating Glassmorphic Pill (HUD)**:
   - Dynamic, subtle, floating overlay docked either right above the active caret or anchored at the bottom-center of the screen.
   - Fluid spring physics: Expands smoothly from an ambient dot into a sleek pill when activated, showing real-time acoustic reactive waveform bars.
   - Dynamic width adjustments based on audio amplitude and transcription status.
   - Non-intrusive alpha: Translucent background blur (macOS Vibrancy / Windows Mica/Acrylic) prevents blocking critical text underneath.

3. **Tactile Sound Feedback (Acoustic Engineering)**:
   - Voice interfaces lack physical tactile travel (unlike a mechanical switch). Wispr Flow compensates with carefully tuned, low-latency audio micro-cues:
     - **Activation Chime**: A 40ms, soft upward tonal chirp (440Hz -> 880Hz sine wave with exponential decay) confirming the audio pipeline is recording.
     - **Release / Processing Whoosh**: A 35ms subtle atmospheric swoosh indicating audio capture has ceased and inference is running.
     - **Paste Drop / Pop**: A crisp 25ms wooden droplet sound (`plop`) coinciding exactly with the synthetic `Ctrl+V` paste event.
     - **Cancel / Error Double-Bump**: A 60ms soft low-frequency double thud (120Hz) if speech was too short or an error occurred.

4. **Zero-Lag Perception & Immediate Paste**:
   - High-throughput audio chunking: Starts processing while the user is still speaking (speculative transcription).
   - Instant Clipboard Swap-and-Restore: Backs up user clipboard in <2ms, places transcript into clipboard, fires synthetic `Ctrl+V` (or `Cmd+V`), and restores prior clipboard contents within 15ms.

5. **Disfluency Pruning & Stylistic Adaptation**:
   - Converts conversational speech into written prose.
   - Example Raw Speech: *"Hey uh Sarah can you send me that uh financial deck by like 3pm today question mark wait actually make it 4pm."*
   - Wispr Output: *"Hey Sarah, can you send me that financial deck by 4:00 PM today?"*

---

### 2.2 Core Feature Matrix Comparison

| Feature Capability | Wispr Flow | Legacy Dictation (Apple / Win11) | WhisperFlow Clone (Target Spec) |
| :--- | :--- | :--- | :--- |
| **System Footprint** | Background daemon + HUD | Heavy UI or OS modal | Lightweight Rust/Flutter tray daemon + HUD |
| **Local Inference** | Cloud-first (Cloud Whisper + LLM) | Local / Cloud hybrid | 100% Local (Whisper.cpp / ONNX) + Cloud Fallback |
| **Push-to-Talk Latency** | ~350ms - 800ms (Network dependent) | ~800ms - 1500ms | **< 300ms** (Local Turbo / TensorRT / Metal) |
| **Disfluency Removal** | Advanced (LLM-based) | None (Verbatim) | Multi-tier: Fast Rule-engine + Local SLM (Llama-3.2-1B / Qwen-2.5-0.5B) |
| **Custom Dictionary** | Acronyms, Names, Terms | Basic vocabulary editor | Phonetic sound-alike matching + Regex replace + LLM prompt injection |
| **Snippets & Voice Macros**| Voice triggers (e.g., "/zoom") | None | Macro engine with variable expansion (`{date}`, `{clipboard}`, `{url}`) |
| **Prompt Style Presets** | 4-5 styles | verbiage only | Context-aware presets: Formal, Casual, Bullet Points, Code, Raw Verbatim |
| **Notetaker Mode** | Meeting notes window | None / Voice memos | Continuous recording, speaker diarization, auto-action items |
| **Privacy & Security** | Cloud encrypted | OS proprietary | Zero-telemetry local mode, military-grade on-device storage |

---

## 3. Comprehensive Feature Matrix & System Architecture

```
+---------------------------------------------------------------------------------------+
|                               SYSTEM ARCHITECTURE BLOCK DIAGRAM                       |
+---------------------------------------------------------------------------------------+
|                                                                                       |
|   +-------------------------------------------------------------------------------+   |
|   |                            OS INPUT & HOOK SUBSYSTEM                          |   |
|   |   - Low-Level Keyboard Hook (Push-to-Talk / Toggle Detection)                 |   |
|   |   - Active Window & Caret Coordinates Tracker (UIAutomation / AXUIElement)    |   |
|   |   - Synthetic Key Simulator & Clipboard Multiplexer (SendInput / CGEvent)     |   |
|   +-------------------------------------------------------------------------------+   |
|                                         |                                             |
|                                         v                                             |
|   +-------------------------------------------------------------------------------+   |
|   |                           AUDIO ENGINE & CAPTURE LAYER                        |   |
|   |   - Wasapi / CoreAudio / ALSA Low-Latency Input Stream                        |   |
|   |   - Ring Buffer (Pre-roll 250ms circular audio cache)                         |   |
|   |   - Real-time VAD (Silero VAD / WebRTC VAD)                                    |   |
|   |   - Real-time FFT Visualizer Stream (60fps to HUD)                            |   |
|   +-------------------------------------------------------------------------------+   |
|                                         |                                             |
|                                         v                                             |
|   +-------------------------------------------------------------------------------+   |
|   |                      STT & TRANSCRIPTION PIPELINE                             |   |
|   |   - Model Engine: whisper.cpp / ONNX Runtime DirectML / Apple Metal CoreML    |   |
|   |   - Quantized Weight Packs: Base (75MB), Small (240MB), Large-v3-Turbo (750MB)|   |
|   |   - Speculative Streaming Decoder (Continuous VAD chunking)                   |   |
|   +-------------------------------------------------------------------------------+   |
|                                         |                                             |
|                                         v                                             |
|   +-------------------------------------------------------------------------------+   |
|   |                   INTELLIGENT POST-PROCESSING ENGINE                          |   |
|   |   - Disfluency Filter (Regex + Language Model Grammar Pass)                   |   |
|   |   - Custom Dictionary Phonetic Resolver & Acronym Mapper                      |   |
|   |   - Snippet & Voice Macro Expander (/cal, /zoom, /addr)                       |   |
|   |   - Tone & Formatting Stylizer (Formal, Casual, Bullets, Raw, Code)          |   |
|   +-------------------------------------------------------------------------------+   |
|                                         |                                             |
|                                         v                                             |
|   +-------------------------------------------------------------------------------+   |
|   |                      PRESENTATION & HUD OVERLAY SUBSYSTEM                     |   |
|   |   - Frameless, Click-Through Glassmorphic Floating HUD Window                 |   |
|   |   - Sound FX Dispatcher (Low-latency audio playback)                          |   |
|   |   - Desktop Management Settings & Onboarding GUI                              |   |
|   +-------------------------------------------------------------------------------+   |
|                                                                                       |
+---------------------------------------------------------------------------------------+
```

### 3.1 Feature Specification: Dictation Mode
- **Operation**: Push-to-Talk (Hold Hotkey -> Speak -> Release) or Toggle Mode (Tap Hotkey to start -> Speak -> Tap Hotkey to finish).
- **Audio Pre-roll**: 200ms circular ring buffer captures audio before the key is fully recognized, preventing truncated leading syllables.
- **Post-Roll**: 150ms buffer capture post-release to catch final trailing consonants.
- **Smart Formatting**: Automatic capitalization of sentence beginnings, smart punctuation placement based on vocal cadence and pitch contour, number normalization ("two thousand twenty-six" -> "2026", "five dollars" -> "$5.00").

### 3.2 Feature Specification: Meeting / Notetaker Mode
- **Operation**: Long-form, persistent transcription session.
- **UI Element**: Detachable floating scratchpad or docked sidebar.
- **Speaker Diarization**: Multi-speaker clustering (`Speaker 1`, `Speaker 2`).
- **Live Action Items**: Automatic heuristic parser identifying tasks ("TODO: follow up with Mark on Tuesday") and bulletizing them in real time.
- **Export Formats**: Markdown (.md), Plain Text (.txt), JSON with timestamps and confidence scores.

### 3.3 Feature Specification: Custom Dictionary
- **Problem**: Speech recognition frequently fails on domain-specific acronyms, unusual names, and internal company jargon (e.g., "Kubernetes", "Supabase", "Wispr", "SaaS", "PostgreSQL", "CRDT").
- **Solution**: Multi-layered injection:
  1. **Whisper Initial Prompt Injection**: Inject the top 50 most frequently used custom terms into the Whisper model's `initial_prompt` token context window.
  2. **Phonetic Sound-Alike Matching**: Double Metaphone / Levenshtein distance post-pass mapping phonetically ambiguous tokens (e.g., "Super base" -> "Supabase", "See sequel" -> "SQL").
  3. **Case-Preserving Replacement**: Custom casing rules (e.g., "macOS", "gRPC", "Next.js").

### 3.4 Feature Specification: Snippets & Voice Macros
- **Voice Macro Triggers**: Spoken keywords configured to expand into rich templates.
- **Examples**:
  - *"Insert my zoom"* -> `https://zoom.us/j/9876543210`
  - *"Insert calendar link"* -> `https://cal.com/ravitheja/30min`
  - *"Bug report template"* ->
    ```markdown
    ### Bug Description:
    ### Steps to Reproduce:
    1.
    2.
    ### Expected Behavior:
    ### Actual Behavior:
    ```
- **Dynamic Variables**: Supports dynamic tag resolution:
  - `{date}` -> Current date (e.g., `2026-11-21`)
  - `{time}` -> Current time (e.g., `19:15`)
  - `{clipboard}` -> Inserts current clipboard contents
  - `{cursor}` -> Places text caret at specific location after paste

### 3.5 Feature Specification: Prompt Style Presets
Users can toggle or configure active prompt transformation presets:
1. **Formal Business**: Polished corporate tone, eliminates slang, expands contractions ("don't" -> "do not"), structures coherent paragraphs.
2. **Casual Slack**: Conversational, keeps contractions, natural punctuation, retains friendly cadence.
3. **Bullet Points**: Automatically converts spoken stream of thoughts into a structured markdown unordered list.
4. **Code / Identifier Mode**: Converts spoken text into programmatic identifiers:
   - *"get user profile by id"* -> `getUserProfileById` (camelCase) or `get_user_profile_by_id` (snake_case).
5. **Raw Verbatim**: Zero AI filtering; outputs exact phonemes and words including fillers ("um", "ah") for legal, medical, or verbatim transcription requirements.

---

## 4. End-to-End Onboarding Flow Specification

The onboarding experience is the make-or-break moment for desktop voice apps. It must turn an inquisitive user into a high-conviction daily active user in **under 90 seconds**.

### 4.1 Onboarding Architecture: 6-Step Progressive Wizard

```
+-------------------------------------------------------------------------------------------------------------+
|                                        6-STEP ONBOARDING WIZARD FLOW                                        |
+-------------------------------------------------------------------------------------------------------------+
|                                                                                                             |
|  [Step 1: Welcome]  -->  [Step 2: Permissions]  -->  [Step 3: Model Setup]  -->  [Step 4: Hotkey Config]      |
|  - Value Prop           - Mic Permission             - Fast / Balanced / Turbo    - Push-to-Talk vs Toggle  |
|  - Animated Hero Demo   - Accessibility / Input      - Progress & SHA-256 Hash    - Hotkey Picker (CapsLk)  |
|                                                                                             |               |
|                                                                                             v               |
|  [Step 6: Finish & Tray] <--------------------------------------------- [Step 5: Interactive Playground]    |
|  - Tray Icon Docking                                                    - Live Audio Reactive HUD Test      |
|  - Background Daemon Affirmation                                        - Voice Test: "Hello world, um..."  |
|  - Quick Cheat Sheet Card                                               - Real-time Clean Paste Demo        |
|                                                                                                             |
+-------------------------------------------------------------------------------------------------------------+
```

### 4.2 Step-by-Step Technical & UX Specification

#### Step 1: Welcome & Value Proposition
- **Headline**: *"Type at the speed of thought."*
- **Subheadline**: *"Speak naturally anywhere on your computer. WhisperFlow cleans your words, removes filler sounds, and pastes the result instantly."*
- **Visuals**:
  - Looping vector micro-animation of the floating HUD expanding, transcribing, and injecting text into an IDE and Slack window.
  - Three value badge cards:
    - ⚡ **3x Faster Than Typing**: Average human types 40 WPM, speaks at 150 WPM.
    - 🔒 **100% On-Device & Private**: No audio ever leaves your computer.
    - 🌐 **Works in Every App**: Discord, Slack, VS Code, Google Docs, Notion, Word.
- **CTA Button**: `Get Started [Enter ->]`

#### Step 2: System Permissions Check
- **Windows Requirements**:
  1. Microphone Access (`Windows Privacy Settings -> Microphone -> Allow desktop apps`).
  2. Synthetic Input Capability (`SendInput` API access, no administrator prompt needed in user mode, UIAccess manifest for elevated windows).
- **macOS Requirements**:
  1. Microphone Permission (`AVCaptureDevice authorizationStatus`).
  2. Accessibility Permission (`AXIsProcessTrustedWithOptions`).
- **UI Component**: Interactive checklist with live reactive status pingers:
  ```
  +------------------------------------------------------------------------+
  |  [OK] Microphone Access .............................. [ GRANTED ]   |
  |       Standard audio input driver detected (Realtek / USB Mic)         |
  |                                                                        |
  |  [!]  Accessibility / Input Simulation ............... [ GRANT ACCESS ]|
  |       Required to paste transcribed text directly at your cursor       |
  +------------------------------------------------------------------------+
  ```
- **Permission Escalation Flow**: Clicking `Grant Access` deep-links directly to the OS Settings page (`ms-settings:privacy-microphone` on Windows; `x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility` on macOS).
- **Live Polling**: Background thread checks permission state every 500ms; automatically advances when both green checkmarks illuminate.

#### Step 3: Model Setup & Local Download
- **Model Tiers**:
  1. **Fast (Base)**: ~75 MB download, 160MB VRAM/RAM. Perfect for older laptops, ultra-fast response (<150ms).
  2. **Balanced (Small)** *(Recommended)*: ~240 MB download, 450MB VRAM/RAM. Sweet spot between accuracy and latency (~250ms).
  3. **High-Accuracy (Large-v3-Turbo / Distil-Whisper)**: ~750 MB download, 1.2GB VRAM/RAM. Professional grade, handles heavy accents and background noise (~400ms).
- **Download Pipeline**:
  - Chunked HTTP/HTTPS streaming with resume capability.
  - Live animated progress bar with instantaneous download speed (MB/s), ETA (seconds remaining), and downloaded bytes.
  - Cryptographic SHA-256 integrity verification against hardcoded public hashes to prevent corrupted weights or supply chain tampering.
  - Post-download initialization benchmark: Loads model weights into memory and runs a dummy 0.5s audio slice through the inference engine to warm up GPU/NPU/CPU caches.

#### Step 4: Hotkey Selection & Configuration
- **Interaction Model Toggle**:
  - `[x] Push-to-Talk (Recommended)`: Hold down key while speaking, release when done.
  - `[ ] Toggle Mode`: Tap once to start recording, tap again to finish.
- **Preset Hotkey Selector**:
  - `Caps Lock` *(Recommended - replaces rarely used key; double-tap still enables normal caps lock)*.
  - `Fn` (macOS / Modern Windows laptops).
  - `Ctrl + Space` / `Cmd + Shift + Space`.
  - `Right Alt / Option`.
  - `Custom Combination` (Interactive recorder box: user presses keys).
- **Collision Detection**: If the user selects a globally bound hotkey (e.g., `Ctrl+C`, `Cmd+Space`), the app displays an inline warning: *"Conflict with Spotlight / OS shortcut. Please select another key."*

#### Step 5: Interactive Dictation Playground
This is the **"Aha! Moment"** sandbox:
- **Challenge Prompt**:
  > *"Let's test your setup! Hold down your chosen hotkey (**[ Caps Lock ]**) and say the following phrase out loud:"*
  >
  > **"Hello world, um let me see if this works, right now."**
- **Live Reactive Sandbox**:
  - As the user presses and holds `Caps Lock`, the floating HUD pill slides in smoothly right above the sandbox input box.
  - The live waveform oscillates in real time responding to user speech.
  - When the user releases `Caps Lock`:
    - The HUD morphs into the glowing "Transcribing..." spinner for ~200ms.
    - Sound effect plays: crisp `pop`.
    - The cleaned text magically types into the input box:
      `"Hello world, let me see if this works right now."`
    - Notice that `"um"` has been cleanly pruned, and punctuation has been properly placed.
  - Celebratory micro-interaction: Confetti explosion or green radiant pulse around the input field with a metric counter: *"Transcribed in 238ms - 100% on-device"*.

#### Step 6: Completion & System Tray Minimized State
- **Celebration Screen**: *"You're ready to flow!"*
- **Key Takeaways Display**:
  - `[ Caps Lock ]` anywhere on your computer.
  - `Right-click` tray icon for Settings & Dictionary.
  - `Double-click Caps Lock` if you ever need real uppercase typing.
- **Dismiss Action**: Clicking `Start Using WhisperFlow` smoothly minimizes the onboarding window into the system tray with an OS notification: *"WhisperFlow is active in your system tray. Press Caps Lock anytime to speak."*

---

## 5. Full Application State Machine & HUD Overlay States

The floating HUD overlay is the sole visual touchpoint during normal operation. It must be responsive, aesthetically pristine, and mathematically predictable.

### 5.1 Comprehensive HUD Overlay State Machine

```mermaid
stateDiagram-v2
    [*] --> Idle

    Idle --> Listening : Hotkey Pressed (Hold) / Toggle Tap
    Listening --> Processing : Hotkey Released / VAD Silence
    Listening --> Cancelled : Esc Pressed / Audio Duration < 250ms

    Processing --> Pasting : Inference Complete & Valid Text
    Processing --> Error : Model Failure / No Speech Detected

    Pasting --> Idle : Keystroke Injected & Clipboard Restored (150ms timeout)
    Error --> Idle : Shake Animation Completed (1200ms timeout)
    Cancelled --> Idle : HUD Slide-out Collapse (150ms timeout)
```

### 5.2 Detailed State Specifications

```
+------------------------------------------------------------------------------------+
|                               HUD OVERLAY VISUAL STATES                            |
+------------------------------------------------------------------------------------+
|                                                                                    |
|  1. IDLE STATE:                                                                    |
|     (Hidden by default, or subtle 6px circular ambient micro-dot in screen corner) |
|                                                                                    |
|  2. LISTENING / RECORDING STATE:                                                   |
|     +------------------------------------------------------------------------+     |
|     |  (o) REC   | | | | | | | | | | | | | | | | | | | | | |      00:03.4    |     |
|     +------------------------------------------------------------------------+     |
|     - Glassmorphic translucent pill (320px x 44px, border-radius: 22px)            |
|     - Pulsing red recording dot                                                    |
|     - 24-channel dynamic FFT audio waveform bars (reactive height 4px to 28px)     |
|     - Live elapsed timer in monospace font                                         |
|                                                                                    |
|  3. PROCESSING / TRANSCRIBING STATE:                                               |
|     +------------------------------------------------------------------------+     |
|     |    * * * Transcribing... (Local Turbo)                                 |     |
|     +------------------------------------------------------------------------+     |
|     - Compact pill morphs to 220px x 40px                                          |
|     - Indeterminate glowing aurora border (cyan/violet gradient cycle)            |
|     - Three orbiting quantum loading dots                                          |
|                                                                                    |
|  4. PASTING / SUCCESS STATE:                                                       |
|     +------------------------------------------------------------------------+     |
|     |    [✓] Done (18 words injected)                                        |     |
|     +------------------------------------------------------------------------+     |
|     - Pill flashes subtle emerald green glow (accent: #10B981)                     |
|     - Animated SVG checkmark drawn with spring scale                               |
|     - Injects text into active application caret                                   |
|     - Fades out after 250ms                                                        |
|                                                                                    |
|  5. ERROR / WARNING STATE:                                                         |
|     +------------------------------------------------------------------------+     |
|     |    [!] No speech detected (Audio too quiet)                            |     |
|     +------------------------------------------------------------------------+     |
|     - Horizontal shake animation (damping spring, 3 oscillations over 400ms)       |
|     - Amber/Red border (#EF4444) with descriptive micro-tooltip                    |
|     - Double-bump audio tone                                                       |
|                                                                                    |
+------------------------------------------------------------------------------------+
```

### 5.3 HUD Positioning & Geometry Engine
1. **Caret-Attached Mode (Default)**:
   - Queries OS accessibility APIs (`GetGUIThreadInfo` / `UIAutomation` on Windows, `AXUIElementCopyAttributeValue` for `kAXFocusedUIElementAttribute` on macOS) to retrieve exact bounding box `(x, y)` of the active text caret.
   - Places the HUD centered **12px above** or **12px below** the active cursor, preventing obstruction of typed lines.
2. **Fixed Screen Anchor Mode (Fallback)**:
   - If the active application does not expose caret coordinates (e.g., custom OpenGL/DirectX games or legacy Java apps), the HUD docks **bottom-center** (40px above taskbar/dock) on the current active display monitor.
   - Multi-monitor aware: Detects which monitor contains the mouse pointer or focused window handle (`MonitorFromWindow`).

---

## 6. Settings & Management Desktop UI Specification

The Settings window is a modern, standalone desktop dashboard accessible via system tray right-click or global shortcut (`Ctrl + Shift + ,`).

```
+------------------------------------------------------------------------------------+
|  WHISPERFLOW SETTINGS                                                     [ - ][ X ]|
+------------------------------------------------------------------------------------+
|  [Sidebar]       |  [Content Area: General Settings]                               |
|                  |                                                                 |
|  (*) General     |  ACTIVATION HOTKEY                                              |
|  ( ) Audio       |  Mode:   (o) Push-to-Talk       ( ) Toggle On/Off               |
|  ( ) Models      |  Key:    [ Caps Lock                        ] [ Change Key ]     |
|  ( ) Dictionary  |  [v] Suppress native Caps Lock (Double-tap to activate UPPERCASE)|
|  ( ) Snippets    |                                                                 |
|  ( ) Styles      |  SYSTEM & STARTUP                                               |
|  ( ) History     |  [v] Start WhisperFlow automatically on system boot             |
|  ( ) Privacy     |  [v] Minimize to system tray on close                           |
|                  |  [v] Show floating HUD overlay during recording                 |
|                  |                                                                 |
|                  |  HUD POSITIONING                                                |
|                  |  Anchor: [ Follow active text caret (Smart Dock)            v ] |
|                  |                                                                 |
|                  |  AUDIO FEEDBACK & SOUND EFFECTS                                 |
|                  |  Sound Pack: [ Modern Minimal (Wispr)                       v ] |
|                  |  Volume:     [======|==============] 65%   [ Play Test Sound ]  |
+------------------------------------------------------------------------------------+
```

### 6.1 Settings Tab Breakdown

#### Tab 1: General
- **Activation Hotkey**: Push-to-Talk vs Toggle; Hotkey recorder input.
- **Caps Lock Suppression**: Intercepts `WM_KEYDOWN` / `CGEventTap` to prevent accidental toggling of uppercase lock unless double-tapped within 300ms.
- **Startup**: Registry auto-start on Windows (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`), LaunchAgent on macOS.
- **Sound Effects**: Theme selector (Modern Minimal, Mechanical Click, Subdued Chimes, Mute). Volume slider with preview trigger.

#### Tab 2: Audio & Microphone
- **Input Device Selector**: Enumerates all hardware microphones with real-time green VU peak meter.
- **Noise Suppression**:
  - Toggle: `[x] Active Noise Suppression (RNNoise Engine)`.
  - Removes fan noise, mechanical keyboard clicks, and background chatter before passing audio to Whisper.
- **Voice Activity Detection (VAD)**:
  - Algorithm: Silero VAD v4.
  - Sensitivity Slider: Aggressive (cuts off immediately when speech stops) to Lenient (allows 600ms pauses for natural breathers).
  - Maximum Speech Timeout: Automatic cutoff at 60 seconds (configurable) to avoid runaway buffer overflows.

#### Tab 3: Model Engine & Storage
- **Engine Selector**:
  - `whisper.cpp` (Ultra-optimized C++ runtime).
  - `ONNX Runtime` (DirectML GPU acceleration for AMD/Intel/NVIDIA on Windows).
  - `Apple Silicon CoreML` (ANE Neural Engine acceleration for M1/M2/M3/M4).
- **Available Models Table**:

| Model Name | Size | Architecture | Memory (VRAM/RAM) | Inference Speed (RTF) | Status | Action |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Whisper Base** | 75 MB | q5_0 int8 | ~160 MB | 0.05x (Instant) | Downloaded | `[Active]` |
| **Whisper Small** | 240 MB | q5_1 int8 | ~420 MB | 0.12x (Fast) | Downloaded | `[Switch]` |
| **Whisper Large-v3-Turbo** | 750 MB | q8_0 int8 | ~1.1 GB | 0.22x (High Acc) | Available | `[Download]` |
| **Distil-Whisper English** | 380 MB | fp16 | ~650 MB | 0.08x (Ultra-Acc)| Available | `[Download]` |

- **Local Storage Manager**: Displays total disk usage of model weights (e.g., `1.06 GB used`); provides one-click `Clean Cache` button.

#### Tab 4: Custom Dictionary & Phonetics
- **CRUD Table Interface**:

```
+---------------------------------------------------------------------------------------+
| Search terms... [                      ]                  [ + Add New Word / Term ]   |
+---------------------------------------------------------------------------------------+
| Written Word / Term      | Phonetic Sounds Like / Hint    | Case Sensitive | Actions  |
+--------------------------+--------------------------------+----------------+----------+
| Supabase                 | super base, soup a base        | Exact Case     | [Edit][x]|
| Kubernetes               | kuber netties, k8s             | Exact Case     | [Edit][x]|
| gRPC                     | gee r p c                      | Exact Case     | [Edit][x]|
| PostgreSQL               | post gres q l, post gres       | Exact Case     | [Edit][x]|
| Ravitheja                | ravi teja, ravi the ja         | Exact Case     | [Edit][x]|
+---------------------------------------------------------------------------------------+
| [ Import CSV / JSON ]                                            [ Export Backup ]    |
+---------------------------------------------------------------------------------------+
```

#### Tab 5: Snippets & Voice Macros
- **Voice Macro Builder**:
  - Spoken Trigger Phrase: *"schedule call"*
  - Expanded Insertion: *"Thanks for reaching out! You can book a convenient time directly on my calendar here: https://cal.com/ravitheja/30min. Looking forward to our conversation!"*
  - Variable insertion helper buttons: `[ + Today's Date ]`, `[ + Current Time ]`, `[ + Clipboard Contents ]`, `[ + Cursor Marker ]`.

#### Tab 6: Style Presets & AI Post-Processing
- **Style Selector**: Choose default dictation style (Natural Clean, Formal Corporate, Slack Casual, Bullet List, Raw Verbatim).
- **Custom System Prompt**: Advanced power users can customize the SLM prompt rules:
  ```
  Rule 1: Never output conversational replies. Only output cleaned transcription.
  Rule 2: Convert numbers to digits unless starting a sentence.
  Rule 3: Remove filler sounds: um, uh, like, you know.
  ```

#### Tab 7: History & Privacy
- **Chronological History Feed**:
  - Filterable by date, search query, or application origin.
  - Each entry shows: Timestamp, Duration (e.g., `4.2s`), Word Count, Target App (e.g., `Visual Studio Code`), and Cleaned Transcript.
  - Actions per entry: `[ Copy Text ]`, `[ Re-run Style ]`, `[ Delete Entry ]`.
- **Privacy Mode Toggle**:
  - `[x] Incognito / Ephemeral Mode`: Dictation is processed in-memory only and never logged to local database or disk.
  - `[ Clear All History Data ]`: Irrevocably purges local SQLite history database.

---

## 7. Technical Sequence Diagrams & User Journey Maps

### 7.1 Push-to-Talk Lifecycle Sequence Diagram

```mermaid
sequenceDiagram
    autonumber
    actor User
    participant OS as OS Input / Window Mgr
    participant Hook as Low-Level Hook Thread
    participant Audio as Audio Ringbuffer / VAD
    participant HUD as Floating HUD Overlay
    participant Engine as Whisper Inference Engine
    participant Post as Post-Processing (LLM / Dict)
    participant Sim as Synthetic Key Simulator

    User->>OS: Press & Hold Hotkey (e.g., Caps Lock)
    OS->>Hook: Low-level KeyDown Event
    Hook->>HUD: Show Listening State (expand pill)
    Hook->>Audio: Start active slice (drain pre-roll buffer)
    HUD->>User: Play Activation Chime & Render live FFT wave
    
    User->>Audio: Vocal speech: "Draft an email to... um... John"
    Audio->>Audio: Buffer 16kHz PCM samples & run VAD

    User->>OS: Release Hotkey (KeyUp Event)
    OS->>Hook: Low-level KeyUp Event
    Hook->>Audio: Stop recording (flush post-roll buffer)
    Hook->>HUD: Transition to "Processing" State (pulsing glow)
    HUD->>User: Play Release Whoosh sound

    Audio->>Engine: Send 16kHz float32 audio tensor
    Engine->>Engine: Run Whisper.cpp encoder/decoder
    Engine-->>Post: Raw token string: "Draft an email to um John"

    Post->>Post: Apply Custom Dictionary & Prune Disfluency ("um")
    Post-->>Sim: Final clean text: "Draft an email to John"

    Sim->>OS: 1. Backup existing clipboard content
    Sim->>OS: 2. Set clipboard to "Draft an email to John"
    Sim->>OS: 3. Dispatch SendInput: Ctrl+V (or Cmd+V)
    Sim->>OS: 4. Sleep 15ms -> Restore original clipboard content

    Sim->>HUD: Signal Success Event
    HUD->>User: Play Pop Sound & Show Checkmark [✓]
    HUD->>HUD: Fade out & return to Idle
```

### 7.2 Onboarding User Journey Map

```mermaid
journey
    title First-Time User Onboarding Journey
    section Discovery & Launch
      Download installer & launch app: 5: User
      View Welcome screen & value pillars: 5: User
    section System Permissions
      Prompt for Microphone: 4: User, System
      Grant Microphone access: 5: User
      Prompt for Accessibility / Input: 3: User, System
      Navigate OS settings & grant: 4: User
    section Engine Setup
      Select Model (Small recommended): 5: User
      Download 240MB weights with SHA-256 verify: 4: User, System
      Warm up neural engine: 5: System
    section Muscle Memory Calibration
      Select Push-to-Talk Hotkey (Caps Lock): 5: User
      Test speech in Interactive Playground: 5: User
      Experience instant clean paste & filler removal: 5: User
    section Daily Habit
      App docks silently into System Tray: 5: User, System
      User triggers dictation in their favorite app: 5: User
```

---

## 8. Failure Modes, Edge Cases & Recovery Architecture

| Edge Case / Scenario | Root Cause | System Defense & Mitigation Strategy |
| :--- | :--- | :--- |
| **Elevated / Admin Window Active** | User tries to paste into an Administrator terminal (e.g., PowerShell Admin or Task Manager). Standard user-mode app cannot inject keystrokes into elevated windows (UAC UIPI). | Manifest configured with `uiAccess="true"` and digital code signing, OR graceful fallback: copies text to clipboard and flashes HUD tooltip: *"Pasted to clipboard (Press Ctrl+V in Admin window)"*. |
| **Modifier Key Stuck State** | User releases Caps Lock or Ctrl while mouse is clicked outside window, causing the OS hook to miss the `KeyUp` message. | 1. Safety heartbeat timer: If audio exceeds configured max record limit (e.g. 45s), automatically trigger synthetic keyup.<br>2. Hook checks physical hardware key state via `GetAsyncKeyState(VK_CAPITAL)` every 100ms. |
| **Double-Tap Caps Lock Intent** | User actually wants standard uppercase typing (e.g., typing an SQL query or license key). | Intelligent tap detector: If Caps Lock is tapped twice within 300ms without sustained speech, pass standard `VK_CAPITAL` toggle state to the OS, illuminating the keyboard Caps Lock LED. |
| **Sub-300ms Accidental Tap** | User accidentally taps hotkey for a split second. | Minimum audio duration filter: Audio buffers < 250ms are discarded silently without triggering inference or sound effects. |
| **Microphone Disconnected / In Use** | Audio device unplugged mid-recording or locked exclusively by another app. | Catches WASAPI / CoreAudio error stream; HUD instantly shakes with message *"Audio device lost"*; falls back gracefully to default OS communications device. |
| **Clipboard Race Condition** | User had a large image or sensitive password in clipboard prior to dictation. | Thread-safe in-memory clipboard snapshot: Reads clipboard formats (`CF_UNICODETEXT`, `CF_DIB`, `CF_HDROP`), injects text, delays 15ms until target app consumes `WM_PASTE`, then restores prior formats accurately. |

---

## 9. Next Steps & Development Roadmap

1. **Phase 1: Core Engine & Hook Subsystem**
   - High-performance global keyboard hook in Rust / C++ with Flutter Desktop UI bindings.
   - Low-latency WASAPI / CoreAudio streaming with circular ringbuffer.
2. **Phase 2: Local Whisper Inference & VAD Pipeline**
   - Integration of `whisper.cpp` with quantized GGML models.
   - Silero VAD integration for zero-latency speech endpointing.
3. **Phase 3: Floating Glassmorphic HUD & Sound Design**
   - Frameless, always-on-top, click-through HUD overlay with real-time FFT visualizer.
   - Custom low-latency audio micro-cues.
4. **Phase 4: Onboarding Wizard & Management Dashboard**
   - 6-step interactive onboarding flow with live dictation playground.
   - Settings window with custom dictionary, snippets, and model switcher.
