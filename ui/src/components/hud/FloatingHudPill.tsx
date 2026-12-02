import React, { useState, useEffect, useRef } from 'react';
import {
  Mic,
  Sparkles,
  Asterisk,
  Check,
  Loader2,
  AlertCircle,
  Code,
  FileText,
  MessageSquare,
} from 'lucide-react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { DotMatrixWaveform } from './DotMatrixWaveform';
import {
  HudContext,
  HudStateMachine,
  DictationMode,
  isTauriEnvironment,
} from '../../state/hudStateMachine';

export interface FloatingHudPillProps {
  stateMachine: HudStateMachine;
  onOpenSettings?: () => void;
  onOpenHub?: () => void;
  onDockToMain?: () => void;
}

const DICTATION_MODES: readonly DictationMode[] = ['AUTO_POLISH', 'CODE', 'FORMAL', 'RAW'];

const getModeLabel = (mode: DictationMode): string => {
  switch (mode) {
    case 'AUTO_POLISH':
      return 'Auto Polish';
    case 'CODE':
      return 'Code';
    case 'FORMAL':
      return 'Formal';
    default:
      return 'Raw';
  }
};

const formatTimer = (totalSeconds: number): string => {
  const mins = Math.floor(totalSeconds / 60);
  const secs = totalSeconds % 60;
  return `${mins}:${secs.toString().padStart(2, '0')}`;
};

/**
 * FloatingHudPill - Minimalist Yap Floating HUD Widget.
 *
 * Preserves the hardware-crafted Wispr-style floating capsule interaction:
 *
 * 1. Resting / Idle State (Not Hovered):
 *    - Sleek black oblong capsule with crisp hairline border and white microphone: `[ 🎙 ]`.
 *
 * 2. Hovered State (Hovered):
 *    - Smooth horizontal expansion reveals two tactile options:
 *      • Option 1: Concentric status/record ring with Signal Mint (`#2dd4bf`) ready badge `( ⊚ 🟢 )`.
 *      • Option 2: Royal blue Studio/action trigger with white asterisk `( ✻ )` (left-click opens Studio/Hub, right-click cycles modes).
 *
 * 3. Active Recording State (Listening):
 *    - Expands inside the 340x92 widget footprint into:
 *      • Pulsing recording stop dot
 *      • 60 FPS `DotMatrixWaveform` visualizer
 *      • Tabular digital duration timer (`tabular-nums font-mono`)
 *      • Mode chip (`Auto Polish` / `Code` / `Formal` / `Raw`) with Signal Mint accents
 */
