import React, { useEffect, useRef, useState } from 'react';
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  CheckCircle2,
  Cpu,
  Download,
  HardDrive,
  Loader2,
  Mic,
  RefreshCw,
  Sparkles,
  XCircle,
  Zap,
} from 'lucide-react';
import { DynamicWaveformCanvas } from '../hud/DynamicWaveformCanvas';
import {
  hudStateMachine,
  HudContext,
} from '../../state/hudStateMachine';

/**
 * Discrete step identifiers for the 6-stage Yap onboarding flow.
 */
export type OnboardingStep = 1 | 2 | 3 | 4 | 5 | 6;

/**
 * Props accepted by {@link OnboardingWizard}.
 */
export interface OnboardingWizardProps {
  /** Invoked when the user completes onboarding and launches dictation. */
  onComplete: () => void;
}

type HotkeyChoice = 'CapsLock' | 'CtrlSpace';

const IDLE_BANDS: number[] = [0.08, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.08];

const DEFAULT_PRACTICE_TRANSCRIPT =
  'um hello team comma our next sprint sync is confirmed for tomorrow morning at 10:00 am period';

const KBD_KEYCAP_CLASS =
  'inline-flex items-center px-2 py-0.5 rounded-md bg-yap-input-bg border border-yap-border border-b-2 text-[11px] font-mono font-medium text-yap-text';

/**
 * Strips tier bullets and recommendation tags from catalog names.
 */
function formatModelTitle(name: string): string {
  return name.split('•')[0].replace(/\[Recommended\]/gi, '').trim();
}

/**
 * Maps a persisted hotkey setting string back to the wizard's two primary presets.
 */
function inferHotkeyChoice(hotkeySetting: string): HotkeyChoice {
  const lower = hotkeySetting.toLowerCase();
  return lower.includes('ctrl') || lower.includes('space') ? 'CtrlSpace' : 'CapsLock';
}

/**
 * OnboardingWizard - Six-step setup wizard introducing Yap's local-first dictation workflow.
 *
 * Covers value proposition, push-to-talk hotkey binding, WASAPI & Whisper model verification,
 * an interactive Obsidian Acoustic Bay practice sandbox, zero-trust privacy guarantees, and launch.
 */
