import React from 'react';
import {
  Mic,
  FileText,
  BarChart2,
  Book,
  Code2,
  Sliders,
  Edit3,
  Settings,
  AudioWaveform,
} from 'lucide-react';

export type StudioTab =
  | 'dictation'
  | 'notetaker'
  | 'insights'
  | 'dictionary'
  | 'snippets'
  | 'style'
  | 'scratchpad';

interface SidebarProps {
  activeTab: StudioTab;
  onTabChange: (tab: StudioTab) => void;
  onOpenSettings: () => void;
  userName?: string;
  isPro?: boolean;
  theme?: 'dark' | 'light';
}

interface NavItem {
  id: StudioTab;
  label: string;
  icon: React.ElementType;
  badge?: string;
}

const NAV_ITEMS: NavItem[] = [
  { id: 'dictation', label: 'Dictation', icon: Mic },
  { id: 'notetaker', label: 'Notetaker', icon: FileText },
  { id: 'insights', label: 'Insights', icon: BarChart2 },
  { id: 'dictionary', label: 'Dictionary', icon: Book },
  { id: 'snippets', label: 'Snippets', icon: Code2 },
  { id: 'style', label: 'Style', icon: Sliders },
  { id: 'scratchpad', label: 'Scratchpad', icon: Edit3 },
];

/**
 * Sidebar - Left Navigation Rail for Yap Studio.
 *
 * Matching the screenshot with 100% precision:
 * - Top: Brand mark + "Yap" title
 * - Vertical Navigation items (Dictation, Notetaker, Insights, Dictionary, Snippets, Style, Scratchpad)
 * - Active state: Flat solid background #18181b with crisp #27272a border and #f4f4f5 white text
 * - Inactive state: Muted #a1a1aa text with hover to #f4f4f5
 * - Bottom: User account profile card (Avatar "R", "Ravi", Pro/Free badge, Settings button)
 * - Zero gradients, pure monochrome surfaces
 */
export const Sidebar: React.FC<SidebarProps> = ({
  activeTab,
  onTabChange,
  onOpenSettings,
  userName = 'Ravi',
  isPro = true,
  theme: _theme,
}) => {
  return (
    <aside className="w-56 h-full bg-yap-sidebar border-r border-yap-border flex flex-col justify-between select-none flex-shrink-0 z-40 transition-colors">
      {/* Top Brand Header */}
      <div className="p-4 flex flex-col gap-6">
        {/* App Logo & Title (Window Drag Region) */}
        <div data-tauri-drag-region className="flex items-center gap-2.5 px-2 py-1 cursor-default select-none">
          <div className="w-7 h-7 rounded-lg bg-yap-badge-bg text-yap-badge-text flex items-center justify-center font-bold shadow-sm transition-colors">
            <AudioWaveform className="w-4 h-4 text-yap-badge-text stroke-[2.5]" />
          </div>
          <div className="flex items-baseline gap-1.5">
            <span className="text-base font-semibold text-yap-text tracking-tight">
              Yap
            </span>
            <span className="text-[10px] text-yap-text-dim font-mono font-medium">
              v0.1
            </span>
          </div>
        </div>

        {/* Navigation Item List */}
        <nav className="flex flex-col gap-1">
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon;
            const isActive = activeTab === item.id;

            return (
              <button
                key={item.id}
                onClick={() => onTabChange(item.id)}
                className={`w-full flex items-center gap-3 px-3 py-2 rounded-xl text-xs font-medium transition-colors text-left ${
                  isActive
                    ? 'bg-yap-card-hover text-yap-text border border-yap-border shadow-sm'
                    : 'text-yap-text-muted hover:text-yap-text hover:bg-yap-card-hover border border-transparent'
                }`}
              >
                <Icon
                  className={`w-4 h-4 stroke-[1.8] ${
                    isActive ? 'text-yap-text' : 'text-yap-text-dim'
                  }`}
                />
                <span className="flex-1">{item.label}</span>
                {item.badge && (
                  <span className="text-[9px] px-1.5 py-0.5 rounded bg-yap-border text-yap-text-dim font-mono">
                    {item.badge}
                  </span>
                )}
              </button>
            );
          })}
        </nav>
      </div>

      {/* Bottom User Profile Section */}
      <div className="p-3 border-t border-yap-border space-y-2">
        <div className="w-full flex items-center justify-between p-2 rounded-xl bg-yap-card border border-yap-border transition-colors">
          <div className="flex items-center gap-2.5 min-w-0">
            {/* Avatar Circle */}
            <div className="w-7 h-7 rounded-full bg-yap-badge-bg text-yap-badge-text flex items-center justify-center text-xs font-semibold flex-shrink-0">
              {userName.charAt(0).toUpperCase()}
            </div>
            <div className="flex flex-col min-w-0">
              <span className="text-xs font-medium text-yap-text truncate">
                {userName}
              </span>
              <span className="text-[10px] text-yap-text-dim font-mono">
                {isPro ? 'Pro Plan' : 'Free Tier'}
              </span>
            </div>
          </div>

          {/* Settings Trigger */}
          <button
            onClick={onOpenSettings}
            className="p-1.5 rounded-lg text-yap-text-dim hover:text-yap-text hover:bg-yap-card-hover transition-colors"
            title="Settings & Preferences"
            aria-label="Settings"
          >
            <Settings className="w-3.5 h-3.5 stroke-[1.8]" />
          </button>
        </div>
      </div>
    </aside>
  );
};
