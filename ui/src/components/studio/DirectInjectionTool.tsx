import React, { useState, useRef, useEffect } from 'react';
import { Send, Clock, CheckCircle2 } from 'lucide-react';
import { HudStateMachine } from '../../state/hudStateMachine';

/**
 * Props for the {@link DirectInjectionTool} component.
 */
export interface DirectInjectionToolProps {
  /** Central HUD state machine used to dispatch synthetic foreground text injection. */
  stateMachine: HudStateMachine;
}

const COUNTDOWN_SECONDS = 2;
const SUCCESS_BANNER_MS = 2500;

/**
 * Diagnostic utility card that counts down before synthetically injecting a test
 * string into whichever foreground window the user focuses.
 */
export const DirectInjectionTool: React.FC<DirectInjectionToolProps> = ({
  stateMachine,
}) => {
  const [testText, setTestText] = useState(
    'Yap delivers ultra-low latency voice dictation directly into any application.'
  );
  const [countdown, setCountdown] = useState<number | null>(null);
  const [isSuccess, setIsSuccess] = useState(false);

  const intervalRef = useRef<ReturnType<typeof setInterval> | null>(null);
  const successTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const isMountedRef = useRef<boolean>(true);

  useEffect(() => {
    isMountedRef.current = true;
    return () => {
      isMountedRef.current = false;
      if (intervalRef.current !== null) {
        clearInterval(intervalRef.current);
        intervalRef.current = null;
      }
      if (successTimeoutRef.current !== null) {
        clearTimeout(successTimeoutRef.current);
        successTimeoutRef.current = null;
      }
    };
  }, []);

  const performInjection = async (textToInject: string) => {
    await stateMachine.performInjection(textToInject, 'Foreground App');
    if (!isMountedRef.current) return;

    setIsSuccess(true);
    if (successTimeoutRef.current !== null) {
      clearTimeout(successTimeoutRef.current);
    }
    successTimeoutRef.current = setTimeout(() => {
      successTimeoutRef.current = null;
      if (isMountedRef.current) {
        setIsSuccess(false);
      }
    }, SUCCESS_BANNER_MS);
  };

  const handleStartCountdown = () => {
    const trimmed = testText.trim();
    if (!trimmed || intervalRef.current !== null) return;

    if (successTimeoutRef.current !== null) {
      clearTimeout(successTimeoutRef.current);
      successTimeoutRef.current = null;
    }

    let remaining = COUNTDOWN_SECONDS;
    setCountdown(remaining);
    setIsSuccess(false);

    intervalRef.current = setInterval(() => {
      remaining -= 1;
      if (!isMountedRef.current) {
        if (intervalRef.current !== null) {
          clearInterval(intervalRef.current);
          intervalRef.current = null;
        }
        return;
      }

      if (remaining > 0) {
        setCountdown(remaining);
      } else {
        if (intervalRef.current !== null) {
          clearInterval(intervalRef.current);
          intervalRef.current = null;
        }
        setCountdown(null);
        void performInjection(testText);
      }
    }, 1000);
  };

  const isCountingDown = countdown !== null;

  return (
    <div className="w-full bg-yap-card border border-yap-border rounded-2xl p-6 shadow-sm space-y-4 transition-colors">
      <div className="flex flex-col sm:flex-row items-start sm:items-center justify-between gap-2">
        <div>
          <h3 className="text-sm font-semibold text-yap-text flex items-center gap-2">
            <Send className="w-4 h-4 text-teal-700 dark:text-teal-400 shrink-0" />
            <span>Direct Test Injection Tool</span>
          </h3>
          <p className="text-xs text-yap-text-muted mt-0.5">
            Type any sample string to test synthetic injection into any foreground window
          </p>
        </div>

        {isSuccess && (
          <div className="flex items-center gap-1.5 px-3 py-1 rounded-full bg-teal-500/[0.12] text-teal-700 dark:text-teal-400 border border-teal-600/25 dark:border-teal-400/30 text-xs font-medium animate-fade-in">
            <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
            <span>Successfully injected</span>
          </div>
        )}
      </div>

      <div className="space-y-3">
        <textarea
          rows={2}
          value={testText}
          onChange={(e) => setTestText(e.target.value)}
          placeholder="Enter text to test injection..."
          className="w-full px-4 py-2.5 rounded-xl bg-yap-input-bg border border-yap-input-border text-xs text-yap-text placeholder-yap-text-dim focus:outline-none focus:border-teal-600/50 dark:focus:border-teal-400/50 resize-none font-sans transition-colors"
        />

        <div className="flex flex-col sm:flex-row items-start sm:items-center justify-between gap-3">
          <div className="text-xs text-yap-text-dim">
            {isCountingDown ? (
              <span className="text-teal-700 dark:text-teal-400 font-semibold inline-flex items-center gap-1.5 font-mono tabular-nums">
                <Clock className="w-3.5 h-3.5 animate-spin shrink-0" />
                <span>Switch to your target app now... {countdown}s</span>
              </span>
            ) : (
              <span>
                Click below, then switch to Notepad, Word, or Slack within{' '}
                <span className="font-mono tabular-nums">2s</span>.
              </span>
            )}
          </div>

          <button
            type="button"
            onClick={handleStartCountdown}
            disabled={isCountingDown || !testText.trim()}
            className={`flex items-center gap-2 px-4 py-2 rounded-xl text-xs font-semibold shadow-sm transition-all duration-200 cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-teal-600/40 dark:focus-visible:ring-teal-400/40 shrink-0 ${
              isCountingDown
                ? 'bg-yap-border text-yap-text-dim cursor-wait'
                : 'bg-yap-badge-bg text-yap-badge-text hover:opacity-90 active:scale-[0.98]'
            } disabled:opacity-50 disabled:cursor-not-allowed`}
          >
            {isCountingDown ? (
              <>
                <Clock className="w-3.5 h-3.5 animate-spin shrink-0" />
                <span className="font-mono tabular-nums">Injecting in {countdown}s...</span>
              </>
            ) : (
              <>
                <Send className="w-3.5 h-3.5 shrink-0" />
                <span>
                  Inject Text (<span className="font-mono tabular-nums">2s</span> Countdown)
                </span>
              </>
            )}
          </button>
        </div>
      </div>
    </div>
  );
};
