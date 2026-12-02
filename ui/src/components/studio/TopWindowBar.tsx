import React, { useState, useEffect } from 'react';
import { Sun, Moon, Minus, Square, Copy, Maximize2, X, Layers } from 'lucide-react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { invoke } from '@tauri-apps/api/core';
import { DictationMode, HudState, isTauriEnvironment } from '../../state/hudStateMachine';

export interface TopWindowBarProps {
  onToggleTheme?: (newTheme: 'dark' | 'light') => void;
  theme?: 'dark' | 'light';
  isDark?: boolean;
  isWidgetVisible?: boolean;
  onToggleWidget?: () => void;
  engineState?: HudState;
  activeMode?: DictationMode;
  hotkey?: string;
}

const formatModeLabel = (mode: DictationMode): string => {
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

const extractKeycapLabel = (hotkey?: string): string => {
  if (!hotkey) return 'Caps Lock';
  const cleaned = hotkey.replace(/\s*\(.*?\)\s*/g, '').trim();
  return cleaned || 'Caps Lock';
};

const getEngineReadinessMeta = (
  state: HudState
): { label: string; dotClass: string; textClass: string } => {
  switch (state) {
    case 'LISTENING':
      return {
        label: 'Listening',
        dotClass: 'bg-rose-500 animate-pulse',
        textClass: 'text-rose-600 dark:text-rose-400',
      };
    case 'PROCESSING':
      return {
        label: 'Polishing',
        dotClass: 'bg-violet-500 animate-pulse',
        textClass: 'text-violet-600 dark:text-violet-400',
      };
    case 'PASTING':
      return {
        label: 'Inserting',
        dotClass: 'bg-yap-accent animate-pulse',
        textClass: 'text-yap-accent',
      };
    case 'ERROR':
      return {
        label: 'Capture error',
        dotClass: 'bg-rose-500',
        textClass: 'text-rose-600 dark:text-rose-400',
      };
    case 'SUCCESS':
    case 'IDLE':
    default:
      return {
        label: 'Engine ready',
        dotClass: 'bg-yap-accent',
        textClass: 'text-yap-text-muted',
      };
  }
};

/**
 * TopWindowBar - Native Drag Titlebar & Engine Telemetry Strip for Yap Studio.
 *
 * Features:
 * - Native Tauri drag region with double-click maximize support.
 * - Live engine readiness indicator with Signal Mint status dot, active mode chip, and hotkey keycap.
 * - HUD Pill visibility toggle (`HUD Visible` / `Summon HUD`).
 * - Persistent light/dark theme switcher.
 * - Native Minimize, Maximize/Restore, Fullscreen (F11), and Close window controls.
 */
export const TopWindowBar: React.FC<TopWindowBarProps> = ({
  onToggleTheme,
  theme: propTheme,
  isDark = true,
  isWidgetVisible = true,
  onToggleWidget,
  engineState = 'IDLE',
  activeMode = 'AUTO_POLISH',
  hotkey = 'Caps Lock (Hold to Dictate)',
}) => {
  const [theme, setTheme] = useState<'dark' | 'light'>(() => {
    if (typeof window !== 'undefined') {
      const saved = localStorage.getItem('yap-theme') as 'dark' | 'light' | null;
      if (saved === 'dark' || saved === 'light') return saved;
    }
    return propTheme || (isDark ? 'dark' : 'light');
  });

  const [isMaximized, setIsMaximized] = useState(false);

  // Sync theme with DOM on initial mount
  useEffect(() => {
    const savedTheme =
      (typeof window !== 'undefined'
        ? (localStorage.getItem('yap-theme') as 'dark' | 'light' | null)
        : null) ||
      propTheme ||
      (isDark ? 'dark' : 'light') ||
      'dark';
    setTheme(savedTheme);
    const isDarkTheme = savedTheme === 'dark';
    document.documentElement.classList.toggle('dark', isDarkTheme);
    document.body.classList.toggle('dark', isDarkTheme);
  }, []);

  // Track window maximized state
  useEffect(() => {
    if (!isTauriEnvironment()) return;
    try {
      const win = getCurrentWindow();
      win.isMaximized().then(setIsMaximized).catch(() => {});
      const unlistenPromise = win.onResized(() => {
        win.isMaximized().then(setIsMaximized).catch(() => {});
      });
      return () => {
        unlistenPromise.then((unlisten) => unlisten()).catch(() => {});
      };
    } catch {
      // Browser preview fallback
    }
  }, []);

  // Update when propTheme changes externally
  useEffect(() => {
    if (propTheme && propTheme !== theme) {
      setTheme(propTheme);
      const isDarkTheme = propTheme === 'dark';
      document.documentElement.classList.toggle('dark', isDarkTheme);
      document.body.classList.toggle('dark', isDarkTheme);
    }
  }, [propTheme, theme]);

  const handleThemeToggle = () => {
    const newTheme: 'dark' | 'light' = theme === 'dark' ? 'light' : 'dark';
    setTheme(newTheme);
    const isDarkTheme = newTheme === 'dark';
    document.documentElement.classList.toggle('dark', isDarkTheme);
    document.body.classList.toggle('dark', isDarkTheme);
    try {
      localStorage.setItem('yap-theme', newTheme);
    } catch {
      // Ignore storage failures
    }
    if (onToggleTheme) {
      onToggleTheme(newTheme);
    }
  };

  const handleMinimize = async () => {
    try {
      await getCurrentWindow().minimize();
    } catch {
      try {
        await invoke('minimize_window');
      } catch (err) {
        console.warn('Failed to minimize window:', err);
      }
    }
  };

  const handleMaximize = async () => {
    try {
      await getCurrentWindow().toggleMaximize();
      const max = await getCurrentWindow().isMaximized();
      setIsMaximized(max);
    } catch {
      try {
        const isMax = await invoke<boolean>('toggle_maximize_window');
        setIsMaximized(isMax);
      } catch (err) {
        console.warn('Failed to toggle maximize window:', err);
      }
    }
  };

  const handleToggleFullscreen = async () => {
    try {
      const win = getCurrentWindow();
      const current = await win.isFullscreen();
      await win.setFullscreen(!current);
    } catch {
      try {
        await invoke('toggle_fullscreen');
      } catch (err) {
        console.warn('Failed to toggle fullscreen:', err);
      }
    }
  };

  const handleClose = async () => {
    try {
      await getCurrentWindow().close();
    } catch {
      try {
        await invoke('close_window');
      } catch (err) {
        console.warn('Failed to close window:', err);
      }
    }
  };

  const readiness = getEngineReadinessMeta(engineState);
  const keycap = extractKeycapLabel(hotkey);
  const focusRing =
    'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-yap-accent';

  return (
    <header className="w-full h-10 bg-yap-sidebar border-b border-yap-border flex items-center justify-between px-2 sm:px-4 select-none z-50 flex-shrink-0 transition-colors">
      {/* Left Drag Area: Engine Readiness, Active Mode, and Trigger Keycap */}
      <div
        data-tauri-drag-region
        onDoubleClick={handleMaximize}
        className="flex items-center gap-2 sm:gap-2.5 flex-1 h-full cursor-default select-none min-w-0"
      >
        <div
          data-tauri-drag-region
          className="inline-flex items-center gap-1.5 px-2 py-0.5 rounded-md bg-yap-card border border-yap-border text-[11px] font-medium whitespace-nowrap shrink-0"
        >
          <span className={`w-1.5 h-1.5 rounded-full shrink-0 ${readiness.dotClass}`} />
          <span className={readiness.textClass}>{readiness.label}</span>
        </div>

        <span
          data-tauri-drag-region
          className="hidden sm:inline-flex items-center px-2 py-0.5 rounded-md bg-yap-input-bg border border-yap-input-border text-[11px] font-medium text-yap-text-muted"
        >
          {formatModeLabel(activeMode)}
        </span>

        <kbd
          data-tauri-drag-region
          className="hidden md:inline-flex items-center px-1.5 py-0.5 rounded bg-yap-card border border-yap-border text-[10px] font-mono text-yap-text-dim"
        >
          {keycap}
        </kbd>
      </div>

      {/* Right Controls (Explicitly Non-Draggable Window Controls) */}
      <div
        className="flex items-center gap-1.5 z-50 shrink-0"
        style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
      >
        {/* HUD Pill Visibility Toggle */}
        {onToggleWidget && (
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onToggleWidget();
            }}
            onMouseDown={(e) => e.stopPropagation()}
            style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
            className={`flex items-center gap-1.5 px-2.5 py-1 rounded-lg text-[11px] font-medium border transition-colors cursor-pointer ${focusRing} ${
              isWidgetVisible
                ? 'bg-yap-accent-soft text-yap-accent border-teal-600/35 dark:border-[#2dd4bf]/35'
                : 'bg-yap-card text-yap-text-muted border-yap-border hover:bg-yap-card-hover hover:text-yap-text'
            }`}
            title={
              isWidgetVisible
                ? 'Floating HUD pill is visible. Click to hide.'
                : 'Floating HUD pill is hidden. Click to summon.'
            }
          >
            <Layers className="w-3 h-3 shrink-0" />
            <span>{isWidgetVisible ? 'HUD Visible' : 'Summon HUD'}</span>
          </button>
        )}

        {/* Light / Dark Theme Switcher */}
        <button
          type="button"
          onClick={handleThemeToggle}
          onMouseDown={(e) => e.stopPropagation()}
          aria-label="Toggle theme"
          className={`p-1.5 rounded-md text-yap-text-muted hover:text-yap-text hover:bg-yap-card-hover transition-colors cursor-pointer ${focusRing}`}
          title={`Switch to ${theme === 'dark' ? 'light' : 'dark'} theme`}
          style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
        >
          {theme === 'dark' ? (
            <Sun className="w-3.5 h-3.5 stroke-[1.8]" />
          ) : (
            <Moon className="w-3.5 h-3.5 stroke-[1.8]" />
          )}
        </button>

        <div className="h-4 w-px bg-yap-border mx-0.5" />

        {/* Native Window Controls: Minimize, Maximize/Restore, Fullscreen, Close */}
        <button
          type="button"
          onClick={handleMinimize}
          onMouseDown={(e) => e.stopPropagation()}
          aria-label="Minimize"
          className={`p-1.5 rounded-md text-yap-text-muted hover:text-yap-text hover:bg-yap-card-hover transition-colors cursor-pointer ${focusRing}`}
          title="Minimize window"
          style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
        >
          <Minus className="w-3.5 h-3.5 stroke-[2]" />
        </button>

        <button
          type="button"
          onClick={handleMaximize}
          onMouseDown={(e) => e.stopPropagation()}
          aria-label={isMaximized ? 'Restore window' : 'Maximize window'}
          className={`p-1.5 rounded-md text-yap-text-muted hover:text-yap-text hover:bg-yap-card-hover transition-colors cursor-pointer ${focusRing}`}
          title={isMaximized ? 'Restore window' : 'Maximize window'}
          style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
        >
          {isMaximized ? (
            <Copy className="w-3 h-3 stroke-[2] rotate-90" />
          ) : (
            <Square className="w-3 h-3 stroke-[2]" />
          )}
        </button>

        <button
          type="button"
          onClick={handleToggleFullscreen}
          onMouseDown={(e) => e.stopPropagation()}
          aria-label="Toggle Full Screen (F11)"
          className={`p-1.5 rounded-md text-yap-text-muted hover:text-yap-text hover:bg-yap-card-hover transition-colors cursor-pointer ${focusRing}`}
          title="Toggle Full Screen (F11)"
          style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
        >
          <Maximize2 className="w-3.5 h-3.5 stroke-[2]" />
        </button>

        <button
          type="button"
          onClick={handleClose}
          onMouseDown={(e) => e.stopPropagation()}
          aria-label="Close"
          className={`p-1.5 rounded-md text-yap-text-muted hover:text-white hover:bg-[#e81123] transition-colors cursor-pointer ${focusRing}`}
          title="Close window"
          style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
        >
          <X className="w-3.5 h-3.5 stroke-[2]" />
        </button>
      </div>
    </header>
  );
};
