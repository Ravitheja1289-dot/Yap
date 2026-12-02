/**
 * @file StudioErrorBoundary.tsx
 * @brief High-resilience React Error Boundary guarding Yap Studio, Hub, and HUD views against runtime crashes.
 *
 * Catches JavaScript runtime rendering exceptions anywhere in child component trees,
 * logs diagnostic error details to the developer console, and renders a restrained
 * Obsidian Ink / Paper Mist recovery panel using the unified Yap design token system.
 *
 * @threadSafety Main UI thread only (React class ErrorBoundary lifecycle).
 */

import { Component, ErrorInfo, ReactNode } from 'react';
import { AlertTriangle, RefreshCw, ChevronDown, ChevronRight, Home } from 'lucide-react';

export interface StudioErrorBoundaryProps {
  /** Descendant subtree guarded by this error boundary. */
  children: ReactNode;
  /** Optional heading shown when a descendant throws during render/commit. */
  fallbackTitle?: string;
  /** Optional guidance copy explaining recovery status to the user. */
  fallbackMessage?: string;
  /** Optional callback triggered after clearing error state via "Try again". */
  onReset?: () => void;
}

export interface StudioErrorBoundaryState {
  hasError: boolean;
  error: Error | null;
  errorInfo: ErrorInfo | null;
  showDetails: boolean;
}

/**
 * StudioErrorBoundary isolates UI crashes per window or subview so a rendering fault
 * never terminates the host Tauri WebView or active background dictation pipeline.
 */
export class StudioErrorBoundary extends Component<
  StudioErrorBoundaryProps,
  StudioErrorBoundaryState
> {
  constructor(props: StudioErrorBoundaryProps) {
    super(props);
    this.state = {
      hasError: false,
      error: null,
      errorInfo: null,
      showDetails: false,
    };
  }

  static getDerivedStateFromError(error: Error): Partial<StudioErrorBoundaryState> {
    return {
      hasError: true,
      error,
    };
  }

  componentDidCatch(error: Error, errorInfo: ErrorInfo): void {
    this.setState({
      error,
      errorInfo,
    });

    console.error('[StudioErrorBoundary] Caught unhandled view exception:', error, errorInfo);
  }

  private handleReset = (): void => {
    this.setState({
      hasError: false,
      error: null,
      errorInfo: null,
      showDetails: false,
    });

    if (this.props.onReset) {
      this.props.onReset();
    }
  };

  private handleReloadWindow = (): void => {
    if (typeof window !== 'undefined') {
      window.location.reload();
    }
  };

  private toggleDetails = (): void => {
    this.setState((prev) => ({ showDetails: !prev.showDetails }));
  };

  render(): ReactNode {
    if (this.state.hasError) {
      const title = this.props.fallbackTitle || 'This view stopped responding';
      const message =
        this.props.fallbackMessage ||
        'A rendering error interrupted this panel. Your local Whisper models and dictation history remain intact.';

      return (
        <div
          role="alert"
          className="w-full h-full min-h-[240px] flex items-center justify-center p-6 bg-yap-bg/95 text-yap-text backdrop-blur-xl select-none font-sans"
        >
          <div className="max-w-md w-full bg-yap-card border border-yap-border rounded-2xl p-6 shadow-2xl space-y-5 text-center">
            <div className="w-11 h-11 mx-auto rounded-xl bg-yap-danger-soft border border-yap-danger/25 flex items-center justify-center text-yap-danger">
              <AlertTriangle className="w-5 h-5" />
            </div>

            <div className="space-y-1.5">
              <h2 className="text-base font-semibold text-yap-text tracking-tight">{title}</h2>
              <p className="text-xs text-yap-text-muted leading-relaxed">{message}</p>
            </div>

            <div className="flex items-center justify-center gap-2.5 pt-1">
              <button
                type="button"
                onClick={this.handleReset}
                className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl bg-yap-accent hover:bg-yap-accent-hover text-yap-accent-fg font-semibold text-xs transition-colors cursor-pointer"
              >
                <RefreshCw className="w-3.5 h-3.5" />
                <span>Try again</span>
              </button>

              <button
                type="button"
                onClick={this.handleReloadWindow}
                className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl bg-yap-card-hover hover:bg-yap-border text-yap-text-muted hover:text-yap-text border border-yap-border text-xs font-medium transition-colors cursor-pointer"
              >
                <Home className="w-3.5 h-3.5" />
                <span>Reload window</span>
              </button>
            </div>

            {this.state.error && (
              <div className="pt-3 text-left border-t border-yap-border">
                <button
                  type="button"
                  onClick={this.toggleDetails}
                  aria-expanded={this.state.showDetails}
                  className="flex items-center gap-1.5 text-[11px] font-mono text-yap-text-dim hover:text-yap-text-muted transition-colors w-full cursor-pointer"
                >
                  {this.state.showDetails ? (
                    <ChevronDown className="w-3.5 h-3.5 shrink-0" />
                  ) : (
                    <ChevronRight className="w-3.5 h-3.5 shrink-0" />
                  )}
                  <span>Diagnostic details</span>
                </button>

                {this.state.showDetails && (
                  <div className="mt-2 p-3 rounded-xl bg-yap-bg border border-yap-border font-mono tabular-nums text-[11px] text-yap-danger overflow-x-auto max-h-40 leading-relaxed whitespace-pre-wrap select-text">
                    <p className="font-semibold">{this.state.error.toString()}</p>
                    {this.state.errorInfo?.componentStack && (
                      <p className="mt-1.5 text-yap-text-dim">{this.state.errorInfo.componentStack}</p>
                    )}
                  </div>
                )}
              </div>
            )}
          </div>
        </div>
      );
    }

    return this.props.children;
  }
}

export default StudioErrorBoundary;
