import React, { useState, useEffect } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { invoke } from '@tauri-apps/api/core';
import { FloatingHudPill } from './components/hud/FloatingHudPill';
import { YapStudio } from './components/studio/YapStudio';
import { OnboardingWizard } from './components/onboarding/OnboardingWizard';
import { YapHubWindow } from './components/hub/YapHubWindow';
import { StudioErrorBoundary } from './components/common/StudioErrorBoundary';
import {
  hudStateMachine,
  isTauriEnvironment,
  detectWindowLabel,
  HudContext,
} from './state/hudStateMachine';
import { Layers, Play, RotateCcw, Cpu } from 'lucide-react';

/**
 * App - Multi-Window Desktop Entry for Yap.
 *
 * Automatically detects whether the active window is "widget", "hub", or "main":
 * - "widget": Renders the sleek floating HUD pill (FloatingHudPill) with 340x60 glassmorphism.
 * - "hub": Renders the standalone Yap Hub window (Model Manager & Subsystems).
 * - "main": Renders the full desktop application dashboard (YapStudio).
 *
 * Includes full support for Tauri v2 multi-window IPC and standalone browser dev mode.
 */
export const App: React.FC = () => {
  const [activeWindow, setActiveWindow] = useState<string>(() => detectWindowLabel());
  const [isTauri, setIsTauri] = useState<boolean>(false);
  const [context, setContext] = useState<HudContext>(hudStateMachine.getContext());
  const [showOnboarding, setShowOnboarding] = useState<boolean>(false);
  const [showHub, setShowHub] = useState<boolean>(false);

  useEffect(() => {
    setIsTauri(isTauriEnvironment());

    // Subscribe to HUD state machine context
    const unsubscribeContext = hudStateMachine.subscribe(setContext);

    // Initialize Tauri IPC event channels
    let cleanupIpc: (() => void) | undefined;
    hudStateMachine.initTauriIpc().then((cleanup) => {
      cleanupIpc = cleanup;
    });

    // Listen for hashchange or popstate if testing window routes in browser
    const handleUrlChange = () => {
      setActiveWindow(detectWindowLabel());
    };
    window.addEventListener('hashchange', handleUrlChange);
    window.addEventListener('popstate', handleUrlChange);

    // Global F11 key shortcut to toggle full screen mode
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
        } else {
          if (!document.fullscreenElement) {
            document.documentElement.requestFullscreen().catch(() => {});
          } else {
            document.exitFullscreen().catch(() => {});
          }
        }
      }
    };
    window.addEventListener('keydown', handleKeyDown);

    return () => {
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

  // If Yap Hub modal is active
  if (showHub) {
    return (
      <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/85 backdrop-blur-md p-4">
        <div className="relative w-full max-w-4xl max-h-[95vh] overflow-y-auto">
          <YapHubWindow onClose={() => setShowHub(false)} />
        </div>
      </div>
    );
  }

  // If Onboarding modal is active
  if (showOnboarding) {
    return (
      <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/85 backdrop-blur-md p-4">
        <div className="relative w-full max-w-2xl max-h-[95vh] overflow-y-auto">
          <button
            onClick={() => setShowOnboarding(false)}
            className="absolute top-4 right-4 z-50 px-3 py-1 rounded-full bg-white/10 hover:bg-white/20 text-xs text-white/80 transition-colors"
          >
            Close
          </button>
          <OnboardingWizard onComplete={() => setShowOnboarding(false)} />
        </div>
      </div>
    );
  }

  // Standalone Hub Window Route
  if (activeWindow === 'hub') {
    return (
      <main className="w-screen h-screen bg-zinc-950 p-4 flex items-center justify-center overflow-auto">
        <StudioErrorBoundary fallbackTitle="Model Hub Window Error">
          <YapHubWindow isStandalone={true} />
        </StudioErrorBoundary>
      </main>
    );
  }

  // 1. WIDGET WINDOW: Sleek floating 340x60 HUD pill
  if (activeWindow === 'widget') {
    return (
      <main className="w-screen h-screen flex flex-col items-center justify-start bg-transparent overflow-hidden select-none p-1">
        {/* Sleek Floating HUD Pill */}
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
          <aside className="mt-4 p-3 max-w-xs w-full bg-zinc-900 border border-zinc-800 rounded-2xl shadow-2xl text-zinc-100 text-xs space-y-2 font-sans font-poppins">
            <div className="flex items-center justify-between border-b border-zinc-800 pb-1.5">
              <span className="font-semibold text-zinc-100 text-[11px] flex items-center gap-1">
                <Layers className="w-3 h-3 text-zinc-400" /> Dev Mode: Widget
              </span>
              <button
                onClick={handleToggleDevWindow}
                className="text-[10px] text-zinc-400 hover:text-zinc-100 underline cursor-pointer"
              >
                Switch to Studio
              </button>
            </div>

            <div className="grid grid-cols-2 gap-1.5">
              <button
                onClick={() => hudStateMachine.startBrowserMock()}
                disabled={context.state !== 'IDLE'}
                className="flex items-center justify-center gap-1 px-2 py-1.5 rounded-lg bg-zinc-100 text-zinc-950 hover:bg-white disabled:opacity-40 text-[10px] font-medium transition-colors cursor-pointer"
              >
                <Play className="w-3 h-3" /> Run Cycle
              </button>
              <button
                onClick={() => hudStateMachine.stopBrowserMock()}
                className="flex items-center justify-center gap-1 px-2 py-1.5 rounded-lg bg-zinc-800 hover:bg-zinc-700 text-zinc-300 hover:text-zinc-100 border border-zinc-700 text-[10px] transition-colors cursor-pointer"
              >
                <RotateCcw className="w-3 h-3" /> Reset
              </button>
            </div>

            <div className="pt-1.5 border-t border-zinc-800 flex items-center justify-between">
              <button
                onClick={() => setShowHub(true)}
                className="w-full flex items-center justify-center gap-1.5 px-2 py-1 rounded-lg bg-zinc-800/80 hover:bg-zinc-700 text-zinc-200 text-[10px] font-medium transition-colors cursor-pointer"
              >
                <Cpu className="w-3 h-3 text-sky-400" />
                <span>Open Model Hub</span>
              </button>
            </div>
          </aside>
        )}
      </main>
    );
  }

  // 2. MAIN WINDOW: Full Yap Desktop Application Dashboard ("Yap Studio")
  return (
    <div className="w-full min-h-screen bg-zinc-950 text-zinc-100 font-sans font-poppins">
      <StudioErrorBoundary fallbackTitle="Yap Studio Dashboard Error">
        <YapStudio
          context={context}
          stateMachine={hudStateMachine}
          onToggleDevWindow={handleToggleDevWindow}
          isDevMode={!isTauri}
          currentWindow={activeWindow}
        />
      </StudioErrorBoundary>
    </div>
  );
};
export default App;
