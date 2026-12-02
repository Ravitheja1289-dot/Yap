import React, { useState, useEffect, useRef, useMemo, useCallback } from 'react';
import {
  Copy,
  Check,
  RotateCcw,
  Trash2,
  Activity,
  Clock,
  Terminal,
  Search,
  Sparkles,
  Star,
  Play,
  Square,
  X,
} from 'lucide-react';
import {
  TranscriptionHistoryItem,
  HudStateMachine,
  DictationMode,
} from '../../state/hudStateMachine';
import { HistoryExportService } from '../../infrastructure/export/HistoryExportService';

/**
 * Props for the {@link HistoryFeed} detailed transcription comparison feed.
 */
export interface HistoryFeedProps {
  /** Historical transcription entries from the state machine context. */
  history: TranscriptionHistoryItem[];
  /** State machine controller handling clipboard, star toggles, re-injection, and deletion. */
  stateMachine: HudStateMachine;
}

type HistoryFilterMode = 'ALL' | 'STARRED' | DictationMode;

interface HistoryDateGroup {
  label: string;
  items: TranscriptionHistoryItem[];
}

interface HistoryFeedRowProps {
  item: TranscriptionHistoryItem;
  isCopied: boolean;
  isReInjecting: boolean;
  isPlaying: boolean;
  onCopy: (id: string, text: string) => void;
  onToggleStar: (id: string) => void;
  onToggleRevertAi: (id: string) => void;
  onTogglePlay: (id: string, text: string) => void;
  onReInject: (item: TranscriptionHistoryItem) => void;
  onDelete: (id: string) => void;
}

const MODE_DISPLAY_LABELS: Record<DictationMode, string> = {
  AUTO_POLISH: 'Auto-Polish',
  CODE: 'Code',
  FORMAL: 'Formal',
  RAW: 'Raw',
};

const FOCUS_RING_CLASS =
  'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--yap-accent,#0d9488)] dark:focus-visible:ring-[var(--yap-accent,#2dd4bf)]';

/**
 * Formats an epoch millisecond timestamp into a concise relative or clock string.
 */
