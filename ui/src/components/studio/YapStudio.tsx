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
import { Layers, Command, ArrowDownToLine, X } from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

interface UpdateInfo {
  version: string;
  body?: string;
}

interface YapStudioProps {
  context: HudContext;
  stateMachine: HudStateMachine;
  onToggleDevWindow?: () => void;
  isDevMode?: boolean;
  currentWindow?: string;
  theme?: 'dark' | 'light';
  onToggleTheme?: (newTheme: 'dark' | 'light') => void;
}

/**
 * YapStudio - Main Desktop Application Dashboard.
 *
 * Matching the exact screenshot with 100% precision:
 * - Left Navigation Sidebar (Dictation, Notetaker, Insights, Dictionary, Snippets, Style, Scratchpad)
 * - Top Window Drag Bar with theme toggle, notification bell, window minimize/maximize/close
 * - Greeting: "Hey Ravi, get back into the flow with [Caps Lock]"
 * - Center Column: HeroBanner ("Try Yap in another app") + TranscriptionList ("TODAY")
 * - Right Column: StatsSidebar (Daily Metrics, Your Voice Profile, 100 Words Challenge)
 * - Floating Widget quick toggle & Status HUD summoner
 * - 100% monochrome palette, pure solid flat surfaces, dynamic Dark/Light theme switching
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

  const { isWidgetVisible, history, settings, mode } = context;

  // Sync theme with DOM and localStorage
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
  }, [propTheme]);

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

  return (
    <div className="w-full h-screen bg-yap-bg text-yap-text font-sans flex overflow-hidden select-none antialiased transition-colors">
      {/* 1. Left Navigation Sidebar */}
      <Sidebar
        theme={theme}
        activeTab={activeTab}
        onTabChange={setActiveTab}
        onOpenSettings={() => setShowSettings(true)}
        userName="Ravi"
        isPro={true}
      />

      {/* 2. Main Content Right Frame */}
      <div className="flex-1 flex flex-col min-w-0 h-full overflow-hidden bg-yap-bg transition-colors">
        {/* Top Window Bar with Native Controls */}
        <TopWindowBar
          theme={theme}
          isDark={theme === 'dark'}
          onToggleTheme={handleToggleTheme}
          isWidgetVisible={isWidgetVisible}
          onToggleWidget={handleToggleWidget}
        />

        {/* Scrollable Main Studio Body */}
        <main className="flex-1 overflow-y-auto px-6 py-6 sm:px-8 sm:py-7 space-y-6">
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

          {/* Top Greeting & HUD Summon Bar */}
          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 pb-2">
            {/* Greeting Header */}
            <div className="space-y-1">
              <h1 className="text-xl sm:text-2xl font-semibold text-yap-text tracking-tight flex items-center flex-wrap gap-2">
                <span>Hey Ravi, get back into the flow with</span>
                <span className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-lg bg-yap-card border border-yap-border text-yap-text text-xs font-mono font-medium shadow-sm">
                  <Command className="w-3 h-3 text-yap-text-dim" />
                  <span>Caps Lock</span>
                </span>
              </h1>
              <p className="text-xs text-yap-text-muted font-normal">
                Press and hold to dictate seamlessly into any active window or workspace.
              </p>
            </div>

            {/* Quick Actions (Floating Widget Toggle & Dev Mode View) */}
            <div className="flex items-center gap-2 flex-shrink-0">
              <button
                onClick={handleToggleWidget}
                className={`flex items-center gap-2 px-3 py-1.5 rounded-xl text-xs font-medium border transition-colors ${
                  isWidgetVisible
                    ? 'bg-yap-badge-bg text-yap-badge-text border-transparent shadow-sm'
                    : 'bg-yap-card text-yap-text-muted hover:text-yap-text border-yap-border hover:bg-yap-card-hover'
                }`}
                title={isWidgetVisible ? 'Hide floating HUD widget' : 'Summon floating HUD widget'}
              >
                <Layers className="w-3.5 h-3.5 text-yap-text-dim" />
                <span>{isWidgetVisible ? 'HUD Pill Visible' : 'Summon HUD Pill'}</span>
                <span
                  className={`w-1.5 h-1.5 rounded-full ${
                    isWidgetVisible ? 'bg-yap-badge-text' : 'bg-yap-text-dim'
                  }`}
                />
              </button>

              {/* Dev Mode Window Switcher */}
              {isDevMode && onToggleDevWindow && (
                <button
                  onClick={onToggleDevWindow}
                  className="px-2.5 py-1.5 rounded-xl bg-yap-card hover:bg-yap-card-hover border border-yap-border text-[11px] font-mono text-yap-text-muted hover:text-yap-text transition-colors"
                  title="Switch between Studio and Widget view in dev mode"
                >
                  View: {currentWindow === 'widget' ? 'Widget' : 'Studio'}
                </button>
              )}
            </div>
          </div>

          {/* Conditional Sub-View Rendering */}
          <StudioErrorBoundary fallbackTitle="Studio View Error">
            {activeTab === 'dictation' ? (
              /* Dictation Main View: Central Column + Right Stats Sidebar */
              <div className="flex flex-col lg:flex-row gap-6 items-start">
                {/* Central Column: Hero Banner + Transcription Activity List */}
                <div className="flex-1 min-w-0 space-y-6 w-full">
                  <HeroBanner onGetStarted={handleToggleWidget} />
                  <TranscriptionList history={history} stateMachine={stateMachine} />
                </div>

                {/* Right Column: Stats Sidebar */}
                <StatsSidebar history={history} />
              </div>
            ) : (
              /* Dedicated Views for Notetaker, Insights, Dictionary, Snippets, Style, Scratchpad */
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
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/85 backdrop-blur-md p-4 animate-fade-in select-none">
          <YapHubWindow onClose={() => setShowHub(false)} />
        </div>
      )}
    </div>
  );
};
