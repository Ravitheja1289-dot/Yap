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

/**
 * FloatingHudPill - Minimalist Yap Floating HUD Widget.
 *
 * Implements the signature minimalist Yap floating capsule:
 *
 * 1. Resting / Idle State (Not Hovered):
 *    - Sleek black oblong capsule with crisp white microphone: `[ 🎙 ]`.
 *    - Compact footprint, zero visual noise, sits subtly at bottom-center of active display.
 *
 * 2. Hovered State (Hovered):
 *    - Smooth spring animation expands the widget horizontally to reveal the TWO options:
 *      • Option 1: Status / Record button with concentric rings & mint-green indicator badge `( ⊚ 🟢 )`.
 *      • Option 2: Vibrant royal blue action button with white asterisk/sparkle `( ✻ )`.
 *    - Left-clicking Option 2 opens the Studio Hub & Settings; Right-clicking cycles dictation modes.
 *
 * 3. Active Recording State (Listening):
 *    - Automatically transitions to full live visualizer:
 *      • Pulsing red recording dot (`🔴`).
 *      • 60 FPS dot-matrix frequency audio waveform (`DotMatrixWaveform`).
 *      • Digital duration timer (`0:00`).
 *      • Mode pill (`[ ✨ Auto Polish ]`).
 *
 * 4. Processing / Success / Error States:
 *    - Purple polishing spinner (`[ ⚙ Polishing... ]`).
 *    - Green checkmark confirmation (`[ ✓ Inserted ]`).
 *    - Error recovery chip with reset click.
 */
