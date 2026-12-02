import React, { Suspense, useState, useEffect } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { invoke } from '@tauri-apps/api/core';
import { Layers, Play, RotateCcw, Cpu } from 'lucide-react';
import { FloatingHudPill } from './components/hud/FloatingHudPill';
import { StudioErrorBoundary } from './components/common/StudioErrorBoundary';
import {
  hudStateMachine,
  isTauriEnvironment,
  detectWindowLabel,
  HudContext,
} from './state/hudStateMachine';

// Lazy-load heavyweight desktop views so the #widget overlay WebView starts instantaneously
// without parsing or evaluating Studio, Hub, or Onboarding bundles.
const YapStudio = React.lazy(() =>
  import('./components/studio/YapStudio').then((m) => ({ default: m.YapStudio }))
);
const YapHubWindow = React.lazy(() =>
  import('./components/hub/YapHubWindow').then((m) => ({ default: m.YapHubWindow }))
);
const OnboardingWizard = React.lazy(() =>
  import('./components/onboarding/OnboardingWizard').then((m) => ({ default: m.OnboardingWizard }))
);

/**
 * Minimal theme-aware Suspense fallback matching Obsidian Ink (dark) and Paper Mist (light)
 * so lazy window chunks hydrate without background flash.
 */
const StudioShellFallback: React.FC<{ label?: string }> = ({ label = 'Loading workspace...' }) => (
  <div
    role="status"
    aria-live="polite"
    className="w-full h-full min-h-[280px] flex items-center justify-center bg-yap-bg text-yap-text select-none font-sans"
  >
    <div className="flex items-center gap-2.5 px-4 py-2.5 rounded-xl bg-yap-card border border-yap-border text-xs text-yap-text-muted">
      <span className="w-2 h-2 rounded-full bg-yap-accent animate-pulse" aria-hidden="true" />
      <span>{label}</span>
    </div>
  </div>
);

/**
 * Syncs the document root theme class with persisted `yap-theme` preference immediately
 * so Suspense fallbacks, ErrorBoundary panels, and standalone Hub windows share the active palette.
 */
function syncDocumentThemeClass(): void {
  if (typeof window === 'undefined' || typeof document === 'undefined') return;
  let savedTheme: string | null = null;
  try {
    savedTheme = window.localStorage.getItem('yap-theme');
  } catch {
    // Ignore storage access failures in restricted environments
  }
  const isDark = savedTheme !== 'light';
  document.documentElement.classList.toggle('dark', isDark);
  document.body.classList.toggle('dark', isDark);
}

const ONBOARDING_COMPLETE_KEY = 'yap_onboarding_complete';

/**
 * Resolves the active window label, treating `#hub` hash cleanly alongside `?window=hub`.
 */
function resolveActiveWindowLabel(): string {
  if (typeof window !== 'undefined' && window.location.hash === '#hub') {
    return 'hub';
  }
  return detectWindowLabel();
}

/**
 * Determines whether the onboarding wizard should auto-open on startup.
 * Never auto-opens inside `'widget'` or `'hub'` windows.
 */
function shouldAutoOpenOnboarding(): boolean {
  if (typeof window === 'undefined') return false;
  if (resolveActiveWindowLabel() !== 'main') return false;
  try {
    return window.localStorage.getItem(ONBOARDING_COMPLETE_KEY) !== 'true';
  } catch {
    return false;
  }
}

/**
 * App - Multi-Window Desktop Entry for Yap.
 *
 * Automatically detects whether the active window is "widget", "hub", or "main":
 * - "widget": Synchronously renders FloatingHudPill with zero Suspense flicker.
 * - "hub": Lazy-loads the standalone Yap Hub window (Model Manager & Subsystems).
 * - "main": Lazy-loads the full desktop application dashboard (YapStudio).
 *
 * Includes full support for Tauri v2 multi-window IPC and standalone browser dev mode.
 */
