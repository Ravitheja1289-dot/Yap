import React, { useState } from 'react';
import { Send, Clock, CheckCircle2 } from 'lucide-react';
import { HudStateMachine } from '../../state/hudStateMachine';

interface DirectInjectionToolProps {
  stateMachine: HudStateMachine;
}

export const DirectInjectionTool: React.FC<DirectInjectionToolProps> = ({
  stateMachine,
}) => {
  const [testText, setTestText] = useState(
    'Yap delivers ultra-low latency voice dictation directly into any application.'
  );
  const [countdown, setCountdown] = useState<number | null>(null);
  const [isSuccess, setIsSuccess] = useState(false);

  const handleStartCountdown = () => {
    if (!testText.trim()) return;

    let remaining = 2;
    setCountdown(remaining);
    setIsSuccess(false);

    const timer = setInterval(() => {
      remaining -= 1;
      if (remaining > 0) {
        setCountdown(remaining);
      } else {
        clearInterval(timer);
        setCountdown(null);
        performInjection();
      }
    }, 1000);
  };

  const performInjection = async () => {
    await stateMachine.performInjection(testText, 'Foreground App');
    setIsSuccess(true);
    setTimeout(() => setIsSuccess(false), 2500);
  };

  return (
    <div className="w-full bg-yap-card border border-yap-border rounded-3xl p-6 shadow-sm space-y-4 transition-colors">
      <div className="flex flex-col sm:flex-row items-start sm:items-center justify-between gap-2">
        <div>
          <h3 className="text-sm font-semibold text-yap-text flex items-center gap-2">
            <Send className="w-4 h-4 text-yap-text-muted" />
            <span>Direct Test Injection Tool</span>
          </h3>
          <p className="text-xs text-yap-text-muted mt-0.5">
            Type any sample string to test synthetic injection into any foreground window
          </p>
        </div>

        {isSuccess && (
          <div className="flex items-center gap-1.5 px-3 py-1 rounded-full bg-emerald-500/20 text-emerald-400 text-xs font-medium animate-fade-in">
            <CheckCircle2 className="w-3.5 h-3.5" />
            <span>Successfully Injected!</span>
          </div>
        )}
      </div>

      <div className="space-y-3">
        <textarea
          rows={2}
          value={testText}
          onChange={(e) => setTestText(e.target.value)}
          placeholder="Enter text to test injection..."
          className="w-full px-4 py-2.5 rounded-2xl bg-yap-input-bg border border-yap-input-border text-xs text-yap-text placeholder-yap-text-dim focus:outline-none focus:border-yap-border resize-none font-sans transition-colors"
        />

        <div className="flex flex-col sm:flex-row items-center justify-between gap-3">
          <span className="text-[11px] text-yap-text-dim font-mono">
            {countdown !== null ? (
              <span className="text-amber-500 font-semibold flex items-center gap-1.5">
                <Clock className="w-3.5 h-3.5 animate-spin" />
                Switch to your target app now... {countdown}s
              </span>
            ) : (
              'Click below, then switch to Notepad, Word, or Slack within 2 seconds.'
            )}
          </span>

          <button
            onClick={handleStartCountdown}
            disabled={countdown !== null || !testText.trim()}
            className={`flex items-center gap-2 px-4 py-2 rounded-xl text-xs font-semibold shadow-sm transition-all duration-200 cursor-pointer ${
              countdown !== null
                ? 'bg-yap-border text-yap-text-dim cursor-wait'
                : 'bg-yap-badge-bg text-yap-badge-text hover:opacity-90 active:scale-[0.98]'
            } disabled:opacity-50`}
          >
            {countdown !== null ? (
              <>
                <Clock className="w-3.5 h-3.5 animate-spin" />
                <span>Injecting in {countdown}s...</span>
              </>
            ) : (
              <>
                <Send className="w-3.5 h-3.5" />
                <span>Inject Text (2s Countdown)</span>
              </>
            )}
          </button>
        </div>
      </div>
    </div>
  );
};
