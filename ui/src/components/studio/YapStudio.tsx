import React, { useState, useEffect } from 'react';
import { Sidebar, StudioTab } from './Sidebar';
import { TopWindowBar } from './TopWindowBar';
import { HeroBanner } from './HeroBanner';
import { TranscriptionList } from './TranscriptionList';
import { StatsSidebar } from './StatsSidebar';
import { StudioSubViews } from './StudioSubViews';
import { SettingsModal } from './SettingsModal';
import { YapHubWindow } from '../hub/YapHubWindow';
import { StudioErrorBoundary } from '../common/StudioErrorBoundary';
import { HudContext, HudStateMachine, isTauriEnvironment } from '../../state/hudStateMachine';
import { ArrowDownToLine, X } from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

interface UpdateInfo {
  version: string;
  body?: string;
}

export interface YapStudioProps {
  context: HudContext;
  stateMachine: HudStateMachine;
  onToggleDevWindow?: () => void;
  isDevMode?: boolean;
  currentWindow?: string;
  theme?: 'dark' | 'light';
  onToggleTheme?: (newTheme: 'dark' | 'light') => void;
}

const extractHotkeyName = (hotkey?: string): string => {
  if (!hotkey) return 'Caps Lock';
  const cleaned = hotkey.replace(/\s*\(.*?\)\s*/g, '').trim();
  return cleaned || 'Caps Lock';
};

/**
 * YapStudio - Main Desktop Application Workstation.
 *
 * Architecture:
 * - Left 220px Navigation Rail (`Sidebar` with Signal Mint 4-bar logo & active bar)
 * - Native Drag Titlebar (`TopWindowBar` with live readiness badge, HUD toggle, theme switcher, window controls)
 * - Primary Workspace (`HeroBanner` interactive dictation bar, `TranscriptionList` activity feed, `StatsSidebar` memoized telemetry)
 * - Clean local-first typography in sentence case with Signal Mint (`#2dd4bf` / `#0d9488`) hardware accents.
 */
