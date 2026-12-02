import React from 'react';
import {
  Mic,
  BarChart2,
  Book,
  Code2,
  Sliders,
  Settings,
  Cpu,
} from 'lucide-react';

export type StudioTab =
  | 'dictation'
  | 'insights'
  | 'dictionary'
  | 'snippets'
  | 'style';

export interface SidebarProps {
  activeTab: StudioTab;
  onTabChange: (tab: StudioTab) => void;
  onOpenSettings: () => void;
  onOpenHub?: () => void;
  activeModelId?: string;
  userName?: string;
  isPro?: boolean;
  theme?: 'dark' | 'light';
}

interface NavItem {
  id: StudioTab;
  label: string;
  icon: React.ElementType;
}

const NAV_ITEMS: NavItem[] = [
  { id: 'dictation', label: 'Dictation', icon: Mic },
  { id: 'insights', label: 'Insights', icon: BarChart2 },
  { id: 'dictionary', label: 'Dictionary', icon: Book },
  { id: 'snippets', label: 'Snippets', icon: Code2 },
  { id: 'style', label: 'Style', icon: Sliders },
];

/**
 * YapSignatureMark - Renders Yap's 4-bar waveform mark matching `public/favicon.svg`.
 */
const YapSignatureMark: React.FC = () => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    viewBox="0 0 100 100"
    className="w-7 h-7 shrink-0 rounded-lg shadow-sm"
    aria-hidden="true"
  >
    <rect
      width="92"
      height="92"
      x="4"
      y="4"
      rx="20"
      fill="#0c0d10"
      stroke="#27272a"
      strokeWidth="2"
    />
    <rect x="23" y="37" width="8.2" height="26" rx="4.1" fill="#ffffff" />
    <rect x="36.6" y="27" width="8.2" height="46" rx="4.1" fill="#ffffff" />
    <rect x="50.2" y="22" width="8.5" height="56" rx="4.25" fill="#2dd4bf" />
    <rect x="63.8" y="33" width="8.2" height="34" rx="4.1" fill="#ffffff" />
  </svg>
);

/**
 * Sidebar - Left 220px Precision Navigation Rail for Yap Studio.
 *
 * Features:
 * - Signature 4-bar Signal Mint waveform brand lockup matching `favicon.svg`.
 * - Crisp left Signal Mint bar + Graphite surface highlight on active view.
 * - Clean local-first footer with Model Hub (`Models & Audio`) and `Settings` triggers.
 */
export const Sidebar: React.FC<SidebarProps> = ({
  activeTab,
  onTabChange,
  onOpenSettings,
  onOpenHub,
  activeModelId,
}) => {
  const focusRing =
    'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-yap-accent';

  return (
    <aside
      className="w-16 md:w-[220px] h-full bg-yap-sidebar border-r border-yap-border flex flex-col justify-between select-none flex-shrink-0 z-40 transition-all"
      aria-label="Workspace navigation"
    >
      {/* Top Brand Header & Primary Navigation */}
      <div className="p-2 md:p-3.5 flex flex-col gap-5">
        {/* App Logo & Wordmark (Window Drag Region) */}
        <div
          data-tauri-drag-region
          className="flex items-center justify-center md:justify-start gap-2.5 px-1 md:px-2 py-1 cursor-default select-none"
        >
          <YapSignatureMark />
          <div className="hidden md:flex flex-col min-w-0">
            <span className="text-[15px] font-semibold text-yap-text tracking-tight leading-none">
              Yap
            </span>
            <span className="text-[11px] text-yap-text-dim mt-0.5 truncate">
              Voice workstation
            </span>
          </div>
        </div>

        {/* Navigation Item List */}
        <nav className="flex flex-col gap-1" aria-label="Studio views">
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon;
            const isActive = activeTab === item.id;

            return (
              <button
                key={item.id}
                type="button"
                onClick={() => onTabChange(item.id)}
                title={item.label}
                aria-label={item.label}
                aria-current={isActive ? 'page' : undefined}
                className={`relative w-full flex items-center justify-center md:justify-start gap-3 px-2 md:px-3 py-2 rounded-xl text-xs font-medium transition-colors text-left cursor-pointer ${focusRing} ${
                  isActive
                    ? 'bg-yap-card-hover text-yap-text border border-yap-border shadow-sm'
                    : 'text-yap-text-muted hover:text-yap-text hover:bg-yap-card-hover border border-transparent'
                }`}
              >
                {/* Left Signal Mint active indicator bar */}
                {isActive && (
                  <span
                    className="absolute left-0 top-1/2 -translate-y-1/2 w-[3px] h-4 rounded-r-full bg-yap-accent"
                    aria-hidden="true"
                  />
                )}
                <Icon
                  className={`w-4 h-4 stroke-[1.8] shrink-0 transition-colors ${
                    isActive ? 'text-yap-accent' : 'text-yap-text-dim'
                  }`}
                />
                <span className="hidden md:inline flex-1 truncate">{item.label}</span>
              </button>
            );
          })}
        </nav>
      </div>

      {/* Bottom Local Workspace & Engine Controls */}
      <div className="p-2 md:p-3 border-t border-yap-border space-y-2">
        <div className="w-full p-1.5 md:p-2.5 rounded-xl bg-yap-card border border-yap-border space-y-2 transition-colors">
          <div className="hidden md:flex flex-col gap-1.5">
            <div className="flex items-center gap-2 min-w-0">
              <span
                className="w-2 h-2 rounded-full bg-yap-accent shrink-0"
                aria-hidden="true"
              />
              <div className="flex flex-col min-w-0">
                <span className="text-xs font-medium text-yap-text truncate">
                  Local Workspace
                </span>
                <span className="text-[11px] text-yap-text-dim truncate">
                  100% On-Device
                </span>
              </div>
            </div>
            {activeModelId && (
              <span
                title={activeModelId}
                className="text-[10px] font-mono tabular-nums px-2 py-0.5 rounded-md bg-yap-input-bg border border-yap-input-border text-yap-text-muted truncate"
              >
                {activeModelId}
              </span>
            )}
          </div>

          <div className="flex flex-col gap-1.5 md:pt-1 md:border-t md:border-yap-border">
            <button
              type="button"
              onClick={onOpenHub || onOpenSettings}
              className={`w-full flex items-center justify-center md:justify-start gap-2 px-2 py-1.5 rounded-lg bg-yap-input-bg hover:bg-yap-card-hover border border-yap-input-border text-[11px] font-medium text-yap-text-muted hover:text-yap-text transition-colors cursor-pointer ${focusRing}`}
              title="Open Model Hub & Audio Endpoints"
              aria-label="Models and Audio"
            >
              <Cpu className="w-3.5 h-3.5 stroke-[1.8] shrink-0 text-yap-accent" />
              <span className="hidden md:inline truncate">Models &amp; Audio</span>
            </button>

            <button
              type="button"
              onClick={onOpenSettings}
              className={`w-full flex items-center justify-center md:justify-start gap-2 px-2 py-1.5 rounded-lg bg-yap-input-bg hover:bg-yap-card-hover border border-yap-input-border text-[11px] font-medium text-yap-text-muted hover:text-yap-text transition-colors cursor-pointer ${focusRing}`}
              title="Settings & Preferences"
              aria-label="Settings"
            >
              <Settings className="w-3.5 h-3.5 stroke-[1.8] shrink-0" />
              <span className="hidden md:inline truncate">Settings</span>
            </button>
          </div>
        </div>
      </div>
    </aside>
  );
};
