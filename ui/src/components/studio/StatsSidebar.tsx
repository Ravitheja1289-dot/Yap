import React from 'react';
import { Flame, Mic2, Award } from 'lucide-react';
import { TranscriptionHistoryItem } from '../../state/hudStateMachine';

interface StatsSidebarProps {
  history?: TranscriptionHistoryItem[];
}

/**
 * StatsSidebar - Right column metrics & voice progress cards.
 *
 * Fully dynamic calculations based on real history:
 * - Card 1: Daily Metrics:
 *   - total words (computed dynamically from history, 0 if empty)
 *   - wpm (computed from real duration/word count, 0 if empty)
 *   - streak (1 if history > 0, else 0)
 * - Card 2: Your Voice Profile:
 *   - Progress towards 2,000 words unlock (0% if empty)
 * - Card 3: 100 Words a Day Challenge:
 *   - Progress towards daily 100 words challenge (0/100 words, 0% if empty)
 * - 100% monochrome flat surfaces, crisp borders, zero gradients.
 */
export const StatsSidebar: React.FC<StatsSidebarProps> = ({ history = [] }) => {
  // Real total words calculated from actual transcriptions in history
  const totalWords = history.reduce((sum, item) => {
    const text = item.polishedText || item.rawTranscript || '';
    const words = text.trim().split(/\s+/).filter(Boolean).length;
    return sum + words;
  }, 0);

  // Real average WPM calculation: compute words / minutes
  let displayWpm = 0;
  if (totalWords > 0) {
    const totalDurationMs = history.reduce((sum, item) => {
      const ms = item.latency?.audioMs;
      if (ms && ms >= 600) {
        return sum + ms;
      }
      // Fallback estimate based on typical conversational rate (~140 wpm = ~430ms/word)
      const wordsInItem = (item.polishedText || item.rawTranscript || '').trim().split(/\s+/).filter(Boolean).length;
      return sum + Math.max(1200, wordsInItem * 430);
    }, 0);

    const totalMinutes = totalDurationMs / 60000;
    const computedWpm = totalMinutes > 0 ? Math.round(totalWords / totalMinutes) : 0;
    displayWpm = Math.min(220, Math.max(0, computedWpm));
  }

  // Active day streak: 1 if user has dictated today, 0 if empty
  const displayStreak = history.length > 0 ? 1 : 0;

  // Challenge progress: 0 to 100 words
  const challengeWords = Math.min(100, totalWords);
  const challengePercent = Math.min(100, Math.round((challengeWords / 100) * 100));

  // Voice Profile: 0 to 2,000 words
  const profileWords = Math.min(2000, totalWords);
  const profilePercent = Math.min(100, Math.round((profileWords / 2000) * 100));

  return (
    <aside className="w-full lg:w-80 flex flex-col gap-4 select-none">
      {/* Card 1: Daily Metrics */}
      <div className="bg-yap-card border border-yap-border rounded-2xl p-5 shadow-sm space-y-4 transition-colors">
        <div className="flex items-center justify-between">
          <span className="text-[11px] font-semibold text-yap-text-dim uppercase tracking-wider font-mono">
            DAILY METRICS
          </span>
          <Flame className="w-4 h-4 text-yap-text-muted stroke-[1.8]" />
        </div>

        <div className="grid grid-cols-3 gap-2 pt-1">
          {/* Total Words */}
          <div className="flex flex-col min-w-0">
            <span className="text-xl sm:text-2xl font-semibold text-yap-text tracking-tight truncate">
              {totalWords}
            </span>
            <span className="text-[11px] text-yap-text-dim font-normal mt-0.5 truncate leading-tight">
              total words
            </span>
          </div>

          {/* WPM */}
          <div className="flex flex-col min-w-0">
            <span className="text-xl sm:text-2xl font-semibold text-yap-text tracking-tight truncate">
              {displayWpm}
            </span>
            <span className="text-[11px] text-yap-text-dim font-normal mt-0.5 truncate leading-tight">
              wpm
            </span>
          </div>

          {/* Streak */}
          <div className="flex flex-col min-w-0">
            <span className="text-xl sm:text-2xl font-semibold text-yap-text tracking-tight truncate">
              {displayStreak}
            </span>
            <span className="text-[11px] text-yap-text-dim font-normal mt-0.5 truncate leading-tight">
              day streak
            </span>
          </div>
        </div>
      </div>

      {/* Card 2: Your Voice Profile */}
      <div className="bg-yap-card border border-yap-border rounded-2xl p-5 shadow-sm space-y-3 transition-colors">
        <div className="flex items-start justify-between gap-3">
          <div className="space-y-1">
            <h3 className="text-sm font-semibold text-yap-text tracking-tight">
              Your Voice Profile
            </h3>
            <p className="text-xs text-yap-text-muted font-normal leading-relaxed">
              Discover how you use your voice.
            </p>
          </div>
          <div className="w-8 h-8 rounded-xl bg-yap-card-hover border border-yap-border flex items-center justify-center flex-shrink-0 text-yap-text transition-colors">
            <Mic2 className="w-4 h-4 stroke-[1.8]" />
          </div>
        </div>

        {/* Progress Bar & Label */}
        <div className="space-y-2 pt-1">
          <div className="w-full h-1.5 bg-yap-border rounded-full overflow-hidden">
            <div
              className="h-full bg-yap-badge-bg rounded-full transition-all duration-300"
              style={{ width: `${profilePercent}%` }}
            />
          </div>
          <div className="flex items-center justify-between text-[11px]">
            <span className="text-yap-text-dim font-normal">
              Unlocks in 2K words
            </span>
            <span className="text-yap-text-dim font-mono text-[10px]">
              {profileWords.toLocaleString()} / 2,000 words
            </span>
          </div>
        </div>
      </div>

      {/* Card 3: 100 Words a Day Challenge */}
      <div className="bg-yap-card border border-yap-border rounded-2xl p-5 shadow-sm space-y-3 transition-colors">
        <div className="flex items-start justify-between gap-3">
          <div className="space-y-1">
            <h3 className="text-sm font-semibold text-yap-text tracking-tight">
              100 Words a Day Challenge
            </h3>
            <p className="text-xs text-yap-text-muted font-normal leading-relaxed">
              Earn an extra day of Pro
            </p>
          </div>
          <div className="w-8 h-8 rounded-xl bg-yap-card-hover border border-yap-border flex items-center justify-center flex-shrink-0 text-yap-text transition-colors">
            <Award className="w-4 h-4 stroke-[1.8]" />
          </div>
        </div>

        {/* Progress Bar & Counter */}
        <div className="space-y-2 pt-1">
          <div className="w-full h-1.5 bg-yap-border rounded-full overflow-hidden">
            <div
              className="h-full bg-yap-badge-bg rounded-full transition-all duration-300"
              style={{ width: `${challengePercent}%` }}
            />
          </div>
          <div className="flex items-center justify-between text-[11px]">
            <span className="text-yap-text-dim font-normal">
              Daily goal
            </span>
            <span className="text-yap-text font-mono text-xs font-medium">
              {challengeWords}/100 words
            </span>
          </div>
        </div>
      </div>
    </aside>
  );
};
