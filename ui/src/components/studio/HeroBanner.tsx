import React, { useState, useEffect } from 'react';
import {
  Mic,
  Square,
  Cpu,
  Sparkles,
  Code,
  FileText,
  MessageSquare,
  Loader2,
  Check,
  AlertCircle,
} from 'lucide-react';
import { DotMatrixWaveform } from '../hud/DotMatrixWaveform';
import {
  DictationMode,
  HudContext,
  HudStateMachine,
} from '../../state/hudStateMachine';

export interface HeroBannerProps {
  onGetStarted?: () => void;
  theme?: 'dark' | 'light';
  stateMachine?: HudStateMachine;
  context?: HudContext;
  onOpenHub?: () => void;
}

interface ModeOption {
  id: DictationMode;
  label: string;
  icon: React.ElementType;
}

const MODE_OPTIONS: ModeOption[] = [
  { id: 'AUTO_POLISH', label: 'Auto Polish', icon: Sparkles },
  { id: 'CODE', label: 'Code', icon: Code },
  { id: 'FORMAL', label: 'Formal', icon: FileText },
  { id: 'RAW', label: 'Raw', icon: MessageSquare },
];

const formatTimer = (totalSeconds: number): string => {
  const mins = Math.floor(totalSeconds / 60);
  const secs = totalSeconds % 60;
  return `${mins}:${secs.toString().padStart(2, '0')}`;
};

const extractTriggerName = (hotkey?: string): string => {
  if (!hotkey) return 'Caps Lock';
  const cleaned = hotkey.replace(/\s*\(.*?\)\s*/g, '').trim();
  return cleaned || 'Caps Lock';
};

/**
 * HeroBanner - Interactive Dictation Strip & Live Engine Bar.
 *
 * Replaces generic marketing cards with a functional acoustic workspace strip:
 * - Active trigger key readout (default `Caps Lock`).
 * - Direct mode switcher pills (`Auto Polish`, `Code`, `Formal`, `Raw`) wired to `HudStateMachine`.
 * - Primary `"Test microphone"` / `"Stop dictation"` action and `"Open Model Hub"` trigger.
 * - Live streaming transcript & 60 FPS `DotMatrixWaveform` drawer while dictating inside Studio.
 */
