import React, { useState, useEffect, useRef, useMemo, useCallback } from 'react';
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
  RotateCcw,
  X,
} from 'lucide-react';
import {
  TranscriptionHistoryItem,
  HudStateMachine,
  DictationMode,
} from '../../state/hudStateMachine';
import { HistoryExportService } from '../../infrastructure/export/HistoryExportService';

/**
 * Props for the {@link TranscriptionList} activity feed component.
 */
export interface TranscriptionListProps {
  /** Historical transcription entries emitted by the HUD state machine. */
  history?: TranscriptionHistoryItem[];
  /** State machine controller used for clipboard, injection, bookmarking, and deletion. */
  stateMachine?: HudStateMachine;
  /** Optional active theme hint ('dark' | 'light'). Theme tokens resolve automatically via CSS variables. */
  theme?: 'dark' | 'light';
}

interface DisplayItem {
  id: string;
  timeStr: string;
  dateLabel: string;
  text: string;
  rawText: string;
  bookmarked: boolean;
  targetApp: string;
  mode: DictationMode;
  timestamp: number;
  totalMs: number;
}

interface DateGroup {
  label: string;
  items: DisplayItem[];
}

interface MenuState {
  id: string;
  top: number;
  left: number;
  item: DisplayItem;
}

interface TranscriptionRowProps {
  item: DisplayItem;
  isLastInGroup: boolean;
  isCopied: boolean;
  isPlaying: boolean;
  isReInjecting: boolean;
  isMenuOpen: boolean;
  canReInject: boolean;
  onCopy: (id: string, text: string) => void;
  onToggleBookmark: (id: string) => void;
  onTogglePlay: (id: string, text: string) => void;
  onReInject: (item: DisplayItem) => void;
  onOpenMenu: (e: React.MouseEvent<HTMLButtonElement>, item: DisplayItem) => void;
}

const MODE_LABELS: Record<DictationMode, string> = {
  AUTO_POLISH: 'Auto-Polish',
  CODE: 'Code',
  FORMAL: 'Formal',
  RAW: 'Raw',
};

const FOCUS_RING_CLASS =
  'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--yap-accent,#0d9488)] dark:focus-visible:ring-[var(--yap-accent,#2dd4bf)]';

/**
 * Formats an epoch millisecond timestamp into a compact localized time string.
 */
function formatTimestamp(ts: number): string {
  if (!Number.isFinite(ts)) return '--:--';
  return new Date(ts)
    .toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })
    .toLowerCase()
    .replace(/\s+/g, '');
}

/**
 * Groups an epoch millisecond timestamp into `Today`, `Yesterday`, or `MMM D, YYYY`.
 */
function formatDateGroupLabel(ts: number): string {
  if (!Number.isFinite(ts)) return 'Earlier';
  const date = new Date(ts);
  const targetMidnight = new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  const now = new Date();
  const todayMidnight = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const yesterdayMidnight = todayMidnight - 86_400_000;

  if (targetMidnight === todayMidnight) return 'Today';
  if (targetMidnight === yesterdayMidnight) return 'Yesterday';
  return date.toLocaleDateString('en-US', {
    month: 'short',
    day: 'numeric',
    year: 'numeric',
  });
}

/**
 * Loads locally persisted bookmark IDs for standalone browser previews without a state machine.
 */
function loadLocalBookmarks(): Set<string> {
  if (typeof window === 'undefined' || !window.localStorage) {
    return new Set<string>();
  }
  try {
    const saved = window.localStorage.getItem('yap_bookmarks');
    if (saved) {
      const parsed: unknown = JSON.parse(saved);
      if (Array.isArray(parsed)) {
        return new Set(parsed.filter((v): v is string => typeof v === 'string'));
      }
    }
  } catch {
    // Ignore malformed local storage
  }
  return new Set<string>();
}

/**
 * Memoized transcription activity row preventing unnecessary re-renders across sibling items.
 */