export const FloatingHudPill: React.FC<FloatingHudPillProps> = ({
  stateMachine,
  onOpenSettings,
  onOpenHub,
  onDockToMain,
}) => {
  const [context, setContext] = useState<HudContext>(stateMachine.getContext());
  const [isHovered, setIsHovered] = useState<boolean>(false);
  const hoverTimeoutRef = useRef<NodeJS.Timeout | null>(null);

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
    // Smooth 250ms debounce before collapsing options to prevent jitter when cursor glides near edges
    hoverTimeoutRef.current = setTimeout(() => {
      setIsHovered(false);
    }, 250);
  };

  const handleMouseDown = async (e: React.MouseEvent) => {
    // Only drag with primary left mouse button
    if (e.button !== 0) return;

    // Do not initiate drag if user clicked an interactive button or control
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
      // Standalone browser preview drag mode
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
  } = context;

  const cycleMode = () => {
    const modes: DictationMode[] = ['AUTO_POLISH', 'CODE', 'FORMAL', 'RAW'];
    const nextIdx = (modes.indexOf(mode) + 1) % modes.length;
    stateMachine.transition({ type: 'SET_MODE', mode: modes[nextIdx] });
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

  const formatTimer = (totalSeconds: number) => {
    const mins = Math.floor(totalSeconds / 60);
    const secs = totalSeconds % 60;
    return `${mins}:${secs.toString().padStart(2, '0')}`;
  };

  const getModeIcon = (m: DictationMode) => {
    switch (m) {
      case 'AUTO_POLISH':
        return <Sparkles className="w-3.5 h-3.5 text-sky-400 group-hover/action:rotate-12 transition-transform" />;
      case 'CODE':
        return <Code className="w-3.5 h-3.5 text-sky-400 group-hover/action:scale-110 transition-transform" />;
      case 'FORMAL':
        return <FileText className="w-3.5 h-3.5 text-sky-400 group-hover/action:scale-110 transition-transform" />;
      default:
        return <MessageSquare className="w-3.5 h-3.5 text-sky-400 group-hover/action:scale-110 transition-transform" />;
    }
  };

  const getModeLabel = (m: DictationMode) => {
    switch (m) {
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

  // WCAG focus-visible ring styles for accessible keyboard navigation
  const FOCUS_RING =
    'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-sky-400 focus-visible:ring-offset-2 focus-visible:ring-offset-zinc-950';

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
      className={`flex items-center justify-center p-2 relative select-none ${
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
            ? 'bg-zinc-950/95 border border-zinc-700/80 shadow-[0_8px_30px_rgba(0,0,0,0.85)]'
            : isProcessing
            ? 'bg-zinc-950/95 border border-purple-500/50 shadow-[0_8px_30px_rgba(168,85,247,0.3)]'
            : isSuccess
            ? 'bg-zinc-950/95 border border-emerald-500/50 shadow-[0_8px_30px_rgba(52,211,153,0.3)]'
            : isError
            ? 'bg-zinc-950/95 border border-rose-500/50 shadow-[0_8px_30px_rgba(244,63,94,0.3)]'
            : 'bg-transparent'
        }`}
      >
        {/* Model Download Progress View */}
        {state === 'IDLE' && isDownloadingModel && (
          <div
            className="flex items-center justify-between text-xs text-white/90 gap-2 px-3 py-1 bg-zinc-950/95 border border-amber-500/40 rounded-full shadow-2xl animate-yap-fade-in"
            data-tauri-drag-region
          >
            <div className="flex items-center gap-2 min-w-0" data-tauri-drag-region>
              <Loader2 className="w-3.5 h-3.5 text-amber-400 animate-spin shrink-0" />
              <div className="flex flex-col min-w-0">
                <div className="flex items-center gap-1.5 font-medium text-[11px] text-amber-300 truncate">
                  <span>Downloading Model</span>
                  <span className="font-mono font-bold">{modelDownloadProgress?.percent ?? 0}%</span>
                </div>
                <div className="w-20 h-1 bg-white/10 rounded-full overflow-hidden mt-0.5">
                  <div
                    className="h-full bg-amber-400 transition-all duration-150"
                    style={{ width: `${modelDownloadProgress?.percent ?? 0}%` }}
                  />
                </div>
              </div>
            </div>
            <span className="text-[10px] font-mono text-sky-400 shrink-0">
              {modelDownloadProgress?.speed_mbps.toFixed(1) ?? '12.4'} MB/s
            </span>
          </div>
        )}

        {/* -------------------------------------------------------------------------------- */}
        {/* VIEW 1: SIGNATURE YAP FLOATING WIDGET (Idle & Resting State)                     */}
        {/* [ 🎙 ] ( ⊚ 🟢 ) ( ✻ ) with smooth hover reveal of 2 options                     */}
        {/* -------------------------------------------------------------------------------- */}
        {(!isDownloadingModel || state !== 'IDLE') && state === 'IDLE' && (
          <div
            className="flex items-center gap-1.5 whitespace-nowrap"
            data-tauri-drag-region
          >
            {/* 1. Microphone Oblong Capsule ([ 🎙 ]) - Always visible, primary anchor */}
            <button
              onClick={(e) => {
                e.stopPropagation();
                stateMachine.toggleDictation();
              }}
              onMouseDown={(e) => e.stopPropagation()}
              data-no-drag="true"
              style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
              className={`h-8 px-4 rounded-full bg-black hover:bg-zinc-900 border border-white/15 hover:border-white/25 flex items-center justify-center transition-all duration-200 cursor-pointer shadow-[0_4px_16px_rgba(0,0,0,0.7)] hover:scale-105 active:scale-95 group/mic shrink-0 ${FOCUS_RING}`}
              title="Click to Dictate (or Press & Hold CapsLock)"
              aria-label="Click to Dictate"
            >
              <Mic className="w-4 h-4 text-white group-hover/mic:scale-110 transition-transform" />
            </button>

            {/* 2 & 3. Hover Options Container: Smooth horizontal spring expansion */}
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
                className={`w-8 h-8 rounded-full bg-[#18181b] hover:bg-[#27272a] border border-white/15 relative flex items-center justify-center transition-all cursor-pointer shadow-[0_4px_14px_rgba(0,0,0,0.5)] hover:scale-105 active:scale-95 group/ring shrink-0 ${FOCUS_RING}`}
                title="Voice Engine Ready (Click to Start Dictation)"
                aria-label="Voice Engine Ready"
              >
                {/* Concentric Circle Record Icon */}
                <div className="w-4.5 h-4.5 rounded-full border border-white flex items-center justify-center">
                  <div className="w-1.5 h-1.5 rounded-full bg-white" />
                </div>

                {/* Mint-Green Status Indicator Dot Badge */}
                <span
                  className="w-2.5 h-2.5 rounded-full absolute -top-0.5 -right-0.5 border-2 border-zinc-950 bg-[#2dd4bf] shadow-[0_0_8px_rgba(45,212,191,0.8)] transition-all"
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
                title={`${getModeLabel(mode)} / Open Studio Hub (Right-click to switch mode)`}
                aria-label="Open Studio Hub and Settings"
              >
                <Asterisk className="w-4.5 h-4.5 text-white stroke-[2.5] group-hover/action:rotate-45 transition-transform" />
              </button>
            </div>
          </div>
        )}

        {/* -------------------------------------------------------------------------------- */}
        {/* VIEW 2: ACTIVE RECORDING STATE (Listening)                                       */}
        {/* Expands into 60 FPS dot-matrix frequency waveform, timer, and mode capsule       */}
        {/* -------------------------------------------------------------------------------- */}
        {isRecording && (
          <div
            className="flex items-center gap-2 px-2 py-0.5 animate-yap-fade-in whitespace-nowrap"
            data-tauri-drag-region
          >
            {/* Glowing Pulsing Red Dot */}
            <button
              onClick={(e) => {
                e.stopPropagation();
                stateMachine.toggleDictation();
              }}
              onMouseDown={(e) => e.stopPropagation()}
              data-no-drag="true"
              style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
              className={`relative flex items-center justify-center w-7 h-7 rounded-full bg-zinc-900 border border-zinc-800 cursor-pointer shrink-0 group/rec ${FOCUS_RING}`}
              title="Click to Stop Dictation"
              aria-label="Click to Stop Dictation"
            >
              <div className="w-3.5 h-3.5 rounded-full bg-[#ef4444] shadow-[0_0_12px_rgba(239,68,68,0.95)] animate-pulse group-hover/rec:scale-110 transition-transform" />
            </button>

            {/* Dot-Matrix Audio Visualizer Canvas */}
            <div className="flex items-center justify-center px-1" data-tauri-drag-region>
              <DotMatrixWaveform
                isRecording={true}
                stateMachine={stateMachine}
                frequencyBands={frequencyBands}
                width={115}
                height={16}
                dotCount={24}
              />
            </div>

            {/* Digital Duration Timer */}
            <span
              data-tauri-drag-region
              className="font-mono text-xs text-zinc-300 font-medium px-1 select-none shrink-0"
            >
              {formatTimer(audioDurationSeconds)}
            </span>

            {/* Auto Polish Capsule Button */}
            <button
              onClick={handleOpenStudio}
              onContextMenu={handleModeContextMenu}
              onMouseDown={(e) => e.stopPropagation()}
              data-no-drag="true"
              style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
              className={`h-7 px-3 rounded-full bg-zinc-900 hover:bg-zinc-800 border border-zinc-700/60 flex items-center gap-1.5 cursor-pointer transition-all hover:scale-105 active:scale-95 group/action shrink-0 shadow-sm ${FOCUS_RING}`}
              title={`${getModeLabel(mode)} (Right-click to switch mode)`}
              aria-label="Dictation Mode / Auto Polish"
            >
              {getModeIcon(mode)}
              <span className="text-xs font-medium text-zinc-200">{getModeLabel(mode)}</span>
            </button>
          </div>
        )}

        {/* -------------------------------------------------------------------------------- */}
        {/* VIEW 3: PROCESSING STATE                                                         */}
        {/* -------------------------------------------------------------------------------- */}
        {isProcessing && (
          <div
            className="flex items-center gap-2 px-3 py-1 text-xs text-purple-200 animate-yap-fade-in whitespace-nowrap"
            data-tauri-drag-region
          >
            <Loader2 className="w-4 h-4 text-purple-400 animate-spin shrink-0" />
            <span className="font-medium text-[12px] tracking-tight">Polishing transcript...</span>
          </div>
        )}

        {/* -------------------------------------------------------------------------------- */}
        {/* VIEW 4: PASTING STATE                                                            */}
        {/* -------------------------------------------------------------------------------- */}
        {isPasting && (
          <div
            className="flex items-center gap-2 px-3 py-1 text-xs text-emerald-200 animate-yap-fade-in whitespace-nowrap"
            data-tauri-drag-region
          >
            <div className="w-2.5 h-2.5 rounded-full bg-emerald-400 animate-ping shrink-0" />
            <span className="font-medium text-[12px] tracking-tight">
              Pasting into {targetApp || 'window'}...
            </span>
          </div>
        )}

        {/* -------------------------------------------------------------------------------- */}
        {/* VIEW 5: SUCCESS STATE                                                            */}
        {/* -------------------------------------------------------------------------------- */}
        {isSuccess && (
          <div
            className="flex items-center gap-2 px-3 py-1 text-xs text-emerald-400 font-medium animate-yap-fade-in whitespace-nowrap"
            data-tauri-drag-region
          >
            <Check className="w-4 h-4 text-emerald-400 shrink-0" />
            <span className="text-[12px] tracking-tight">Inserted cleanly</span>
          </div>
        )}

        {/* -------------------------------------------------------------------------------- */}
        {/* VIEW 6: ERROR STATE                                                              */}
        {/* -------------------------------------------------------------------------------- */}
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
                stateMachine.transition({ type: 'RESET' });
              }
            }}
          >
            <AlertCircle className="w-3.5 h-3.5 text-rose-500 shrink-0" />
            <span className="truncate max-w-[160px] text-[11px] font-medium">
              {errorMessage || 'Audio capture failed'}
            </span>
          </div>
        )}

        {/* Live Streamed Tokens Chip below the floating dock */}
        {transcriptionStream && (isRecording || isProcessing) && (
          <div
            data-tauri-drag-region
            className="absolute top-full left-1/2 -translate-x-1/2 mt-1.5 px-3 py-1 rounded-full bg-zinc-950/95 backdrop-blur-xl border border-zinc-800 text-xs text-zinc-100 shadow-2xl truncate max-w-[280px] cursor-grab active:cursor-grabbing flex items-center gap-1.5 animate-yap-fade-in z-20 select-none"
          >
            <span className="text-zinc-500 font-mono text-[9px] shrink-0 font-bold uppercase">LIVE:</span>
            <span className="truncate">{transcriptionStream}</span>
          </div>
        )}
      </div>
    </div>
  );
};

export default FloatingHudPill;
