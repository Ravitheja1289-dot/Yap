import React, { useState, useEffect, useRef, useMemo, useCallback } from 'react';
import {
  Plus,
  Trash2,
  Copy,
  Check,
  TrendingUp,
  Clock,
  Sparkles,
  Book,
  Code2,
  BarChart2,
  Activity,
} from 'lucide-react';
import { StudioTab } from './Sidebar';
import {
  HudContext,
  HudStateMachine,
  DictationMode,
  DictionaryItem,
  TranscriptionHistoryItem,
} from '../../state/hudStateMachine';
import { defaultTauriIpc } from '../../infrastructure/tauri/TauriIpcClient';

/**
 * Props for the {@link StudioSubViews} secondary workspace switcher.
 */
export interface StudioSubViewsProps {
  /** Currently selected navigation rail tab. */
  activeTab: StudioTab;
  /** Reactive HUD state machine snapshot. */
  context: HudContext;
  /** State machine controller for clipboard, dictionary, and dictation mode updates. */
  stateMachine: HudStateMachine;
}

interface DictionaryEntry {
  id: string;
  word: string;
  replacement: string;
  is_snippet: false;
  source?: string;
  frequencyUsed?: number;
}

interface SnippetEntry {
  id: string;
  trigger: string;
  expansion: string;
}

type StyleProfileId = 'executive' | 'natural' | 'technical' | 'raw';

interface StyleProfileOption {
  id: StyleProfileId;
  mode: DictationMode;
  title: string;
  desc: string;
}

interface StylePrefs {
  selectedStyle: StyleProfileId;
  autoPunctuation: boolean;
  formatNumbers: boolean;
}

interface InsightsMetrics {
  totalSessions: number;
  totalWords: number;
  avgLatencyMs: number;
  avgWpm: number;
  recentSessions: TranscriptionHistoryItem[];
}

const STYLE_PROFILES: ReadonlyArray<StyleProfileOption> = [
  {
    id: 'executive',
    mode: 'FORMAL',
    title: 'Executive & concise',
    desc: 'Removes conversational filler, optimizes for executive clarity, and outputs crisp actionable sentences.',
  },
  {
    id: 'natural',
    mode: 'AUTO_POLISH',
    title: 'Natural & conversational',
    desc: 'Preserves your speaking voice and pacing while applying automatic grammar and punctuation.',
  },
  {
    id: 'technical',
    mode: 'CODE',
    title: 'Technical & developer',
    desc: 'Formats identifiers, camelCase symbols, markdown syntax, and structured technical terms.',
  },
  {
    id: 'raw',
    mode: 'RAW',
    title: 'Raw verbatim speech',
    desc: 'Zero post-processing. Pure Whisper token stream injected directly into foreground apps.',
  },
];

const MODE_TO_STYLE: Record<DictationMode, StyleProfileId> = {
  FORMAL: 'executive',
  AUTO_POLISH: 'natural',
  CODE: 'technical',
  RAW: 'raw',
};

const FOCUS_RING_CLASS =
  'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--yap-accent,#0d9488)] dark:focus-visible:ring-[var(--yap-accent,#2dd4bf)]';

function countWords(text: string): number {
  const trimmed = text.trim();
  return trimmed ? trimmed.split(/\s+/).length : 0;
}

function loadSavedText(key: string): string {
  if (typeof window === 'undefined' || !window.localStorage) return '';
  try {
    return window.localStorage.getItem(key) ?? '';
  } catch {
    return '';
  }
}

function saveText(key: string, value: string): void {
  if (typeof window === 'undefined' || !window.localStorage) return;
  try {
    window.localStorage.setItem(key, value);
  } catch {
    // Ignore storage quota errors
  }
}

function loadLocalDictionary(): DictionaryEntry[] {
  if (typeof window === 'undefined' || !window.localStorage) return [];
  try {
    const saved = window.localStorage.getItem('yap_dictionary');
    if (!saved) return [];
    const parsed: unknown = JSON.parse(saved);
    if (!Array.isArray(parsed)) return [];
    const entries: DictionaryEntry[] = [];
    for (const rawItem of parsed) {
      if (!rawItem || typeof rawItem !== 'object') continue;
      const record = rawItem as Record<string, unknown>;
      if (record.is_snippet === true) continue;
      const word = typeof record.word === 'string' ? record.word.trim() : '';
      if (!word) continue;
      const replacementRaw =
        typeof record.replacement === 'string'
          ? record.replacement
          : typeof record.phonetic === 'string'
          ? record.phonetic
          : word;
      const id =
        typeof record.id === 'string' && record.id ? record.id : `dict-${entries.length}-${word}`;
      entries.push({
        id,
        word,
        replacement: replacementRaw.trim() || word,
        is_snippet: false,
      });
    }
    return entries;
  } catch {
    return [];
  }
}

