import React, { useState, useEffect, useRef } from 'react';
import {
  Mic,
  Square,
  Sparkles,
  Code,
  FileText,
  Volume2,
} from 'lucide-react';
import { DynamicWaveformCanvas } from '../hud/DynamicWaveformCanvas';
import {
  HudContext,
  HudStateMachine,
  DictationMode,
} from '../../state/hudStateMachine';

/**
 * Props for the {@link LiveStudioCard} component.
 */
export interface LiveStudioCardProps {
  /** Current reactive snapshot of the HUD state machine context. */
  context: HudContext;
  /** Central HUD state machine controller. */
  stateMachine: HudStateMachine;
}

interface ModeChipConfig {
  mode: DictationMode;
  label: string;
  Icon: React.ComponentType<{ className?: string }>;
}

const MODE_CHIPS: readonly ModeChipConfig[] = [
  { mode: 'AUTO_POLISH', label: 'Auto-Polish', Icon: Sparkles },
  { mode: 'CODE', label: 'Code', Icon: Code },
  { mode: 'FORMAL', label: 'Formal', Icon: FileText },
  { mode: 'RAW', label: 'Raw', Icon: Volume2 },
];

function formatTimer(totalSeconds: number): string {
  const safeSeconds = Math.max(0, Math.floor(totalSeconds));
  const mins = Math.floor(safeSeconds / 60);
  const secs = safeSeconds % 60;
  return `${mins}:${secs.toString().padStart(2, '0')}`;
}

/**
 * Interactive desktop audio studio card featuring a high-contrast Obsidian Acoustic Bay
 * waveform visualizer, live transcription stream preview, push-to-talk control,
 * and unified Signal Mint dictation mode selector.
 */
