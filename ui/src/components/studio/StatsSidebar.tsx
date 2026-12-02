import React, { useMemo } from 'react';
import { Activity, Sliders } from 'lucide-react';
import { DictationMode, TranscriptionHistoryItem } from '../../state/hudStateMachine';

export interface StatsSidebarProps {
  history?: TranscriptionHistoryItem[];
  currentMode?: DictationMode;
}

interface ModeStat {
  id: DictationMode;
  label: string;
  count: number;
  percent: number;
}

interface ComputedTelemetry {
  totalWords: number;
  averageWpm: number | null;
  sessionsToday: number;
  totalSessions: number;
  modeBreakdown: ModeStat[];
}

const MODE_LABELS: ReadonlyArray<{ id: DictationMode; label: string }> = [
  { id: 'AUTO_POLISH', label: 'Auto Polish' },
  { id: 'CODE', label: 'Code' },
  { id: 'FORMAL', label: 'Formal' },
  { id: 'RAW', label: 'Raw' },
];

/**
 * StatsSidebar - Right Column Vocal Telemetry & Mode Distribution Panel.
 *
 * All history aggregations are memoized via `useMemo` to prevent unnecessary
 * recalculation on unrelated HUD or UI state updates.
 * Renders `tabular-nums` metrics (`Words dictated`, `Average speed`, `Sessions today`)
 * and real per-mode breakdown with hairline dividers and Signal Mint bars.
 */