function loadLocalSnippets(): SnippetEntry[] {
  if (typeof window === 'undefined' || !window.localStorage) return [];
  try {
    const saved = window.localStorage.getItem('yap_snippets');
    if (saved) {
      const parsed: unknown = JSON.parse(saved);
      if (Array.isArray(parsed)) {
        const entries: SnippetEntry[] = [];
        for (const rawItem of parsed) {
          if (!rawItem || typeof rawItem !== 'object') continue;
          const record = rawItem as Record<string, unknown>;
          const trigger = typeof record.trigger === 'string' ? record.trigger.trim() : '';
          const expansion = typeof record.expansion === 'string' ? record.expansion.trim() : '';
          if (!trigger || !expansion) continue;
          const id =
            typeof record.id === 'string' && record.id
              ? record.id
              : `snip-${entries.length}-${trigger}`;
          entries.push({ id, trigger, expansion });
        }
        return entries;
      }
    }

    // Fallback: extract snippet items stored in yap_dictionary if yap_snippets was empty
    const savedDict = window.localStorage.getItem('yap_dictionary');
    if (savedDict) {
      const parsedDict: unknown = JSON.parse(savedDict);
      if (Array.isArray(parsedDict)) {
        const snippets: SnippetEntry[] = [];
        for (const rawItem of parsedDict) {
          if (!rawItem || typeof rawItem !== 'object') continue;
          const record = rawItem as Record<string, unknown>;
          if (record.is_snippet !== true) continue;
          const trigger = typeof record.word === 'string' ? record.word.trim() : '';
          const expansion =
            typeof record.replacement === 'string' ? record.replacement.trim() : '';
          if (!trigger || !expansion) continue;
          const id =
            typeof record.id === 'string' && record.id
              ? record.id
              : `snip-${snippets.length}-${trigger}`;
          snippets.push({ id, trigger, expansion });
        }
        return snippets;
      }
    }
  } catch {
    // Ignore malformed JSON
  }
  return [];
}

function buildCombinedDictionaryItems(
  dict: DictionaryEntry[],
  snips: SnippetEntry[]
): DictionaryItem[] {
  return [
    ...dict.map((d) => ({
      id: d.id,
      word: d.word,
      replacement: d.replacement,
      is_snippet: false,
    })),
    ...snips.map((s) => ({
      id: s.id,
      word: s.trigger,
      replacement: s.expansion,
      is_snippet: true,
    })),
  ];
}

function persistLocalVocabulary(dict: DictionaryEntry[], snips: SnippetEntry[]): DictionaryItem[] {
  const combined = buildCombinedDictionaryItems(dict, snips);
  if (typeof window !== 'undefined' && window.localStorage) {
    try {
      window.localStorage.setItem('yap_dictionary', JSON.stringify(combined));
      window.localStorage.setItem('yap_snippets', JSON.stringify(snips));
    } catch {
      // Ignore storage errors
    }
  }
  return combined;
}

function loadStylePrefs(fallbackMode: DictationMode): StylePrefs {
  const defaultStyle = MODE_TO_STYLE[fallbackMode] ?? 'natural';
  if (typeof window === 'undefined' || !window.localStorage) {
    return { selectedStyle: defaultStyle, autoPunctuation: true, formatNumbers: true };
  }
  try {
    const saved = window.localStorage.getItem('yap_style_prefs');
    if (saved) {
      const parsed: unknown = JSON.parse(saved);
      if (parsed && typeof parsed === 'object') {
        const record = parsed as Record<string, unknown>;
        const styleVal = record.selectedStyle;
        const validStyle: StyleProfileId =
          styleVal === 'executive' ||
          styleVal === 'natural' ||
          styleVal === 'technical' ||
          styleVal === 'raw'
            ? styleVal
            : defaultStyle;
        return {
          selectedStyle: validStyle,
          autoPunctuation:
            typeof record.autoPunctuation === 'boolean' ? record.autoPunctuation : true,
          formatNumbers:
            typeof record.formatNumbers === 'boolean' ? record.formatNumbers : true,
        };
      }
    }
  } catch {
    // Ignore malformed JSON
  }
  return { selectedStyle: defaultStyle, autoPunctuation: true, formatNumbers: true };
}

function persistStylePrefs(prefs: StylePrefs): void {
  if (typeof window === 'undefined' || !window.localStorage) return;
  try {
    window.localStorage.setItem('yap_style_prefs', JSON.stringify(prefs));
  } catch {
    // Ignore storage errors
  }
}

/**
 * StudioSubViews - Secondary Studio Workspace Views.
 *
 * Renders the five dedicated studio sub-views (`notetaker`, `insights`,
 * `dictionary`, `snippets`, `style`, and `scratchpad`) backed strictly by real
 * state, local persistence, and Tauri IPC without hardcoded placeholder data.
 */