export const FloatingHudPill: React.FC<FloatingHudPillProps> = ({
  stateMachine,
  onOpenSettings,
  onOpenHub,
  onDockToMain,
}) => {
  const [context, setContext] = useState<HudContext>(() => stateMachine.getContext());
  const [isHovered, setIsHovered] = useState<boolean>(false);
  const hoverTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  // Standalone browser preview drag state (fallback when running outside Tauri)
  const [position, setPosition] = useState<{ x: number; y: number }>({ x: 0, y: 0 });
  const [isDragging, setIsDragging] = useState<boolean>(false);
  const dragStartRef = useRef<{ mouseX: number; mouseY: number; posX: number; posY: number }>({
    mouseX: 0,
    mouseY: 0,
    posX: 0,
    posY: 0,
  });

  const isTauri = isTauriEnvironment();

  useEffect(() => {
    return stateMachine.subscribe(setContext);
  }, [stateMachine]);

  useEffect(() => {
    return () => {
      if (hoverTimeoutRef.current) {
        clearTimeout(hoverTimeoutRef.current);
        hoverTimeoutRef.current = null;
      }
    };
  }, []);

  // Handle browser drag listeners when active
  useEffect(() => {
    if (!isDragging) return;

    const handleMouseMove = (e: MouseEvent) => {
      const dx = e.clientX - dragStartRef.current.mouseX;
      const dy = e.clientY - dragStartRef.current.mouseY;
      setPosition({
        x: dragStartRef.current.posX + dx,
        y: dragStartRef.current.posY + dy,
      });
    };

    const handleMouseUp = () => {
      setIsDragging(false);
    };

    window.addEventListener('mousemove', handleMouseMove);
    window.addEventListener('mouseup', handleMouseUp);

    return () => {
      window.removeEventListener('mousemove', handleMouseMove);
      window.removeEventListener('mouseup', handleMouseUp);
    };
  }, [isDragging]);

  const handleMouseEnter = () => {
    if (hoverTimeoutRef.current) {
      clearTimeout(hoverTimeoutRef.current);
      hoverTimeoutRef.current = null;
    }
    setIsHovered(true);
  };

  const handleMouseLeave = () => {
    hoverTimeoutRef.current = setTimeout(() => {
      setIsHovered(false);
    }, 250);
  };

  const handleMouseDown = async (e: React.MouseEvent) => {
    if (e.button !== 0) return;

    const target = e.target as HTMLElement;
    if (target.closest('button, [data-no-drag="true"], input, select, textarea')) {
      return;
    }

    if (isTauri) {
      try {
        const win = getCurrentWindow();
        await win.startDragging();
      } catch (err) {
        console.warn('Tauri startDragging failed:', err);
      }
    } else {
      e.preventDefault();
      setIsDragging(true);
      dragStartRef.current = {
        mouseX: e.clientX,
        mouseY: e.clientY,
        posX: position.x,
        posY: position.y,
      };
    }
  };

  const handleResetPosition = (e: React.MouseEvent) => {
    const target = e.target as HTMLElement;
    if (target.closest('button, [data-no-drag="true"], input, select, textarea')) return;
    if (!isTauri) {
      setPosition({ x: 0, y: 0 });
    }
  };

  const {
    state,
    mode,
    audioDurationSeconds,
    transcriptionStream,
    errorMessage,
    targetApp,
    isDownloadingModel,
    modelDownloadProgress,
    frequencyBands,
    isHandsFree,
    isCommandMode,
  } = context;

  const cycleMode = () => {
    const nextIdx = (DICTATION_MODES.indexOf(mode) + 1) % DICTATION_MODES.length;
    stateMachine.transition({ type: 'SET_MODE', mode: DICTATION_MODES[nextIdx] });
  };

  const handleOpenStudio = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (onOpenSettings) {
      onOpenSettings();
    } else if (onOpenHub) {
      onOpenHub();
    } else if (onDockToMain) {
      onDockToMain();
    } else {
      stateMachine.openStudioWindow();
    }
  };

  const handleModeContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    cycleMode();
  };

  const renderModeIcon = (m: DictationMode) => {
    const iconCls = 'w-3.5 h-3.5 text-[#2dd4bf] shrink-0 transition-transform duration-150';
    switch (m) {
      case 'AUTO_POLISH':
        return <Sparkles className={`${iconCls} group-hover/action:rotate-12`} />;
      case 'CODE':
        return <Code className={`${iconCls} group-hover/action:scale-110`} />;
      case 'FORMAL':
        return <FileText className={`${iconCls} group-hover/action:scale-110`} />;
      default:
        return <MessageSquare className={`${iconCls} group-hover/action:scale-110`} />;
    }
  };

  // Accessible Signal Mint focus-visible ring
  const FOCUS_RING =
    'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#2dd4bf] focus-visible:ring-offset-2 focus-visible:ring-offset-zinc-950';

  const isRecording = state === 'LISTENING';
  const isProcessing = state === 'PROCESSING';
  const isPasting = state === 'PASTING';
  const isSuccess = state === 'SUCCESS';
  const isError = state === 'ERROR';

  return (
    <div
      data-tauri-drag-region
      onMouseDown={handleMouseDown}
      onDoubleClick={handleResetPosition}
      onMouseEnter={handleMouseEnter}
      onMouseLeave={handleMouseLeave}
      className={`flex items-center justify-center p-1.5 relative select-none ${
        isDragging ? 'cursor-grabbing' : 'cursor-grab'
      }`}
      style={{
        transform:
          !isTauri && (position.x !== 0 || position.y !== 0)
            ? `translate3d(${position.x}px, ${position.y}px, 0)`
            : undefined,
        transition: isDragging ? 'none' : 'transform 0.1s ease-out',
      }}
    >
      {/* Floating Yap Dock Container */}
      <div
        data-tauri-drag-region
        onMouseEnter={handleMouseEnter}
        onMouseLeave={handleMouseLeave}
        className={`relative flex items-center p-1 rounded-full text-white cursor-grab active:cursor-grabbing transition-all duration-300 ease-out ${
          isRecording
            ? 'bg-zinc-950/95 border border-white/15 shadow-[0_10px_28px_rgba(0,0,0,0.88),0_0_0_1px_rgba(45,212,191,0.18)]'
            : isProcessing
            ? 'bg-zinc-950/95 border border-violet-400/45 shadow-[0_8px_28px_rgba(139,92,246,0.25)]'
            : isPasting || isSuccess
            ? 'bg-zinc-950/95 border border-[#2dd4bf]/50 shadow-[0_8px_28px_rgba(45,212,191,0.22)]'
            : isError
            ? 'bg-zinc-950/95 border border-rose-500/50 shadow-[0_8px_28px_rgba(244,63,94,0.25)]'
            : 'bg-transparent'
        }`}
      >
        {/* Model Download Progress View */}
        {state === 'IDLE' && isDownloadingModel && (
          <div
            className="flex items-center justify-between text-xs text-white/90 gap-2 px-3 py-1 bg-zinc-950/95 border border-white/15 rounded-full shadow-2xl animate-yap-fade-in"
            data-tauri-drag-region
          >
            <div className="flex items-center gap-2 min-w-0" data-tauri-drag-region>
              <Loader2 className="w-3.5 h-3.5 text-[#2dd4bf] animate-spin shrink-0" />
              <div className="flex flex-col min-w-0">
                <div className="flex items-center gap-1.5 font-medium text-[11px] text-zinc-100 truncate">
                  <span>Downloading model</span>
                  <span className="font-mono tabular-nums font-semibold text-[#2dd4bf]">
                    {modelDownloadProgress?.percent ?? 0}%
                  </span>
                </div>
                <div className="w-20 h-1 bg-white/10 rounded-full overflow-hidden mt-0.5">
                  <div
                    className="h-full bg-[#2dd4bf] transition-all duration-150"
                    style={{ width: `${modelDownloadProgress?.percent ?? 0}%` }}
                  />
                </div>
              </div>
            </div>
            <span className="text-[10px] font-mono tabular-nums text-zinc-400 shrink-0">
              {modelDownloadProgress?.speed_mbps.toFixed(1) ?? '0.0'} MB/s
            </span>
          </div>
        )}

        {/* VIEW 1: SIGNATURE YAP FLOATING WIDGET (Idle & Resting State) */}
        {state === 'IDLE' && !isDownloadingModel && (
          <div
            className="flex items-center gap-1.5 whitespace-nowrap"
            data-tauri-drag-region
          >
            {/* 1. Resting Microphone Capsule ([ 🎙 ]) */}
            <button
              onClick={(e) => {
                e.stopPropagation();
                stateMachine.toggleDictation();
              }}
              onMouseDown={(e) => e.stopPropagation()}
              data-no-drag="true"
              style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
              className={`h-8 px-4 rounded-full bg-black hover:bg-zinc-900 border border-white/15 hover:border-white/25 flex items-center justify-center transition-all duration-200 cursor-pointer shadow-[0_4px_16px_rgba(0,0,0,0.75)] hover:scale-105 active:scale-95 group/mic shrink-0 ${FOCUS_RING}`}
              title="Click to dictate (or hold Caps Lock)"
              aria-label="Click to dictate"
            >
              <Mic className="w-4 h-4 text-white group-hover/mic:scale-110 transition-transform" />
            </button>

            {/* 2 & 3. Hover Options Container: Smooth horizontal spring reveal */}
            <div
              className={`flex items-center gap-1.5 overflow-hidden transition-all duration-300 ease-[cubic-bezier(0.16,1,0.3,1)] ${
                isHovered
                  ? 'max-w-[120px] opacity-100 translate-x-0'
                  : 'max-w-0 opacity-0 -translate-x-2 pointer-events-none'
              }`}
            >
              {/* Option 1: Status / Record Ring Button (( ⊚ 🟢 )) */}
              <button
                onClick={(e) => {
                  e.stopPropagation();
                  stateMachine.toggleDictation();
                }}
                onMouseDown={(e) => e.stopPropagation()}
                data-no-drag="true"
                style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
                className={`w-8 h-8 rounded-full bg-zinc-900 hover:bg-zinc-800 border border-white/15 hover:border-[#2dd4bf]/50 relative flex items-center justify-center transition-all cursor-pointer shadow-[0_4px_14px_rgba(0,0,0,0.55)] hover:scale-105 active:scale-95 group/ring shrink-0 ${FOCUS_RING}`}
                title="Voice engine ready (click to start dictation)"
                aria-label="Voice engine ready"
              >
                <div className="w-4 h-4 rounded-full border border-white/90 flex items-center justify-center">
                  <div className="w-1.5 h-1.5 rounded-full bg-white" />
                </div>

                {/* Signal Mint Ready Indicator Dot Badge */}
                <span
                  className="w-2.5 h-2.5 rounded-full absolute -top-0.5 -right-0.5 border-2 border-zinc-950 bg-[#2dd4bf] shadow-[0_0_8px_rgba(45,212,191,0.85)] transition-all"
                  aria-hidden="true"
                />
              </button>

              {/* Option 2: Royal Blue Action / Studio Button (( ✻ )) */}
              <button
                onClick={handleOpenStudio}
                onContextMenu={handleModeContextMenu}
                onMouseDown={(e) => e.stopPropagation()}
                data-no-drag="true"
                style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
                className={`w-8 h-8 rounded-full bg-[#2563eb] hover:bg-[#1d4ed8] text-white flex items-center justify-center shadow-[0_4px_14px_rgba(37,99,235,0.45)] transition-all cursor-pointer hover:scale-105 active:scale-95 group/action shrink-0 border border-white/20 ${FOCUS_RING}`}
                title={`${getModeLabel(mode)} · Open Studio (right-click to switch mode)`}
                aria-label="Open Studio and settings"
              >
                <Asterisk className="w-4 h-4 text-white stroke-[2.5] group-hover/action:rotate-45 transition-transform" />
              </button>
            </div>
          </div>
        )}

        {/* VIEW 2: ACTIVE RECORDING STATE (Listening) */}
        {isRecording && (
          <div
            className="flex items-center gap-2 px-1.5 py-0.5 animate-yap-fade-in whitespace-nowrap"
            data-tauri-drag-region
          >
            {/* Pulsing Red Recording Dot */}
            <button
              onClick={(e) => {
                e.stopPropagation();
                stateMachine.toggleDictation();
              }}
              onMouseDown={(e) => e.stopPropagation()}
              data-no-drag="true"
              style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
              className={`relative flex items-center justify-center w-7 h-7 rounded-full bg-zinc-900 border border-white/10 hover:border-rose-400/50 cursor-pointer shrink-0 group/rec transition-colors ${FOCUS_RING}`}
              title="Click to stop dictation"
              aria-label="Click to stop dictation"
            >
              <div className="w-3 h-3 rounded-full bg-[#ef4444] shadow-[0_0_10px_rgba(239,68,68,0.9)] animate-pulse group-hover/rec:scale-110 transition-transform" />
            </button>

            {/* 60 FPS Dot-Matrix Audio Visualizer */}
            <div className="flex items-center justify-center px-0.5" data-tauri-drag-region>
              <DotMatrixWaveform
                isRecording={true}
                stateMachine={stateMachine}
                frequencyBands={frequencyBands}
                width={106}
                height={16}
                dotCount={24}
              />
            </div>

            {/* Tabular Digital Duration Timer */}
            <span
              data-tauri-drag-region
              className="font-mono tabular-nums text-[11px] text-zinc-200 font-medium w-9 text-center select-none shrink-0"
            >
              {formatTimer(audioDurationSeconds)}
            </span>

            {/* Mode Capsule Button */}
            <button
              onClick={handleOpenStudio}
              onContextMenu={handleModeContextMenu}
              onMouseDown={(e) => e.stopPropagation()}
              data-no-drag="true"
              style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
              className={`h-7 px-2.5 rounded-full bg-zinc-900 hover:bg-zinc-800 border border-white/15 hover:border-[#2dd4bf]/45 flex items-center gap-1.5 cursor-pointer transition-all active:scale-95 group/action shrink-0 shadow-sm ${FOCUS_RING}`}
              title={`${getModeLabel(mode)} (right-click to switch mode)`}
              aria-label={`Dictation mode: ${getModeLabel(mode)}`}
            >
              {renderModeIcon(mode)}
              <span className="text-[11px] font-medium text-zinc-100">
                {isCommandMode ? 'Cmd' : getModeLabel(mode)}
              </span>
              {isHandsFree && (
                <span className="px-1 py-0.2 rounded bg-[#2dd4bf]/20 border border-[#2dd4bf]/40 text-[9px] font-semibold tracking-wider text-[#2dd4bf]">
                  HF
                </span>
              )}
            </button>
          </div>
        )}

        {/* VIEW 3: PROCESSING STATE */}
        {isProcessing && (
          <div
            className="flex items-center gap-2 px-3 py-1 text-xs text-violet-200 animate-yap-fade-in whitespace-nowrap"
            data-tauri-drag-region
          >
            <Loader2 className="w-3.5 h-3.5 text-violet-400 animate-spin shrink-0" />
            <span className="font-medium text-[12px] tracking-tight">Polishing transcript...</span>
          </div>
        )}

        {/* VIEW 4: PASTING STATE */}
        {isPasting && (
          <div
            className="flex items-center gap-2 px-3 py-1 text-xs text-[#2dd4bf] animate-yap-fade-in whitespace-nowrap"
            data-tauri-drag-region
          >
            <span className="w-2 h-2 rounded-full bg-[#2dd4bf] animate-ping shrink-0" />
            <span className="font-medium text-[12px] tracking-tight text-zinc-100 truncate max-w-[220px]">
              Inserting into {targetApp || 'window'}...
            </span>
          </div>
        )}

        {/* VIEW 5: SUCCESS STATE */}
        {isSuccess && (
          <div
            className="flex items-center gap-2 px-3 py-1 text-xs text-[#2dd4bf] font-medium animate-yap-fade-in whitespace-nowrap"
            data-tauri-drag-region
          >
            <Check className="w-3.5 h-3.5 text-[#2dd4bf] shrink-0" />
            <span className="text-[12px] tracking-tight text-zinc-100">Inserted</span>
          </div>
        )}

        {/* VIEW 6: ERROR STATE */}
        {isError && (
          <div
            onClick={(e) => {
              e.stopPropagation();
              stateMachine.transition({ type: 'RESET' });
            }}
            className={`flex items-center gap-1.5 px-3 py-1 text-xs text-rose-400 cursor-pointer animate-yap-fade-in ${FOCUS_RING} rounded-full whitespace-nowrap`}
            data-no-drag="true"
            style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
            title="Click to dismiss error"
            role="button"
            tabIndex={0}
            onKeyDown={(e) => {
              if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                stateMachine.transition({ type: 'RESET' });
              }
            }}
          >
            <AlertCircle className="w-3.5 h-3.5 text-rose-500 shrink-0" />
            <span className="truncate max-w-[190px] text-[11px] font-medium">
              {errorMessage || 'Audio capture failed'}
            </span>
          </div>
        )}

        {/* Live Streamed Tokens Chip below the floating dock */}
        {transcriptionStream && (isRecording || isProcessing) && (
          <div
            data-tauri-drag-region
            className="absolute top-full left-1/2 -translate-x-1/2 mt-1.5 px-3 py-1 rounded-full bg-zinc-950/95 backdrop-blur-xl border border-white/15 text-[11px] text-zinc-100 shadow-2xl truncate max-w-[296px] cursor-grab active:cursor-grabbing flex items-center gap-1.5 animate-yap-fade-in z-20 select-none"
          >
            <span className="w-1.5 h-1.5 rounded-full bg-[#2dd4bf] shrink-0" aria-hidden="true" />
            <span className="truncate">{transcriptionStream}</span>
          </div>
        )}
      </div>
    </div>
  );
};

export default FloatingHudPill;
