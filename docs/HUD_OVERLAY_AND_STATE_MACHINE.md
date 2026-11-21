# WhisperFlow Floating HUD Overlay & State Machine Specification

## 1. Overview & Architectural Philosophy

The **Floating Heads-Up Display (HUD)** is the primary visual interface of WhisperFlow during daily operation. Unlike standard software applications that demand a dedicated workspace, the HUD is an ephemeral, ambient, glassmorphic widget that materializes only when invoked, communicates status with zero cognitive burden, and vanishes without leaving a trace.

### Key Architectural Tenets
1. **Zero Window Stealing**: The HUD window is configured with the OS flags `WS_EX_NOACTIVATE` and `WS_EX_TOPMOST` (Windows) or `.nonactivatingPanel` (macOS). It **never steals focus** from the user's active typing context.
2. **Sub-16ms Frame Budget (60fps / 120fps)**: Audio waveform rendering, layout animations, and state transitions are hardware accelerated via GPU shaders (DirectX / Skia / Metal).
3. **Spring-Based Natural Physics**: Dimensions morph fluidly using cubic bezier or mass-spring-damper physics rather than jarring hard-cuts.

---

## 2. Complete State Machine Specification

```mermaid
stateDiagram-v2
    [*] --> Idle

    state Idle {
        [*] --> Hidden : Default Setting
        [*] --> AmbientDot : Micro-indicator Setting
    }

    Idle --> Listening : Hotkey Down / Toggle Trigger
    
    state Listening {
        [*] --> ExpandingPill
        ExpandingPill --> ActiveRecording : Animation Complete (120ms)
        ActiveRecording --> ActiveRecording : Real-time Audio Stream (60fps FFT)
    }

    Listening --> Processing : Hotkey Up / VAD Silence Detection
    Listening --> Cancelled : Esc Tapped / Duration < 250ms

    state Processing {
        [*] --> MorphToCompact
        MorphToCompact --> RunningInference : Shimmer & Quantum Orbit
        RunningInference --> InferenceComplete : Text Stream Received
    }

    Processing --> Pasting : Inference Success (Valid Text)
    Processing --> Error : Inference Failure / Empty Speech

    state Pasting {
        [*] --> GreenFlash
        GreenFlash --> InjectSyntheticKey : Backup -> Clipboard -> Ctrl+V -> Restore
        InjectSyntheticKey --> FadeOut : Timeout (150ms)
    }

    state Error {
        [*] --> RedShakeAnimation
        RedShakeAnimation --> ShowTooltip : Display Cause
        ShowTooltip --> FadeOut : Timeout (1200ms)
    }

    state Cancelled {
        [*] --> CollapseAnimation : Shrink to 0px
        CollapseAnimation --> Idle : Timeout (150ms)
    }

    Pasting --> Idle
    Error --> Idle
    Cancelled --> Idle
```

---

## 3. Visual States & Design Token Specifications

### 3.1 Design System & Color Tokens

```css
:root {
  /* Surfaces */
  --hud-bg-surface: rgba(18, 20, 29, 0.75);
  --hud-border-idle: rgba(255, 255, 255, 0.12);
  --hud-border-glow-cyan: rgba(56, 189, 248, 0.60);
  --hud-border-glow-violet: rgba(168, 85, 247, 0.60);
  --hud-backdrop-blur: 24px;
  
  /* Accents */
  --hud-recording-red: #EF4444;
  --hud-success-emerald: #10B981;
  --hud-warning-amber: #F59E0B;
  --hud-error-rose: #F43F5E;
  --hud-accent-blue: #3B82F6;

  /* Typography */
  --hud-font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "Inter", sans-serif;
  --hud-font-mono: "JetBrains Mono", "SF Mono", "Consolas", monospace;
  --hud-text-primary: #FFFFFF;
  --hud-text-secondary: rgba(255, 255, 255, 0.70);
  --hud-text-muted: rgba(255, 255, 255, 0.45);
}
```

---

### 3.2 State-by-State Wireframe & Geometry

#### STATE 1: Idle
- **Visual**: Default is completely invisible (opacity: `0.0`, hidden from compositor). Optional setting: 6px circular semi-translucent dot anchored in taskbar corner.
- **CPU / GPU Cost**: 0% GPU, 0% CPU. Event listener in low-level OS thread.

#### STATE 2: Listening / Recording
```
+---------------------------------------------------------------------------------+
|  [●] REC   | | | | | | | | | | | | | | | | | | | | | | | |           00:04.2    |
+---------------------------------------------------------------------------------+
```
- **Geometry**:
  - Width: `340px` (expands smoothly from `60px`).
  - Height: `44px`.
  - Border Radius: `22px` (Pill shape).
  - Background: Glassmorphic dark blur with subtle outer border: `1px solid rgba(255, 255, 255, 0.14)`.
  - Box Shadow: `0 8px 32px 0 rgba(0, 0, 0, 0.37)`.
