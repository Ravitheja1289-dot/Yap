import React, { useState } from 'react';
import {
  Copy,
  Check,
  RotateCcw,
  Trash2,
  Zap,
  Clock,
  Terminal,
  Search,
  Sparkles,
  Star,
} from 'lucide-react';
import {
  TranscriptionHistoryItem,
  HudStateMachine,
} from '../../state/hudStateMachine';
import { HistoryExportService } from '../../infrastructure/export/HistoryExportService';

interface HistoryFeedProps {
  history: TranscriptionHistoryItem[];
  stateMachine: HudStateMachine;
}

export const HistoryFeed: React.FC<HistoryFeedProps> = ({
  history,
  stateMachine,
}) => {
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [reInjectingId, setReInjectingId] = useState<string | null>(null);
  const [searchQuery, setSearchQuery] = useState('');
  const [selectedFilterMode, setSelectedFilterMode] = useState<string>('ALL');

  const handleCopy = async (id: string, text: string) => {
    const success = await stateMachine.copyToClipboard(text);
    if (success) {
      setCopiedId(id);
      setTimeout(() => setCopiedId(null), 1800);
    }
  };

  const handleReInject = async (item: TranscriptionHistoryItem) => {
    setReInjectingId(item.id);
    await stateMachine.performInjection(item.polishedText, item.targetApp);
    setTimeout(() => setReInjectingId(null), 1200);
  };

  const handleDelete = (id: string) => {
    stateMachine.transition({ type: 'DELETE_HISTORY', id });
  };

  const handleClearAll = () => {
    if (window.confirm('Clear all transcription history?')) {
      stateMachine.transition({ type: 'CLEAR_HISTORY' });
    }
  };

  const handleExport = (format: 'md' | 'csv' | 'json') => {
    if (format === 'md') {
      const content = HistoryExportService.exportToMarkdown(filteredHistory);
      HistoryExportService.downloadFile(
        content,
        `yap-history-${Date.now()}.md`,
        'text/markdown;charset=utf-8'
      );
    } else if (format === 'csv') {
      const content = HistoryExportService.exportToCSV(filteredHistory);
      HistoryExportService.downloadFile(
        content,
        `yap-history-${Date.now()}.csv`,
        'text/csv;charset=utf-8'
      );
    } else {
      const content = HistoryExportService.exportToJSON(filteredHistory, true);
      HistoryExportService.downloadFile(
        content,
        `yap-history-${Date.now()}.json`,
        'application/json;charset=utf-8'
      );
    }
  };

  const formatTimestamp = (ts: number) => {
    const diffSecs = Math.floor((Date.now() - ts) / 1000);
    if (diffSecs < 60) return 'Just now';
    if (diffSecs < 3600) return `${Math.floor(diffSecs / 60)}m ago`;
    const d = new Date(ts);
    return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  };

  const filteredHistory = history.filter((item) => {
    const matchesSearch =
      item.polishedText.toLowerCase().includes(searchQuery.toLowerCase()) ||
      item.rawTranscript.toLowerCase().includes(searchQuery.toLowerCase()) ||
      item.targetApp.toLowerCase().includes(searchQuery.toLowerCase());

    const matchesMode =
      selectedFilterMode === 'ALL' || item.mode === selectedFilterMode;

    return matchesSearch && matchesMode;
  });

  return (
    <div className="w-full bg-slate-900/60 border border-white/10 rounded-3xl p-6 backdrop-blur-xl shadow-2xl space-y-5">
      {/* Feed Header */}
      <div className="flex flex-col sm:flex-row items-start sm:items-center justify-between gap-4 pb-4 border-b border-white/10">
        <div>
          <h2 className="text-base font-bold text-white flex items-center gap-2">
            <span>Transcription History & Activity Feed</span>
            <span className="text-xs px-2 py-0.5 rounded-full bg-sky-500/20 text-sky-400 font-mono">
              {filteredHistory.length}
            </span>
          </h2>
          <p className="text-xs text-slate-400">
            Real-time utterances, local STT normalization, and injection breakdown
          </p>
        </div>

        {/* Search & Actions */}
        <div className="flex items-center gap-2.5 w-full sm:w-auto">
          {/* Search Input */}
          <div className="relative flex-1 sm:w-48">
            <Search className="w-3.5 h-3.5 text-slate-500 absolute left-3 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              placeholder="Search history..."
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              className="w-full pl-8 pr-3 py-1.5 rounded-xl bg-slate-950/80 border border-white/10 text-xs text-slate-200 placeholder-slate-500 focus:outline-none focus:border-sky-500/50"
            />
          </div>

          {/* Mode Filter Selector */}
          <select
            value={selectedFilterMode}
            onChange={(e) => setSelectedFilterMode(e.target.value)}
            className="px-2.5 py-1.5 rounded-xl bg-slate-950/80 border border-white/10 text-xs text-slate-300 focus:outline-none focus:border-sky-500/50"
          >
            <option value="ALL">All Modes</option>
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
                  if (e.target.value) {
                    handleExport(e.target.value as 'md' | 'csv' | 'json');
                    e.target.value = '';
                  }
                }}
                defaultValue=""
                className="px-2.5 py-1.5 rounded-xl bg-slate-800/80 hover:bg-slate-700/80 border border-white/10 text-xs text-slate-300 focus:outline-none focus:border-sky-500/50 cursor-pointer"
                title="Export transcription history"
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
                className="px-2.5 py-1.5 rounded-xl bg-slate-800/80 hover:bg-rose-500/20 hover:text-rose-400 border border-white/10 text-xs text-slate-400 transition-colors"
                title="Clear all history"
              >
                Clear
              </button>
            </>
          )}
        </div>
      </div>

      {/* History Items List */}
      <div className="space-y-4 max-h-[500px] overflow-y-auto pr-1">
        {filteredHistory.length === 0 ? (
          <div className="py-12 flex flex-col items-center justify-center text-center space-y-2">
            <Terminal className="w-8 h-8 text-slate-600" />
            <p className="text-sm font-medium text-slate-400">No utterances recorded yet</p>
            <p className="text-xs text-slate-500">
              Press Caps Lock or click Push-to-Talk to dictate your first message.
            </p>
          </div>
        ) : (
          filteredHistory.map((item) => (
            <div
              key={item.id}
              className="group bg-slate-950/70 hover:bg-slate-950/90 border border-white/5 hover:border-white/15 rounded-2xl p-4 transition-all duration-200 shadow-md space-y-3"
            >
              {/* Item Header: Target Process, Timestamp, Mode */}
              <div className="flex items-center justify-between text-xs">
                <div className="flex items-center gap-2">
                  {/* Process Name Badge */}
                  <span className="flex items-center gap-1.5 px-2.5 py-0.5 rounded-lg bg-slate-800/80 text-sky-300 font-mono text-[11px] border border-white/10">
                    <span className="w-1.5 h-1.5 rounded-full bg-emerald-400" />
                    {item.targetApp}
                  </span>

                  {/* Dictation Mode */}
                  <span className="px-2 py-0.5 rounded-md bg-white/5 text-slate-400 text-[10px] font-sans">
                    {item.mode}
                  </span>
                </div>

                <div className="flex items-center gap-3">
                  <span className="flex items-center gap-1 text-[11px] text-slate-500 font-mono">
                    <Clock className="w-3 h-3" />
                    {formatTimestamp(item.timestamp)}
                  </span>

                  {/* Quick Action Buttons */}
                  <div className="flex items-center gap-1">
                    {/* Star Button */}
                    <button
                      onClick={() => stateMachine.toggleStarHistory(item.id)}
                      className={`p-1.5 rounded-lg transition-colors ${
                        item.starred
                          ? 'bg-amber-500/20 text-amber-400'
                          : 'hover:bg-white/10 text-slate-400 hover:text-amber-300'
                      }`}
                      title={item.starred ? 'Unstar Entry' : 'Star Entry'}
                    >
                      <Star className={`w-3.5 h-3.5 ${item.starred ? 'fill-current' : ''}`} />
                    </button>

                    {/* Copy Button */}
                    <button
                      onClick={() => handleCopy(item.id, item.polishedText)}
                      className={`p-1.5 rounded-lg transition-colors ${
                        copiedId === item.id
                          ? 'bg-emerald-500/20 text-emerald-400'
                          : 'hover:bg-white/10 text-slate-400 hover:text-white'
                      }`}
                      title="Copy Polished Text"
                    >
                      {copiedId === item.id ? (
                        <Check className="w-3.5 h-3.5" />
                      ) : (
                        <Copy className="w-3.5 h-3.5" />
                      )}
                    </button>

                    {/* Re-inject Button */}
                    <button
                      onClick={() => handleReInject(item)}
                      disabled={reInjectingId === item.id}
                      className={`p-1.5 rounded-lg transition-colors ${
                        reInjectingId === item.id
                          ? 'bg-purple-500/20 text-purple-400 animate-spin'
                          : 'hover:bg-white/10 text-slate-400 hover:text-sky-300'
                      }`}
                      title="Re-inject text into foreground app"
                    >
                      <RotateCcw className="w-3.5 h-3.5" />
                    </button>

                    {/* Delete Button */}
                    <button
                      onClick={() => handleDelete(item.id)}
                      className="p-1.5 rounded-lg hover:bg-rose-500/20 text-slate-500 hover:text-rose-400 transition-colors"
                      title="Delete Entry"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>
              </div>

              {/* Text Comparison: Raw vs. Polished */}
              <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                {/* Raw Audio Transcript */}
                <div className="bg-slate-900/60 rounded-xl p-3 border border-white/5 space-y-1">
                  <div className="flex items-center justify-between text-[10px] text-slate-400 font-mono uppercase">
                    <span>Raw Audio Stream</span>
                    <span className="text-amber-400/80">Unfiltered</span>
                  </div>
                  <p className="text-xs text-slate-300/80 font-normal leading-relaxed line-through decoration-slate-600/60">
                    "{item.rawTranscript}"
                  </p>
                </div>

                {/* Polished Yap Text */}
                <div className="bg-sky-950/20 rounded-xl p-3 border border-sky-500/20 space-y-1">
                  <div className="flex items-center justify-between text-[10px] text-sky-400 font-mono uppercase">
                    <span className="flex items-center gap-1 font-semibold">
                      <Sparkles className="w-3 h-3 text-sky-400" />
                      Polished Yap Text
                    </span>
                    <span className="text-emerald-400">Clean</span>
                  </div>
                  <p className="text-xs text-white font-medium leading-relaxed whitespace-pre-wrap">
                    {item.polishedText}
                  </p>
                </div>
              </div>

              {/* Latency Breakdown Chips */}
              {item.latency && (
                <div className="flex flex-wrap items-center gap-2 pt-1 border-t border-white/5">
                  <span className="text-[10px] font-mono text-slate-500 flex items-center gap-1">
                    <Zap className="w-3 h-3 text-amber-400" /> Pipeline Latency:
                  </span>

                  <span className="px-2 py-0.5 rounded-md bg-slate-800/80 border border-white/5 text-[10px] font-mono text-slate-300">
                    Audio: <strong className="text-sky-400">{item.latency?.audioMs ?? 0}ms</strong>
                  </span>

                  <span className="px-2 py-0.5 rounded-md bg-slate-800/80 border border-white/5 text-[10px] font-mono text-slate-300">
                    STT: <strong className="text-indigo-400">{item.latency?.sttMs ?? 0}ms</strong>
                  </span>

                  <span className="px-2 py-0.5 rounded-md bg-slate-800/80 border border-white/5 text-[10px] font-mono text-slate-300">
                    Norm: <strong className="text-purple-400">{item.latency?.normalizationMs ?? 0}ms</strong>
                  </span>

                  <span className="px-2 py-0.5 rounded-md bg-slate-800/80 border border-white/5 text-[10px] font-mono text-slate-300">
                    Inject: <strong className="text-emerald-400">{item.latency?.injectionMs ?? 0}ms</strong>
                  </span>

                  <span className="ml-auto px-2 py-0.5 rounded-md bg-emerald-500/10 border border-emerald-500/20 text-[10px] font-mono text-emerald-400 font-semibold">
                    Total: {item.latency?.totalMs ?? 0}ms ⚡
                  </span>
                </div>
              )}
            </div>
          ))
        )}
      </div>
    </div>
  );
};