export const App: React.FC = () => {
  const [activeWindow, setActiveWindow] = useState<string>(() => {
    syncDocumentThemeClass();
    return resolveActiveWindowLabel();
  });
  const [isTauri, setIsTauri] = useState<boolean>(false);
  const [context, setContext] = useState<HudContext>(() => hudStateMachine.getContext());
  const [showOnboarding, setShowOnboarding] = useState<boolean>(shouldAutoOpenOnboarding);
  const [showHub, setShowHub] = useState<boolean>(false);

  useEffect(() => {
    syncDocumentThemeClass();
    setIsTauri(isTauriEnvironment());

    const unsubscribeContext = hudStateMachine.subscribe(setContext);

    let cleanupIpc: (() => void) | undefined;
    let isDisposed = false;
    hudStateMachine.initTauriIpc().then((cleanup) => {
      if (isDisposed) {
        cleanup();
      } else {
        cleanupIpc = cleanup;
      }
    });

    const handleUrlChange = () => {
      setActiveWindow(resolveActiveWindowLabel());
    };
    window.addEventListener('hashchange', handleUrlChange);
    window.addEventListener('popstate', handleUrlChange);

    const handleKeyDown = async (e: KeyboardEvent) => {
      if (e.key === 'F11') {
        e.preventDefault();
        if (isTauriEnvironment()) {
          try {
            const win = getCurrentWindow();
            const current = await win.isFullscreen();
            await win.setFullscreen(!current);
          } catch {
            await invoke('toggle_fullscreen').catch(() => {});
          }
        } else if (!document.fullscreenElement) {
          document.documentElement.requestFullscreen().catch(() => {});
        } else {
          document.exitFullscreen().catch(() => {});
        }
      }
    };
    window.addEventListener('keydown', handleKeyDown);

    return () => {
      isDisposed = true;
      unsubscribeContext();
      if (cleanupIpc) cleanupIpc();
      window.removeEventListener('hashchange', handleUrlChange);
      window.removeEventListener('popstate', handleUrlChange);
      window.removeEventListener('keydown', handleKeyDown);
    };
  }, []);

  const handleToggleDevWindow = () => {
    setActiveWindow((prev) => (prev === 'widget' ? 'main' : 'widget'));
  };

  const handleOpenSettingsOrHub = () => {
    if (isTauri) {
      hudStateMachine.openStudioWindow();
    } else {
      setShowHub(true);
    }
  };

  const handleDockToMain = () => {
    if (isTauri) {
      hudStateMachine.openStudioWindow();
    } else {
      setActiveWindow('main');
    }
  };

  // Lazy Yap Hub modal overlay
  if (showHub) {
    return (
      <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 backdrop-blur-md p-4">
        <div className="relative w-full max-w-4xl max-h-[95vh] overflow-y-auto">
          <StudioErrorBoundary fallbackTitle="Model Hub Window Error" onReset={() => setShowHub(false)}>
            <Suspense fallback={<StudioShellFallback label="Loading Model Hub..." />}>
              <YapHubWindow onClose={() => setShowHub(false)} />
            </Suspense>
          </StudioErrorBoundary>
        </div>
      </div>
    );
  }

  const completeOnboarding = () => {
    try {
      window.localStorage.setItem(ONBOARDING_COMPLETE_KEY, 'true');
    } catch {
      // Ignore storage access failures in restricted environments
    }
    setShowOnboarding(false);
  };

  // Lazy Onboarding modal overlay
  if (showOnboarding) {
    return (
      <div
        role="dialog"
        aria-modal="true"
        aria-label="Yap Onboarding Setup"
        className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 backdrop-blur-md p-4"
      >
        <div className="relative w-full max-w-xl max-h-[95vh] overflow-y-auto">
          <button
            type="button"
            onClick={completeOnboarding}
            className="absolute top-4 right-4 z-50 px-3 py-1 rounded-full bg-yap-card hover:bg-yap-card-hover border border-yap-border text-xs text-yap-text-muted hover:text-yap-text transition-colors cursor-pointer"
          >
            Close
          </button>
          <StudioErrorBoundary fallbackTitle="Setup Wizard Error" onReset={completeOnboarding}>
            <Suspense fallback={<StudioShellFallback label="Loading setup..." />}>
              <OnboardingWizard onComplete={completeOnboarding} />
            </Suspense>
          </StudioErrorBoundary>
        </div>
      </div>
    );
  }

  // Standalone Hub Window Route (lazy-loaded)
  if (activeWindow === 'hub') {
    return (
      <main className="w-screen h-screen bg-yap-bg text-yap-text font-sans p-4 flex items-center justify-center overflow-auto">
        <StudioErrorBoundary fallbackTitle="Model Hub Window Error">
          <Suspense fallback={<StudioShellFallback label="Loading Model Hub..." />}>
            <YapHubWindow isStandalone={true} />
          </Suspense>
        </StudioErrorBoundary>
      </main>
    );
  }

  // 1. WIDGET WINDOW: Synchronously mounted floating HUD pill (zero Suspense flicker)
  if (activeWindow === 'widget') {
    return (
      <main className="w-screen h-screen flex flex-col items-center justify-start bg-transparent overflow-hidden select-none p-1 font-sans">
        <div className="animate-scale-in">
          <StudioErrorBoundary fallbackTitle="Floating HUD Error">
            <FloatingHudPill
              stateMachine={hudStateMachine}
              onOpenSettings={handleOpenSettingsOrHub}
              onOpenHub={handleOpenSettingsOrHub}
              onDockToMain={handleDockToMain}
            />
          </StudioErrorBoundary>
        </div>

        {/* Browser Developer Controls (Hidden in Tauri) */}
        {!isTauri && (
          <aside className="mt-4 p-3 max-w-xs w-full bg-yap-card border border-yap-border rounded-2xl shadow-2xl text-yap-text text-xs space-y-2 font-sans">
            <div className="flex items-center justify-between border-b border-yap-border pb-1.5">
              <span className="font-semibold text-yap-text text-[11px] flex items-center gap-1.5">
                <Layers className="w-3 h-3 text-yap-accent" /> Dev Mode: Widget
              </span>
              <button
                type="button"
                onClick={handleToggleDevWindow}
                className="text-[10px] text-yap-text-muted hover:text-yap-text underline cursor-pointer"
              >
                Switch to Studio
              </button>
            </div>

            <div className="grid grid-cols-2 gap-1.5">
              <button
                type="button"
                onClick={() => hudStateMachine.startBrowserMock()}
                disabled={context.state !== 'IDLE'}
                className="flex items-center justify-center gap-1 px-2 py-1.5 rounded-lg bg-yap-accent text-yap-accent-fg hover:bg-yap-accent-hover disabled:opacity-40 text-[10px] font-semibold transition-colors cursor-pointer"
              >
                <Play className="w-3 h-3" /> Run Cycle
              </button>
              <button
                type="button"
                onClick={() => hudStateMachine.stopBrowserMock()}
                className="flex items-center justify-center gap-1 px-2 py-1.5 rounded-lg bg-yap-card-hover hover:bg-yap-border text-yap-text-muted hover:text-yap-text border border-yap-border text-[10px] transition-colors cursor-pointer"
              >
                <RotateCcw className="w-3 h-3" /> Reset
              </button>
            </div>

            <div className="pt-1.5 border-t border-yap-border flex items-center justify-between">
              <button
                type="button"
                onClick={() => setShowHub(true)}
                className="w-full flex items-center justify-center gap-1.5 px-2 py-1 rounded-lg bg-yap-card-hover hover:bg-yap-border text-yap-text text-[10px] font-medium transition-colors cursor-pointer border border-yap-border"
              >
                <Cpu className="w-3 h-3 text-yap-accent" />
                <span>Open Model Hub</span>
              </button>
            </div>
          </aside>
        )}
      </main>
    );
  }

  // 2. MAIN WINDOW: Full Yap Desktop Application Dashboard ("Yap Studio", lazy-loaded)
  return (
    <div className="w-full min-h-screen bg-yap-bg text-yap-text font-sans">
      <StudioErrorBoundary fallbackTitle="Yap Studio Dashboard Error">
        <Suspense fallback={<StudioShellFallback label="Loading Yap Studio..." />}>
          <YapStudio
            context={context}
            stateMachine={hudStateMachine}
            onToggleDevWindow={handleToggleDevWindow}
            isDevMode={!isTauri}
            currentWindow={activeWindow}
          />
        </Suspense>
      </StudioErrorBoundary>
    </div>
  );
};

export default App;