- **Sub-components**:
  1. **Recording Indicator**: 8px circular indicator with CSS pulse keyframe (`scale(1.0)` to `scale(1.3)` every 800ms) colored `--hud-recording-red`.
  2. **Waveform Bar Visualizer**:
     - 24 vertical bars, width: `3px`, gap: `2px`, border-radius: `1.5px`.
     - Idle bar height: `4px`.
     - Dynamic speech reactive height: `4px` to `26px`.
     - Color: Gradient from Cyan (`#38BDF8`) to Violet (`#A855F7`).
  3. **Elapsed Timer**:
     - Right-aligned monospace timer (`00:04.2`).
     - Font size: `12px`, color: `--hud-text-secondary`.
- **Sound Trigger**: Plays `sound_record_start.wav` (40ms upward chirp).

#### STATE 3: Processing / Transcribing
```
+--------------------------------------------------------------------+
|     ● ● ●   Transcribing... (Local Turbo)                          |
+--------------------------------------------------------------------+
```
- **Geometry**:
  - Width: Morphs down to `220px` via spring animation (damping ratio: 0.75, stiffness: 220).
  - Height: `40px`.
  - Border Radius: `20px`.
  - Border: Animated shimmering gradient border rotating around the perimeter (linear gradient: `#38BDF8`, `#A855F7`, `#EC4899`, `#38BDF8`).
- **Sub-components**:
  1. **Orbital Quantum Dots**: Three 4px dots bouncing in sequential sine-wave phase.
  2. **Status Label**: "Transcribing..." with current active model badge in muted text ("Local Turbo").
- **Sound Trigger**: Plays `sound_process_start.wav` (35ms soft swoosh).

#### STATE 4: Pasting / Success
```
+--------------------------------------------------------------------+
|     [✓]  Done (14 words pasted)                                    |
+--------------------------------------------------------------------+
```
- **Geometry**:
  - Width: `210px`.
  - Height: `40px`.
  - Border: `1.5px solid #10B981` (Emerald green).
  - Inner Glow: `box-shadow: inset 0 0 16px rgba(16, 185, 129, 0.25)`.
- **Sub-components**:
  1. **Animated Checkmark**: SVG path drawn using stroke-dashoffset animation over 120ms.
  2. **Metric Summary**: Number of words injected.
- **Sound Trigger**: Plays `sound_paste_success.wav` (25ms wooden droplet pop).
- **Auto-Dismiss**: Holds for 250ms, then fades to opacity `0.0` over 120ms.

#### STATE 5: Error / Warning
```
+--------------------------------------------------------------------+
|  [!] Audio Too Quiet - No Speech Detected                          |
+--------------------------------------------------------------------+
```
- **Geometry**:
  - Width: `280px`.
  - Height: `40px`.
  - Border: `1.5px solid #F43F5E` (Rose red).
- **Physics Motion**: Horizontal damping shake:
  - `t=0ms: translateX(-8px)`
  - `t=100ms: translateX(8px)`
  - `t=200ms: translateX(-4px)`
  - `t=300ms: translateX(4px)`
  - `t=400ms: translateX(0px)`
- **Sound Trigger**: Plays `sound_error_bump.wav` (60ms double bump).
- **Auto-Dismiss**: Fades out after 1200ms.

---

## 4. Real-time Audio Waveform Visualizer Pipeline

The waveform in the recording state is not random pseudo-animation; it is mathematically derived from the real-time audio input stream.

```mermaid
flowchart LR
    Mic[16kHz PCM Audio Stream] --> Slice[50ms Audio Slice]
    Slice --> Window[Hann Window Function]
    Window --> FFT[Real FFT Algorithm]
    FFT --> Bands[24 Logarithmic Frequency Bands: 80Hz - 6000Hz]
    Bands --> DynamicGain[Automatic Gain Normalization AGC]
    DynamicGain --> Smooth[Exponential Decay Smoothing EMA]
    Smooth --> Render[60fps Canvas / Skia Bar Heights]
```

### 4.1 Mathematical Formulation for Bar Heights

1. **Logarithmic Frequency Binning**:
   Human speech concentrates acoustic energy between 100Hz and 4000Hz. We calculate center frequencies $f_k$ for $k \in [0, 23]$:
   $$f_k = f_{\min} \cdot \left(\frac{f_{\max}}{f_{\min}}\right)^{\frac{k}{N-1}}$$
   Where $f_{\min} = 80\,\text{Hz}$, $f_{\max} = 6500\,\text{Hz}$, and $N = 24$.

2. **Energy Normalization & Compression**:
   Audio amplitude is converted to logarithmic decibels and normalized to $[0.0, 1.0]$:
   $$E_k = \text{clamp}\left(\frac{20 \log_{10}(A_k) - \text{dB}_{\min}}{\text{dB}_{\max} - \text{dB}_{\min}},\, 0.0,\, 1.0\right)$$
   Where $\text{dB}_{\min} = -60\,\text{dB}$ and $\text{dB}_{\max} = -6\,\text{dB}$.