export const YapStudio: React.FC<YapStudioProps> = ({
  context,
  stateMachine,
  onToggleDevWindow,
  isDevMode,
  currentWindow,
  theme: propTheme,
  onToggleTheme,
}) => {
  const [activeTab, setActiveTab] = useState<StudioTab>('dictation');
  const [showSettings, setShowSettings] = useState<boolean>(false);
  const [showHub, setShowHub] = useState<boolean>(false);
  const [availableUpdate, setAvailableUpdate] = useState<UpdateInfo | null>(null);
  const [isInstallingUpdate, setIsInstallingUpdate] = useState<boolean>(false);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [theme, setTheme] = useState<'dark' | 'light'>(() => {
    if (typeof window !== 'undefined') {
      const saved = localStorage.getItem('yap-theme') as 'dark' | 'light' | null;
      if (saved === 'dark' || saved === 'light') return saved;
    }
    return propTheme || 'dark';
  });

  const { isWidgetVisible, history, settings, mode, state, activeModelId } = context;

  // Sync theme with DOM
  useEffect(() => {
    const isDark = theme === 'dark';
    document.documentElement.classList.toggle('dark', isDark);
    document.body.classList.toggle('dark', isDark);
  }, [theme]);

  // Update when propTheme changes externally
  useEffect(() => {
    if (propTheme && propTheme !== theme) {
      setTheme(propTheme);
    }
  }, [propTheme, theme]);

  // Listen for background update notifications & check once on Studio mount
  useEffect(() => {
    if (!isTauriEnvironment()) return;

    let unlisten: (() => void) | undefined;
    listen<UpdateInfo>('yap://update_available', (event) => {
      if (event.payload?.version) {
        setAvailableUpdate(event.payload);
      }
    }).then((fn) => {
      unlisten = fn;
    });

    invoke<UpdateInfo | null>('check_for_update')
      .then((info) => {
        if (info?.version) {
          setAvailableUpdate(info);
        }
      })
      .catch(() => {
        // Ignore update check failures in offline/dev environments
      });

    return () => {
      unlisten?.();
    };
  }, []);

  const handleInstallUpdate = async () => {
    if (isInstallingUpdate) return;
    setIsInstallingUpdate(true);
    setUpdateError(null);
    try {
      await invoke('install_update');
    } catch (err) {
      setUpdateError(err instanceof Error ? err.message : String(err));
      setIsInstallingUpdate(false);
    }
  };

  const handleToggleTheme = (newTheme: 'dark' | 'light') => {
    setTheme(newTheme);
    if (onToggleTheme) {
      onToggleTheme(newTheme);
    }
  };

  const handleToggleWidget = () => {
    stateMachine.toggleWidgetWindow(!isWidgetVisible);
  };

  const hotkeyLabel = extractHotkeyName(settings?.hotkey);

  return (
    <div className="w-full h-screen bg-yap-bg text-yap-text font-sans flex overflow-hidden select-none antialiased transition-colors">
      {/* 1. Left Precision Navigation Rail */}
      <Sidebar
        theme={theme}
        activeTab={activeTab}
        onTabChange={setActiveTab}
        onOpenSettings={() => setShowSettings(true)}
        onOpenHub={() => setShowHub(true)}
        activeModelId={activeModelId}
      />

      {/* 2. Main Content Right Frame */}
      <div className="flex-1 flex flex-col min-w-0 h-full overflow-hidden bg-yap-bg transition-colors">
        {/* Top Window Bar with Native Controls & Engine Readiness */}
        <TopWindowBar
          theme={theme}
          isDark={theme === 'dark'}
          onToggleTheme={handleToggleTheme}
          isWidgetVisible={isWidgetVisible}
          onToggleWidget={handleToggleWidget}
          engineState={state}
          activeMode={mode}
          hotkey={settings?.hotkey}
        />

        {/* Scrollable Main Studio Body */}
        <main className="flex-1 overflow-y-auto px-4 py-4 sm:px-6 sm:py-6 lg:px-8 lg:py-7 space-y-6">
          {/* App Update Banner */}
          {availableUpdate && (
            <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 px-4 py-3 rounded-2xl bg-yap-card border border-yap-border shadow-sm">
              <div className="flex items-center gap-3 min-w-0">
                <div className="w-8 h-8 rounded-xl bg-yap-badge-bg text-yap-badge-text flex items-center justify-center flex-shrink-0">
                  <ArrowDownToLine className="w-4 h-4" />
                </div>
                <div className="min-w-0">
                  <p className="text-xs font-semibold text-yap-text">
                    Update available: v{availableUpdate.version}
                  </p>
                  <p className="text-[11px] text-yap-text-muted truncate">
                    {updateError
                      ? `Update failed: ${updateError}`
                      : availableUpdate.body || 'A newer version of Yap is ready to install.'}
                  </p>
                </div>
              </div>
              <div className="flex items-center gap-2 flex-shrink-0">
                <button
                  onClick={handleInstallUpdate}
                  disabled={isInstallingUpdate}
                  className="px-3 py-1.5 rounded-xl bg-yap-badge-bg text-yap-badge-text text-xs font-medium hover:opacity-90 disabled:opacity-50 transition-opacity"
                >
                  {isInstallingUpdate ? 'Installing...' : 'Install & Restart'}
                </button>
                {!isInstallingUpdate && (
                  <button
                    onClick={() => setAvailableUpdate(null)}
                    className="p-1.5 rounded-lg text-yap-text-dim hover:text-yap-text hover:bg-yap-card-hover transition-colors"
                    title="Dismiss update notice"
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                )}
              </div>
            </div>
          )}

          {/* Workspace Header (shown on primary Dictation view or when dev switcher is visible) */}
          {(activeTab === 'dictation' || (isDevMode && onToggleDevWindow)) && (
            <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
              {activeTab === 'dictation' ? (
                <div className="space-y-1">
                  <div className="flex items-center flex-wrap gap-2.5">
                    <h1 className="text-xl sm:text-2xl font-semibold text-yap-text tracking-tight">
                      Dictation
                    </h1>
                    <span className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full bg-yap-card border border-yap-border text-[11px] font-medium text-yap-text-muted">
                      <span
                        className="w-1.5 h-1.5 rounded-full bg-yap-accent"
                        aria-hidden="true"
                      />
                      <span>Local Workspace · 100% On-Device</span>
                    </span>
                  </div>
                  <p className="text-xs text-yap-text-muted font-normal">
                    Hold {hotkeyLabel} to dictate anywhere
                  </p>
                </div>
              ) : (
                <div />
              )}

              {/* Dev Mode Window Switcher */}
              {isDevMode && onToggleDevWindow && (
                <button
                  type="button"
                  onClick={onToggleDevWindow}
                  className="px-2.5 py-1.5 rounded-xl bg-yap-card hover:bg-yap-card-hover border border-yap-border text-[11px] font-mono text-yap-text-muted hover:text-yap-text transition-colors cursor-pointer self-start sm:self-auto"
                  title="Switch between Studio and Widget view in dev mode"
                >
                  View: {currentWindow === 'widget' ? 'Widget' : 'Studio'}
                </button>
              )}
            </div>
          )}

          {/* Conditional Sub-View Rendering */}
          <StudioErrorBoundary fallbackTitle="Studio View Error">
            {activeTab === 'dictation' ? (
              /* Dictation Main View: Interactive Engine Bar + Activity + Telemetry */
              <div className="flex flex-col lg:flex-row gap-6 items-start">
                <div className="flex-1 min-w-0 space-y-6 w-full">
                  <HeroBanner
                    onGetStarted={handleToggleWidget}
                    theme={theme}
                    stateMachine={stateMachine}
                    context={context}
                    onOpenHub={() => setShowHub(true)}
                  />
                  <TranscriptionList
                    history={history}
                    stateMachine={stateMachine}
                    theme={theme}
                    hotkey={settings?.hotkey}
                  />
                </div>

                {/* Right Column: Memoized Vocal Telemetry */}
                <StatsSidebar history={history} currentMode={mode} />
              </div>
            ) : (
              /* Dedicated Sub-Views */
              <StudioSubViews
                activeTab={activeTab}
                context={context}
                stateMachine={stateMachine}
              />
            )}
          </StudioErrorBoundary>
        </main>
      </div>

      {/* Settings Modal */}
      {showSettings && (
        <SettingsModal
          settings={settings}
          mode={mode}
          stateMachine={stateMachine}
          onClose={() => setShowSettings(false)}
          onOpenHub={() => setShowHub(true)}
        />
      )}

      {/* Yap Hub Modal */}
      {showHub && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label="Yap Model Hub"
          onClick={() => setShowHub(false)}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/85 backdrop-blur-md p-4 animate-fade-in select-none"
        >
          <div onClick={(e) => e.stopPropagation()} className="w-full max-w-4xl max-h-[92vh] overflow-y-auto">
            <YapHubWindow onClose={() => setShowHub(false)} />
          </div>
        </div>
      )}
    </div>
  );
};