const TranscriptionRow = React.memo<TranscriptionRowProps>(
  ({
    item,
    isLastInGroup,
    isCopied,
    isPlaying,
    isReInjecting,
    isMenuOpen,
    canReInject,
    onCopy,
    onToggleBookmark,
    onTogglePlay,
    onReInject,
    onOpenMenu,
  }) => {
    const modeLabel = MODE_LABELS[item.mode] ?? 'Auto-Polish';

    return (
      <div
        className={`px-5 py-3.5 hover:bg-yap-card-hover transition-colors flex items-start sm:items-center justify-between gap-4 group ${
          isLastInGroup ? 'rounded-b-2xl' : ''
        } ${isMenuOpen ? 'relative z-20' : 'relative z-0'}`}
      >
        {/* Left: Timestamp */}
        <div className="w-16 flex-shrink-0 text-left pt-0.5 sm:pt-0">
          <span className="text-xs text-yap-text-dim font-medium font-mono tabular-nums select-none">
            {item.timeStr}
          </span>
        </div>

        {/* Middle: Transcript Text & Compact Telemetry */}
        <div className="flex-1 min-w-0 pr-2 space-y-1">
          <p className="text-xs sm:text-sm text-yap-text font-normal leading-relaxed break-words">
            {item.text || <span className="italic text-yap-text-dim">Empty transcript</span>}
          </p>
          <div className="flex flex-wrap items-center gap-2 text-[11px] text-yap-text-dim">
            <span className="truncate max-w-[180px]">{item.targetApp}</span>
            <span aria-hidden="true">·</span>
            <span>{modeLabel}</span>
            {item.totalMs > 0 && (
              <>
                <span aria-hidden="true">·</span>
                <span className="font-mono tabular-nums">{item.totalMs}ms</span>
              </>
            )}
            {isPlaying && (
              <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-md bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-teal-700 dark:text-teal-400 text-[10px] font-medium">
                <span className="w-1.5 h-1.5 rounded-full bg-teal-600 dark:bg-teal-400 animate-pulse" />
                Playing
              </span>
            )}
          </div>
        </div>

        {/* Right: Action Buttons */}
        <div className="flex items-center gap-1 flex-shrink-0 relative">
          {/* Audio Playback Preview */}
          <button
            type="button"
            onClick={() => onTogglePlay(item.id, item.text)}
            aria-label={isPlaying ? 'Stop audio preview' : 'Play audio preview'}
            className={`p-1.5 rounded-lg border transition-colors cursor-pointer ${FOCUS_RING_CLASS} ${
              isPlaying
                ? 'text-teal-700 dark:text-teal-400 bg-teal-500/10 border-teal-600/30 dark:border-teal-400/30'
                : 'border-transparent text-yap-text-dim hover:text-yap-text hover:bg-yap-card-hover'
            }`}
            title={isPlaying ? 'Stop playback' : 'Play audio preview'}
          >
            {isPlaying ? (
              <Square className="w-3.5 h-3.5 fill-current" />
            ) : (
              <Play className="w-3.5 h-3.5 stroke-[1.8]" />
            )}
          </button>

          {/* Bookmark / Star Button */}
          <button
            type="button"
            onClick={() => onToggleBookmark(item.id)}
            aria-label={item.bookmarked ? 'Remove bookmark' : 'Bookmark transcription'}
            aria-pressed={item.bookmarked}
            className={`p-1.5 rounded-lg border transition-colors cursor-pointer ${FOCUS_RING_CLASS} ${
              item.bookmarked
                ? 'text-teal-700 dark:text-teal-400 bg-teal-500/10 border-teal-600/30 dark:border-teal-400/30'
                : 'border-transparent text-yap-text-dim hover:text-yap-text hover:bg-yap-card-hover'
            }`}
            title={item.bookmarked ? 'Remove bookmark' : 'Bookmark transcription'}
          >
            <Bookmark
              className={`w-3.5 h-3.5 stroke-[1.8] ${item.bookmarked ? 'fill-current' : ''}`}
            />
          </button>

          {/* Re-inject Quick Action */}
          {canReInject && (
            <button
              type="button"
              onClick={() => onReInject(item)}
              disabled={isReInjecting}
              aria-label="Re-inject text into target app"
              className={`p-1.5 rounded-lg border transition-colors cursor-pointer ${FOCUS_RING_CLASS} ${
                isReInjecting
                  ? 'text-teal-700 dark:text-teal-400 bg-teal-500/10 border-teal-600/30 dark:border-teal-400/30'
                  : 'border-transparent text-yap-text-dim hover:text-yap-text hover:bg-yap-card-hover'
              }`}
              title={`Re-inject into ${item.targetApp}`}
            >
              <RotateCcw
                className={`w-3.5 h-3.5 stroke-[1.8] ${isReInjecting ? 'animate-spin' : ''}`}
              />
            </button>
          )}

          {/* Quick Copy Button */}
          <button
            type="button"
            onClick={() => onCopy(item.id, item.text)}
            aria-label="Copy to clipboard"
            className={`p-1.5 rounded-lg border transition-colors cursor-pointer ${FOCUS_RING_CLASS} ${
              isCopied
                ? 'text-teal-700 dark:text-teal-400 bg-teal-500/10 border-teal-600/30 dark:border-teal-400/30'
                : 'border-transparent text-yap-text-dim hover:text-yap-text hover:bg-yap-card-hover'
            }`}
            title={isCopied ? 'Copied' : 'Copy to clipboard'}
          >
            {isCopied ? (
              <Check className="w-3.5 h-3.5 stroke-[2.2]" />
            ) : (
              <Copy className="w-3.5 h-3.5 stroke-[1.8]" />
            )}
          </button>

          {/* More Options Trigger */}
          <button
            type="button"
            onClick={(e) => onOpenMenu(e, item)}
            aria-label="More options"
            aria-expanded={isMenuOpen}
            className={`p-1.5 rounded-lg border transition-colors cursor-pointer ${FOCUS_RING_CLASS} ${
              isMenuOpen
                ? 'text-yap-text bg-yap-card-hover border-yap-border'
                : 'border-transparent text-yap-text-dim hover:text-yap-text hover:bg-yap-card-hover'
            }`}
            title="More actions"
          >
            <MoreVertical className="w-3.5 h-3.5 stroke-[1.8]" />
          </button>
        </div>
      </div>
    );
  }
);