3. **Attack & Decay Smoothing (Exponential Moving Average)**:
   To prevent jittery, flickering bars, the visualizer applies fast attack and slow exponential decay:
   $$H_k(t) = \begin{cases} 
      \alpha_{\text{attack}} E_k + (1 - \alpha_{\text{attack}}) H_k(t-1), & \text{if } E_k > H_k(t-1) \\
      \alpha_{\text{decay}} E_k + (1 - \alpha_{\text{decay}}) H_k(t-1), & \text{if } E_k \le H_k(t-1)
   \end{cases}$$
   Where $\alpha_{\text{attack}} = 0.85$ (instant snap upward) and $\alpha_{\text{decay}} = 0.20$ (smooth liquid drop).

4. **Final Pixel Height**:
   $$\text{Height}_k = \text{Height}_{\min} + H_k(t) \cdot (\text{Height}_{\max} - \text{Height}_{\min})$$
   $$\text{Height}_k = 4\text{px} + H_k(t) \cdot 22\text{px}$$

---

## 5. Caret Tracking & Screen Placement Engine

A major differentiator of Wispr Flow is its contextual positioning: the HUD docks directly adjacent to where the user is typing, rather than remaining stuck in a fixed corner.

```
+---------------------------------------------------------------------------------+
|                               CARET POSITIONING ALGORITHM                       |
+---------------------------------------------------------------------------------+
|                                                                                 |
|  Active Application Text Area:                                                  |
|  Dear team, please find attached the quarter report                             |
|                                                    | <--- Active Caret (x, y)   |
|                                                                                 |
|         +---------------------------------------------------------------+       |
|         |  [●] REC   |||||||||||||||||||||||||||||||         00:03.1    |       |
|         +---------------------------------------------------------------+       |
|         (HUD docks 12px below caret; shifts 12px above if near screen bottom)   |
|                                                                                 |
+---------------------------------------------------------------------------------+
```

### 5.1 Multi-OS Caret Retrieval Protocol

#### Windows Caret Detection Routine:
1. **Tier 1 (Win32 GUI Thread Info)**:
   ```c
   GUITHREADINFO gti = { sizeof(GUITHREADINFO) };
   HWND foregroundHwnd = GetForegroundWindow();
   DWORD threadId = GetWindowThreadProcessId(foregroundHwnd, NULL);
   if (GetGUIThreadInfo(threadId, &gti) && gti.hwndCaret != NULL) {
       POINT pt = { gti.rcCaret.left, gti.rcCaret.bottom };
       ClientToScreen(gti.hwndCaret, &pt);
       // Return (pt.x, pt.y)
   }
   ```
2. **Tier 2 (Windows UIAutomation Fallback)**:
   - If `rcCaret` is empty (e.g., in Chromium browsers, VS Code, or Electron apps), query `IUIAutomation::GetFocusedElement()`.
   - Query `UIA_TextPatternId` or `UIA_TextChildPatternId` to retrieve `GetSelection()`.
   - Call `GetBoundingRectangles()` on the active selection text range.
3. **Tier 3 (Fixed Screen Center Fallback)**:
   - If application renders with custom non-accessible buffers (e.g. video games, legacy Java Swing without accessibility bridges), place HUD at:
     $$\text{Pos}_X = \text{Monitor.Left} + \frac{\text{Monitor.Width} - \text{HUD.Width}}{2}$$
     $$\text{Pos}_Y = \text{Monitor.Bottom} - \text{HUD.Height} - 60\,\text{px}$$

---

## 6. Sound Design & Micro-Acoustics Specification

WhisperFlow packages an ultra-compact embedded soundbank (uncompressed 48kHz 16-bit PCM wav files embedded into the binary):

| Cue Name | Trigger Event | Acoustic Profile | Synthesizer Parameters | Perceived Emotion |
| :--- | :--- | :--- | :--- | :--- |
| `sound_record_start.wav` | Hotkey Down | Upward chirp | Sine wave 440Hz -> 880Hz, 38ms duration, exponential decay | Crisp, alert, attentive |
| `sound_process_start.wav` | Hotkey Up | Soft whoosh | White noise with bandpass filter sweeping 2kHz -> 800Hz, 35ms duration | Fluid, transitional |
| `sound_paste_success.wav`| Text Injected | Wooden droplet | Harmonic marimba strike at 1200Hz, 25ms duration | Satisfying, tactile, done |
| `sound_error_bump.wav`   | Empty / Failure | Double thud | Damped square wave at 110Hz -> 90Hz (x2), 65ms duration | Gentle, informative |

*All sounds are rendered through a dedicated non-blocking thread using platform native audio drivers (WASAPI on Windows, AVAudioEngine on macOS) with latency < 5ms.*