export const HeroBanner: React.FC<HeroBannerProps> = ({
  onGetStarted,
  stateMachine,
  context,
  onOpenHub,
}) => {
  const [subscribedContext, setSubscribedContext] = useState<HudContext | undefined>(() =>
    !context && stateMachine ? stateMachine.getContext() : undefined
  );

  useEffect(() => {
    if (context || !stateMachine) {
      setSubscribedContext(undefined);
      return;
    }
    return stateMachine.subscribe(setSubscribedContext);
  }, [context, stateMachine]);

  const resolvedContext = context ?? subscribedContext ?? stateMachine?.getContext();
  const state = resolvedContext?.state ?? 'IDLE';
  const mode = resolvedContext?.mode ?? 'AUTO_POLISH';
  const audioDurationSeconds = resolvedContext?.audioDurationSeconds ?? 0;
  const transcriptionStream = resolvedContext?.transcriptionStream ?? '';
  const finalText = resolvedContext?.finalText ?? '';
  const targetApp = resolvedContext?.targetApp ?? 'Active Window';
  const errorMessage = resolvedContext?.errorMessage;
  const activeModelId = resolvedContext?.activeModelId ?? 'large-v3-turbo-q5_0';
  const triggerKey = extractTriggerName(resolvedContext?.settings?.hotkey);
  const frequencyBands = resolvedContext?.frequencyBands;

  const isListening = state === 'LISTENING';
  const isProcessing = state === 'PROCESSING';
  const isPasting = state === 'PASTING';
  const isSuccess = state === 'SUCCESS';
  const isError = state === 'ERROR';
  const showLiveDrawer =
    isListening ||
    isProcessing ||
    isPasting ||
    isSuccess ||
    isError ||
    Boolean(transcriptionStream) ||
    Boolean(finalText);

  const handleToggleDictation = () => {
    if (stateMachine) {
      stateMachine.toggleDictation();
    } else if (onGetStarted) {
      onGetStarted();
    }
  };

  const handleSelectMode = (nextMode: DictationMode) => {
    if (stateMachine) {
      stateMachine.transition({ type: 'SET_MODE', mode: nextMode });
    }
  };

  const handleOpenModelHub = () => {
    if (onOpenHub) {
      onOpenHub();
    } else if (onGetStarted) {
      onGetStarted();
    }
  };

  const focusRing =
    'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-yap-accent';

  return (
    <section
      className="w-full bg-yap-card border border-yap-border rounded-2xl p-5 shadow-sm space-y-4 transition-colors"
      aria-label="Live dictation engine controls"
    >
      {/* Top Row: Trigger Status + Action Buttons */}
      <div className="flex flex-col md:flex-row md:items-center justify-between gap-4">
        <div className="space-y-1.5 min-w-0">
          <div className="flex items-center flex-wrap gap-2">
            <span
              className={`w-2 h-2 rounded-full shrink-0 ${
                isListening
                  ? 'bg-rose-500 animate-pulse'
                  : isProcessing
                  ? 'bg-violet-500 animate-pulse'
                  : isError
                  ? 'bg-rose-500'
                  : 'bg-yap-accent'
              }`}
              aria-hidden="true"
            />
            <h2 className="text-base font-semibold text-yap-text tracking-tight">
              {isListening
                ? 'Listening for speech'
                : isProcessing
                ? 'Polishing transcript'
                : isPasting
                ? `Inserting into ${targetApp}`
                : isSuccess
                ? 'Transcript inserted'
                : 'Live dictation bar'}
            </h2>
            <kbd className="inline-flex items-center px-2 py-0.5 rounded-md bg-yap-input-bg border border-yap-input-border text-[11px] font-mono text-yap-text">
              {triggerKey}
            </kbd>
          </div>

          <p className="text-xs text-yap-text-muted">
            Hold {triggerKey} to dictate anywhere, or test capture directly from Studio.
          </p>
        </div>

        {/* Direct Action Controls */}
        <div className="flex items-center flex-wrap gap-2 shrink-0">
          <button
            type="button"
            disabled={isProcessing || isPasting}
            onClick={handleToggleDictation}
            className={`inline-flex items-center gap-2 px-3.5 py-2 rounded-xl text-xs font-medium transition-colors cursor-pointer active:scale-[0.98] disabled:opacity-60 disabled:cursor-not-allowed ${focusRing} ${
              isListening
                ? 'bg-rose-600 hover:bg-rose-500 text-white shadow-sm'
                : 'bg-yap-badge-bg hover:opacity-90 text-yap-badge-text shadow-sm'
            }`}
          >
            {isListening ? (
              <>
                <Square className="w-3.5 h-3.5 fill-current" />
                <span>Stop dictation</span>
              </>
            ) : isProcessing ? (
              <span>Polishing...</span>
            ) : isPasting ? (
              <span>Inserting...</span>
            ) : (
              <>
                <Mic className="w-3.5 h-3.5 stroke-[2]" />
                <span>Test microphone</span>
              </>
            )}
          </button>

          <button
            type="button"
            onClick={handleOpenModelHub}
            className={`inline-flex items-center gap-2 px-3.5 py-2 rounded-xl bg-yap-input-bg hover:bg-yap-card-hover border border-yap-input-border text-xs font-medium text-yap-text transition-colors cursor-pointer ${focusRing}`}
          >
            <Cpu className="w-3.5 h-3.5 text-yap-accent" />
            <span>Open Model Hub</span>
          </button>
        </div>
      </div>

      {/* Mode Switcher Bar */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 pt-3 border-t border-yap-border">
        <div
          className="flex items-center flex-wrap gap-1.5"
          role="group"
          aria-label="Dictation mode"
        >
          {MODE_OPTIONS.map((option) => {
            const Icon = option.icon;
            const isSelected = mode === option.id;

            return (
              <button
                key={option.id}
                type="button"
                onClick={() => handleSelectMode(option.id)}
                aria-pressed={isSelected}
                className={`inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium border transition-colors cursor-pointer ${focusRing} ${
                  isSelected
                    ? 'bg-yap-accent-soft text-yap-accent border-teal-600/40 dark:border-[#2dd4bf]/40'
                    : 'bg-transparent hover:bg-yap-card-hover text-yap-text-muted hover:text-yap-text border-yap-border'
                }`}
              >
                <Icon className="w-3.5 h-3.5 shrink-0" />
                <span>{option.label}</span>
              </button>
            );
          })}
        </div>

        <div className="flex items-center gap-2 text-[11px] text-yap-text-dim">
          <span>Active model</span>
          <span className="font-mono text-yap-text-muted px-2 py-0.5 rounded-md bg-yap-input-bg border border-yap-input-border">
            {activeModelId}
          </span>
        </div>
      </div>

      {/* Live Streaming & Acoustic Telemetry Drawer */}
      {showLiveDrawer && (
        <div className="rounded-xl bg-zinc-950 border border-zinc-800 px-4 py-3 flex flex-col sm:flex-row sm:items-center justify-between gap-3 animate-fade-in">
          <div className="flex items-center gap-3 min-w-0 flex-1">
            {isListening ? (
              <>
                <span className="w-2.5 h-2.5 rounded-full bg-rose-500 animate-pulse shrink-0" />
                <DotMatrixWaveform
                  isRecording={true}
                  stateMachine={stateMachine}
                  frequencyBands={frequencyBands}
                  width={128}
                  height={18}
                  dotCount={24}
                />
                <span className="font-mono tabular-nums text-xs text-zinc-200 shrink-0">
                  {formatTimer(audioDurationSeconds)}
                </span>
              </>
            ) : isProcessing ? (
              <Loader2 className="w-4 h-4 text-violet-400 animate-spin shrink-0" />
            ) : isSuccess || isPasting ? (
              <Check className="w-4 h-4 text-[#2dd4bf] shrink-0" />
            ) : isError ? (
              <AlertCircle className="w-4 h-4 text-rose-400 shrink-0" />
            ) : null}

            <p className="text-xs text-zinc-200 truncate">
              {isError
                ? errorMessage || 'Audio capture failed'
                : transcriptionStream ||
                  finalText ||
                  (isListening ? 'Listening for voice input...' : 'Processing audio buffer...')}
            </p>
          </div>

          <span className="text-[11px] font-mono text-zinc-400 shrink-0">
            Target: {targetApp}
          </span>
        </div>
      )}
    </section>
  );
};