TranscriptionRow.displayName = 'TranscriptionRow';

/**
 * TranscriptionList - Primary Studio Activity Feed.
 *
 * Displays date-grouped dictation history with memoized filtering, Web Speech
 * audio preview playback, Signal Mint active feedback, inline clear confirmation,
 * multi-format export via {@link HistoryExportService}, and a Portal action menu.
 */
export const TranscriptionList: React.FC<TranscriptionListProps> = ({
  history = [],
  stateMachine,
  theme: _theme,
}) => {
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchQuery, setSearchQuery] = useState('');
  const [menuPosition, setMenuPosition] = useState<MenuState | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [playingId, setPlayingId] = useState<string | null>(null);
  const [reInjectingId, setReInjectingId] = useState<string | null>(null);
  const [confirmingClear, setConfirmingClear] = useState(false);
  const [bookmarkedIds, setBookmarkedIds] = useState<Set<string>>(loadLocalBookmarks);

  const menuRef = useRef<HTMLDivElement>(null);
  const copyTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const reInjectTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const playTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const clearTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const utteranceRef = useRef<SpeechSynthesisUtterance | null>(null);

  const stopSpeechPlayback = useCallback(() => {
    if (playTimerRef.current) {
      clearTimeout(playTimerRef.current);
      playTimerRef.current = null;
    }
    utteranceRef.current = null;
    if (typeof window !== 'undefined' && 'speechSynthesis' in window) {
      try {
        window.speechSynthesis.cancel();
      } catch {
        // Ignore browser synthesis errors
      }
    }
    setPlayingId(null);
  }, []);

  // Cleanup active timers and speech synthesis on unmount
  useEffect(() => {
    return () => {
      if (copyTimerRef.current) clearTimeout(copyTimerRef.current);
      if (reInjectTimerRef.current) clearTimeout(reInjectTimerRef.current);
      if (playTimerRef.current) clearTimeout(playTimerRef.current);
      if (clearTimerRef.current) clearTimeout(clearTimerRef.current);
      utteranceRef.current = null;
      if (typeof window !== 'undefined' && 'speechSynthesis' in window) {
        try {
          window.speechSynthesis.cancel();
        } catch {
          // Ignore browser synthesis errors
        }
      }
    };
  }, []);

  // Reset inline clear confirmation if history becomes empty
  useEffect(() => {
    if (history.length === 0 && confirmingClear) {
      setConfirmingClear(false);
      if (clearTimerRef.current) {
        clearTimeout(clearTimerRef.current);
        clearTimerRef.current = null;
      }
    }
  }, [history.length, confirmingClear]);

  // Close portal dropdown on outside click, Escape, scroll, or resize
  useEffect(() => {
    if (!menuPosition) return;

    const handleOutsideClick = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuPosition(null);
      }
    };
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setMenuPosition(null);
      }
    };
    const handleScrollOrResize = () => {
      setMenuPosition(null);
    };

    document.addEventListener('mousedown', handleOutsideClick);
    document.addEventListener('keydown', handleKeyDown);
    window.addEventListener('scroll', handleScrollOrResize, true);
    window.addEventListener('resize', handleScrollOrResize);

    return () => {
      document.removeEventListener('mousedown', handleOutsideClick);
      document.removeEventListener('keydown', handleKeyDown);
      window.removeEventListener('scroll', handleScrollOrResize, true);
      window.removeEventListener('resize', handleScrollOrResize);
    };
  }, [menuPosition]);

  const hasStateMachine = Boolean(stateMachine);

  // Transform, sort newest first, filter, and group by date
  const { dateGroups, filteredCount, filteredHistorySource } = useMemo(() => {
    const query = searchQuery.trim().toLowerCase();

    const sortedSource = [...history].sort((a, b) => (b.timestamp ?? 0) - (a.timestamp ?? 0));

    const matchedSource = query
      ? sortedSource.filter((item) => {
          const polished = (item.polishedText ?? '').toLowerCase();
          const raw = (item.rawTranscript ?? '').toLowerCase();
          const app = (item.targetApp ?? 'Active Window').toLowerCase();
          return polished.includes(query) || raw.includes(query) || app.includes(query);
        })
      : sortedSource;

    const groupsMap = new Map<string, DisplayItem[]>();

    for (const item of matchedSource) {
      const ts = item.timestamp ?? 0;
      const dateLabel = formatDateGroupLabel(ts);
      const displayItem: DisplayItem = {
        id: item.id,
        timeStr: formatTimestamp(ts),
        dateLabel,
        text: item.polishedText || item.rawTranscript || '',
        rawText: item.rawTranscript ?? '',
        bookmarked: hasStateMachine ? Boolean(item.starred) : bookmarkedIds.has(item.id),
        targetApp: item.targetApp || 'Active Window',
        mode: item.mode || 'AUTO_POLISH',
        timestamp: ts,
        totalMs: item.latency?.totalMs ?? 0,
      };

      const existing = groupsMap.get(dateLabel);
      if (existing) {
        existing.push(displayItem);
      } else {
        groupsMap.set(dateLabel, [displayItem]);
      }
    }

    const groups: DateGroup[] = [];
    for (const [label, items] of groupsMap.entries()) {
      groups.push({ label, items });
    }

    return {
      dateGroups: groups,
      filteredCount: matchedSource.length,
      filteredHistorySource: matchedSource,
    };
  }, [history, searchQuery, hasStateMachine, bookmarkedIds]);

  const handleCopy = useCallback(
    async (id: string, text: string) => {
      try {
        if (stateMachine) {
          await stateMachine.copyToClipboard(text);
        } else if (typeof navigator !== 'undefined' && navigator.clipboard) {
          await navigator.clipboard.writeText(text);
        }
        setCopiedId(id);
        if (copyTimerRef.current) clearTimeout(copyTimerRef.current);
        copyTimerRef.current = setTimeout(() => {
          setCopiedId((curr) => (curr === id ? null : curr));
        }, 2000);
      } finally {
        setMenuPosition(null);
      }
    },
    [stateMachine]
  );

  const handleToggleBookmark = useCallback(
    (id: string) => {
      if (stateMachine) {
        if (typeof stateMachine.toggleStarHistory === 'function') {
          void stateMachine.toggleStarHistory(id);
        } else {
          stateMachine.transition({ type: 'TOGGLE_STAR_HISTORY', id });
        }
        setMenuPosition((curr) =>
          curr && curr.id === id
            ? { ...curr, item: { ...curr.item, bookmarked: !curr.item.bookmarked } }
            : curr
        );
        return;
      }

      setBookmarkedIds((prev) => {
        const next = new Set(prev);
        const willBookmark = !next.has(id);
        if (willBookmark) {
          next.add(id);
        } else {
          next.delete(id);
        }
        if (typeof window !== 'undefined' && window.localStorage) {
          try {
            window.localStorage.setItem('yap_bookmarks', JSON.stringify([...next]));
          } catch {
            // Ignore storage errors
          }
        }
        setMenuPosition((curr) =>
          curr && curr.id === id
            ? { ...curr, item: { ...curr.item, bookmarked: willBookmark } }
            : curr
        );
        return next;
      });
    },
    [stateMachine]
  );

  const handleDelete = useCallback(
    (id: string) => {
      if (playingId === id) {
        stopSpeechPlayback();
      }
      if (stateMachine) {
        stateMachine.transition({ type: 'DELETE_HISTORY', id });
      }
      setMenuPosition(null);
    },
    [stateMachine, playingId, stopSpeechPlayback]
  );

  const handleReInject = useCallback(
    async (item: DisplayItem) => {
      setMenuPosition(null);
      if (!stateMachine) return;
      setReInjectingId(item.id);
      try {
        await stateMachine.performInjection(item.text, item.targetApp);
      } finally {
        if (reInjectTimerRef.current) clearTimeout(reInjectTimerRef.current);
        reInjectTimerRef.current = setTimeout(() => {
          setReInjectingId((curr) => (curr === item.id ? null : curr));
        }, 1200);
      }
    },
    [stateMachine]
  );

  const handleTogglePlay = useCallback(
    (id: string, text: string) => {
      if (playingId === id) {
        stopSpeechPlayback();
        return;
      }

      // Cancel any prior speech/timer before starting new utterance
      if (playTimerRef.current) {
        clearTimeout(playTimerRef.current);
        playTimerRef.current = null;
      }
      if (typeof window !== 'undefined' && 'speechSynthesis' in window) {
        try {
          window.speechSynthesis.cancel();
        } catch {
          // Ignore
        }
      }

      const spokenText = text.trim();
      setPlayingId(id);

      const finishPlayback = () => {
        if (playTimerRef.current) {
          clearTimeout(playTimerRef.current);
          playTimerRef.current = null;
        }
        utteranceRef.current = null;
        setPlayingId((curr) => (curr === id ? null : curr));
      };

      const hasSpeechApi =
        spokenText.length > 0 &&
        typeof window !== 'undefined' &&
        'speechSynthesis' in window &&
        typeof SpeechSynthesisUtterance !== 'undefined';

      if (hasSpeechApi) {
        try {
          const utterance = new SpeechSynthesisUtterance(spokenText);
          utteranceRef.current = utterance;
          utterance.onend = finishPlayback;
          utterance.onerror = finishPlayback;
          window.speechSynthesis.speak(utterance);

          // Safety timer in case WebView2 / browser speechSynthesis stalls without firing onend
          const safetyMs = Math.max(4000, Math.min(45000, spokenText.length * 110 + 3000));
          playTimerRef.current = setTimeout(finishPlayback, safetyMs);
          return;
        } catch {
          // Fall through to simulated fallback timer
        }
      }

      const fallbackMs = Math.max(1500, Math.min(6000, spokenText.length * 55));
      playTimerRef.current = setTimeout(finishPlayback, fallbackMs);
    },
    [playingId, stopSpeechPlayback]
  );

  const handleOpenMenu = useCallback(
    (e: React.MouseEvent<HTMLButtonElement>, item: DisplayItem) => {
      e.stopPropagation();
      if (menuPosition?.id === item.id) {
        setMenuPosition(null);
        return;
      }
      const rect = e.currentTarget.getBoundingClientRect();
      const MENU_HEIGHT = 160;
      const MENU_WIDTH = 160;
      const spaceBelow = window.innerHeight - rect.bottom;
      const openUpward = spaceBelow < MENU_HEIGHT + 12;

      const top = openUpward
        ? Math.max(10, rect.top - MENU_HEIGHT - 6)
        : Math.min(window.innerHeight - MENU_HEIGHT - 10, rect.bottom + 6);
      const left = Math.max(
        10,
        Math.min(window.innerWidth - MENU_WIDTH - 10, rect.right - MENU_WIDTH)
      );

      setMenuPosition({
        id: item.id,
        top,
        left,
        item,
      });
    },
    [menuPosition?.id]
  );

  const handleRequestClear = useCallback(() => {
    setConfirmingClear(true);
    if (clearTimerRef.current) clearTimeout(clearTimerRef.current);
    clearTimerRef.current = setTimeout(() => {
      setConfirmingClear(false);
    }, 4000);
  }, []);

  const handleCancelClear = useCallback(() => {
    setConfirmingClear(false);
    if (clearTimerRef.current) {
      clearTimeout(clearTimerRef.current);
      clearTimerRef.current = null;
    }
  }, []);

  const handleConfirmClear = useCallback(() => {
    if (clearTimerRef.current) {
      clearTimeout(clearTimerRef.current);
      clearTimerRef.current = null;
    }
    setConfirmingClear(false);
    setMenuPosition(null);
    stopSpeechPlayback();
    if (stateMachine) {
      stateMachine.transition({ type: 'CLEAR_HISTORY' });
    }
  }, [stateMachine, stopSpeechPlayback]);

  const handleExport = useCallback(
    (format: 'md' | 'csv' | 'json') => {
      const stamp = Date.now();
      if (format === 'md') {
        HistoryExportService.downloadFile(
          HistoryExportService.exportToMarkdown(filteredHistorySource),
          `yap-history-${stamp}.md`,
          'text/markdown;charset=utf-8'
        );
      } else if (format === 'csv') {
        HistoryExportService.downloadFile(
          HistoryExportService.exportToCSV(filteredHistorySource),
          `yap-history-${stamp}.csv`,
          'text/csv;charset=utf-8'
        );
      } else {
        HistoryExportService.downloadFile(
          HistoryExportService.exportToJSON(filteredHistorySource, true),
          `yap-history-${stamp}.json`,
          'application/json;charset=utf-8'
        );
      }
    },
    [filteredHistorySource]
  );

  const handleStartSpeaking = useCallback(() => {
    if (stateMachine) {
      void stateMachine.toggleDictation();
    }
  }, [stateMachine]);

  const handleTestInjection = useCallback(() => {
    if (stateMachine) {
      void stateMachine.injectDirectText('Testing Yap ambient voice dictation.');
    }
  }, [stateMachine]);

  return (
    <div className="w-full bg-yap-card border border-yap-border rounded-2xl shadow-sm transition-colors relative">
      {/* Header bar: Sentence-case title + Search, Export, Clear controls */}
      <div className="px-5 py-3.5 flex flex-wrap items-center justify-between gap-3 border-b border-yap-border rounded-t-2xl">
        <div className="flex items-center gap-2">
          <h2 className="text-xs font-semibold text-yap-text-muted">
            {history.length === 0 ? 'Today' : 'Activity'}
          </h2>
          <span className="px-1.5 py-0.5 rounded-md bg-yap-input-bg border border-yap-input-border text-[11px] text-yap-text-dim font-mono tabular-nums">
            {filteredCount}
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {searchOpen ? (
            <div className="flex items-center gap-1.5 bg-yap-input-bg border border-yap-input-border focus-within:border-teal-600/40 dark:focus-within:border-teal-400/40 rounded-lg px-2.5 py-1 transition-colors">
              <Search className="w-3.5 h-3.5 text-yap-text-dim shrink-0" />
              <input
                type="text"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                placeholder="Search transcripts..."
                aria-label="Search transcripts"
                className="bg-transparent text-xs text-yap-text placeholder-yap-text-dim outline-none w-36 sm:w-48"
                autoFocus
              />
              <button
                type="button"
                onClick={() => {
                  setSearchQuery('');
                  setSearchOpen(false);
                }}
                className={`text-yap-text-dim hover:text-yap-text p-0.5 rounded cursor-pointer ${FOCUS_RING_CLASS}`}
                aria-label="Close search"
              >
                <X className="w-3 h-3" />
              </button>
            </div>
          ) : (
            <button
              type="button"
              onClick={() => setSearchOpen(true)}
              className={`p-1.5 rounded-lg text-yap-text-dim hover:text-yap-text hover:bg-yap-card-hover transition-colors cursor-pointer ${FOCUS_RING_CLASS}`}
              title="Search transcripts"
              aria-label="Search transcripts"
            >
              <Search className="w-3.5 h-3.5 stroke-[2]" />
            </button>
          )}

          {history.length > 0 && (
            <>
              <select
                onChange={(e) => {
                  const value = e.currentTarget.value;
                  if (value === 'md' || value === 'csv' || value === 'json') {
                    handleExport(value);
                    e.currentTarget.value = '';
                  }
                }}
                defaultValue=""
                className={`h-7 px-2.5 rounded-lg bg-yap-input-bg border border-yap-input-border text-[11px] leading-none text-yap-text-muted hover:text-yap-text cursor-pointer transition-colors ${FOCUS_RING_CLASS}`}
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

              {confirmingClear ? (
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={handleConfirmClear}
                    className={`px-2.5 py-1 rounded-lg bg-red-500/10 hover:bg-red-500/20 border border-red-500/30 text-[11px] font-medium text-red-600 dark:text-red-400 transition-colors cursor-pointer ${FOCUS_RING_CLASS}`}
                  >
                    Confirm
                  </button>
                  <button
                    type="button"
                    onClick={handleCancelClear}
                    className={`px-2 py-1 rounded-lg bg-yap-input-bg hover:bg-yap-card-hover border border-yap-input-border text-[11px] text-yap-text-muted hover:text-yap-text transition-colors cursor-pointer ${FOCUS_RING_CLASS}`}
                  >
                    Cancel
                  </button>
                </div>
              ) : (
                <button
                  type="button"
                  onClick={handleRequestClear}
                  className={`px-2.5 py-1 rounded-lg bg-yap-input-bg hover:bg-red-500/10 hover:text-red-600 dark:hover:text-red-400 hover:border-red-500/30 border border-yap-input-border text-[11px] text-yap-text-muted transition-colors cursor-pointer ${FOCUS_RING_CLASS}`}
                  title="Clear all history"
                >
                  Clear
                </button>
              )}
            </>
          )}
        </div>
      </div>

      {/* Grouped Transcription Rows or Empty State */}
      {history.length === 0 ? (
        <div className="py-16 px-6 flex flex-col items-center justify-center text-center space-y-4">
          <div className="w-12 h-12 rounded-2xl bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 flex items-center justify-center text-teal-700 dark:text-teal-400">
            <Mic className="w-6 h-6 stroke-[1.6]" />
          </div>
          <div className="space-y-1.5 max-w-sm">
            <h3 className="text-sm font-semibold text-yap-text tracking-tight">
              No dictations yet today
            </h3>
            <p className="text-xs text-yap-text-dim font-normal leading-relaxed">
              Press and hold Caps Lock anywhere or click below to start dictating.
            </p>
          </div>
          <div className="flex flex-wrap items-center justify-center gap-2.5 pt-2">
            <button
              type="button"
              onClick={handleStartSpeaking}
              className={`inline-flex items-center gap-2 px-4 py-2 rounded-xl bg-teal-700 hover:bg-teal-800 dark:bg-teal-400 dark:hover:bg-teal-300 text-white dark:text-zinc-950 text-xs font-semibold transition-all duration-150 active:scale-[0.98] shadow-sm cursor-pointer ${FOCUS_RING_CLASS}`}
            >
              <Mic className="w-3.5 h-3.5 stroke-[2.2]" />
              <span>Start speaking</span>
            </button>
            <button
              type="button"
              onClick={handleTestInjection}
              className={`inline-flex items-center gap-2 px-3.5 py-2 rounded-xl bg-yap-card-hover hover:bg-yap-border border border-yap-border text-yap-text-muted hover:text-yap-text text-xs font-medium transition-colors cursor-pointer ${FOCUS_RING_CLASS}`}
            >
              <Sparkles className="w-3.5 h-3.5 stroke-[1.8]" />
              <span>Test direct injection</span>
            </button>
          </div>
        </div>
      ) : dateGroups.length === 0 ? (
        <div className="py-12 px-5 text-center text-yap-text-dim text-xs">
          No transcriptions matching &ldquo;{searchQuery}&rdquo;.
        </div>
      ) : (
        <div>
          {dateGroups.map((group, groupIndex) => {
            const isLastGroup = groupIndex === dateGroups.length - 1;

            return (
              <section key={group.label} aria-label={group.label}>
                <div
                  className={`px-5 py-2 bg-yap-input-bg border-b border-yap-border flex items-center justify-between ${
                    groupIndex > 0 ? 'border-t border-yap-border' : ''
                  }`}
                >
                  <h3 className="text-xs font-semibold text-yap-text-muted">{group.label}</h3>
                  <span className="text-[11px] font-mono tabular-nums text-yap-text-dim">
                    {group.items.length}
                  </span>
                </div>

                <div className="divide-y divide-yap-border">
                  {group.items.map((item, itemIndex) => (
                    <TranscriptionRow
                      key={item.id}
                      item={item}
                      isLastInGroup={isLastGroup && itemIndex === group.items.length - 1}
                      isCopied={copiedId === item.id}
                      isPlaying={playingId === item.id}
                      isReInjecting={reInjectingId === item.id}
                      isMenuOpen={menuPosition?.id === item.id}
                      canReInject={hasStateMachine}
                      onCopy={handleCopy}
                      onToggleBookmark={handleToggleBookmark}
                      onTogglePlay={handleTogglePlay}
                      onReInject={handleReInject}
                      onOpenMenu={handleOpenMenu}
                    />
                  ))}
                </div>
              </section>
            );
          })}
        </div>
      )}

      {/* Floating Action Menu rendered via React Portal into document.body */}
      {menuPosition &&
        typeof document !== 'undefined' &&
        createPortal(
          <div
            ref={menuRef}
            role="menu"
            style={{
              position: 'fixed',
              top: `${menuPosition.top}px`,
              left: `${menuPosition.left}px`,
              zIndex: 99999,
            }}
            className="w-40 bg-yap-card border border-yap-border rounded-xl shadow-2xl py-1 text-xs text-yap-text animate-scale-in select-none"
          >
            <button
              type="button"
              role="menuitem"
              onClick={() => handleCopy(menuPosition.item.id, menuPosition.item.text)}
              className="w-full text-left px-3 py-1.5 text-yap-text hover:bg-yap-card-hover flex items-center gap-2 cursor-pointer transition-colors"
            >
              <Copy className="w-3.5 h-3.5 text-yap-text-muted" />
              <span>Copy text</span>
            </button>
            <button
              type="button"
              role="menuitem"
              disabled={!hasStateMachine}
              onClick={() => handleReInject(menuPosition.item)}
              className="w-full text-left px-3 py-1.5 text-yap-text hover:bg-yap-card-hover disabled:opacity-40 disabled:cursor-not-allowed flex items-center gap-2 cursor-pointer transition-colors"
            >
              <RotateCcw className="w-3.5 h-3.5 text-yap-text-muted" />
              <span>Re-inject</span>
            </button>
            <button
              type="button"
              role="menuitem"
              onClick={() => handleToggleBookmark(menuPosition.item.id)}
              className="w-full text-left px-3 py-1.5 text-yap-text hover:bg-yap-card-hover flex items-center gap-2 cursor-pointer transition-colors"
            >
              <Bookmark
                className={`w-3.5 h-3.5 ${
                  menuPosition.item.bookmarked
                    ? 'text-teal-700 dark:text-teal-400 fill-current'
                    : 'text-yap-text-muted'
                }`}
              />
              <span>{menuPosition.item.bookmarked ? 'Unstar' : 'Star'}</span>
            </button>
            <div className="h-px bg-yap-border my-1" />
            <button
              type="button"
              role="menuitem"
              onClick={() => handleDelete(menuPosition.item.id)}
              className="w-full text-left px-3 py-1.5 text-red-600 dark:text-red-400 hover:bg-red-500/10 flex items-center gap-2 cursor-pointer transition-colors"
            >
              <Trash2 className="w-3.5 h-3.5" />
              <span>Delete</span>
            </button>
          </div>,
          document.body
        )}
    </div>
  );
};
