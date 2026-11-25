import React from 'react';
import {
  Activity,
  Layers,
  Settings,
  Keyboard,
  Radio,
  Sparkles,
} from 'lucide-react';
import { HudContext, HudStateMachine } from '../../state/hudStateMachine';

interface StudioNavbarProps {
  context: HudContext;
  stateMachine: HudStateMachine;
  onOpenSettings: () => void;
  onToggleDevWindow?: () => void;
  isDevMode?: boolean;
  currentWindow?: string;
}

export const StudioNavbar: React.FC<StudioNavbarProps> = ({
  context,
  stateMachine,
  onOpenSettings,
  onToggleDevWindow,
  isDevMode,
  currentWindow,
}) => {
  const { state, isWidgetVisible, settings } = context;

  const handleToggleWidget = () => {
    stateMachine.toggleWidgetWindow(!isWidgetVisible);
  };

  const getStatusBadge = () => {
    switch (state) {
      case 'LISTENING':
        return (
          <div className="flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-red-500/15 border border-red-500/30 text-red-400 text-xs font-medium">
            <span className="w-2 h-2 rounded-full bg-red-500 animate-ping" />
            <span>Listening</span>
          </div>
        );
      case 'PROCESSING':
        return (
          <div className="flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-purple-500/15 border border-purple-500/30 text-purple-400 text-xs font-medium">
            <Activity className="w-3.5 h-3.5 animate-spin" />
            <span>Transcribing</span>
          </div>
        );
      case 'PASTING':
        return (
          <div className="flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-emerald-500/15 border border-emerald-500/30 text-emerald-400 text-xs font-medium">
            <span className="w-2 h-2 rounded-full bg-emerald-400 animate-pulse" />
            <span>Injecting</span>
          </div>
        );
      case 'IDLE':
      default:
        return (
          <div className="flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-emerald-500/10 border border-emerald-500/20 text-emerald-400 text-xs font-medium">
            <span className="w-2 h-2 rounded-full bg-emerald-400 animate-pulse" />
            <span>System Ready</span>
          </div>
        );
    }
  };

  return (
    <header className="w-full bg-slate-900/80 border-b border-white/10 backdrop-blur-xl px-6 py-3.5 flex items-center justify-between sticky top-0 z-40 select-none shadow-lg">
      {/* Brand & App Title */}
      <div className="flex items-center gap-3">
        <div className="flex items-center justify-center w-9 h-9 rounded-xl bg-[#f4f4f5] text-[#09090b] shadow-sm border border-[#27272a]">
          <Sparkles className="w-5 h-5 text-white" />
        </div>
        <div className="flex flex-col">
          <div className="flex items-center gap-2">
            <h1 className="text-base font-bold text-white tracking-tight">Yap</h1>
            <span className="text-[10px] px-1.5 py-0.5 rounded bg-sky-500/20 text-sky-300 font-mono font-medium">
              v0.1.0
            </span>
          </div>
          <p className="text-xs text-slate-400 font-normal">Ambient Voice Dictation</p>
        </div>

        {/* Global Status Badge */}
        <div className="ml-4 hidden sm:block">
          {getStatusBadge()}
        </div>
      </div>

      {/* Middle Status / Device Badges */}
      <div className="hidden lg:flex items-center gap-3 text-xs">
        {/* Audio Device Indicator */}
        <div className="flex items-center gap-2 px-3 py-1.5 rounded-xl bg-slate-800/80 border border-white/10 text-slate-300">
          <Radio className="w-3.5 h-3.5 text-emerald-400 animate-pulse" />
          <span className="truncate max-w-[200px]">{settings.audioDevice}</span>
        </div>

        {/* Hotkey Badge */}
        <div className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-slate-800/80 border border-white/10 text-slate-300 font-mono text-[11px]">
          <Keyboard className="w-3.5 h-3.5 text-sky-400" />
          <span>{settings.hotkey}</span>
        </div>
      </div>

      {/* Right Controls */}
      <div className="flex items-center gap-2.5">
        {/* Floating Widget Toggle Button */}
        <button
          onClick={handleToggleWidget}
          className={`flex items-center gap-2 px-3 py-1.5 rounded-xl text-xs font-medium transition-all duration-200 border ${
            isWidgetVisible
              ? 'bg-sky-500/20 hover:bg-sky-500/30 text-sky-300 border-sky-500/40 shadow-sm shadow-sky-500/10'
              : 'bg-white/5 hover:bg-white/10 text-slate-400 border-white/10'
          }`}
          title={isWidgetVisible ? 'Hide floating HUD pill' : 'Show floating HUD pill'}
        >
          <Layers className="w-3.5 h-3.5 text-sky-400" />
          <span className="hidden md:inline">
            {isWidgetVisible ? 'Widget Visible' : 'Show Widget'}
          </span>
          <span
            className={`w-1.5 h-1.5 rounded-full ${
              isWidgetVisible ? 'bg-sky-400' : 'bg-slate-600'
            }`}
          />
        </button>

        {/* In browser dev mode: switch to widget window view */}
        {isDevMode && onToggleDevWindow && (
          <button
            onClick={onToggleDevWindow}
            className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-xl bg-amber-500/15 hover:bg-amber-500/25 border border-amber-500/30 text-amber-300 text-xs font-mono transition-colors"
            title="Switch between Studio and Widget view in dev mode"
          >
            <span>View: {currentWindow === 'widget' ? 'Widget' : 'Studio'}</span>
          </button>
        )}

        {/* Settings Modal Button */}
        <button
          onClick={onOpenSettings}
          className="flex items-center justify-center w-8 h-8 rounded-xl bg-slate-800/80 hover:bg-slate-700/80 border border-white/10 text-slate-300 hover:text-white transition-colors"
          title="Settings & Preferences"
        >
          <Settings className="w-4 h-4" />
        </button>
      </div>
    </header>
  );
};
