# yap Frontend Design Specification
## Visual Identity, Kinetic Fluidity & The Obsidian Glass Design System

---

## 1. Design Philosophy: Intentional, Calm & Weightless

Following the **`frontend-design`** principles, yap avoids the telltale signs of generic "AI slop" (overused purple-to-cyan gradient cards, heavy drop-shadows, and template typography). Instead, the interface is modeled after the authentic, acclaimed **Yap** desktop design language:

```
+─────────────────────────────────────────────────────────────────────────────+
|                         yap DESIGN PILLARS                          |
|                                                                             |
|  1. Ambient Weightlessness   Floats unobtrusively above user workflows      |
|  2. Signature Warmth         Liquid Amber (#FFA024) to Gold (#FFD467)       |
|  3. Micro-Interaction Polish Spring morphing, tactile keycaps (<kbd>)       |
|  4. Strict Restraint         Zero visual noise during deep work             |
+─────────────────────────────────────────────────────────────────────────────+
```

---

## 2. Color System & Design Tokens

yap's palette is grounded in **Obsidian Glass** with high-contrast, organic warmth:

| Token Name | Value | Role in Interface |
| :--- | :--- | :--- |
| `--wf-obsidian` | `#0B0C10` | Base dark canvas and modal backdrop |
| `--wf-bg-pill` | `rgba(22, 23, 30, 0.90)` | Floating HUD capsule backdrop |
| `--wf-amber-primary`| `#FFA024` | **Yap Signature Amber** (Active voice pulse, accents) |
| `--wf-amber-light` | `#FFD467` | Champagne Gold highlight for waveform crests |
| `--wf-amber-glow` | `rgba(255, 160, 36, 0.35)` | Ambient listening aura |
| `--wf-twilight` | `#A394C7` | Polishing state and secondary metadata |
| `--wf-emerald` | `#4FBF78` | Caret insertion confirmation and successful status |
| `--wf-coral` | `#F87171` | Micro-error guidance and mic disconnected warning |
| `--wf-border-idle` | `rgba(255, 255, 255, 0.08)` | Delicate hairline border |
| `--wf-border-hover`| `rgba(255, 255, 255, 0.16)` | Interactive hover boundary |

---

## 3. Typography Hierarchy

Yap’s typographic identity combines humanist geometric curves with technical clarity:

1. **Primary Interface Font — Figtree (`font-sans`):**
   - Clean, geometric, humanist sans-serif.
   - Letter-spacing: `-0.015em` on headings, `0.005em` on micro-copy.
   - Optical weights: `400` (Regular), `500` (Medium), `600` (SemiBold).
2. **Keyboard Keys & Telemetry — JetBrains Mono (`font-mono`):**
   - Fixed-pitch typography for shortcuts (`<kbd className="wf-kbd">Caps Lock</kbd>`) and live timers (`0:03`).
3. **Tactile `<kbd>` Keycap Anatomy:**
   - Subtle 3D depth with a 1px top highlight, 2px bottom border, and soft drop shadow to mimic a physical laptop keyboard key.

---

## 4. The Floating Pill HUD: State Machine & Kinetic Morphing

The primary HUD capsule (`ui/src/components/hud/FloatingHudPill.tsx`) floats above all applications without stealing OS focus (`WS_EX_NOACTIVATE`).

### 4.1 State Morphing Sequence

```mermaid
stateDiagram-v2
    [*] --> Idle: App Boot
    Idle --> Listening: Push-to-Talk (Hold >250ms)
    Listening --> Polishing: Release Key (KeyUp)
    Polishing --> Inserted: Transcription Finalized
    Inserted --> Idle: 600ms Decay Fade
    Listening --> Error: Audio Dropout / No Mic
    Error --> Idle: Timeout / Esc
```

#### 1. Idle (Resting State)
- Width: `250px`
- Content: Glowing amber status dot + `Hold` + `<kbd className="wf-kbd">Caps Lock</kbd>` + `to talk` + Active Mode Badge (`✦ Auto-Polish`).

#### 2. Listening (Active Speech)
- Width: Morphs smoothly to `340px` via `cubic-bezier(0.16, 1, 0.3, 1)`.
- Content: Pulsing red recording dot with concentric ripple ring + 60 FPS Canvas Waveform + Monospace Timer (`0:02`) + Target App badge (`VS Code`).

#### 3. Polishing (Processing Speech)
- Content: Shimmering gold sheen text (`"Polishing speech..."`) + spinning twilight loader.

#### 4. Inserted (Success)
- Content: Soft emerald checkmark (`#4FBF78`) + `"Inserted into <TargetApp>"`.

---

## 5. The Companion App: yap Hub

Clicking the settings gear or double-tapping the tray opens the **yap Hub** (`ui/src/components/hub/YapStudio.tsx`):
- **Dictation History:** Real-time log of prior dictations, character counts, elapsed duration, target application, and one-click clipboard copy.
- **Snippets & Vocabulary:** User-defined expansions (e.g. spoken `"my email"` expands to real email, technical keywords like `Next.js`, `Kubernetes`).
- **Tone & Styles:** One-click switching between Auto-Polish, Developer / Code mode, Executive Formal, and Raw verbatim.
- **Hotkeys & Privacy:** Configuration of Push-to-Talk thresholds (250ms), audio pre-roll buffer (250ms), and UI Automation password field exclusion.

---

## 6. Real-Time Waveform Engine (`DynamicWaveformCanvas.tsx`)

- **Rendering Frequency:** Exactly 60 FPS (capped to display refresh rate).
- **Zero Idle Overhead:** Animation frame loop is completely dismantled (`cancelAnimationFrame`) when `isRecording === false`, resulting in **0.0% CPU and GPU utilization during idle**.
- **Acoustic Palette:** 12 rounded vertical bars rendered with dynamic linear gradients (`#FFD467` -> `#FFA024` -> `#E68A00`) with exponential moving average (EMA) smoothing for natural acoustic bounce.