export const OnboardingWizard: React.FC<OnboardingWizardProps> = ({ onComplete }) => {
  const [context, setContext] = useState<HudContext>(() => hudStateMachine.getContext());
  const [currentStep, setCurrentStep] = useState<OnboardingStep>(1);
  const [selectedHotkey, setSelectedHotkey] = useState<HotkeyChoice>(() =>
    inferHotkeyChoice(hudStateMachine.getContext().settings.hotkey)
  );
  const [selectedModelId, setSelectedModelId] = useState<string>(
    () => hudStateMachine.getContext().activeModelId || 'large-v3-turbo-q5_0'
  );
  const [isTestRecording, setIsTestRecording] = useState<boolean>(false);
  const [practiceInput, setPracticeInput] = useState<string>(DEFAULT_PRACTICE_TRANSCRIPT);
  const [playgroundOutput, setPlaygroundOutput] = useState<string>('');
  const [mockFrequencyBands, setMockFrequencyBands] = useState<number[]>(IDLE_BANDS);

  const practiceTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const waveformIntervalRef = useRef<ReturnType<typeof setInterval> | null>(null);

  const clearPracticeTimers = () => {
    if (practiceTimeoutRef.current) {
      clearTimeout(practiceTimeoutRef.current);
      practiceTimeoutRef.current = null;
    }
    if (waveformIntervalRef.current) {
      clearInterval(waveformIntervalRef.current);
      waveformIntervalRef.current = null;
    }
  };

  useEffect(() => {
    const unsubscribe = hudStateMachine.subscribe(setContext);
    return () => {
      unsubscribe();
      clearPracticeTimers();
    };
  }, []);

  const activeModel =
    context.models.find((m) => m.id === selectedModelId) ?? context.models[0];
  const isDownloading = context.isDownloadingModel;
  const progress = context.modelDownloadProgress;
  const percent = progress ? Math.max(0, Math.min(100, progress.percent)) : 0;
  const downloadedMb = progress
    ? (progress.downloaded_bytes / (1024 * 1024)).toFixed(1)
    : '0.0';
  const totalMb = progress
    ? (progress.total_bytes / (1024 * 1024)).toFixed(1)
    : '0.0';

  const handleSelectHotkey = (choice: HotkeyChoice) => {
    setSelectedHotkey(choice);
    const formattedHotkey =
      choice === 'CapsLock'
        ? 'Caps Lock (Hold to Dictate)'
        : 'Ctrl + Space (Push to Talk)';
    hudStateMachine.transition({
      type: 'UPDATE_SETTINGS',
      settings: { hotkey: formattedHotkey },
    });
  };

  const runPracticeRecording = () => {
    clearPracticeTimers();
    const sourceText = practiceInput.trim() || DEFAULT_PRACTICE_TRANSCRIPT;

    setIsTestRecording(true);
    setMockFrequencyBands([0.32, 0.58, 0.88, 0.82, 0.94, 0.68, 0.42, 0.24]);

    waveformIntervalRef.current = setInterval(() => {
      setMockFrequencyBands([
        0.22 + Math.random() * 0.35,
        0.38 + Math.random() * 0.48,
        0.52 + Math.random() * 0.44,
        0.48 + Math.random() * 0.46,
        0.54 + Math.random() * 0.42,
        0.36 + Math.random() * 0.48,
        0.26 + Math.random() * 0.38,
        0.18 + Math.random() * 0.26,
      ]);
    }, 120);

    practiceTimeoutRef.current = setTimeout(() => {
      clearPracticeTimers();
      setIsTestRecording(false);
      setMockFrequencyBands(IDLE_BANDS);
      const polished = hudStateMachine.normalizeSpokenText(sourceText, 'AUTO_POLISH');
      setPlaygroundOutput(polished);
    }, 1800);
  };

  const handleInstantCleanup = () => {
    clearPracticeTimers();
    setIsTestRecording(false);
    setMockFrequencyBands(IDLE_BANDS);
    const sourceText = practiceInput.trim() || DEFAULT_PRACTICE_TRANSCRIPT;
    setPlaygroundOutput(hudStateMachine.normalizeSpokenText(sourceText, 'AUTO_POLISH'));
  };

  const stepHeadingSuffix = `Step ${currentStep} of 6`;

  return (
    <div className="w-full max-w-xl mx-auto bg-yap-card border border-yap-border rounded-3xl p-6 sm:p-8 shadow-2xl relative overflow-hidden text-yap-text font-sans transition-colors">
      {/* Progress Stepper Bar */}
      <div className="flex items-center justify-between gap-3 mb-7 pr-14 sm:pr-12">
        <div className="flex items-center gap-2">
          <div className="flex items-center justify-center w-7 h-7 rounded-lg bg-teal-500/10 border border-teal-600/35 dark:border-teal-400/35 text-teal-700 dark:text-teal-400">
            <Sparkles className="w-3.5 h-3.5" />
          </div>
          <span className="text-xs font-semibold text-yap-text">Yap Setup</span>
        </div>

        <div className="flex items-center gap-2.5">
          <span className="text-[11px] font-mono tabular-nums text-yap-text-dim">
            {stepHeadingSuffix}
          </span>
          <div className="flex items-center gap-1.5" aria-label="Setup progress">
            {([1, 2, 3, 4, 5, 6] as OnboardingStep[]).map((s) => (
              <div
                key={s}
                className={`h-1.5 rounded-full transition-all duration-300 ${
                  s === currentStep
                    ? 'w-6 bg-teal-600 dark:bg-teal-400'
                    : s < currentStep
                    ? 'w-2.5 bg-teal-600/50 dark:bg-teal-400/50'
                    : 'w-2 bg-yap-border'
                }`}
              />
            ))}
          </div>
        </div>
      </div>

      {/* STEP 1: VALUE PROPOSITION */}
      {currentStep === 1 && (
        <div className="text-center space-y-6">
          <div className="inline-flex p-4 rounded-2xl bg-teal-500/10 border border-teal-600/35 dark:border-teal-400/35 text-teal-700 dark:text-teal-400">
            <Zap className="w-8 h-8" />
          </div>

          <div className="space-y-2">
            <h1 className="text-2xl font-bold tracking-tight text-yap-text">
              Speak 3x faster than you type
            </h1>
            <p className="text-xs text-yap-text-muted leading-relaxed max-w-md mx-auto">
              Yap is an ambient, local-first voice dictation workspace. Hold your trigger key anywhere in Windows, speak naturally, and cleanly punctuated text flows directly to your cursor.
            </p>
          </div>

          <div className="grid grid-cols-3 gap-2.5 pt-1">
            <div className="p-3 rounded-2xl bg-yap-input-bg border border-yap-input-border text-center">
              <span className="text-teal-700 dark:text-teal-400 font-mono tabular-nums text-base font-bold">
                100%
              </span>
              <p className="text-[11px] text-yap-text-muted mt-0.5">Local offline</p>
            </div>
            <div className="p-3 rounded-2xl bg-yap-input-bg border border-yap-input-border text-center">
              <span className="text-yap-text font-mono tabular-nums text-base font-bold">
                &lt; 150 ms
              </span>
              <p className="text-[11px] text-yap-text-muted mt-0.5">Target SLA</p>
            </div>
            <div className="p-3 rounded-2xl bg-yap-input-bg border border-yap-input-border text-center">
              <span className="text-teal-700 dark:text-teal-400 font-mono tabular-nums text-base font-bold">
                0
              </span>
              <p className="text-[11px] text-yap-text-muted mt-0.5">Cloud uploads</p>
            </div>
          </div>

          <button
            type="button"
            onClick={() => setCurrentStep(2)}
            className="w-full py-3 px-6 rounded-2xl bg-teal-700 hover:bg-teal-800 dark:bg-teal-400 dark:hover:bg-teal-300 text-white dark:text-zinc-950 font-semibold text-xs transition-colors flex items-center justify-center gap-2 cursor-pointer"
          >
            <span>Configure activation key</span>
            <ArrowRight className="w-4 h-4" />
          </button>
        </div>
      )}

      {/* STEP 2: HOTKEY SETUP */}
      {currentStep === 2 && (
        <div className="space-y-6">
          <div className="text-center space-y-1">
            <h2 className="text-xl font-bold text-yap-text">Select your activation hotkey</h2>
            <p className="text-xs text-yap-text-muted">
              Push-to-talk records only while you hold the trigger key down.
            </p>
          </div>

          <div className="space-y-3">
            <button
              type="button"
              onClick={() => handleSelectHotkey('CapsLock')}
              className={`w-full text-left p-4 rounded-2xl border cursor-pointer transition-colors flex items-center justify-between gap-3 ${
                selectedHotkey === 'CapsLock'
                  ? 'bg-teal-500/10 border-teal-600/35 dark:border-teal-400/35'
                  : 'bg-yap-input-bg border-yap-input-border hover:bg-yap-card-hover'
              }`}
            >
              <div className="flex items-center gap-3 min-w-0">
                <kbd className={`${KBD_KEYCAP_CLASS} px-2.5 py-1 shrink-0`}>Caps Lock</kbd>
                <div className="min-w-0">
                  <div className="text-xs font-semibold text-yap-text">
                    Caps Lock (Recommended)
                  </div>
                  <div className="text-[11px] text-yap-text-muted mt-0.5">
                    Hold <span className="font-mono tabular-nums">&gt;= 250 ms</span> to dictate. Quick tap toggles native Caps Lock.
                  </div>
                </div>
              </div>
              {selectedHotkey === 'CapsLock' && (
                <CheckCircle2 className="w-4 h-4 text-teal-700 dark:text-teal-400 shrink-0" />
              )}
            </button>

            <button
              type="button"
              onClick={() => handleSelectHotkey('CtrlSpace')}
              className={`w-full text-left p-4 rounded-2xl border cursor-pointer transition-colors flex items-center justify-between gap-3 ${
                selectedHotkey === 'CtrlSpace'
                  ? 'bg-teal-500/10 border-teal-600/35 dark:border-teal-400/35'
                  : 'bg-yap-input-bg border-yap-input-border hover:bg-yap-card-hover'
              }`}
            >
              <div className="flex items-center gap-3 min-w-0">
                <div className="flex items-center gap-1 shrink-0">
                  <kbd className={KBD_KEYCAP_CLASS}>Ctrl</kbd>
                  <kbd className={KBD_KEYCAP_CLASS}>Space</kbd>
                </div>
                <div className="min-w-0">
                  <div className="text-xs font-semibold text-yap-text">Control + Space</div>
                  <div className="text-[11px] text-yap-text-muted mt-0.5">
                    Push-to-talk chord that leaves your Caps Lock state untouched.
                  </div>
                </div>
              </div>
              {selectedHotkey === 'CtrlSpace' && (
                <CheckCircle2 className="w-4 h-4 text-teal-700 dark:text-teal-400 shrink-0" />
              )}
            </button>
          </div>

          <div className="flex items-center gap-2.5">
            <button
              type="button"
              onClick={() => setCurrentStep(1)}
              className="px-4 py-3 rounded-2xl bg-yap-input-bg hover:bg-yap-card-hover border border-yap-input-border text-yap-text-muted hover:text-yap-text text-xs font-medium transition-colors flex items-center gap-1.5 cursor-pointer"
            >
              <ArrowLeft className="w-3.5 h-3.5" />
              <span>Back</span>
            </button>
            <button
              type="button"
              onClick={() => setCurrentStep(3)}
              className="flex-1 py-3 px-6 rounded-2xl bg-teal-700 hover:bg-teal-800 dark:bg-teal-400 dark:hover:bg-teal-300 text-white dark:text-zinc-950 font-semibold text-xs transition-colors flex items-center justify-center gap-2 cursor-pointer"
            >
              <span>Next: Audio &amp; model setup</span>
              <ArrowRight className="w-4 h-4" />
            </button>
          </div>
        </div>
      )}

      {/* STEP 3: AUDIO HARDWARE & WHISPER MODEL SETUP */}
      {currentStep === 3 && (
        <div className="space-y-4">
          <div className="text-center space-y-1">
            <h2 className="text-xl font-bold text-yap-text">Audio &amp; Whisper model setup</h2>
            <p className="text-xs text-yap-text-muted">
              Verify WASAPI microphone capture and ready your 100% offline speech model.
            </p>
          </div>

          {/* Audio WASAPI verification */}
          <div className="p-3.5 rounded-2xl bg-yap-input-bg border border-yap-input-border flex items-center justify-between gap-3">
            <div className="flex items-center gap-2.5 min-w-0">
              <div className="p-2 rounded-xl bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-teal-700 dark:text-teal-400 shrink-0">
                <Mic className="w-4 h-4" />
              </div>
              <div className="min-w-0">
                <div className="text-xs font-medium text-yap-text truncate">
                  {context.settings.audioDevice || 'Default Communications Microphone'}
                </div>
                <div className="text-[11px] text-yap-text-muted font-mono tabular-nums">
                  16,000 Hz • 32-bit float mono • MMCSS Pro Audio
                </div>
              </div>
            </div>
            <span className="px-2 py-0.5 rounded-full bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-teal-700 dark:text-teal-400 font-medium text-[11px] shrink-0">
              Ready
            </span>
          </div>

          {/* Whisper Model Setup Card */}
          <div className="p-4 rounded-2xl bg-yap-input-bg border border-yap-input-border space-y-3.5">
            {/* Header: Dynamic model title & status */}
            <div className="flex items-start justify-between gap-3">
              <div className="flex items-center gap-2.5 min-w-0">
                <div className="p-2 rounded-xl bg-teal-500/10 text-teal-700 dark:text-teal-400 border border-teal-600/30 dark:border-teal-400/30 shrink-0">
                  <Cpu className="w-4 h-4" />
                </div>
                <div className="min-w-0">
                  <div className="text-xs font-semibold text-yap-text flex items-center gap-1.5 flex-wrap">
                    <span>{activeModel ? formatModelTitle(activeModel.name) : 'Whisper Base (English)'}</span>
                    {activeModel?.id === 'large-v3-turbo-q5_0' && (
                      <span className="px-1.5 py-0.5 rounded-full bg-teal-500/10 text-teal-700 dark:text-teal-400 text-[10px] font-medium border border-teal-600/30 dark:border-teal-400/30">
                        Recommended
                      </span>
                    )}
                  </div>
                  <div className="text-[11px] text-yap-text-muted mt-0.5 flex items-center gap-2 font-mono tabular-nums flex-wrap">
                    <span>{activeModel?.size_mb ?? 148} MB</span>
                    <span aria-hidden="true">•</span>
                    <span className="font-sans text-teal-700 dark:text-teal-400">
                      100% offline speech recognition
                    </span>
                  </div>
                </div>
              </div>

              {activeModel?.installed ? (
                <div className="flex items-center gap-1 px-2.5 py-1 rounded-full bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-teal-700 dark:text-teal-400 text-[10px] font-semibold shrink-0">
                  <CheckCircle2 className="w-3.5 h-3.5" />
                  <span>Ready</span>
                </div>
              ) : isDownloading ? (
                <div className="flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-teal-700 dark:text-teal-400 text-[10px] font-mono tabular-nums font-semibold shrink-0">
                  <Loader2 className="w-3 h-3 animate-spin" />
                  <span>{percent}%</span>
                </div>
              ) : (
                <div className="px-2.5 py-1 rounded-full bg-yap-card border border-yap-border text-yap-text-dim text-[10px] font-medium shrink-0">
                  Not installed
                </div>
              )}
            </div>

            {/* Dynamic Model Format Spec Strip */}
            <div className="p-2.5 rounded-xl bg-yap-card border border-yap-border flex items-center justify-between gap-2 text-[11px] text-yap-text-muted">
              <span className="flex items-center gap-1.5 min-w-0 truncate">
                <HardDrive className="w-3.5 h-3.5 text-teal-700 dark:text-teal-400 shrink-0" />
                <span className="truncate font-mono">
                  {activeModel?.filename ?? 'ggml-large-v3-turbo-q5_0.bin'}
                </span>
              </span>
              <span className="font-mono text-[10px] text-yap-text shrink-0">
                whisper.cpp GGML
              </span>
            </div>

            {/* Model Selector Tabs */}
            <div className="grid grid-cols-3 gap-1.5">
              {context.models.map((m) => (
                <button
                  key={m.id}
                  type="button"
                  disabled={isDownloading}
                  onClick={() => {
                    setSelectedModelId(m.id);
                    hudStateMachine.setActiveModel(m.id);
                  }}
                  className={`px-2.5 py-2 rounded-xl text-left transition-colors border cursor-pointer disabled:opacity-60 ${
                    selectedModelId === m.id
                      ? 'bg-yap-card border-teal-600/40 dark:border-teal-400/40 text-yap-text shadow-sm'
                      : 'bg-yap-card border-yap-border hover:bg-yap-card-hover text-yap-text-muted'
                  }`}
                >
                  <div className="text-[11px] font-medium text-yap-text truncate">
                    {formatModelTitle(m.name)}
                  </div>
                  <div className="text-[10px] text-yap-text-dim font-mono tabular-nums mt-0.5 flex items-center justify-between">
                    <span>{m.size_mb} MB</span>
                    {m.installed && (
                      <span className="font-sans text-teal-700 dark:text-teal-400 font-medium">
                        Ready
                      </span>
                    )}
                  </div>
                </button>
              ))}
            </div>

            {/* Error Alert */}
            {context.modelError && !isDownloading && (
              <div
                role="alert"
                className="p-2.5 rounded-xl bg-red-500/10 border border-red-600/30 dark:border-red-400/30 flex items-center gap-2 text-[11px] text-red-700 dark:text-red-400"
              >
                <AlertTriangle className="w-3.5 h-3.5 shrink-0" />
                <span className="truncate">{context.modelError}</span>
              </div>
            )}

            {/* Live Progress Bar when downloading */}
            {isDownloading && (
              <div className="space-y-2 p-3 rounded-xl bg-yap-card border border-teal-600/35 dark:border-teal-400/35 animate-fade-in">
                <div className="flex items-center justify-between gap-2 text-[11px]">
                  <span className="font-semibold text-yap-text flex items-center gap-1.5 min-w-0 truncate">
                    <Loader2 className="w-3.5 h-3.5 text-teal-700 dark:text-teal-400 animate-spin shrink-0" />
                    <span className="truncate">
                      Downloading {progress?.model_name ?? activeModel?.name ?? 'Whisper model'}
                    </span>
                  </span>
                  <div className="flex items-center gap-2 font-mono tabular-nums text-[10px] shrink-0">
                    <span className="text-teal-700 dark:text-teal-400 font-semibold">
                      {(progress?.speed_mbps ?? 0).toFixed(1)} MB/s
                    </span>
                    <span className="text-yap-text-muted">
                      {downloadedMb} / {totalMb} MB
                    </span>
                    <span className="text-yap-text font-semibold">{percent}%</span>
                  </div>
                </div>

                {/* Signal Mint Progress Bar */}
                <div className="w-full h-2 bg-yap-input-bg rounded-full overflow-hidden border border-yap-border">
                  <div
                    className="h-full bg-teal-600 dark:bg-teal-400 rounded-full transition-all duration-150"
                    style={{ width: `${percent}%` }}
                  />
                </div>

                <div className="flex justify-end pt-0.5">
                  <button
                    type="button"
                    onClick={() => hudStateMachine.cancelModelDownload()}
                    className="flex items-center gap-1 text-[11px] text-red-700 dark:text-red-400 hover:underline transition-colors cursor-pointer"
                  >
                    <XCircle className="w-3.5 h-3.5" />
                    <span>Cancel download</span>
                  </button>
                </div>
              </div>
            )}

            {/* Download / Re-verify Action Controls */}
            {!isDownloading && (
              <div className="pt-0.5">
                {!activeModel?.installed ? (
                  <button
                    type="button"
                    onClick={() => hudStateMachine.startModelDownload(selectedModelId)}
                    className="w-full py-2.5 px-4 rounded-xl bg-teal-700 hover:bg-teal-800 dark:bg-teal-400 dark:hover:bg-teal-300 text-white dark:text-zinc-950 font-semibold text-xs transition-colors flex items-center justify-center gap-2 cursor-pointer font-mono tabular-nums"
                  >
                    <Download className="w-3.5 h-3.5 stroke-[2.2]" />
                    <span className="font-sans">Download &amp; install</span>
                    <span>({activeModel?.size_mb ?? 148} MB)</span>
                  </button>
                ) : (
                  <div className="w-full flex items-center justify-between gap-2 p-2.5 rounded-xl bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-xs">
                    <span className="text-teal-700 dark:text-teal-400 text-[11px] flex items-center gap-1.5 font-medium">
                      <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
                      <span>Model verified locally. Zero cloud latency.</span>
                    </span>
                    <button
                      type="button"
                      onClick={() => hudStateMachine.startModelDownload(selectedModelId)}
                      className="text-[11px] text-yap-text-muted hover:text-yap-text flex items-center gap-1 underline transition-colors cursor-pointer shrink-0"
                      title="Re-verify or re-download model weights"
                    >
                      <RefreshCw className="w-3 h-3" />
                      <span>Re-verify</span>
                    </button>
                  </div>
                )}
              </div>
            )}
          </div>

          {/* Stepper Navigation */}
          <div className="flex items-center gap-2.5">
            <button
              type="button"
              onClick={() => setCurrentStep(2)}
              disabled={isDownloading}
              className="px-4 py-3 rounded-2xl bg-yap-input-bg hover:bg-yap-card-hover border border-yap-input-border text-yap-text-muted hover:text-yap-text text-xs font-medium transition-colors flex items-center gap-1.5 cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
            >
              <ArrowLeft className="w-3.5 h-3.5" />
              <span>Back</span>
            </button>

            <button
              type="button"
              onClick={() => {
                if (!activeModel?.installed && !isDownloading) {
                  hudStateMachine.startModelDownload(selectedModelId);
                } else {
                  setCurrentStep(4);
                }
              }}
              disabled={isDownloading}
              className={`flex-1 py-3 px-6 rounded-2xl font-semibold text-xs transition-colors flex items-center justify-center gap-2 ${
                isDownloading
                  ? 'bg-yap-input-bg text-yap-text-dim border border-yap-input-border cursor-not-allowed'
                  : activeModel?.installed
                  ? 'bg-teal-700 hover:bg-teal-800 dark:bg-teal-400 dark:hover:bg-teal-300 text-white dark:text-zinc-950 cursor-pointer'
                  : 'bg-yap-input-bg hover:bg-yap-card-hover text-yap-text border border-yap-border cursor-pointer'
              }`}
            >
              {isDownloading ? (
                <>
                  <Loader2 className="w-4 h-4 animate-spin" />
                  <span className="font-mono tabular-nums">Downloading model ({percent}%)...</span>
                </>
              ) : activeModel?.installed ? (
                <>
                  <span>Next: Interactive practice</span>
                  <ArrowRight className="w-4 h-4" />
                </>
              ) : (
                <>
                  <Download className="w-4 h-4" />
                  <span>Download model to continue</span>
                </>
              )}
            </button>
          </div>
        </div>
      )}

      {/* STEP 4: INTERACTIVE PRACTICE PLAYGROUND */}
      {currentStep === 4 && (
        <div className="space-y-5">
          <div className="text-center space-y-1">
            <h2 className="text-xl font-bold text-yap-text">Interactive practice</h2>
            <p className="text-xs text-yap-text-muted">
              Preview the acoustic waveform bay and Tier-1 spoken punctuation cleanup.
            </p>
          </div>

          <div className="p-4 sm:p-5 rounded-2xl bg-yap-input-bg border border-yap-input-border space-y-4">
            {/* Obsidian Acoustic Bay for high-contrast DynamicWaveformCanvas */}
            <div className="flex flex-col items-center justify-center gap-2 px-5 py-4 rounded-xl bg-zinc-950 border border-yap-border">
              <div className="flex items-center gap-2 text-[11px] font-mono text-zinc-400">
                <span
                  className={`w-2 h-2 rounded-full ${
                    isTestRecording ? 'bg-red-500 animate-pulse' : 'bg-teal-400'
                  }`}
                  aria-hidden="true"
                />
                <span>
                  {isTestRecording ? 'Sampling acoustic waveform...' : 'Obsidian Acoustic Bay ready'}
                </span>
              </div>
              <DynamicWaveformCanvas
                isRecording={isTestRecording}
                frequencyBands={mockFrequencyBands}
                width={220}
                height={32}
              />
            </div>

            {/* Editable sample phrase to test real Tier-1 normalizer */}
            <div className="space-y-1.5">
              <label
                htmlFor="yap-onboarding-practice-input"
                className="block text-[11px] font-medium text-yap-text-muted"
              >
                Sample spoken transcript (try editing words, fillers, or &ldquo;comma&rdquo; / &ldquo;period&rdquo;)
              </label>
              <textarea
                id="yap-onboarding-practice-input"
                rows={2}
                value={practiceInput}
                onChange={(e) => setPracticeInput(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-yap-card border border-yap-border text-xs text-yap-text placeholder:text-yap-text-dim focus:outline-none resize-none select-text"
              />
            </div>

            <div className="flex flex-wrap items-center justify-center gap-2">
              <button
                type="button"
                onClick={runPracticeRecording}
                disabled={isTestRecording}
                className={`px-4 py-2 rounded-full text-xs font-semibold transition-colors cursor-pointer flex items-center gap-1.5 ${
                  isTestRecording
                    ? 'bg-red-600 text-white animate-pulse cursor-wait'
                    : 'bg-teal-700 hover:bg-teal-800 dark:bg-teal-400 dark:hover:bg-teal-300 text-white dark:text-zinc-950'
                }`}
              >
                <Mic className="w-3.5 h-3.5" />
                <span>
                  {isTestRecording ? 'Simulating voice capture...' : 'Run sample voice cleanup'}
                </span>
              </button>

              <button
                type="button"
                onClick={handleInstantCleanup}
                className="px-3.5 py-2 rounded-full text-xs font-medium bg-yap-card hover:bg-yap-card-hover text-yap-text border border-yap-border transition-colors cursor-pointer"
              >
                Normalize text now
              </button>
            </div>

            {/* Output Transcript */}
            {playgroundOutput && (
              <div className="p-3.5 rounded-xl bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-left animate-fade-in space-y-1">
                <div className="text-[11px] font-medium text-teal-700 dark:text-teal-400">
                  Polished output
                </div>
                <p className="text-xs text-yap-text leading-relaxed select-text">
                  {playgroundOutput}
                </p>
              </div>
            )}
          </div>

          <div className="flex items-center gap-2.5">
            <button
              type="button"
              onClick={() => {
                clearPracticeTimers();
                setIsTestRecording(false);
                setMockFrequencyBands(IDLE_BANDS);
                setCurrentStep(3);
              }}
              className="px-4 py-3 rounded-2xl bg-yap-input-bg hover:bg-yap-card-hover border border-yap-input-border text-yap-text-muted hover:text-yap-text text-xs font-medium transition-colors flex items-center gap-1.5 cursor-pointer"
            >
              <ArrowLeft className="w-3.5 h-3.5" />
              <span>Back</span>
            </button>
            <button
              type="button"
              onClick={() => {
                clearPracticeTimers();
                setIsTestRecording(false);
                setMockFrequencyBands(IDLE_BANDS);
                setCurrentStep(5);
              }}
              className="flex-1 py-3 px-6 rounded-2xl bg-teal-700 hover:bg-teal-800 dark:bg-teal-400 dark:hover:bg-teal-300 text-white dark:text-zinc-950 font-semibold text-xs transition-colors flex items-center justify-center gap-2 cursor-pointer"
            >
              <span>Next: Review privacy guarantees</span>
              <ArrowRight className="w-4 h-4" />
            </button>
          </div>
        </div>
      )}

      {/* STEP 5: PRIVACY GUARANTEES */}
      {currentStep === 5 && (
        <div className="space-y-6">
          <div className="text-center space-y-1">
            <h2 className="text-xl font-bold text-yap-text">Zero-trust local privacy</h2>
            <p className="text-xs text-yap-text-muted">
              Your voice and dictations never leave your Windows device.
            </p>
          </div>

          <div className="space-y-2.5">
            {[
              {
                title: '100% offline model execution',
                desc: 'whisper.cpp processes speech strictly in local RAM with zero outbound audio sockets.',
              },
              {
                title: 'UI Automation password guard',
                desc: 'Context inspection halts automatically whenever the active control is a password field (IsPassword=true).',
              },
              {
                title: 'Process denylist protection',
                desc: 'Automatic safeguards prevent context reading inside password managers such as 1Password and Bitwarden.',
              },
            ].map((item) => (
              <div
                key={item.title}
                className="p-3.5 rounded-2xl bg-yap-input-bg border border-yap-input-border flex items-start gap-3"
              >
                <CheckCircle2 className="w-4 h-4 text-teal-700 dark:text-teal-400 shrink-0 mt-0.5" />
                <div>
                  <div className="text-xs font-semibold text-yap-text">{item.title}</div>
                  <div className="text-[11px] text-yap-text-muted leading-relaxed mt-0.5">
                    {item.desc}
                  </div>
                </div>
              </div>
            ))}
          </div>

          <div className="flex items-center gap-2.5">
            <button
              type="button"
              onClick={() => setCurrentStep(4)}
              className="px-4 py-3 rounded-2xl bg-yap-input-bg hover:bg-yap-card-hover border border-yap-input-border text-yap-text-muted hover:text-yap-text text-xs font-medium transition-colors flex items-center gap-1.5 cursor-pointer"
            >
              <ArrowLeft className="w-3.5 h-3.5" />
              <span>Back</span>
            </button>
            <button
              type="button"
              onClick={() => setCurrentStep(6)}
              className="flex-1 py-3 px-6 rounded-2xl bg-teal-700 hover:bg-teal-800 dark:bg-teal-400 dark:hover:bg-teal-300 text-white dark:text-zinc-950 font-semibold text-xs transition-colors flex items-center justify-center gap-2 cursor-pointer"
            >
              <span>Finish &amp; prepare Yap</span>
              <ArrowRight className="w-4 h-4" />
            </button>
          </div>
        </div>
      )}

      {/* STEP 6: READY TO DICTATE */}
      {currentStep === 6 && (
        <div className="text-center space-y-6">
          <div className="inline-flex p-4 rounded-2xl bg-teal-500/10 border border-teal-600/35 dark:border-teal-400/35 text-teal-700 dark:text-teal-400">
            <CheckCircle2 className="w-8 h-8" />
          </div>

          <div className="space-y-2">
            <h2 className="text-2xl font-bold text-yap-text">You&apos;re ready to dictate</h2>
            <p className="text-xs text-yap-text-muted max-w-sm mx-auto leading-relaxed">
              Hold{' '}
              {selectedHotkey === 'CapsLock' ? (
                <kbd className={KBD_KEYCAP_CLASS}>Caps Lock</kbd>
              ) : (
                <span className="inline-flex items-center gap-1 align-middle">
                  <kbd className={KBD_KEYCAP_CLASS}>Ctrl</kbd>
                  <span className="text-yap-text-dim">+</span>
                  <kbd className={KBD_KEYCAP_CLASS}>Space</kbd>
                </span>
              )}{' '}
              anywhere in Windows to speak and insert clean text directly at your cursor.
            </p>
          </div>

          <div className="flex items-center gap-2.5">
            <button
              type="button"
              onClick={() => setCurrentStep(5)}
              className="px-4 py-3.5 rounded-2xl bg-yap-input-bg hover:bg-yap-card-hover border border-yap-input-border text-yap-text-muted hover:text-yap-text text-xs font-medium transition-colors flex items-center gap-1.5 cursor-pointer"
            >
              <ArrowLeft className="w-3.5 h-3.5" />
              <span>Back</span>
            </button>
            <button
              type="button"
              onClick={onComplete}
              className="flex-1 py-3.5 px-6 rounded-2xl bg-teal-700 hover:bg-teal-800 dark:bg-teal-400 dark:hover:bg-teal-300 text-white dark:text-zinc-950 font-semibold text-xs transition-colors flex items-center justify-center gap-2 cursor-pointer"
            >
              <span>Start dictating now</span>
              <ArrowRight className="w-4 h-4" />
            </button>
          </div>
        </div>
      )}
    </div>
  );
};

export default OnboardingWizard;