function formatRelativeTimestamp(ts: number): string {
  if (!Number.isFinite(ts)) return '--:--';
  const diffSecs = Math.max(0, Math.floor((Date.now() - ts) / 1000));
  if (diffSecs < 60) return 'Just now';
  if (diffSecs < 3600) return `${Math.floor(diffSecs / 60)}m ago`;
  return new Date(ts).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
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
 * Memoized detailed utterance card showing raw vs. polished output and pipeline latency chips.
 */
const HistoryFeedRow = React.memo<HistoryFeedRowProps>(
  ({
    item,
    isCopied,
    isReInjecting,
    isPlaying,
    onCopy,
    onToggleStar,
    onToggleRevertAi,
    onTogglePlay,
    onReInject,
    onDelete,
  }) => {
    const rawTranscript = item.rawTranscript ?? '';
    const polishedText = item.polishedText ?? '';
    const targetApp = item.targetApp ?? 'Active Window';
    const hasRevertedAi = Boolean(item.hasRevertedAi);
    const displayText = hasRevertedAi ? rawTranscript || polishedText : polishedText || rawTranscript;
    const modeLabel = MODE_DISPLAY_LABELS[item.mode ?? 'AUTO_POLISH'] ?? 'Auto-Polish';
    const isStarred = Boolean(item.starred);

    const audioMs = item.latency?.audioMs ?? 0;
    const sttMs = item.latency?.sttMs ?? 0;
    const normalizationMs = item.latency?.normalizationMs ?? 0;
    const injectionMs = item.latency?.injectionMs ?? 0;
    const totalMs = item.latency?.totalMs ?? 0;

    return (
      <article className="group bg-yap-card hover:bg-yap-card-hover border border-yap-border rounded-2xl p-4 transition-colors space-y-3">
        {/* Item Header: Target Process, Mode, Timestamp, Actions */}
        <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
          <div className="flex items-center gap-2 min-w-0">
            {/* Target Window / App Badge */}
            <span className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-lg bg-yap-input-bg text-yap-text font-mono text-[11px] border border-yap-input-border truncate max-w-[200px]">
              <span
                className="w-1.5 h-1.5 rounded-full bg-teal-600 dark:bg-teal-400 shrink-0"
                aria-hidden="true"
              />
              <span className="truncate">{targetApp}</span>
            </span>

            {/* Dictation Mode Chip */}
            <span className="px-2 py-0.5 rounded-md bg-yap-input-bg border border-yap-input-border text-yap-text-muted text-[11px] font-medium">
              {modeLabel}
            </span>

            {item.verificationStatus && item.verificationStatus !== 'Skipped' && (
              <span className="px-2 py-0.5 rounded-md bg-teal-500/10 border border-teal-600/25 text-teal-700 dark:text-teal-400 text-[10px] font-medium">
                {item.verificationStatus === 'VerifiedBeforeAfter' || item.verificationStatus === 'Verified'
                  ? 'UIA Verified'
                  : item.verificationStatus}
              </span>
            )}
          </div>

          <div className="flex items-center gap-2.5">
            <span className="flex items-center gap-1 text-[11px] text-yap-text-dim font-mono tabular-nums">
              <Clock className="w-3 h-3" />
              {formatRelativeTimestamp(item.timestamp)}
            </span>

            {/* Quick Action Buttons */}
            <div className="flex items-center gap-1">
              {/* Audio Playback Preview */}
              <button
                type="button"
                onClick={() => onTogglePlay(item.id, displayText)}
                aria-label={isPlaying ? 'Stop audio preview' : 'Play audio preview'}
                className={`p-1.5 rounded-lg border transition-colors cursor-pointer ${FOCUS_RING_CLASS} ${
                  isPlaying
                    ? 'bg-teal-500/10 border-teal-600/30 dark:border-teal-400/30 text-teal-700 dark:text-teal-400'
                    : 'border-transparent hover:bg-yap-card-hover text-yap-text-dim hover:text-yap-text'
                }`}
                title={isPlaying ? 'Stop playback' : 'Play audio preview'}
              >
                {isPlaying ? (
                  <Square className="w-3.5 h-3.5 fill-current" />
                ) : (
                  <Play className="w-3.5 h-3.5 stroke-[1.8]" />
                )}
              </button>

              {/* Star Button */}
              <button
                type="button"
                onClick={() => onToggleStar(item.id)}
                aria-label={isStarred ? 'Unstar entry' : 'Star entry'}
                aria-pressed={isStarred}
                className={`p-1.5 rounded-lg border transition-colors cursor-pointer ${FOCUS_RING_CLASS} ${
                  isStarred
                    ? 'bg-teal-500/10 border-teal-600/30 dark:border-teal-400/30 text-teal-700 dark:text-teal-400'
                    : 'border-transparent hover:bg-yap-card-hover text-yap-text-dim hover:text-yap-text'
                }`}
                title={isStarred ? 'Unstar entry' : 'Star entry'}
              >
                <Star className={`w-3.5 h-3.5 stroke-[1.8] ${isStarred ? 'fill-current' : ''}`} />
              </button>

              {/* Copy Button */}
              <button
                type="button"
                onClick={() => onCopy(item.id, displayText)}
                aria-label="Copy polished output"
                className={`p-1.5 rounded-lg border transition-colors cursor-pointer ${FOCUS_RING_CLASS} ${
                  isCopied
                    ? 'bg-teal-500/10 border-teal-600/30 dark:border-teal-400/30 text-teal-700 dark:text-teal-400'
                    : 'border-transparent hover:bg-yap-card-hover text-yap-text-dim hover:text-yap-text'
                }`}
                title={isCopied ? 'Copied' : 'Copy polished output'}
              >
                {isCopied ? (
                  <Check className="w-3.5 h-3.5 stroke-[2.2]" />
                ) : (
                  <Copy className="w-3.5 h-3.5 stroke-[1.8]" />
                )}
              </button>

              {/* Re-inject Button */}
              <button
                type="button"
                onClick={() => onReInject(item)}
                disabled={isReInjecting}
                aria-label="Re-inject text into foreground app"
                className={`p-1.5 rounded-lg border transition-colors cursor-pointer ${FOCUS_RING_CLASS} ${
                  isReInjecting
                    ? 'bg-teal-500/10 border-teal-600/30 dark:border-teal-400/30 text-teal-700 dark:text-teal-400'
                    : 'border-transparent hover:bg-yap-card-hover text-yap-text-dim hover:text-yap-text'
                }`}
                title={`Re-inject text into ${targetApp}`}
              >
                <RotateCcw
                  className={`w-3.5 h-3.5 stroke-[1.8] ${isReInjecting ? 'animate-spin' : ''}`}
                />
              </button>

              {/* Delete Button */}
              <button
                type="button"
                onClick={() => onDelete(item.id)}
                aria-label="Delete entry"
                className={`p-1.5 rounded-lg border border-transparent hover:bg-red-500/10 hover:border-red-500/30 text-yap-text-dim hover:text-red-600 dark:hover:text-red-400 transition-colors cursor-pointer ${FOCUS_RING_CLASS}`}
                title="Delete entry"
              >
                <Trash2 className="w-3.5 h-3.5 stroke-[1.8]" />
              </button>
            </div>
          </div>
        </div>

        {/* Text Comparison: Raw Stream vs. Polished Output */}
        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          {/* Raw Stream */}
          <div
            className={`bg-yap-input-bg rounded-xl p-3 border space-y-1.5 transition-colors ${
              hasRevertedAi
                ? 'border-amber-500/50 dark:border-amber-400/50'
                : 'border-yap-input-border'
            }`}
          >
            <div className="flex items-center justify-between text-[11px] text-yap-text-dim">
              <span className="font-medium text-yap-text-muted">Raw stream</span>
              {rawTranscript && rawTranscript !== polishedText ? (
                <button
                  type="button"
                  onClick={() => onToggleRevertAi(item.id)}
                  className={`px-1.5 py-0.5 rounded text-[10px] font-medium cursor-pointer transition-colors ${
                    hasRevertedAi
                      ? 'bg-amber-500/15 text-amber-600 dark:text-amber-300'
                      : 'hover:bg-yap-card-hover text-yap-text-dim hover:text-yap-text'
                  }`}
                >
                  {hasRevertedAi ? 'Active (Raw)' : 'Use raw'}
                </button>
              ) : (
                <span>Unfiltered</span>
              )}
            </div>
            <p className="text-xs text-yap-text-muted font-normal leading-relaxed break-words">
              {rawTranscript ? `"${rawTranscript}"` : 'No raw stream captured'}
            </p>
          </div>

          {/* Polished Output */}
          <div
            className={`bg-yap-input-bg rounded-xl p-3 border space-y-1.5 transition-colors ${
              !hasRevertedAi
                ? 'border-teal-600/30 dark:border-teal-400/30'
                : 'border-yap-input-border opacity-75'
            }`}
          >
            <div className="flex items-center justify-between text-[11px]">
              <span className="flex items-center gap-1 font-medium text-teal-700 dark:text-teal-400">
                <Sparkles className="w-3 h-3" />
                Polished output
              </span>
              <span className="text-teal-700 dark:text-teal-400 font-medium">
                {isPlaying ? 'Playing' : hasRevertedAi ? 'Bypassed' : 'Clean'}
              </span>
            </div>
            <p className="text-xs text-yap-text font-medium leading-relaxed whitespace-pre-wrap break-words">
              {polishedText || rawTranscript || 'Empty transcript'}
            </p>
          </div>
        </div>

        {/* Latency Breakdown Chips */}
        {item.latency && (
          <div className="flex flex-wrap items-center gap-2 pt-2 border-t border-yap-border">
            <span className="text-[11px] text-yap-text-dim flex items-center gap-1">
              <Activity className="w-3 h-3 text-teal-700 dark:text-teal-400" />
              <span>Pipeline latency:</span>
            </span>

            <span className="px-2 py-0.5 rounded-md bg-yap-card border border-yap-border text-[11px] font-mono tabular-nums text-yap-text-muted">
              Audio: <strong className="text-yap-text font-semibold">{audioMs}ms</strong>
            </span>

            <span className="px-2 py-0.5 rounded-md bg-yap-card border border-yap-border text-[11px] font-mono tabular-nums text-yap-text-muted">
              STT: <strong className="text-yap-text font-semibold">{sttMs}ms</strong>
            </span>

            <span className="px-2 py-0.5 rounded-md bg-yap-card border border-yap-border text-[11px] font-mono tabular-nums text-yap-text-muted">
              Norm: <strong className="text-yap-text font-semibold">{normalizationMs}ms</strong>
            </span>

            <span className="px-2 py-0.5 rounded-md bg-yap-card border border-yap-border text-[11px] font-mono tabular-nums text-yap-text-muted">
              Inject: <strong className="text-yap-text font-semibold">{injectionMs}ms</strong>
            </span>

            <span className="ml-auto px-2.5 py-0.5 rounded-md bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-[11px] font-mono tabular-nums text-teal-700 dark:text-teal-300 font-semibold">
              Total: {totalMs}ms
            </span>
          </div>
        )}
      </article>
    );
  }
);

HistoryFeedRow.displayName = 'HistoryFeedRow';

/**
 * HistoryFeed - Detailed Transcription & Pipeline Latency Feed.
 *
 * Renders date-grouped utterances with side-by-side raw vs. polished inspection,
 * per-stage pipeline latency chips, mode/starred filtering, Web Speech audio
 * preview, inline clear confirmation, and multi-format export.
 */
export const HistoryFeed: React.FC<HistoryFeedProps> = ({
  history,
  stateMachine,
}) => {
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [reInjectingId, setReInjectingId] = useState<string | null>(null);
  const [playingId, setPlayingId] = useState<string | null>(null);
  const [confirmingClear, setConfirmingClear] = useState(false);
  const [searchQuery, setSearchQuery] = useState('');
  const [selectedFilterMode, setSelectedFilterMode] = useState<HistoryFilterMode>('ALL');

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

  useEffect(() => {
    if (history.length === 0 && confirmingClear) {
      setConfirmingClear(false);
      if (clearTimerRef.current) {
        clearTimeout(clearTimerRef.current);
        clearTimerRef.current = null;
      }
    }
  }, [history.length, confirmingClear]);

  // Filter, sort newest first, and group items by date
  const { filteredHistory, dateGroups } = useMemo(() => {
    const query = searchQuery.trim().toLowerCase();

    const sorted = [...(history ?? [])].sort((a, b) => (b.timestamp ?? 0) - (a.timestamp ?? 0));

    const matched = sorted.filter((item) => {
      const polished = (item.polishedText ?? '').toLowerCase();
      const raw = (item.rawTranscript ?? '').toLowerCase();
      const app = (item.targetApp ?? 'Active Window').toLowerCase();

      const matchesSearch =
        !query || polished.includes(query) || raw.includes(query) || app.includes(query);

      const matchesMode =
        selectedFilterMode === 'ALL'
          ? true
          : selectedFilterMode === 'STARRED'
          ? Boolean(item.starred)
          : item.mode === selectedFilterMode;

      return matchesSearch && matchesMode;
    });

    const groupsMap = new Map<string, TranscriptionHistoryItem[]>();
    for (const item of matched) {
      const label = formatDateGroupLabel(item.timestamp ?? 0);
      const list = groupsMap.get(label);
      if (list) {
        list.push(item);
      } else {
        groupsMap.set(label, [item]);
      }
    }

    const groups: HistoryDateGroup[] = [];
    for (const [label, items] of groupsMap.entries()) {
      groups.push({ label, items });
    }

    return { filteredHistory: matched, dateGroups: groups };
  }, [history, searchQuery, selectedFilterMode]);

  const handleCopy = useCallback(
    async (id: string, text: string) => {
      const success = await stateMachine.copyToClipboard(text);
      if (success) {
        setCopiedId(id);
        if (copyTimerRef.current) clearTimeout(copyTimerRef.current);
        copyTimerRef.current = setTimeout(() => {
          setCopiedId((curr) => (curr === id ? null : curr));
        }, 1800);
      }
    },
    [stateMachine]
  );

  const handleToggleStar = useCallback(
    (id: string) => {
      if (typeof stateMachine.toggleStarHistory === 'function') {
        void stateMachine.toggleStarHistory(id);
      } else {
        stateMachine.transition({ type: 'TOGGLE_STAR_HISTORY', id });
      }
    },
    [stateMachine]
  );

  const handleToggleRevertAi = useCallback(
    (id: string) => {
      if (typeof stateMachine.toggleRevertAiHistory === 'function') {
        void stateMachine.toggleRevertAiHistory(id);
      } else {
        stateMachine.transition({ type: 'TOGGLE_REVERT_AI_HISTORY', id });
      }
    },
    [stateMachine]
  );

  const handleReInject = useCallback(
    async (item: TranscriptionHistoryItem) => {
      setReInjectingId(item.id);
      const injectPayload = item.hasRevertedAi
        ? item.rawTranscript ?? item.polishedText ?? ''
        : item.polishedText ?? item.rawTranscript ?? '';
      try {
        await stateMachine.performInjection(
          injectPayload,
          item.targetApp ?? 'Active Window'
        );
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

  const handleDelete = useCallback(
    (id: string) => {
      if (playingId === id) {
        stopSpeechPlayback();
      }
      stateMachine.transition({ type: 'DELETE_HISTORY', id });
    },
    [stateMachine, playingId, stopSpeechPlayback]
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
    stopSpeechPlayback();
    stateMachine.transition({ type: 'CLEAR_HISTORY' });
  }, [stateMachine, stopSpeechPlayback]);

  const handleExport = useCallback(
    (format: 'md' | 'csv' | 'json') => {
      const stamp = Date.now();
      if (format === 'md') {
        const content = HistoryExportService.exportToMarkdown(filteredHistory);
        HistoryExportService.downloadFile(
          content,
          `yap-history-${stamp}.md`,
          'text/markdown;charset=utf-8'
        );
      } else if (format === 'csv') {
        const content = HistoryExportService.exportToCSV(filteredHistory);
        HistoryExportService.downloadFile(
          content,
          `yap-history-${stamp}.csv`,
          'text/csv;charset=utf-8'
        );
      } else {
        const content = HistoryExportService.exportToJSON(filteredHistory, true);
        HistoryExportService.downloadFile(
          content,
          `yap-history-${stamp}.json`,
          'application/json;charset=utf-8'
        );
      }
    },
    [filteredHistory]
  );

  return (
    <div className="w-full bg-yap-card border border-yap-border rounded-2xl p-6 shadow-sm text-yap-text space-y-5 transition-colors">
      {/* Feed Header */}
      <div className="flex flex-col lg:flex-row items-start lg:items-center justify-between gap-4 pb-4 border-b border-yap-border">
        <div className="space-y-1">
          <h2 className="text-base font-semibold text-yap-text flex items-center gap-2 tracking-tight">
            <span>Transcription history &amp; activity feed</span>
            <span className="text-xs px-2 py-0.5 rounded-full bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-teal-700 dark:text-teal-400 font-mono tabular-nums">
              {filteredHistory.length}
            </span>
          </h2>
          <p className="text-xs text-yap-text-muted">
            Real-time utterances, local STT normalization, and injection latency breakdown
          </p>
        </div>

        {/* Search, Filter & Actions */}
        <div className="flex flex-wrap items-center gap-2 w-full lg:w-auto">
          {/* Search Input */}
          <div className="relative flex-1 sm:w-48 min-w-[160px]">
            <Search className="w-3.5 h-3.5 text-yap-text-dim absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" />
            <input
              type="text"
              placeholder="Search history..."
              aria-label="Search history"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              className={`w-full pl-8 pr-7 py-1.5 rounded-xl bg-yap-input-bg border border-yap-input-border text-xs text-yap-text placeholder-yap-text-dim focus:border-teal-600/40 dark:focus:border-teal-400/40 transition-colors ${FOCUS_RING_CLASS}`}
            />
            {searchQuery && (
              <button
                type="button"
                onClick={() => setSearchQuery('')}
                aria-label="Clear search"
                className="absolute right-2 top-1/2 -translate-y-1/2 text-yap-text-dim hover:text-yap-text p-0.5 rounded cursor-pointer"
              >
                <X className="w-3 h-3" />
              </button>
            )}
          </div>

          {/* Mode & Starred Filter Selector */}
          <select
            value={selectedFilterMode}
            onChange={(e) => setSelectedFilterMode(e.target.value as HistoryFilterMode)}
            aria-label="Filter by mode"
            className={`h-8 px-2.5 rounded-xl bg-yap-input-bg border border-yap-input-border text-xs leading-none text-yap-text-muted hover:text-yap-text cursor-pointer transition-colors ${FOCUS_RING_CLASS}`}
          >
            <option value="ALL">All modes</option>
            <option value="STARRED">Starred</option>
            <option value="AUTO_POLISH">Auto-Polish</option>
            <option value="CODE">Code</option>
            <option value="FORMAL">Formal</option>
            <option value="RAW">Raw</option>
          </select>

          {history.length > 0 && (
            <>
              {/* Export Dropdown */}
              <select
                onChange={(e) => {
                  const value = e.currentTarget.value;
                  if (value === 'md' || value === 'csv' || value === 'json') {
                    handleExport(value);
                    e.currentTarget.value = '';
                  }
                }}
                defaultValue=""
                aria-label="Export transcription history"
                className={`h-8 px-2.5 rounded-xl bg-yap-input-bg hover:bg-yap-card-hover border border-yap-input-border text-xs leading-none text-yap-text-muted hover:text-yap-text cursor-pointer transition-colors ${FOCUS_RING_CLASS}`}
                title="Export transcription history"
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
                    className={`px-2.5 py-1.5 rounded-xl bg-red-500/10 hover:bg-red-500/20 border border-red-500/30 text-xs font-medium text-red-600 dark:text-red-400 transition-colors cursor-pointer ${FOCUS_RING_CLASS}`}
                  >
                    Confirm
                  </button>
                  <button
                    type="button"
                    onClick={handleCancelClear}
                    className={`px-2.5 py-1.5 rounded-xl bg-yap-input-bg hover:bg-yap-card-hover border border-yap-input-border text-xs text-yap-text-muted hover:text-yap-text transition-colors cursor-pointer ${FOCUS_RING_CLASS}`}
                  >
                    Cancel
                  </button>
                </div>
              ) : (
                <button
                  type="button"
                  onClick={handleRequestClear}
                  className={`px-2.5 py-1.5 rounded-xl bg-yap-input-bg hover:bg-red-500/10 hover:text-red-600 dark:hover:text-red-400 hover:border-red-500/30 border border-yap-input-border text-xs text-yap-text-muted transition-colors cursor-pointer ${FOCUS_RING_CLASS}`}
                  title="Clear all history"
                >
                  Clear
                </button>
              )}
            </>
          )}
        </div>
      </div>

      {/* History Items List */}
      <div className="space-y-5 max-h-[540px] overflow-y-auto pr-1">
        {dateGroups.length === 0 ? (
          <div className="py-12 flex flex-col items-center justify-center text-center space-y-2.5">
            <div className="w-10 h-10 rounded-xl bg-yap-input-bg border border-yap-input-border flex items-center justify-center text-yap-text-dim">
              <Terminal className="w-5 h-5 stroke-[1.6]" />
            </div>
            <p className="text-sm font-medium text-yap-text">
              {history.length === 0
                ? 'No utterances recorded yet'
                : 'No matching utterances'}
            </p>
            <p className="text-xs text-yap-text-dim max-w-sm">
              {history.length === 0
                ? 'Press Caps Lock or click Push-to-Talk to dictate your first message.'
                : 'Try adjusting your search query or mode filter.'}
            </p>
          </div>
        ) : (
          dateGroups.map((group) => (
            <section key={group.label} className="space-y-3" aria-label={group.label}>
              <div className="flex items-center justify-between px-1">
                <h3 className="text-xs font-semibold text-yap-text-muted">{group.label}</h3>
                <span className="text-[11px] font-mono tabular-nums text-yap-text-dim">
                  {group.items.length}
                </span>
              </div>

              <div className="space-y-3">
                {group.items.map((item) => (
                  <HistoryFeedRow
                    key={item.id}
                    item={item}
                    isCopied={copiedId === item.id}
                    isReInjecting={reInjectingId === item.id}
                    isPlaying={playingId === item.id}
                    onCopy={handleCopy}
                    onToggleStar={handleToggleStar}
                    onToggleRevertAi={handleToggleRevertAi}
                    onTogglePlay={handleTogglePlay}
                    onReInject={handleReInject}
                    onDelete={handleDelete}
                  />
                ))}
              </div>
            </section>
          ))
        )}
      </div>
    </div>
  );
};
