import React, { useState, useEffect } from 'react';
import { Sun, Moon, Bell, Minus, Square, Copy, Maximize2, X } from 'lucide-react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { invoke } from '@tauri-apps/api/core';
import { isTauriEnvironment } from '../../state/hudStateMachine';

interface TopWindowBarProps {
  onToggleTheme?: (newTheme: 'dark' | 'light') => void;
  theme?: 'dark' | 'light';
  isDark?: boolean;
  isWidgetVisible?: boolean;
  onToggleWidget?: () => void;
}

/**
 * TopWindowBar - Sleek monochrome window header for Yap Desktop.
 *
 * Features:
 * - Native window drag region for smooth desktop movement
 * - Sun/Moon theme toggle with persistent localStorage & document class sync
 * - Notification bell with subtle unread indicator dot
 * - Prominent Widget Status Chip / Toggle Button (Active with green dot / Off)
 * - Native desktop window controls (Minimize, Maximize/Restore, Close)
 * - 100% monochrome flat styling with dynamic CSS variables
 */
export const TopWindowBar: React.FC<TopWindowBarProps> = ({
  onToggleTheme,
  theme: propTheme,
  isDark = true,
  isWidgetVisible = true,
  onToggleWidget,
}) => {
  const [theme, setTheme] = useState<'dark' | 'light'>(() => {
    if (typeof window !== 'undefined') {
      const saved = localStorage.getItem('yap-theme') as 'dark' | 'light' | null;
      if (saved === 'dark' || saved === 'light') return saved;
    }
    return propTheme || (isDark ? 'dark' : 'light');
  });

  const [hasNotifications] = useState(true);
  const [isMaximized, setIsMaximized] = useState(false);

  // Sync theme with DOM and localStorage on initial mount
  useEffect(() => {
    const savedTheme = (localStorage.getItem('yap-theme') as 'dark' | 'light' | null) || propTheme || (isDark ? 'dark' : 'light') || 'dark';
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
      // In browser fallback mode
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
  }, [propTheme]);

  const handleThemeToggle = () => {
    const newTheme: 'dark' | 'light' = theme === 'dark' ? 'light' : 'dark';
    setTheme(newTheme);
    const isDarkTheme = newTheme === 'dark';
    document.documentElement.classList.toggle('dark', isDarkTheme);
    document.body.classList.toggle('dark', isDarkTheme);
    localStorage.setItem('yap-theme', newTheme);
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

  return (
    <header className="w-full h-10 bg-yap-sidebar border-b border-yap-border flex items-center justify-between px-4 select-none z-50 flex-shrink-0 transition-colors">
      {/* Left empty drag area (Window Drag & Double-Click Maximize Region) */}
      <div
        data-tauri-drag-region
        onDoubleClick={handleMaximize}
        className="flex items-center gap-3 flex-1 h-full cursor-default select-none"
      >
        {/* Subtle status indicator */}
        <div data-tauri-drag-region className="flex items-center gap-1.5 text-[11px] text-yap-text-dim font-medium tracking-wide">
          <span className="w-1.5 h-1.5 rounded-full bg-yap-badge-bg transition-colors" />
          <span className="text-yap-text-muted">Yap Desktop</span>
        </div>

        {/* Prominent Widget Status Chip / Toggle Button */}
        {onToggleWidget && (
          <button
            onClick={(e) => {
              e.stopPropagation();
              onToggleWidget();
            }}
            onMouseDown={(e) => e.stopPropagation()}
            style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
            className={`flex items-center gap-1.5 px-2.5 py-1 rounded-full text-[11px] font-medium border transition-all duration-200 cursor-pointer ${
              isWidgetVisible
              ? 'bg-emerald-50 text-emerald-700 border-emerald-300 hover:bg-emerald-100 dark:bg-emerald-950/40 dark:text-emerald-300 dark:border-emerald-500/40 dark:hover:bg-emerald-900/50 shadow-sm'
              : 'bg-yap-card text-yap-text-muted border-yap-border hover:bg-yap-card-hover hover:text-yap-text'
            }`}
            title={isWidgetVisible ? 'Floating HUD Widget is active. Click to hide.' : 'Floating HUD Widget is off. Click to summon.'}
          >
            <span
              className={`w-2 h-2 rounded-full transition-all duration-300 ${
                isWidgetVisible
                  ? 'bg-emerald-400 shadow-[0_0_8px_#34d399] animate-pulse'
                  : 'bg-yap-text-dim'
              }`}
            />
            <span className="font-sans font-medium">
              {isWidgetVisible ? 'Widget: Active' : 'Widget: Off'}
            </span>
          </button>
        )}
      </div>

      {/* Right Controls (Explicitly Non-Draggable Window Controls) */}
      <div
        className="flex items-center gap-1 z-50"
        style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
      >
        {/* Theme Toggle (Sun/Moon) */}
        <button
          onClick={handleThemeToggle}
          onMouseDown={(e) => e.stopPropagation()}
          aria-label="Toggle theme"
          className="p-1.5 rounded-md text-yap-text-muted hover:text-yap-text hover:bg-yap-card-hover transition-colors cursor-pointer"
          title={`Switch to ${theme === 'dark' ? 'light' : 'dark'} theme`}
          style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
        >
          {theme === 'dark' ? (
            <Sun className="w-4 h-4 stroke-[1.75]" />
          ) : (
            <Moon className="w-4 h-4 stroke-[1.75]" />
          )}
        </button>

        {/* Notification Bell */}
        <button
          onMouseDown={(e) => e.stopPropagation()}
          aria-label="Notifications"
          className="relative p-1.5 rounded-md text-yap-text-muted hover:text-yap-text hover:bg-yap-card-hover transition-colors cursor-pointer"
          title="Notifications"
          style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
        >
          <Bell className="w-4 h-4 stroke-[1.75]" />
          {hasNotifications && (
            <span className="absolute top-1 right-1 w-1.5 h-1.5 bg-yap-badge-bg rounded-full ring-2 ring-yap-sidebar" />
          )}
        </button>

        <div className="h-4 w-px bg-yap-border mx-1" />

        {/* Window Controls: Minimize, Maximize/Restore, Close */}
        <button
          onClick={handleMinimize}
          onMouseDown={(e) => e.stopPropagation()}
          aria-label="Minimize"
          className="p-1.5 rounded-md text-yap-text-muted hover:text-yap-text hover:bg-yap-card-hover transition-colors cursor-pointer"
          title="Minimize window"
          style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
        >
          <Minus className="w-3.5 h-3.5 stroke-[2]" />
        </button>

        <button
          onClick={handleMaximize}
          onMouseDown={(e) => e.stopPropagation()}
          aria-label={isMaximized ? "Restore window" : "Maximize window"}
          className="p-1.5 rounded-md text-yap-text-muted hover:text-yap-text hover:bg-yap-card-hover transition-colors cursor-pointer"
          title={isMaximized ? "Restore window" : "Maximize window"}
          style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
        >
          {isMaximized ? (
            <Copy className="w-3 h-3 stroke-[2] rotate-90" />
          ) : (
            <Square className="w-3 h-3 stroke-[2]" />
          )}
        </button>

        {/* Fullscreen Toggle */}
        <button
          onClick={handleToggleFullscreen}
          onMouseDown={(e) => e.stopPropagation()}
          aria-label="Toggle Full Screen (F11)"
          className="p-1.5 rounded-md text-yap-text-muted hover:text-yap-text hover:bg-yap-card-hover transition-colors cursor-pointer"
          title="Toggle Full Screen (F11)"
          style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
        >
          <Maximize2 className="w-3.5 h-3.5 stroke-[2]" />
        </button>

        <button
          onClick={handleClose}
          onMouseDown={(e) => e.stopPropagation()}
          aria-label="Close"
          className="p-1.5 rounded-md text-yap-text-muted hover:text-white hover:bg-[#e81123] transition-colors cursor-pointer"
          title="Close window"
          style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
        >
          <X className="w-3.5 h-3.5 stroke-[2]" />
        </button>
      </div>
    </header>
  );
};