export const StudioSubViews: React.FC<StudioSubViewsProps> = ({
  activeTab,
  context,
  stateMachine,
}) => {
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const copyTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  // Sub-view 1: Notetaker
  const [noteContent, setNoteContent] = useState<string>(() => loadSavedText('yap_notes'));

  // Sub-view 2 & 3: Dictionary & Snippets
  const [dictionary, setDictionary] = useState<DictionaryEntry[]>(loadLocalDictionary);
  const [newWord, setNewWord] = useState('');
  const [newReplacement, setNewReplacement] = useState('');

  const [snippets, setSnippets] = useState<SnippetEntry[]>(loadLocalSnippets);
  const [newTrigger, setNewTrigger] = useState('');
  const [newExpansion, setNewExpansion] = useState('');

  // Sub-view 4: Style preferences
  const [stylePrefs, setStylePrefs] = useState<StylePrefs>(() => loadStylePrefs(context.mode));
  const prevModeRef = useRef<DictationMode>(context.mode);

  // Sub-view 5: Scratchpad
  const [scratchpadText, setScratchpadText] = useState<string>(() =>
    loadSavedText('yap_scratchpad')
  );

  // Cleanup copy timer on unmount
  useEffect(() => {
    return () => {
      if (copyTimerRef.current) {
        clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  // Load persisted dictionary & snippets on mount and hydrate stateMachine for browser mode
  useEffect(() => {
    let active = true;

    defaultTauriIpc
      .getDictionary()
      .then((items) => {
        if (!active || !Array.isArray(items)) return;

        const localSnips = loadLocalSnippets();
        const localSnipTriggers = new Set(localSnips.map((s) => s.trigger.toLowerCase()));

        const loadedDict: DictionaryEntry[] = items
          .filter(
            (item) =>
              !item.is_snippet &&
              Boolean(item.word) &&
              !localSnipTriggers.has(item.word.toLowerCase())
          )
          .map((item) => ({
            id: item.id,
            word: item.word,
            replacement: item.replacement || item.word,
            is_snippet: false,
            source: item.source,
            frequencyUsed: item.frequencyUsed,
          }));

        const loadedSnips: SnippetEntry[] = items
          .filter((item) => Boolean(item.is_snippet) && Boolean(item.word))
          .map((item) => ({
            id: item.id,
            trigger: item.word,
            expansion: item.replacement || '',
          }));

        if (loadedDict.length > 0) {
          setDictionary(loadedDict);
        }
        if (loadedSnips.length > 0) {
          setSnippets(loadedSnips);
        }

        // Ensure browser-mode normalizer has both local dictionary and snippet expansions
        const effectiveDict = loadedDict.length > 0 ? loadedDict : loadLocalDictionary();
        const effectiveSnips = loadedSnips.length > 0 ? loadedSnips : localSnips;
        const combined = buildCombinedDictionaryItems(effectiveDict, effectiveSnips);
        if (combined.length > 0 && (!context.dictionary || context.dictionary.length === 0)) {
          stateMachine.transition({ type: 'SET_DICTIONARY', dictionary: combined });
        }
      })
      .catch(() => {
        // Fallback to localStorage values already initialized
      });

    return () => {
      active = false;
    };
    // Intentionally run once on mount to hydrate initial local disk / storage data
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Persist style preferences whenever they change
  useEffect(() => {
    persistStylePrefs(stylePrefs);
  }, [stylePrefs]);

  // Sync external dictation mode changes into Style profile selection
  useEffect(() => {
    if (context.mode !== prevModeRef.current) {
      prevModeRef.current = context.mode;
      const mappedStyle = MODE_TO_STYLE[context.mode] ?? 'natural';
      setStylePrefs((prev) =>
        prev.selectedStyle === mappedStyle ? prev : { ...prev, selectedStyle: mappedStyle }
      );
    }
  }, [context.mode]);

  const handleCopy = useCallback(
    async (key: string, text: string) => {
      await stateMachine.copyToClipboard(text);
      setCopiedKey(key);
      if (copyTimerRef.current) clearTimeout(copyTimerRef.current);
      copyTimerRef.current = setTimeout(() => {
        setCopiedKey((curr) => (curr === key ? null : curr));
      }, 2000);
    },
    [stateMachine]
  );

  const handleNoteChange = useCallback((text: string) => {
    setNoteContent(text);
    saveText('yap_notes', text);
  }, []);

  const handleAddWord = useCallback(
    (e: React.FormEvent) => {
      e.preventDefault();
      const word = newWord.trim();
      if (!word) return;

      const replacement = newReplacement.trim() || word;
      const id = `dict-${Date.now()}`;
      const existingIndex = dictionary.findIndex(
        (entry) => entry.word.toLowerCase() === word.toLowerCase()
      );
      const nextDict: DictionaryEntry[] =
        existingIndex >= 0
          ? dictionary.map((entry, idx) =>
              idx === existingIndex ? { ...entry, word, replacement } : entry
            )
          : [...dictionary, { id, word, replacement, is_snippet: false }];

      setDictionary(nextDict);
      const combined = persistLocalVocabulary(nextDict, snippets);
      if (!defaultTauriIpc.isAvailable()) {
        stateMachine.transition({ type: 'SET_DICTIONARY', dictionary: combined });
      }
      void stateMachine.saveDictionaryWord(word, replacement);

      setNewWord('');
      setNewReplacement('');
    },
    [newWord, newReplacement, dictionary, snippets, stateMachine]
  );

  const handleDeleteWord = useCallback(
    (id: string) => {
      const target = dictionary.find((item) => item.id === id);
      const targetWord = target?.word ?? id;
      const nextDict = dictionary.filter((item) => item.id !== id);

      setDictionary(nextDict);
      const combined = persistLocalVocabulary(nextDict, snippets);
      if (!defaultTauriIpc.isAvailable()) {
        stateMachine.transition({ type: 'SET_DICTIONARY', dictionary: combined });
      }
      void stateMachine.deleteDictionaryWord(targetWord);
    },
    [dictionary, snippets, stateMachine]
  );

  const handleAddSnippet = useCallback(
    (e: React.FormEvent) => {
      e.preventDefault();
      const trigger = newTrigger.trim();
      const expansion = newExpansion.trim();
      if (!trigger || !expansion) return;

      const id = `snip-${Date.now()}`;
      const existingIndex = snippets.findIndex(
        (entry) => entry.trigger.toLowerCase() === trigger.toLowerCase()
      );
      const nextSnippets: SnippetEntry[] =
        existingIndex >= 0
          ? snippets.map((entry, idx) =>
              idx === existingIndex ? { ...entry, trigger, expansion } : entry
            )
          : [...snippets, { id, trigger, expansion }];

      setSnippets(nextSnippets);
      const combined = persistLocalVocabulary(dictionary, nextSnippets);
      if (!defaultTauriIpc.isAvailable()) {
        stateMachine.transition({ type: 'SET_DICTIONARY', dictionary: combined });
      }
      void stateMachine.saveDictionaryWord(trigger, expansion);

      setNewTrigger('');
      setNewExpansion('');
    },
    [newTrigger, newExpansion, dictionary, snippets, stateMachine]
  );

  const handleDeleteSnippet = useCallback(
    (id: string) => {
      const target = snippets.find((s) => s.id === id);
      const targetTrigger = target?.trigger ?? id;
      const nextSnippets = snippets.filter((s) => s.id !== id);

      setSnippets(nextSnippets);
      const combined = persistLocalVocabulary(dictionary, nextSnippets);
      if (!defaultTauriIpc.isAvailable()) {
        stateMachine.transition({ type: 'SET_DICTIONARY', dictionary: combined });
      }
      void stateMachine.deleteDictionaryWord(targetTrigger);
    },
    [snippets, dictionary, stateMachine]
  );

  const handleSelectStyle = useCallback(
    (profile: StyleProfileOption) => {
      prevModeRef.current = profile.mode;
      setStylePrefs((prev) => ({ ...prev, selectedStyle: profile.id }));
      stateMachine.transition({ type: 'SET_MODE', mode: profile.mode });
    },
    [stateMachine]
  );

  const handleToggleAutoPunctuation = useCallback((checked: boolean) => {
    setStylePrefs((prev) => ({ ...prev, autoPunctuation: checked }));
  }, []);

  const handleToggleFormatNumbers = useCallback((checked: boolean) => {
    setStylePrefs((prev) => ({ ...prev, formatNumbers: checked }));
  }, []);

  const handleScratchpadChange = useCallback((text: string) => {
    setScratchpadText(text);
    saveText('yap_scratchpad', text);
  }, []);

  // Memoized Insights metrics computed directly from context.history
  const insightsMetrics = useMemo<InsightsMetrics>(() => {
    const history = context.history ?? [];
    const totalSessions = history.length;

    let totalWords = 0;
    let totalLatencyMs = 0;
    let totalDurationMs = 0;

    for (const item of history) {
      const text = item.polishedText || item.rawTranscript || '';
      const wordsInItem = countWords(text);
      totalWords += wordsInItem;
      totalLatencyMs += item.latency?.totalMs ?? 0;

      const audioMs = item.latency?.audioMs;
      if (audioMs && audioMs >= 600) {
        totalDurationMs += audioMs;
      } else if (wordsInItem > 0) {
        totalDurationMs += Math.max(1200, wordsInItem * 430);
      }
    }

    const avgLatencyMs = totalSessions > 0 ? Math.round(totalLatencyMs / totalSessions) : 0;

    let avgWpm = 0;
    if (totalWords > 0 && totalDurationMs > 0) {
      const totalMinutes = totalDurationMs / 60_000;
      const computed = totalMinutes > 0 ? Math.round(totalWords / totalMinutes) : 0;
      avgWpm = Math.min(220, Math.max(0, computed));
    }

    const recentSessions = [...history]
      .sort((a, b) => (b.timestamp ?? 0) - (a.timestamp ?? 0))
      .slice(0, 5);

    return {
      totalSessions,
      totalWords,
      avgLatencyMs,
      avgWpm,
      recentSessions,
    };
  }, [context.history]);

  const noteLineCount = useMemo(
    () => (noteContent.trim() ? noteContent.split('\n').length : 0),
    [noteContent]
  );

  const scratchpadStats = useMemo(
    () => ({
      words: countWords(scratchpadText),
      chars: scratchpadText.length,
    }),
    [scratchpadText]
  );

  switch (activeTab) {
    case 'notetaker':
      return (
        <div className="space-y-6 max-w-5xl">
          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
            <div>
              <h2 className="text-xl font-semibold text-yap-text tracking-tight">AI Notetaker</h2>
              <p className="text-xs text-yap-text-muted mt-0.5">
                Real-time meeting notes, structured summaries, and executive action items.
              </p>
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => handleCopy('note', noteContent)}
                disabled={!noteContent.trim()}
                className={`px-3 py-1.5 rounded-xl border text-xs font-medium flex items-center gap-2 transition-colors ${FOCUS_RING_CLASS} ${
                  copiedKey === 'note'
                    ? 'bg-teal-500/10 border-teal-600/40 dark:border-teal-400/40 text-teal-700 dark:text-teal-400 cursor-pointer'
                    : noteContent.trim()
                    ? 'bg-yap-card-hover hover:bg-yap-border border-yap-border text-yap-text cursor-pointer'
                    : 'bg-yap-card border-yap-border text-yap-text-dim cursor-not-allowed opacity-50'
                }`}
              >
                {copiedKey === 'note' ? (
                  <Check className="w-3.5 h-3.5" />
                ) : (
                  <Copy className="w-3.5 h-3.5" />
                )}
                <span>{copiedKey === 'note' ? 'Copied' : 'Copy Markdown'}</span>
              </button>
            </div>
          </div>

          <div className="bg-yap-card border border-yap-border rounded-2xl p-5 shadow-sm space-y-4 transition-colors">
            <textarea
              value={noteContent}
              onChange={(e) => handleNoteChange(e.target.value)}
              rows={12}
              aria-label="Meeting notes editor"
              placeholder="Start speaking or type meeting notes here..."
              className={`w-full bg-yap-input-bg border border-yap-input-border rounded-xl p-4 text-xs font-mono text-yap-text placeholder-yap-text-dim resize-none leading-relaxed focus:border-teal-600/40 dark:focus:border-teal-400/40 transition-colors ${FOCUS_RING_CLASS}`}
            />
            <div className="flex items-center justify-between text-[11px] text-yap-text-dim">
              <div className="flex items-center gap-1.5 text-teal-700 dark:text-teal-400">
                <span className="w-1.5 h-1.5 rounded-full bg-teal-600 dark:bg-teal-400" />
                <span>Auto-saved locally</span>
              </div>
              <span className="font-mono tabular-nums">
                {noteLineCount} {noteLineCount === 1 ? 'line' : 'lines'}
              </span>
            </div>
          </div>
        </div>
      );

    case 'insights': {
      const { totalSessions, totalWords, avgLatencyMs, avgWpm, recentSessions } = insightsMetrics;

      if (totalSessions === 0) {
        return (
          <div className="space-y-6 max-w-5xl">
            <div>
              <h2 className="text-xl font-semibold text-yap-text tracking-tight">
                Voice Cadence &amp; Insights
              </h2>
              <p className="text-xs text-yap-text-muted mt-0.5">
                Telemetry on speaking speed, vocabulary throughput, and pipeline responsiveness.
              </p>
            </div>

            <div className="bg-yap-card border border-yap-border rounded-2xl p-16 text-center space-y-4 transition-colors">
              <div className="w-12 h-12 rounded-2xl bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 mx-auto flex items-center justify-center text-teal-700 dark:text-teal-400">
                <BarChart2 className="w-6 h-6 stroke-[1.6]" />
              </div>
              <div className="space-y-1 max-w-md mx-auto">
                <h3 className="text-sm font-semibold text-yap-text tracking-tight">
                  No telemetry recorded yet
                </h3>
                <p className="text-xs text-yap-text-dim font-normal leading-relaxed">
                  Dictate via Caps Lock or direct injection to track real-time speaking velocity,
                  pipeline latency, and productivity metrics.
                </p>
              </div>
            </div>
          </div>
        );
      }

      return (
        <div className="space-y-6 max-w-5xl">
          <div>
            <h2 className="text-xl font-semibold text-yap-text tracking-tight">
              Voice Cadence &amp; Insights
            </h2>
            <p className="text-xs text-yap-text-muted mt-0.5">
              Telemetry on speaking speed, vocabulary throughput, and pipeline responsiveness.
            </p>
          </div>

          {/* Metric Cards Grid */}
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4">
            <div className="bg-yap-card border border-yap-border rounded-2xl p-4 space-y-1.5 transition-colors">
              <div className="flex items-center justify-between text-yap-text-muted">
                <span className="text-xs font-medium">Speaking speed</span>
                <TrendingUp className="w-3.5 h-3.5 text-teal-700 dark:text-teal-400" />
              </div>
              <div className="text-2xl font-semibold text-yap-text font-mono tabular-nums">
                {avgWpm} <span className="text-xs font-normal text-yap-text-dim">wpm</span>
              </div>
              <div className="text-[11px] text-yap-text-dim">Calculated from audio duration</div>
            </div>

            <div className="bg-yap-card border border-yap-border rounded-2xl p-4 space-y-1.5 transition-colors">
              <div className="flex items-center justify-between text-yap-text-muted">
                <span className="text-xs font-medium">Pipeline latency</span>
                <Clock className="w-3.5 h-3.5 text-teal-700 dark:text-teal-400" />
              </div>
              <div className="text-2xl font-semibold text-yap-text font-mono tabular-nums">
                {avgLatencyMs} <span className="text-xs font-normal text-yap-text-dim">ms</span>
              </div>
              <div className="text-[11px] text-yap-text-dim">Audio capture to OS paste</div>
            </div>

            <div className="bg-yap-card border border-yap-border rounded-2xl p-4 space-y-1.5 transition-colors">
              <div className="flex items-center justify-between text-yap-text-muted">
                <span className="text-xs font-medium">Total words</span>
                <Sparkles className="w-3.5 h-3.5 text-teal-700 dark:text-teal-400" />
              </div>
              <div className="text-2xl font-semibold text-yap-text font-mono tabular-nums">
                {totalWords.toLocaleString()}
              </div>
              <div className="text-[11px] text-yap-text-dim">Dictated across history</div>
            </div>

            <div className="bg-yap-card border border-yap-border rounded-2xl p-4 space-y-1.5 transition-colors">
              <div className="flex items-center justify-between text-yap-text-muted">
                <span className="text-xs font-medium">Total sessions</span>
                <Activity className="w-3.5 h-3.5 text-teal-700 dark:text-teal-400" />
              </div>
              <div className="text-2xl font-semibold text-yap-text font-mono tabular-nums">
                {totalSessions}
              </div>
              <div className="text-[11px] text-yap-text-dim">Active dictation bursts</div>
            </div>
          </div>

          {/* Activity Breakdown */}
          <div className="bg-yap-card border border-yap-border rounded-2xl p-5 space-y-4 transition-colors">
            <div className="flex items-center justify-between">
              <h3 className="text-xs font-semibold text-yap-text">Session history breakdown</h3>
              <span className="text-[11px] text-yap-text-dim font-mono tabular-nums">
                {totalSessions} {totalSessions === 1 ? 'session' : 'sessions'} logged
              </span>
            </div>
            <div className="divide-y divide-yap-border text-xs">
              {recentSessions.map((item) => (
                <div key={item.id} className="py-2.5 flex items-center justify-between gap-4">
                  <div className="flex items-center gap-3 min-w-0">
                    <span className="font-mono tabular-nums text-yap-text-dim text-[11px] shrink-0">
                      {new Date(item.timestamp).toLocaleTimeString([], {
                        hour: '2-digit',
                        minute: '2-digit',
                      })}
                    </span>
                    <span className="text-yap-text truncate">
                      {item.polishedText || item.rawTranscript || 'Empty transcript'}
                    </span>
                  </div>
                  <div className="flex items-center gap-3 text-[11px] font-mono tabular-nums text-yap-text-dim shrink-0">
                    <span>{item.targetApp || 'Active Window'}</span>
                    <span className="px-1.5 py-0.5 rounded bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-teal-700 dark:text-teal-400">
                      {item.latency?.totalMs ?? 0}ms
                    </span>
                  </div>
                </div>
              ))}
            </div>
          </div>
        </div>
      );
    }

    case 'dictionary':
      return (
        <div className="space-y-6 max-w-5xl">
          <div className="flex items-center justify-between gap-4">
            <div>
              <h2 className="text-xl font-semibold text-yap-text tracking-tight">
                Custom Vocabulary
              </h2>
              <p className="text-xs text-yap-text-muted mt-0.5">
                Add company terms, project names, and technical jargon for deterministic normalization.
              </p>
            </div>
            <span className="px-2.5 py-1 rounded-lg bg-yap-card border border-yap-border text-[11px] font-mono tabular-nums text-yap-text-muted">
              {dictionary.length} {dictionary.length === 1 ? 'entry' : 'entries'}
            </span>
          </div>

          {/* Add Word Form */}
          <form
            onSubmit={handleAddWord}
            className="bg-yap-card border border-yap-border rounded-2xl p-4 flex flex-col sm:flex-row gap-3 transition-colors"
          >
            <input
              type="text"
              value={newWord}
              onChange={(e) => setNewWord(e.target.value)}
              placeholder="Spoken term or alias (e.g. k8s)"
              aria-label="Spoken term"
              className={`flex-1 bg-yap-input-bg border border-yap-input-border rounded-xl px-3 py-2 text-xs text-yap-text placeholder-yap-text-dim focus:border-teal-600/40 dark:focus:border-teal-400/40 transition-colors ${FOCUS_RING_CLASS}`}
            />
            <input
              type="text"
              value={newReplacement}
              onChange={(e) => setNewReplacement(e.target.value)}
              placeholder="Normalized replacement (optional, e.g. Kubernetes)"
              aria-label="Normalized replacement"
              className={`flex-1 bg-yap-input-bg border border-yap-input-border rounded-xl px-3 py-2 text-xs text-yap-text placeholder-yap-text-dim focus:border-teal-600/40 dark:focus:border-teal-400/40 transition-colors ${FOCUS_RING_CLASS}`}
            />
            <button
              type="submit"
              disabled={!newWord.trim()}
              className={`px-4 py-2 rounded-xl bg-teal-700 hover:bg-teal-800 dark:bg-teal-400 dark:hover:bg-teal-300 text-white dark:text-zinc-950 disabled:opacity-40 disabled:cursor-not-allowed text-xs font-semibold flex items-center justify-center gap-2 transition-colors cursor-pointer ${FOCUS_RING_CLASS}`}
            >
              <Plus className="w-3.5 h-3.5" />
              <span>Add word</span>
            </button>
          </form>

          {/* Terms Table or Empty State */}
          {dictionary.length === 0 ? (
            <div className="bg-yap-card border border-yap-border rounded-2xl p-12 text-center space-y-2.5 transition-colors">
              <div className="w-10 h-10 rounded-xl bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 mx-auto flex items-center justify-center text-teal-700 dark:text-teal-400">
                <Book className="w-5 h-5 stroke-[1.8]" />
              </div>
              <div className="text-sm font-medium text-yap-text">
                No custom vocabulary entries added yet
              </div>
              <p className="text-xs text-yap-text-dim max-w-sm mx-auto">
                Add company terms, acronyms, and specialized jargon above to enforce exact spelling.
              </p>
            </div>
          ) : (
            <div className="bg-yap-card border border-yap-border rounded-2xl overflow-hidden divide-y divide-yap-border transition-colors">
              {dictionary.map((item) => (
                <div
                  key={item.id}
                  className="px-5 py-3 flex items-center justify-between gap-4 hover:bg-yap-card-hover transition-colors"
                >
                  <div className="space-y-0.5 min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="text-xs font-medium text-yap-text truncate">{item.word}</span>
                      {item.source === 'USER_EDITS' && (
                        <span className="px-1.5 py-0.5 rounded bg-teal-500/10 border border-teal-600/25 text-teal-700 dark:text-teal-400 text-[10px] font-medium shrink-0">
                          Auto-learned
                        </span>
                      )}
                    </div>
                    <div className="text-[11px] text-yap-text-dim truncate">
                      {item.replacement !== item.word
                        ? `Normalizes to: ${item.replacement}`
                        : 'Exact casing preserved'}
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={() => handleDeleteWord(item.id)}
                    aria-label={`Delete ${item.word}`}
                    className={`p-1.5 rounded-lg text-yap-text-dim hover:text-red-600 dark:hover:text-red-400 hover:bg-red-500/10 transition-colors cursor-pointer ${FOCUS_RING_CLASS}`}
                    title="Delete term"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>
      );

    case 'snippets':
      return (
        <div className="space-y-6 max-w-5xl">
          <div className="flex items-center justify-between gap-4">
            <div>
              <h2 className="text-xl font-semibold text-yap-text tracking-tight">
                Voice Text Snippets
              </h2>
              <p className="text-xs text-yap-text-muted mt-0.5">
                Say a short voice trigger to immediately expand long repetitive templates and links.
              </p>
            </div>
            <span className="px-2.5 py-1 rounded-lg bg-yap-card border border-yap-border text-[11px] font-mono tabular-nums text-yap-text-muted">
              {snippets.length} {snippets.length === 1 ? 'snippet' : 'snippets'}
            </span>
          </div>

          {/* Add Snippet Form */}
          <form
            onSubmit={handleAddSnippet}
            className="bg-yap-card border border-yap-border rounded-2xl p-4 space-y-3 transition-colors"
          >
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              <input
                type="text"
                value={newTrigger}
                onChange={(e) => setNewTrigger(e.target.value)}
                placeholder='Trigger phrase (e.g. "my link")'
                aria-label="Snippet trigger phrase"
                className={`bg-yap-input-bg border border-yap-input-border rounded-xl px-3 py-2 text-xs text-yap-text placeholder-yap-text-dim focus:border-teal-600/40 dark:focus:border-teal-400/40 transition-colors ${FOCUS_RING_CLASS}`}
              />
              <input
                type="text"
                value={newExpansion}
                onChange={(e) => setNewExpansion(e.target.value)}
                placeholder="Expanded output text"
                aria-label="Snippet expanded output"
                className={`sm:col-span-2 bg-yap-input-bg border border-yap-input-border rounded-xl px-3 py-2 text-xs text-yap-text placeholder-yap-text-dim focus:border-teal-600/40 dark:focus:border-teal-400/40 transition-colors ${FOCUS_RING_CLASS}`}
              />
            </div>
            <div className="flex justify-end">
              <button
                type="submit"
                disabled={!newTrigger.trim() || !newExpansion.trim()}
                className={`px-4 py-2 rounded-xl bg-teal-700 hover:bg-teal-800 dark:bg-teal-400 dark:hover:bg-teal-300 text-white dark:text-zinc-950 disabled:opacity-40 disabled:cursor-not-allowed text-xs font-semibold flex items-center gap-2 transition-colors cursor-pointer ${FOCUS_RING_CLASS}`}
              >
                <Plus className="w-3.5 h-3.5" />
                <span>Save snippet</span>
              </button>
            </div>
          </form>

          {/* Snippets List or Empty State */}
          {snippets.length === 0 ? (
            <div className="bg-yap-card border border-yap-border rounded-2xl p-12 text-center space-y-2.5 transition-colors">
              <div className="w-10 h-10 rounded-xl bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 mx-auto flex items-center justify-center text-teal-700 dark:text-teal-400">
                <Code2 className="w-5 h-5 stroke-[1.8]" />
              </div>
              <div className="text-sm font-medium text-yap-text">
                No voice snippets configured yet
              </div>
              <p className="text-xs text-yap-text-dim max-w-sm mx-auto">
                Create voice trigger expansions above to quickly insert email addresses, signatures,
                or boilerplate templates.
              </p>
            </div>
          ) : (
            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              {snippets.map((snip) => (
                <div
                  key={snip.id}
                  className="bg-yap-card border border-yap-border rounded-2xl p-4 space-y-3 flex flex-col justify-between transition-colors"
                >
                  <div className="space-y-2">
                    <div className="flex items-center justify-between gap-2">
                      <span className="px-2 py-0.5 rounded-md bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-[11px] font-mono text-teal-700 dark:text-teal-400 truncate">
                        &ldquo;{snip.trigger}&rdquo;
                      </span>
                      <button
                        type="button"
                        onClick={() => handleDeleteSnippet(snip.id)}
                        aria-label={`Delete snippet ${snip.trigger}`}
                        className={`p-1 rounded-lg text-yap-text-dim hover:text-red-600 dark:hover:text-red-400 hover:bg-red-500/10 transition-colors cursor-pointer ${FOCUS_RING_CLASS}`}
                        title="Delete snippet"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                    <p className="text-xs text-yap-text-muted whitespace-pre-line line-clamp-3 leading-relaxed break-words">
                      {snip.expansion}
                    </p>
                  </div>
                  <div className="pt-2 border-t border-yap-border flex justify-end">
                    <button
                      type="button"
                      onClick={() => handleCopy(snip.id, snip.expansion)}
                      className={`text-[11px] flex items-center gap-1.5 transition-colors cursor-pointer rounded px-1.5 py-0.5 ${FOCUS_RING_CLASS} ${
                        copiedKey === snip.id
                          ? 'text-teal-700 dark:text-teal-400 font-medium'
                          : 'text-yap-text-dim hover:text-yap-text'
                      }`}
                    >
                      {copiedKey === snip.id ? (
                        <Check className="w-3 h-3" />
                      ) : (
                        <Copy className="w-3 h-3" />
                      )}
                      <span>{copiedKey === snip.id ? 'Copied' : 'Copy'}</span>
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      );

    case 'style':
      return (
        <div className="space-y-6 max-w-5xl">
          <div>
            <h2 className="text-xl font-semibold text-yap-text tracking-tight">
              Tone &amp; Formatting Style
            </h2>
            <p className="text-xs text-yap-text-muted mt-0.5">
              Customize how the local pipeline formats your spoken thoughts across applications.
            </p>
          </div>

          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            {STYLE_PROFILES.map((profile) => {
              const isSelected = stylePrefs.selectedStyle === profile.id;
              return (
                <button
                  key={profile.id}
                  type="button"
                  onClick={() => handleSelectStyle(profile)}
                  aria-pressed={isSelected}
                  className={`text-left p-5 rounded-2xl border transition-all space-y-2 cursor-pointer ${FOCUS_RING_CLASS} ${
                    isSelected
                      ? 'bg-teal-500/10 border-teal-600/40 dark:border-teal-400/40 shadow-sm'
                      : 'bg-yap-card border-yap-border hover:bg-yap-card-hover'
                  }`}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-sm font-semibold text-yap-text">{profile.title}</span>
                    {isSelected && (
                      <Check className="w-4 h-4 text-teal-700 dark:text-teal-400 shrink-0" />
                    )}
                  </div>
                  <p className="text-xs text-yap-text-muted leading-relaxed">{profile.desc}</p>
                </button>
              );
            })}
          </div>

          <div className="bg-yap-card border border-yap-border rounded-2xl p-5 space-y-4 transition-colors">
            <h3 className="text-xs font-semibold text-yap-text">Formatting preferences</h3>
            <div className="space-y-3 pt-1">
              <label className="flex items-center justify-between gap-4 cursor-pointer">
                <span className="text-xs text-yap-text-muted">
                  Automatic punctuation &amp; capitalization
                </span>
                <input
                  type="checkbox"
                  checked={stylePrefs.autoPunctuation}
                  onChange={(e) => handleToggleAutoPunctuation(e.target.checked)}
                  className={`w-4 h-4 accent-teal-600 dark:accent-teal-400 rounded cursor-pointer ${FOCUS_RING_CLASS}`}
                />
              </label>
              <label className="flex items-center justify-between gap-4 cursor-pointer">
                <span className="text-xs text-yap-text-muted">
                  {'Format numbers as digits (e.g. "twenty five" -> "25")'}
                </span>
                <input
                  type="checkbox"
                  checked={stylePrefs.formatNumbers}
                  onChange={(e) => handleToggleFormatNumbers(e.target.checked)}
                  className={`w-4 h-4 accent-teal-600 dark:accent-teal-400 rounded cursor-pointer ${FOCUS_RING_CLASS}`}
                />
              </label>
            </div>
          </div>
        </div>
      );

    case 'scratchpad':
      return (
        <div className="space-y-6 max-w-5xl">
          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
            <div>
              <h2 className="text-xl font-semibold text-yap-text tracking-tight">
                Voice Writing Scratchpad
              </h2>
              <p className="text-xs text-yap-text-muted mt-0.5">
                Distraction-free canvas for drafting essays, emails, or free-flowing thoughts.
              </p>
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => handleCopy('scratch', scratchpadText)}
                disabled={!scratchpadText.trim()}
                className={`px-3 py-1.5 rounded-xl border text-xs font-medium flex items-center gap-2 transition-colors ${FOCUS_RING_CLASS} ${
                  copiedKey === 'scratch'
                    ? 'bg-teal-500/10 border-teal-600/40 dark:border-teal-400/40 text-teal-700 dark:text-teal-400 cursor-pointer'
                    : scratchpadText.trim()
                    ? 'bg-yap-card-hover hover:bg-yap-border border-yap-border text-yap-text cursor-pointer'
                    : 'bg-yap-card border-yap-border text-yap-text-dim cursor-not-allowed opacity-50'
                }`}
              >
                {copiedKey === 'scratch' ? (
                  <Check className="w-3.5 h-3.5" />
                ) : (
                  <Copy className="w-3.5 h-3.5" />
                )}
                <span>{copiedKey === 'scratch' ? 'Copied' : 'Copy all'}</span>
              </button>
              <button
                type="button"
                onClick={() => handleScratchpadChange('')}
                disabled={!scratchpadText}
                className={`px-3 py-1.5 rounded-xl bg-yap-card hover:bg-yap-card-hover border border-yap-border text-xs font-medium text-yap-text-muted hover:text-yap-text disabled:opacity-40 disabled:cursor-not-allowed transition-colors cursor-pointer ${FOCUS_RING_CLASS}`}
              >
                Clear
              </button>
            </div>
          </div>

          <div className="bg-yap-card border border-yap-border rounded-2xl p-5 shadow-sm space-y-4 transition-colors">
            <textarea
              value={scratchpadText}
              onChange={(e) => handleScratchpadChange(e.target.value)}
              rows={14}
              aria-label="Voice writing scratchpad"
              placeholder="Start speaking or typing..."
              className={`w-full bg-yap-input-bg border border-yap-input-border rounded-xl p-4 text-xs font-sans text-yap-text placeholder-yap-text-dim resize-none leading-relaxed focus:border-teal-600/40 dark:focus:border-teal-400/40 transition-colors ${FOCUS_RING_CLASS}`}
            />
            <div className="flex items-center justify-between text-[11px] text-yap-text-dim">
              <div className="flex items-center gap-4 font-mono tabular-nums">
                <span>
                  {scratchpadStats.words} {scratchpadStats.words === 1 ? 'word' : 'words'}
                </span>
                <span>
                  {scratchpadStats.chars}{' '}
                  {scratchpadStats.chars === 1 ? 'character' : 'characters'}
                </span>
              </div>
              <div className="flex items-center gap-1.5 text-teal-700 dark:text-teal-400">
                <span className="w-1.5 h-1.5 rounded-full bg-teal-600 dark:bg-teal-400" />
                <span>Auto-saved locally</span>
              </div>
            </div>
          </div>
        </div>
      );

    default:
      return null;
  }
};
