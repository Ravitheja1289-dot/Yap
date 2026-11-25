import React, { useState, useEffect, useRef } from 'react';
import { createPortal } from 'react-dom';
import {
  Search,
  Play,
  Square,
  Bookmark,
  MoreVertical,
  Copy,
  Trash2,
  Check,
  Mic,
  Sparkles,
} from 'lucide-react';
import { TranscriptionHistoryItem, HudStateMachine } from '../../state/hudStateMachine';
import { HistoryExportService } from '../../infrastructure/export/HistoryExportService';

interface TranscriptionListProps {
  history?: TranscriptionHistoryItem[];
  stateMachine?: HudStateMachine;
  theme?: 'dark' | 'light';
}

interface DisplayItem {
  id: string;
  timeStr: string;
  text: string;
  rawText?: string;
  bookmarked: boolean;
  targetApp?: string;
  timestamp: number;
}

/**
 * TranscriptionList - Monochrome Activity Feed.
 *
 * Designed to match the minimalist monochrome studio feed:
 * - Section header: "TODAY" with uppercase tracking and a search button on the right.
 * - Minimalist rows separated by crisp border-t lines.
 * - Left: Formatted timestamp (e.g. 9:09pm).
 * - Middle: Real transcript text from speech engine.
 * - Right: Action icons (Play audio preview, Bookmark/Flag, Copy, More actions/Delete).
 * - Empty state: Clean monochrome outline mic with interactive CTA buttons.
 * - Pure monochrome styling (#09090b, #121214, #222225, #f4f4f5, #a1a1aa, #71717a).
 * - Floating action menu rendered via React Portal into document.body to ensure zero clipping
 *   by card boundaries or parent scroll containers.
 */
