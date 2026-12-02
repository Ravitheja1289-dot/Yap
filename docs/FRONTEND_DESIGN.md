# Yap Frontend Design Specification
## Precision Acoustic Instrument Aesthetic — Obsidian Ink, Paper Mist & Signal Mint

---

## 1. Design Philosophy: Calm Hardware Precision

Following the **`frontend-design`** principles, Yap avoids generic SaaS card templates, rainbow gradient badges, tracked ALL-CAPS eyebrow labels, and unnecessary decorative blurs. Instead, every surface — the floating HUD overlay, Yap Studio, Yap Hub, and Onboarding Wizard — speaks one cohesive hardware-inspired visual language modeled after precision audio tools:

- **Focused Signal Accent:** One deliberate voice accent (**Signal Mint**: `#2DD4BF` in dark mode, `#0D9488` in light mode) shared across Yap's waveform icon, engine readiness dot, active navigation indicator, and live recording status.
- **Hairline Hierarchy:** Surfaces rely on crisp 1px borders (`#1F222A` dark / `#E2E3DF` light) rather than heavy multi-layer drop shadows.
- **Zero-Blocking Offline Typography:** Native Windows ClearType sans (`Segoe UI Variable`, `Inter`, system-ui) paired with dedicated tabular monospace (`Cascadia Code`, `JetBrains Mono`) so latency metrics (`ms`), WPM, model sizes, and recording timers align without jitter (`font-variant-numeric: tabular-nums`).
- **Accessibility & Motion Restraint:** Visible `:focus-visible` Signal Mint rings on every interactive element, contrast-safe light & dark themes, and full `@media (prefers-reduced-motion: reduce)` support.

---

## 2. Color System & Design Tokens (`glassmorphism.css` & `tailwind.config.js`)

| Token Name | Dark (`Obsidian Ink`) | Light (`Paper Mist`) | Role in Interface |
| :--- | :--- | :--- | :--- |
| `--yap-bg` | `#090A0D` | `#F5F5F3` | Primary application canvas |
| `--yap-sidebar` | `#0D0F13` | `#FFFFFF` | Navigation rail & modal footer |
| `--yap-card` | `#121419` | `#FFFFFF` | Studio Graphite elevated surface |
| `--yap-card-hover` | `#191C23` | `#EBECE8` | Hover & active list item fill |
| `--yap-border` | `#1F222A` | `#E2E3DF` | Crisp hairline borders & dividers |
| `--yap-text` | `#F4F5F7` | `#111317` | Primary foreground typography |
| `--yap-text-muted` | `#9CA3AF` | `#52555E` | Secondary metadata & descriptions |
| `--yap-accent` | `#2DD4BF` | `#0D9488` | **Signal Mint** voice & active accent |
| `--yap-accent-soft` | `rgba(45, 212, 191, 0.12)` | `rgba(13, 148, 136, 0.10)` | Subtle accent pill fill |
| `--yap-danger` | `#EF4444` | `#EF4444` | Record Ember & destructive confirm |

---

## 3. Floating HUD Widget (`FloatingHudPill.tsx` & `DotMatrixWaveform.tsx`)

The primary overlay floats unobtrusively at the bottom-center of the active monitor without stealing keyboard focus (`WS_EX_NOACTIVATE` + `WM_MOUSEACTIVATE` -> `MA_NOACTIVATE`):

```text
  Resting:   [ 🎙 ]
  Hovered:   [ 🎙 ]  ( ⊚ 🟢 )  ( ✻ )
  Listening: [ 🔴  ••••••••••••••••••••••••  0:04  ✨ Auto Polish ]
```

1. **Resting Capsule (`IDLE`):** Compact solid-black oblong pill with a white microphone glyph.
2. **Hover Reveal:** Smooth spring expansion (`cubic-bezier(0.16, 1, 0.3, 1)`) revealing the concentric status/record ring (with glowing Signal Mint ready indicator) and the Studio/Mode action button.
3. **Active Recording (`LISTENING`):** Expands smoothly to house the 60 FPS `DotMatrixWaveform` canvas, pulsing Record Ember stop control, `tabular-nums` digital timer, and quick mode switcher (`Auto Polish`, `Code`, `Formal`, `Raw`).

---

## 4. Real-Time Waveform & Bundle Performance

- **Precomputed Canvas Lookup Tables (`DotMatrixWaveform.tsx`):** Hann speech envelope weights, bin interpolation indices/fractions, and dot x-coordinates are precomputed into `Float32Array` buffers outside the `requestAnimationFrame` loop; all 24 dots render in a single `ctx.beginPath()` / `ctx.fill()` draw call.
- **Visibility Gating & Audio Frame Bypass:** Animations cancel automatically when `document.hidden` is true, and `AUDIO_FRAME` IPC updates bypass React reconciliation (`hudStateMachine.subscribeAudioFrame`).
- **Code-Split Shell (`App.tsx`, `vite.config.ts`):** `FloatingHudPill` stays in the synchronous entry bundle (~72 kB) while `YapStudio`, `YapHubWindow`, and `OnboardingWizard` load lazily via `React.lazy()` alongside separated vendor chunks (`vendor-react`, `vendor-icons`, `vendor-tauri`), keeping the overlay cold start lean.
- **Memoized Lists & Aggregations:** `TranscriptionList`, `HistoryFeed`, `StatsSidebar`, `YapHubWindow`, and `StudioSubViews` wrap rows in `React.memo` and memoize search filtering, date grouping, and telemetry calculations with `useMemo`.