export const LiveStudioCard: React.FC<LiveStudioCardProps> = ({
  context,
  stateMachine,
}) => {
  const {
    state,
    mode,
    audioDurationSeconds,
    transcriptionStream,
    finalText,
    targetApp,
    frequencyBands,
  } = context;

  const [isPressing, setIsPressing] = useState(false);
  const transcriptScrollRef = useRef<HTMLDivElement | null>(null);

  const handleMouseDown = () => {
    setIsPressing(true);
    if (state === 'IDLE') {
      void stateMachine.toggleDictation();
    }
  };

  const handleMouseUp = () => {
    setIsPressing(false);
    if (state === 'LISTENING') {
      void stateMachine.toggleDictation();
    }
  };

  const handleMouseLeave = () => {
    if (isPressing) {
      setIsPressing(false);
    }
  };

  const handleClickToggle = () => {
    void stateMachine.toggleDictation();
  };

  const handleSelectMode = (newMode: DictationMode) => {
    stateMachine.transition({ type: 'SET_MODE', mode: newMode });
  };

  const transcriptPreviewText = transcriptionStream || finalText;

  useEffect(() => {
    const el = transcriptScrollRef.current;
    if (el) {
      el.scrollTop = el.scrollHeight;
    }
  }, [transcriptPreviewText]);

  return (
    <div className="w-full bg-yap-card border border-yap-border rounded-2xl p-6 sm:p-7 shadow-sm text-yap-text transition-colors">
      <div className="flex flex-col lg:flex-row items-stretch justify-between gap-8">
        {/* Left Side: Obsidian Acoustic Bay & Live Transcription Preview */}
        <div className="w-full lg:w-3/5 flex flex-col space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2.5">
              <span className="text-xs font-semibold text-yap-text-muted">
                Live studio waveform
              </span>
              {state === 'LISTENING' && (
                <span className="inline-flex items-center gap-1.5 text-[11px] font-mono tabular-nums font-medium text-red-600 dark:text-red-400 bg-red-500/10 px-2 py-0.5 rounded-full border border-red-500/25">
                  <span className="w-1.5 h-1.5 rounded-full bg-red-500 animate-ping" />
                  <span>REC {formatTimer(audioDurationSeconds)}</span>
                </span>
              )}
            </div>

            {/* Target App Badge */}
            <div className="flex items-center gap-1.5 text-xs text-yap-text-muted bg-yap-input-bg px-2.5 py-1 rounded-xl border border-yap-input-border">
              <span className="w-1.5 h-1.5 rounded-full bg-teal-600 dark:bg-teal-400 shrink-0" />
              <span>
                Target: <strong className="font-semibold text-yap-text">{targetApp}</strong>
              </span>
            </div>
          </div>

          {/* Obsidian Acoustic Bay — preserves #f4f4f5 waveform bar contrast in Light & Dark modes */}
          <div className="w-full h-24 bg-zinc-950 border border-yap-border rounded-xl flex items-center justify-center p-3 overflow-hidden">
            {state === 'LISTENING' ? (
              <DynamicWaveformCanvas
                isRecording={true}
                frequencyBands={frequencyBands}
                width={420}
                height={68}
              />
            ) : (
              <div className="flex flex-col items-center justify-center text-zinc-400 space-y-1 text-center">
                <Volume2 className="w-5 h-5 opacity-60" />
                <span className="text-xs font-mono">
                  Microphone standby • Press &amp; hold or click mic to begin
                </span>
              </div>
            )}
          </div>

          {/* Live Transcript Stream Preview Box */}
          <div className="w-full min-h-[88px] max-h-[168px] bg-yap-input-bg border border-yap-input-border rounded-xl p-4 flex flex-col justify-start transition-colors">
            <div className="flex items-center justify-between gap-2 mb-1.5 shrink-0">
              <span className="text-xs font-medium text-yap-text-muted">
                Live transcript preview
              </span>
              {state === 'PROCESSING' && (
                <span className="inline-flex items-center gap-1.5 px-2 py-0.5 rounded-full bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-[11px] font-medium text-teal-700 dark:text-teal-400 animate-pulse">
                  <span className="w-1.5 h-1.5 rounded-full bg-teal-600 dark:bg-teal-400" />
                  <span>Polishing via local AI...</span>
                </span>
              )}
            </div>
            <div
              ref={transcriptScrollRef}
              className="flex-1 overflow-y-auto pr-1 min-h-0"
            >
              {transcriptPreviewText ? (
                <p className="text-sm text-yap-text font-normal leading-relaxed break-words">
                  {transcriptPreviewText}
                </p>
              ) : (
                <p className="text-xs text-yap-text-dim italic leading-relaxed">
                  {state === 'LISTENING'
                    ? 'Listening for speech input...'
                    : 'Your live speech stream and polished output will appear here in real time.'}
                </p>
              )}
            </div>
          </div>
        </div>

        {/* Right Side: Push-To-Talk Button & Mode Switcher */}
        <div className="w-full lg:w-2/5 flex flex-col items-center justify-center border-t lg:border-t-0 lg:border-l border-yap-border pt-6 lg:pt-0 lg:pl-8 space-y-6">
          {/* Central Push-to-Talk Interactive Button */}
          <div className="flex flex-col items-center">
            <button
              type="button"
              onClick={handleClickToggle}
              onMouseDown={handleMouseDown}
              onMouseUp={handleMouseUp}
              onMouseLeave={handleMouseLeave}
              aria-label={
                state === 'LISTENING'
                  ? 'Stop dictation'
                  : state === 'PROCESSING'
                  ? 'Processing dictation'
                  : 'Push to talk'
              }
              aria-pressed={state === 'LISTENING'}
              title="Click to toggle or press and hold to dictate"
              className={`relative flex items-center justify-center w-24 h-24 rounded-full transition-all duration-200 shadow-lg cursor-pointer focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-teal-500/30 ${
                isPressing ? 'scale-95' : ''
              } ${
                state === 'LISTENING'
                  ? 'bg-red-500 text-white ring-4 ring-red-500/25 scale-105'
                  : state === 'PROCESSING'
                  ? 'bg-teal-600 dark:bg-teal-400 text-white dark:text-zinc-950 animate-pulse'
                  : 'bg-yap-badge-bg text-yap-badge-text hover:opacity-90 hover:ring-4 hover:ring-teal-500/20 active:scale-95'
              }`}
            >
              {state === 'LISTENING' ? (
                <Square className="w-8 h-8 fill-current" />
              ) : (
                <Mic className="w-9 h-9" />
              )}

              {state === 'LISTENING' && (
                <span className="absolute inset-0 rounded-full border-2 border-red-400 animate-ping opacity-60" />
              )}
            </button>

            <span className="mt-3 text-xs font-medium text-yap-text">
              {state === 'LISTENING'
                ? 'Click or release to finish'
                : state === 'PROCESSING'
                ? 'Processing speech...'
                : 'Push to talk'}
            </span>
            <span className="mt-1.5 inline-flex items-center gap-1.5 text-[11px] text-yap-text-dim">
              <kbd className="px-1.5 py-0.5 rounded-md bg-yap-input-bg border border-yap-input-border border-b-2 font-mono text-[10px] font-medium text-yap-text shadow-sm">
                Caps Lock
              </kbd>
              <span>Hold to dictate</span>
            </span>
          </div>

          {/* Active Dictation Mode 2x2 Selector */}
          <div className="w-full">
            <div className="text-xs font-medium text-yap-text-muted mb-2.5 text-left">
              Active dictation mode
            </div>
            <div className="grid grid-cols-2 gap-2">
              {MODE_CHIPS.map(({ mode: chipMode, label, Icon }) => {
                const isActive = mode === chipMode;
                return (
                  <button
                    key={chipMode}
                    type="button"
                    aria-pressed={isActive}
                    onClick={() => handleSelectMode(chipMode)}
                    className={`flex items-center justify-start gap-2 px-3 py-2.5 rounded-xl text-xs font-medium leading-none border transition-colors cursor-pointer ${
                      isActive
                        ? 'bg-teal-500/[0.12] border-teal-600/40 dark:border-teal-400/40 text-teal-700 dark:text-teal-300 shadow-sm'
                        : 'bg-yap-input-bg border-yap-input-border text-yap-text-muted hover:text-yap-text hover:bg-yap-card-hover'
                    }`}
                  >
                    <Icon
                      className={`w-3.5 h-3.5 shrink-0 ${
                        isActive
                          ? 'text-teal-700 dark:text-teal-400'
                          : 'text-yap-text-dim'
                      }`}
                    />
                    <span className="truncate">{label}</span>
                  </button>
                );
              })}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