export const TranscriptionList: React.FC<TranscriptionListProps> = ({
  history = [],
  stateMachine,
}) => {
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchQuery, setSearchQuery] = useState('');
  const [menuPosition, setMenuPosition] = useState<{
    id: string;
    top: number;
    left: number;
    item: DisplayItem;
  } | null>(null);
  const menuRef = useRef<HTMLDivElement>(null);

  // Close more-actions dropdown when clicking outside or scrolling/resizing
  useEffect(() => {
    const handleOutsideClick = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuPosition(null);
      }
    };
    const handleScrollOrResize = () => {
      setMenuPosition(null);
    };
    if (menuPosition) {
      document.addEventListener('mousedown', handleOutsideClick);
      window.addEventListener('scroll', handleScrollOrResize, true);
      window.addEventListener('resize', handleScrollOrResize);
    }
    return () => {
      document.removeEventListener('mousedown', handleOutsideClick);
      window.removeEventListener('scroll', handleScrollOrResize, true);
      window.removeEventListener('resize', handleScrollOrResize);
    };
  }, [menuPosition]);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [playingId, setPlayingId] = useState<string | null>(null);
  const [bookmarkedIds, setBookmarkedIds] = useState<Set<string>>(() => {
    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_bookmarks');
        if (saved) return new Set(JSON.parse(saved));
      } catch {
        // Ignore
      }
    }
    return new Set<string>();
  });

  const formatTime = (ts: number): string => {
    const d = new Date(ts);
    return d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' }).toLowerCase().replace(/\s/g, '');
  };

  // Convert incoming context.history into DisplayItems
  const items: DisplayItem[] = history
    .map((item) => ({
      id: item.id,
      timeStr: formatTime(item.timestamp),
      text: item.polishedText || item.rawTranscript || '',
      rawText: item.rawTranscript,
      bookmarked: Boolean(item.starred || bookmarkedIds.has(item.id)),
      targetApp: item.targetApp,
      timestamp: item.timestamp,
    }))
    .sort((a, b) => b.timestamp - a.timestamp);

  const filteredItems = items.filter((item) => {
    if (!searchQuery) return true;
    const query = searchQuery.toLowerCase();
    return (
      item.text.toLowerCase().includes(query) ||
      (item.rawText && item.rawText.toLowerCase().includes(query)) ||
      (item.targetApp && item.targetApp.toLowerCase().includes(query))
    );
  });

  const handleCopy = async (id: string, text: string) => {
    if (stateMachine) {
      await stateMachine.copyToClipboard(text);
    } else if (navigator.clipboard) {
      await navigator.clipboard.writeText(text);
    }
    setCopiedId(id);
    setTimeout(() => setCopiedId(null), 2000);
    setMenuPosition(null);
  };

  const handleToggleBookmark = (id: string) => {
    if (stateMachine && typeof (stateMachine as any).toggleStarHistory === 'function') {
      (stateMachine as any).toggleStarHistory(id);
    } else if (stateMachine) {
      stateMachine.transition({ type: 'TOGGLE_STAR_HISTORY', id });
    }
    setBookmarkedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      if (typeof window !== 'undefined' && window.localStorage) {
        try {
          window.localStorage.setItem('yap_bookmarks', JSON.stringify([...next]));
        } catch {
          // Ignore
        }
      }
      return next;
    });
  };

  const handleDelete = (id: string) => {
    if (stateMachine) {
      stateMachine.transition({ type: 'DELETE_HISTORY', id });
    }
    setMenuPosition(null);
  };

  const handleClearAll = () => {
    if (stateMachine && window.confirm('Clear all transcription history?')) {
      stateMachine.transition({ type: 'CLEAR_HISTORY' });
    }
  };

  const handleExport = (format: 'md' | 'csv' | 'json') => {
    const source = history.filter((item) => {
      if (!searchQuery) return true;
      const query = searchQuery.toLowerCase();
      return (
        item.polishedText.toLowerCase().includes(query) ||
        item.rawTranscript.toLowerCase().includes(query) ||
        item.targetApp.toLowerCase().includes(query)
      );
    });

    if (format === 'md') {
      HistoryExportService.downloadFile(
        HistoryExportService.exportToMarkdown(source),
        `yap-history-${Date.now()}.md`,
        'text/markdown;charset=utf-8'
      );
    } else if (format === 'csv') {
      HistoryExportService.downloadFile(
        HistoryExportService.exportToCSV(source),
        `yap-history-${Date.now()}.csv`,
        'text/csv;charset=utf-8'
      );
    } else {
      HistoryExportService.downloadFile(
        HistoryExportService.exportToJSON(source, true),
        `yap-history-${Date.now()}.json`,
        'application/json;charset=utf-8'
      );
    }
  };

  const handleToggleMenu = (e: React.MouseEvent<HTMLButtonElement>, item: DisplayItem) => {
    e.stopPropagation();
    if (menuPosition?.id === item.id) {
      setMenuPosition(null);
      return;
    }
    const rect = e.currentTarget.getBoundingClientRect();
    const MENU_HEIGHT = 120;
    const MENU_WIDTH = 144; // w-36
    const spaceBelow = window.innerHeight - rect.bottom;
    const openUpward = spaceBelow < MENU_HEIGHT + 12;

    const top = openUpward
      ? Math.max(10, rect.top - MENU_HEIGHT - 6)
      : Math.min(window.innerHeight - MENU_HEIGHT - 10, rect.bottom + 6);
    const left = Math.max(10, Math.min(window.innerWidth - MENU_WIDTH - 10, rect.right - MENU_WIDTH));

    setMenuPosition({
      id: item.id,
      top,
      left,
      item,
    });
  };

  const handleTogglePlay = (id: string) => {
    if (playingId === id) {
      setPlayingId(null);
    } else {
      setPlayingId(id);
      // Simulate playback finish after 2.5s
      setTimeout(() => {
        setPlayingId((curr) => (curr === id ? null : curr));
      }, 2500);
    }
  };

  const handleStartSpeaking = () => {
    if (stateMachine) {
      stateMachine.toggleDictation();
    }
  };

  const handleTestInjection = () => {
    if (stateMachine) {
      stateMachine.injectDirectText('Testing Yap ambient voice dictation.');
    }
  };

  return (
    <div className="w-full bg-yap-card border border-yap-border rounded-2xl shadow-sm transition-colors relative">
      {/* Header bar: TODAY + Search toggle */}
      <div className="px-5 py-3.5 flex items-center justify-between border-b border-yap-border rounded-t-2xl">
        <div className="flex items-center gap-2">
          <span className="text-[11px] font-semibold text-yap-text-dim uppercase tracking-widest font-mono">
            TODAY
          </span>
          <span className="text-[10px] text-yap-text-dim font-normal">
            ({filteredItems.length})
          </span>
        </div>

        <div className="flex items-center gap-2">
          {searchOpen ? (
            <div className="flex items-center gap-1.5 bg-yap-input-bg border border-yap-input-border rounded-lg px-2.5 py-1">
              <Search className="w-3.5 h-3.5 text-yap-text-dim" />
              <input
                type="text"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                placeholder="Search transcripts..."
                className="bg-transparent text-xs text-yap-text placeholder-yap-text-dim outline-none w-36 sm:w-48"
                autoFocus
              />
              <button
                onClick={() => {
                  setSearchQuery('');
                  setSearchOpen(false);
                }}
                className="text-yap-text-dim hover:text-yap-text text-xs px-1"
                aria-label="Close search"
              >
                ✕
              </button>
            </div>
          ) : (
            <button
              onClick={() => setSearchOpen(true)}
              className="p-1.5 rounded-lg text-yap-text-dim hover:text-yap-text hover:bg-yap-card-hover transition-colors"
              title="Search transcripts"
              aria-label="Search"
            >
              <Search className="w-3.5 h-3.5 stroke-[2]" />
            </button>
          )}
          {history.length > 0 && (
            <>
              <select
                onChange={(e) => {
                  if (e.target.value) {
                    handleExport(e.target.value as 'md' | 'csv' | 'json');
                    e.target.value = '';
                  }
                }}
                defaultValue=""
                className="px-2 py-1 rounded-lg bg-yap-input-bg border border-yap-input-border text-[11px] text-yap-text-muted hover:text-yap-text focus:outline-none cursor-pointer transition-colors"
                title="Export transcription history"
                aria-label="Export transcription history"
              >
                <option value="" disabled>
                  Export...
                </option>
                <option value="md">Markdown (.md)</option>
                <option value="csv">CSV (.csv)</option>
                <option value="json">JSON (.json)</option>
              </select>
              <button
                onClick={handleClearAll}
                className="px-2 py-1 rounded-lg bg-yap-input-bg hover:bg-red-500/15 hover:text-red-400 border border-yap-input-border text-[11px] text-yap-text-muted transition-colors cursor-pointer"
                title="Clear all history"
              >
                Clear
              </button>
            </>
          )}
        </div>
      </div>

      {/* Transcription Rows or Empty State */}
      <div className="divide-y divide-yap-border">
        {history.length === 0 ? (
          /* Elegant Monochrome Empty State */
          <div className="py-16 px-6 flex flex-col items-center justify-center text-center space-y-4">
            <div className="w-12 h-12 rounded-2xl bg-yap-card-hover border border-yap-border flex items-center justify-center text-yap-text-muted shadow-inner">
              <Mic className="w-6 h-6 stroke-[1.6]" />
            </div>
            <div className="space-y-1.5 max-w-sm">
              <h3 className="text-sm font-semibold text-yap-text tracking-tight">
                No dictations yet today
              </h3>
              <p className="text-xs text-yap-text-dim font-normal leading-relaxed">
                Press and hold Caps Lock anywhere or click to dictate.
              </p>
            </div>
            <div className="flex flex-wrap items-center justify-center gap-2.5 pt-2">
              <button
                onClick={handleStartSpeaking}
                className="inline-flex items-center gap-2 px-4 py-2 rounded-xl bg-yap-badge-bg hover:opacity-90 text-yap-badge-text text-xs font-semibold tracking-wide transition-all duration-150 active:scale-[0.98] shadow-sm"
              >
                <Mic className="w-3.5 h-3.5 stroke-[2.2]" />
                <span>Start Speaking</span>
              </button>
              <button
                onClick={handleTestInjection}
                className="inline-flex items-center gap-2 px-3.5 py-2 rounded-xl bg-yap-card-hover hover:bg-yap-border border border-yap-border text-yap-text-muted hover:text-yap-text text-xs font-medium transition-colors"
              >
                <Sparkles className="w-3.5 h-3.5 stroke-[1.8]" />
                <span>Test Direct Injection</span>
              </button>
            </div>
          </div>
        ) : filteredItems.length === 0 ? (
          <div className="py-12 text-center text-yap-text-dim text-xs">
            No transcriptions matching "{searchQuery}".
          </div>
        ) : (
          filteredItems.map((item, index) => {
            const isLast = index === filteredItems.length - 1;
            const isItemMenuOpen = menuPosition?.id === item.id;

            return (
              <div
                key={item.id}
                className={`px-5 py-3.5 hover:bg-yap-card-hover transition-colors flex items-center justify-between gap-4 group ${
                  isLast ? 'rounded-b-2xl' : ''
                } ${isItemMenuOpen ? 'relative z-20' : 'relative z-0'}`}
              >
                {/* Left: Timestamp */}
                <div className="w-16 flex-shrink-0 text-left">
                  <span className="text-xs text-yap-text-dim font-medium font-mono select-none">
                    {item.timeStr}
                  </span>
                </div>

                {/* Middle: Transcript Text */}
                <div className="flex-1 min-w-0 pr-2">
                  <p className="text-xs sm:text-sm text-yap-text font-normal leading-relaxed break-words">
                    {item.text}
                  </p>
                </div>

                {/* Right: Action Buttons */}
                <div className="flex items-center gap-1 flex-shrink-0 relative">
                  {/* Audio Play Button */}
                  <button
                    onClick={() => handleTogglePlay(item.id)}
                    aria-label={playingId === item.id ? 'Stop audio' : 'Play audio'}
                    className={`p-1.5 rounded-lg transition-colors ${
                      playingId === item.id
                        ? 'text-yap-text bg-yap-border'
                        : 'text-yap-text-dim hover:text-yap-text hover:bg-yap-card-hover'
                    }`}
                    title={playingId === item.id ? 'Stop audio' : 'Play audio'}
                  >
                    {playingId === item.id ? (
                      <Square className="w-3.5 h-3.5 fill-current" />
                    ) : (
                      <Play className="w-3.5 h-3.5 stroke-[1.8]" />
                    )}
                  </button>

                  {/* Bookmark / Flag Button */}
                  <button
                    onClick={() => handleToggleBookmark(item.id)}
                    aria-label="Bookmark transcription"
                    className={`p-1.5 rounded-lg transition-colors ${
                      item.bookmarked
                        ? 'text-yap-text'
                        : 'text-yap-text-dim hover:text-yap-text hover:bg-yap-card-hover'
                    }`}
                    title={item.bookmarked ? 'Remove bookmark' : 'Bookmark transcription'}
                  >
                    <Bookmark
                      className={`w-3.5 h-3.5 stroke-[1.8] ${
                        item.bookmarked ? 'fill-current' : ''
                      }`}
                    />
                  </button>

                  {/* Quick Copy Button */}
                  <button
                    onClick={() => handleCopy(item.id, item.text)}
                    aria-label="Copy to clipboard"
                    className="p-1.5 rounded-lg text-yap-text-dim hover:text-yap-text hover:bg-yap-card-hover transition-colors"
                    title="Copy to clipboard"
                  >
                    {copiedId === item.id ? (
                      <Check className="w-3.5 h-3.5 text-yap-text" />
                    ) : (
                      <Copy className="w-3.5 h-3.5 stroke-[1.8]" />
                    )}
                  </button>

                  {/* Ellipsis / More Options Trigger */}
                  <button
                    onClick={(e) => handleToggleMenu(e, item)}
                    aria-label="More options"
                    className={`p-1.5 rounded-lg transition-colors ${
                      isItemMenuOpen
                        ? 'text-yap-text bg-yap-border'
                        : 'text-yap-text-dim hover:text-yap-text hover:bg-yap-card-hover'
                    }`}
                    title="More actions"
                  >
                    <MoreVertical className="w-3.5 h-3.5 stroke-[1.8]" />
                  </button>
                </div>
              </div>
            );
          })
        )}
      </div>

      {/* Floating Action Menu rendered via React Portal into document.body to prevent any container clipping */}
      {menuPosition &&
        typeof document !== 'undefined' &&
        createPortal(
          <div
            ref={menuRef}
            style={{
              position: 'fixed',
              top: `${menuPosition.top}px`,
              left: `${menuPosition.left}px`,
              zIndex: 99999,
            }}
            className="w-36 bg-yap-card border border-yap-border rounded-xl shadow-2xl py-1 text-xs animate-scale-in select-none"
          >
            <button
              onClick={() => handleCopy(menuPosition.item.id, menuPosition.item.text)}
              className="w-full text-left px-3 py-1.5 text-yap-text hover:bg-yap-card-hover flex items-center gap-2 cursor-pointer transition-colors"
            >
              <Copy className="w-3 h-3 text-yap-text-muted" />
              <span>Copy text</span>
            </button>
            <button
              onClick={() => handleToggleBookmark(menuPosition.item.id)}
              className="w-full text-left px-3 py-1.5 text-yap-text hover:bg-yap-card-hover flex items-center gap-2 cursor-pointer transition-colors"
            >
              <Bookmark className="w-3 h-3 text-yap-text-muted" />
              <span>{menuPosition.item.bookmarked ? 'Unstar' : 'Star'}</span>
            </button>
            <div className="h-px bg-yap-border my-1" />
            <button
              onClick={() => handleDelete(menuPosition.item.id)}
              className="w-full text-left px-3 py-1.5 text-red-500 hover:bg-red-500/10 flex items-center gap-2 cursor-pointer transition-colors"
            >
              <Trash2 className="w-3 h-3 text-red-500" />
              <span>Delete</span>
            </button>
          </div>,
          document.body
        )}
    </div>
  );
};