export const StatsSidebar: React.FC<StatsSidebarProps> = ({
  history = [],
  currentMode = 'AUTO_POLISH',
}) => {
  const telemetry = useMemo<ComputedTelemetry>(() => {
    const startOfToday = new Date();
    startOfToday.setHours(0, 0, 0, 0);
    const todayCutoffMs = startOfToday.getTime();

    let totalWords = 0;
    let totalDurationMs = 0;
    let sessionsToday = 0;

    const counts: Record<DictationMode, number> = {
      AUTO_POLISH: 0,
      CODE: 0,
      FORMAL: 0,
      RAW: 0,
    };

    for (const item of history) {
      const text = item.polishedText || item.rawTranscript || '';
      const trimmed = text.trim();
      const wordsInItem = trimmed ? trimmed.split(/\s+/).length : 0;
      totalWords += wordsInItem;

      const audioMs = item.latency?.audioMs;
      if (audioMs && audioMs >= 600) {
        totalDurationMs += audioMs;
      } else if (wordsInItem > 0) {
        totalDurationMs += Math.max(1200, wordsInItem * 430);
      }

      if (item.timestamp >= todayCutoffMs) {
        sessionsToday += 1;
      }

      if (item.mode && item.mode in counts) {
        counts[item.mode] += 1;
      } else {
        counts.AUTO_POLISH += 1;
      }
    }

    let averageWpm = 0;
    if (totalWords > 0 && totalDurationMs > 0) {
      const totalMinutes = totalDurationMs / 60000;
      const computed = totalMinutes > 0 ? Math.round(totalWords / totalMinutes) : 0;
      averageWpm = Math.min(220, Math.max(0, computed));
    }

    const totalSessions = history.length;
    const modeBreakdown: ModeStat[] = MODE_LABELS.map(({ id, label }) => {
      const count = counts[id];
      const percent = totalSessions > 0 ? Math.round((count / totalSessions) * 100) : 0;
      return { id, label, count, percent };
    });

    return {
      totalWords,
      averageWpm,
      sessionsToday,
      totalSessions,
      modeBreakdown,
    };
  }, [history]);

  // Normalized cadence ratio (120-200 wpm conversational sweet spot) for subtle signal bar
  const averageWpm = telemetry.averageWpm ?? 0;
  const cadenceRatio = averageWpm > 0
    ? Math.min(100, Math.max(12, Math.round((averageWpm / 180) * 100)))
    : 0;

  return (
    <aside className="w-full lg:w-80 lg:shrink-0 flex flex-col gap-4 select-none" aria-label="Vocal telemetry">
      {/* Card 1: Vocal Telemetry */}
      <section className="bg-yap-card border border-yap-border rounded-2xl p-5 shadow-sm space-y-4 transition-colors">
        <div className="flex items-center justify-between">
          <h3 className="text-sm font-semibold text-yap-text tracking-tight">
            Vocal telemetry
          </h3>
          <Activity className="w-4 h-4 text-yap-accent stroke-[1.8]" />
        </div>

        <div className="divide-y divide-yap-border">
          <div className="pb-3 flex items-baseline justify-between gap-2">
            <span className="text-xs text-yap-text-muted">Words dictated</span>
            <span className="text-xl font-semibold text-yap-text font-mono tabular-nums tracking-tight">
              {telemetry.totalWords.toLocaleString()}
            </span>
          </div>

          <div className="py-3 flex items-baseline justify-between gap-2">
            <span className="text-xs text-yap-text-muted">Average speed</span>
            <div className="flex items-baseline gap-1">
              <span className="text-xl font-semibold text-yap-text font-mono tabular-nums tracking-tight">
                {telemetry.averageWpm}
              </span>
              <span className="text-[11px] text-yap-text-dim font-mono">wpm</span>
            </div>
          </div>

          <div className="pt-3 flex items-baseline justify-between gap-2">
            <span className="text-xs text-yap-text-muted">Sessions today</span>
            <span className="text-xl font-semibold text-yap-text font-mono tabular-nums tracking-tight">
              {telemetry.sessionsToday}
            </span>
          </div>
        </div>

        {/* Subtle Signal Mint cadence bar */}
        <div className="space-y-1.5 pt-1">
          <div className="w-full h-1 bg-yap-border rounded-full overflow-hidden">
            <div
              className="h-full bg-yap-accent rounded-full transition-all duration-300"
              style={{ width: `${cadenceRatio}%` }}
            />
          </div>
          <div className="flex items-center justify-between text-[11px] text-yap-text-dim">
            <span>On-device history</span>
            <span className="font-mono tabular-nums">
              {telemetry.totalSessions} {telemetry.totalSessions === 1 ? 'session' : 'sessions'}
            </span>
          </div>
        </div>
      </section>

      {/* Card 2: Mode Breakdown */}
      <section className="bg-yap-card border border-yap-border rounded-2xl p-5 shadow-sm space-y-3 transition-colors">
        <div className="flex items-center justify-between">
          <h3 className="text-sm font-semibold text-yap-text tracking-tight">
            Mode breakdown
          </h3>
          <Sliders className="w-4 h-4 text-yap-text-dim stroke-[1.8]" />
        </div>

        <div className="divide-y divide-yap-border">
          {telemetry.modeBreakdown.map((entry) => {
            const isActiveMode = entry.id === currentMode;

            return (
              <div key={entry.id} className="py-2.5 first:pt-1 last:pb-0 space-y-1.5">
                <div className="flex items-center justify-between text-xs">
                  <div className="flex items-center gap-2 min-w-0">
                    <span
                      className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                        isActiveMode ? 'bg-yap-accent' : 'bg-yap-border'
                      }`}
                      aria-hidden="true"
                    />
                    <span
                      className={
                        isActiveMode ? 'font-medium text-yap-text' : 'text-yap-text-muted'
                      }
                    >
                      {entry.label}
                    </span>
                  </div>

                  <span className="font-mono tabular-nums text-[11px] text-yap-text-dim">
                    {entry.count}
                  </span>
                </div>

                <div className="w-full h-1 bg-yap-border rounded-full overflow-hidden">
                  <div
                    className="h-full bg-yap-accent rounded-full transition-all duration-300"
                    style={{ width: `${entry.percent}%` }}
                  />
                </div>
              </div>
            );
          })}
        </div>
      </section>
    </aside>
  );
};
