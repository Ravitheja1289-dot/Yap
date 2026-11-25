import React, { useState } from 'react';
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

interface LiveStudioCardProps {
  context: HudContext;
  stateMachine: HudStateMachine;
}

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

  const formatTimer = (totalSeconds: number) => {
    const mins = Math.floor(totalSeconds / 60);
    const secs = totalSeconds % 60;
    return `${mins}:${secs.toString().padStart(2, '0')}`;
  };

  const handleMouseDown = () => {
    setIsPressing(true);
    if (state === 'IDLE') {
      stateMachine.toggleDictation();
    }
  };

  const handleMouseUp = () => {
    setIsPressing(false);
    if (state === 'LISTENING') {
      stateMachine.toggleDictation();
    }
  };

  const handleClickToggle = () => {
    stateMachine.toggleDictation();
  };

  const handleSelectMode = (newMode: DictationMode) => {
    stateMachine.transition({ type: 'SET_MODE', mode: newMode });
  };

  return (
    <div className="w-full bg-slate-900/60 border border-white/10 rounded-3xl p-6 sm:p-8 backdrop-blur-xl shadow-2xl relative overflow-hidden">
      {/* Background ambient decorative glow */}
      <div className="absolute -top-32 -left-32 w-72 h-72 bg-sky-500/10 rounded-full blur-3xl pointer-events-none" />
      <div className="absolute -bottom-32 -right-32 w-72 h-72 bg-purple-500/10 rounded-full blur-3xl pointer-events-none" />

      <div className="flex flex-col lg:flex-row items-center justify-between gap-8 relative z-10">
        {/* Left Side: Visualizer & Live Transcription preview */}
        <div className="w-full lg:w-3/5 flex flex-col space-y-4">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <span className="text-xs font-semibold uppercase tracking-wider text-slate-400">
                Live Studio Waveform
              </span>
              {state === 'LISTENING' && (
                <span className="flex items-center gap-1 text-[11px] font-mono text-red-400 bg-red-500/10 px-2 py-0.5 rounded-full border border-red-500/20">
                  <span className="w-1.5 h-1.5 rounded-full bg-red-500 animate-ping" />
                  REC {formatTimer(audioDurationSeconds)}
                </span>
              )}
            </div>

            {/* Target App Badge */}
            <div className="flex items-center gap-1.5 text-xs text-slate-400 bg-slate-800/80 px-2.5 py-1 rounded-xl border border-white/5">
              <span className="w-1.5 h-1.5 rounded-full bg-emerald-400" />
              <span>Target: <strong className="text-slate-200">{targetApp}</strong></span>
            </div>
          </div>

          {/* Real-time Waveform Canvas Container */}
          <div className="w-full h-24 bg-slate-950/70 rounded-2xl border border-white/5 flex items-center justify-center p-3 relative overflow-hidden">
            {state === 'LISTENING' ? (
              <DynamicWaveformCanvas
                isRecording={true}
                frequencyBands={frequencyBands}
                width={420}
                height={68}
              />
            ) : (
              <div className="flex flex-col items-center justify-center text-slate-500 space-y-1">
                <Volume2 className="w-6 h-6 opacity-40 animate-pulse" />
                <span className="text-xs font-mono">Microphone Standby • Press & hold or click mic to begin</span>
              </div>
            )}
          </div>

          {/* Live Transcript Stream Preview Box */}
          <div className="w-full min-h-[72px] bg-slate-950/50 rounded-2xl border border-white/5 p-4 flex flex-col justify-center">
            <div className="flex items-center justify-between text-[11px] text-slate-400 font-mono mb-1">
              <span>LIVE TRANSCRIPT PREVIEW</span>
              {state === 'PROCESSING' && (
                <span className="text-purple-400 animate-pulse">Polishing via local AI...</span>
              )}
            </div>
            {transcriptionStream || finalText ? (
              <p className="text-sm text-slate-100 font-normal leading-relaxed break-words">
                {transcriptionStream || finalText}
              </p>
            ) : (
              <p className="text-xs text-slate-500 italic">
                {state === 'LISTENING'
                  ? 'Listening for speech input...'
                  : 'Your live speech stream and polished output will appear here in real time.'}
              </p>
            )}
          </div>
        </div>

        {/* Right Side: Push-To-Talk Button & Mode Switcher */}
        <div className="w-full lg:w-2/5 flex flex-col items-center justify-center border-t lg:border-t-0 lg:border-l border-white/10 pt-6 lg:pt-0 lg:pl-8 space-y-6">
          {/* Central Push-to-Talk Interactive Button */}
          <div className="flex flex-col items-center">
            <button
              onClick={handleClickToggle}
              onMouseDown={handleMouseDown}
              onMouseUp={handleMouseUp}
              className={`relative flex items-center justify-center w-24 h-24 rounded-full transition-all duration-300 shadow-2xl cursor-pointer ${
                isPressing ? 'scale-95 ring-2 ring-white/50' : ''
              } ${
                state === 'LISTENING'
                  ? 'bg-red-500 text-white shadow-red-500/40 ring-4 ring-red-500/30 scale-105'
                  : state === 'PROCESSING'
                  ? 'bg-purple-600 text-white shadow-purple-500/40 animate-pulse'
                  : 'bg-[#f4f4f5] text-[#09090b] hover:bg-white active:scale-95'
              }`}
              title="Click to toggle or Press & Hold to dictate"
            >
              {state === 'LISTENING' ? (
                <Square className="w-8 h-8 fill-current" />
              ) : (
                <Mic className="w-9 h-9" />
              )}

              {/* Pulsing visual rings while listening */}
              {state === 'LISTENING' && (
                <span className="absolute inset-0 rounded-full border-2 border-red-400 animate-ping opacity-60" />
              )}
            </button>

            <span className="mt-3 text-xs font-medium text-slate-300">
              {state === 'LISTENING'
                ? 'Click or Release to Finish'
                : 'Push to Talk'}
            </span>
            <span className="text-[11px] text-slate-500 font-mono">
              Caps Lock (Hold to Dictate)
            </span>
          </div>

          {/* Mode Selector Chips */}
          <div className="w-full">
            <div className="text-[11px] text-slate-400 font-semibold uppercase tracking-wider mb-2 text-center">
              Active Dictation Mode
            </div>
            <div className="grid grid-cols-2 gap-2">
              <button
                onClick={() => handleSelectMode('AUTO_POLISH')}
                className={`flex items-center gap-2 p-2 rounded-xl text-xs font-medium transition-all ${
                  mode === 'AUTO_POLISH'
                    ? 'bg-sky-500/20 text-sky-300 border border-sky-500/40 shadow-sm'
                    : 'bg-slate-800/60 hover:bg-slate-800 text-slate-400 border border-white/5'
                }`}
              >
                <Sparkles className="w-3.5 h-3.5 text-sky-400 shrink-0" />
                <span className="truncate">Auto-Polish</span>
              </button>

              <button
                onClick={() => handleSelectMode('CODE')}
                className={`flex items-center gap-2 p-2 rounded-xl text-xs font-medium transition-all ${
                  mode === 'CODE'
                    ? 'bg-emerald-500/20 text-emerald-300 border border-emerald-500/40 shadow-sm'
                    : 'bg-slate-800/60 hover:bg-slate-800 text-slate-400 border border-white/5'
                }`}
              >
                <Code className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
                <span className="truncate">Code</span>
              </button>

              <button
                onClick={() => handleSelectMode('FORMAL')}
                className={`flex items-center gap-2 p-2 rounded-xl text-xs font-medium transition-all ${
                  mode === 'FORMAL'
                    ? 'bg-indigo-500/20 text-indigo-300 border border-indigo-500/40 shadow-sm'
                    : 'bg-slate-800/60 hover:bg-slate-800 text-slate-400 border border-white/5'
                }`}
              >
                <FileText className="w-3.5 h-3.5 text-indigo-400 shrink-0" />
                <span className="truncate">Formal</span>
              </button>

              <button
                onClick={() => handleSelectMode('RAW')}
                className={`flex items-center gap-2 p-2 rounded-xl text-xs font-medium transition-all ${
                  mode === 'RAW'
                    ? 'bg-amber-500/20 text-amber-300 border border-amber-500/40 shadow-sm'
                    : 'bg-slate-800/60 hover:bg-slate-800 text-slate-400 border border-white/5'
                }`}
              >
                <Volume2 className="w-3.5 h-3.5 text-amber-400 shrink-0" />
                <span className="truncate">Raw</span>
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
