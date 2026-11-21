import React, { useState, useEffect } from 'react';
import { Mic, Check, Loader2, AlertCircle, Settings, Sparkles, Code, FileText, MessageSquare } from 'lucide-react';
import { DynamicWaveformCanvas } from './DynamicWaveformCanvas';
import { HudContext, HudStateMachine, DictationMode } from '../../state/hudStateMachine';

interface FloatingHudPillProps {
  stateMachine: HudStateMachine;
  onOpenSettings?: () => void;
}

/**
 * FloatingHudPill - Primary Wispr Flow Clone HUD Overlay.
 * 
 * Features:
 * - Rounded capsule shape floating unobtrusively above any app.
 * - Dynamic status indicator (pulsing red listening dot, spinning loader, success checkmark).
 * - Real-time reactive 120 FPS audio visualizer bars.
 * - Mode indicator pills (Auto-Polish, Code, Formal, Chat).
 * - Live partial transcription stream view.
 */
export const FloatingHudPill: React.FC<FloatingHudPillProps> = ({
  stateMachine,
  onOpenSettings,
}) => {
  const [context, setContext] = useState<HudContext>(stateMachine.getContext());

  useEffect(() => {
    return stateMachine.subscribe(setContext);
  }, [stateMachine]);

  const { state, mode, audioDurationSeconds, transcriptionStream, errorMessage, targetApp } = context;

  const formatTimer = (totalSeconds: number) => {
    const mins = Math.floor(totalSeconds / 60);
    const secs = totalSeconds % 60;
    return `${mins}:${secs.toString().padStart(2, '0')}`;
  };

  const getModeIcon = (m: DictationMode) => {
    switch (m) {
      case 'AUTO_POLISH': return <Sparkles className="w-3.5 h-3.5 text-sky-400" />;
      case 'CODE': return <Code className="w-3.5 h-3.5 text-emerald-400" />;
      case 'FORMAL': return <FileText className="w-3.5 h-3.5 text-indigo-400" />;
      default: return <MessageSquare className="w-3.5 h-3.5 text-amber-400" />;
    }
  };

  return (
    <div className="flex items-center justify-center p-2">
      <div
        className={`hud-glass-panel relative flex items-center gap-3 px-4 py-2.5 rounded-full text-white ${
          state === 'LISTENING' ? 'listening' : ''
        } ${state === 'PROCESSING' ? 'processing' : ''} ${
          state === 'SUCCESS' ? 'success' : ''
        }`}
        style={{
          minWidth: state === 'IDLE' ? '180px' : '360px',
          maxWidth: '540px',
        }}
      >
        {/* Status Dot / Icon */}
        <div className="flex items-center justify-center w-6 h-6 rounded-full bg-white/5 border border-white/10 shrink-0">
          {state === 'LISTENING' && (
            <div className="w-3 h-3 rounded-full bg-red-500 recording-dot shadow-[0_0_8px_#ef4444]" />
          )}
          {state === 'PROCESSING' && (
            <Loader2 className="w-3.5 h-3.5 text-purple-400 animate-spin" />
          )}
          {state === 'PASTING' && (
            <div className="w-3 h-3 rounded-full bg-emerald-400 animate-ping" />
          )}
          {state === 'SUCCESS' && (
            <Check className="w-3.5 h-3.5 text-emerald-400" />
          )}
          {state === 'ERROR' && (
            <AlertCircle className="w-3.5 h-3.5 text-rose-500" />
          )}
          {state === 'IDLE' && (
            <Mic className="w-3.5 h-3.5 text-white/50" />
          )}
        </div>

        {/* Center Content: Idle / Waveform / Transcription / Status */}
        <div className="flex items-center gap-3 flex-1 min-w-0">
          {state === 'IDLE' && (
            <div className="flex items-center justify-between w-full text-xs text-white/60">
              <span className="font-medium tracking-wide">Press & Hold CapsLock</span>
              <button
                onClick={onOpenSettings}
                className="p-1 hover:text-white transition-colors"
                title="Settings"
              >
                <Settings className="w-3.5 h-3.5 text-white/40 hover:text-white" />
              </button>
            </div>
          )}

          {state === 'LISTENING' && (
            <>
              <DynamicWaveformCanvas isRecording={true} width={130} height={24} />
              <div className="text-[11px] font-mono text-white/70 shrink-0">
                {formatTimer(audioDurationSeconds)}
              </div>
              <div className="flex items-center gap-1.5 px-2 py-0.5 rounded-full bg-white/5 border border-white/10 text-[10px] text-white/70 shrink-0">
                {getModeIcon(mode)}
                <span className="capitalize">{mode.toLowerCase().replace('_', ' ')}</span>
              </div>
            </>
          )}

          {state === 'PROCESSING' && (
            <div className="flex items-center gap-2 text-xs text-purple-200">
              <span className="animate-pulse">Polishing transcript...</span>
            </div>
          )}

          {state === 'PASTING' && (
            <div className="flex items-center gap-2 text-xs text-emerald-200">
              <span>Pasting into {targetApp}...</span>
            </div>
          )}

          {state === 'SUCCESS' && (
            <div className="flex items-center gap-2 text-xs text-emerald-400 font-medium">
              <span>Inserted cleanly</span>
            </div>
          )}

          {state === 'ERROR' && (
            <div className="flex items-center gap-1.5 text-xs text-rose-400">
              <span>{errorMessage || 'Failed to capture audio'}</span>
            </div>
          )}
        </div>

        {/* Streamed Tokens Live Preview if present */}
        {transcriptionStream && (state === 'LISTENING' || state === 'PROCESSING') && (
          <div className="absolute top-full left-0 right-0 mt-2 px-4 py-2 rounded-2xl bg-black/85 backdrop-blur-xl border border-white/10 text-xs text-white/90 shadow-2xl truncate">
            <span className="text-white/40 mr-1.5 font-mono text-[10px]">LIVE:</span>
            {transcriptionStream}
          </div>
        )}
      </div>
    </div>
  );
};
