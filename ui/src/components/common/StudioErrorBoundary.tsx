/**
 * @file StudioErrorBoundary.tsx
 * @brief High-resilience React Error Boundary guarding Yap Studio and HUD views against runtime crashes.
 *
 * Catches JavaScript runtime rendering exceptions anywhere in child component trees,
 * logs full diagnostic error details to developer telemetry, and renders a sleek,
 * dark-themed glassmorphism fallback interface with recovery controls.
 */

import { Component, ErrorInfo, ReactNode } from 'react';
import { AlertTriangle, RefreshCw, ChevronDown, ChevronRight, Home } from 'lucide-react';

export interface StudioErrorBoundaryProps {
  children: ReactNode;
  fallbackTitle?: string;
  fallbackMessage?: string;
  onReset?: () => void;
}

export interface StudioErrorBoundaryState {
  hasError: boolean;
  error: Error | null;
  errorInfo: ErrorInfo | null;
  showDetails: boolean;
}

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

    // Log diagnostic info to developer console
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
      const title = this.props.fallbackTitle || 'Studio View Encountered an Error';
      const message =
        this.props.fallbackMessage ||
        'An unexpected rendering error occurred in this view. Your dictation pipeline and local models remain safe.';

      return (
        <div className="w-full h-full min-h-[360px] flex items-center justify-center p-6 bg-slate-950/80 backdrop-blur-xl select-none">
          <div className="max-w-md w-full bg-slate-900 border border-white/10 rounded-3xl p-6 shadow-2xl space-y-5 text-center">
            {/* Warning Icon Badge */}
            <div className="w-12 h-12 mx-auto rounded-2xl bg-amber-500/10 border border-amber-500/20 flex items-center justify-center text-amber-400 shadow-inner">
              <AlertTriangle className="w-6 h-6" />
            </div>

            {/* Title & Message */}
            <div className="space-y-1.5">
              <h2 className="text-base font-bold text-white tracking-tight">{title}</h2>
              <p className="text-xs text-slate-400 leading-relaxed">{message}</p>
            </div>

            {/* Action Buttons */}
            <div className="flex items-center justify-center gap-3 pt-2">
              <button
                onClick={this.handleReset}
                className="flex items-center gap-1.5 px-4 py-2 rounded-xl bg-sky-500 hover:bg-sky-400 text-slate-950 font-semibold text-xs transition-colors shadow-lg shadow-sky-500/20 cursor-pointer"
              >
                <RefreshCw className="w-3.5 h-3.5" />
                <span>Try Again</span>
              </button>

              <button
                onClick={this.handleReloadWindow}
                className="flex items-center gap-1.5 px-4 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 text-slate-300 hover:text-white border border-white/10 text-xs transition-colors cursor-pointer"
              >
                <Home className="w-3.5 h-3.5" />
                <span>Reload App</span>
              </button>
            </div>

            {/* Diagnostic Details Accordion */}
            {this.state.error && (
              <div className="pt-2 text-left border-t border-white/5">
                <button
                  onClick={this.toggleDetails}
                  className="flex items-center gap-1 text-[11px] font-mono text-slate-500 hover:text-slate-300 transition-colors w-full"
                >
                  {this.state.showDetails ? (
                    <ChevronDown className="w-3.5 h-3.5" />
                  ) : (
                    <ChevronRight className="w-3.5 h-3.5" />
                  )}
                  <span>Diagnostic Details</span>
                </button>

                {this.state.showDetails && (
                  <div className="mt-2 p-3 rounded-xl bg-slate-950 border border-white/5 font-mono text-[10px] text-rose-300/90 overflow-x-auto max-h-40 leading-relaxed whitespace-pre-wrap select-text">
                    <p className="font-bold text-rose-400">{this.state.error.toString()}</p>
                    {this.state.errorInfo?.componentStack && (
                      <p className="mt-1 text-slate-500">{this.state.errorInfo.componentStack}</p>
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
