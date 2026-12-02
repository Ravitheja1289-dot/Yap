import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  Activity,
  AlertTriangle,
  Check,
  Cpu,
  Download,
  Loader2,
  Radio,
  RefreshCw,
  Shield,
  Sliders,
  Sparkles,
  Trash2,
  X,
  XCircle,
  Zap,
} from 'lucide-react';
import {
  hudStateMachine,
  HudContext,
  ModelInfo,
} from '../../state/hudStateMachine';

/**
 * Props accepted by {@link YapHubWindow}.
 */
export interface YapHubWindowProps {
  /** Optional close handler rendered when displayed as an in-app modal. */
  onClose?: () => void;
  /** Enables standalone window layout and ensures dark-mode fallback when launched directly. */
  isStandalone?: boolean;
}

/**
 * Navigation tabs available inside Yap Hub.
 */
export type HubTab = 'models' | 'audio' | 'hotkeys' | 'telemetry';

interface ModelHardwareProfile {
  latencyProfile: string;
  recommendedRam: string;
}

const MODEL_PROFILES: Record<string, ModelHardwareProfile> = {
  'tiny.en': {
    latencyProfile: '~45 ms (Ultra-fast)',
    recommendedRam: '512 MB',
  },
  'base.en': {
    latencyProfile: '~75 ms (Balanced)',
    recommendedRam: '1 GB',
  },
  'small.en': {
    latencyProfile: '~140 ms (High-precision)',
    recommendedRam: '2 GB',
  },
  'large-v3-turbo-q5_0': {
    latencyProfile: '~160 ms (Best accuracy & accents)',
    recommendedRam: '2.5 GB',
  },
  'medium.en': {
    latencyProfile: '~280 ms (Studio English)',
    recommendedRam: '3.5 GB',
  },
};

const DEFAULT_MODEL_PROFILE: ModelHardwareProfile = {
  latencyProfile: '~75 ms (Balanced)',
  recommendedRam: '1 GB',
};

const KBD_KEYCAP_CLASS =
  'inline-flex items-center px-2 py-0.5 rounded-md bg-yap-input-bg border border-yap-border border-b-2 text-[11px] font-mono font-medium text-yap-text tabular-nums';

/**
 * Resolves latency and recommended RAM characteristics for a Whisper model identifier.
 */
function getModelProfile(modelId: string): ModelHardwareProfile {
  return MODEL_PROFILES[modelId] ?? DEFAULT_MODEL_PROFILE;
}

/**
 * Strips redundant tier annotations from catalog names for clean card headings.
 */
function formatShortModelName(name: string): string {
  return name.split('•')[0].replace(/\[Recommended\]/gi, '').trim();
}

/**
 * Formats dictation mode identifiers into crisp sentence-case labels.
 */
function formatDictationMode(mode: HudContext['mode']): string {
  switch (mode) {
    case 'AUTO_POLISH':
      return 'Auto Polish';
    case 'CODE':
      return 'Code';
    case 'FORMAL':
      return 'Formal';
    case 'RAW':
    default:
      return 'Raw';
  }
}

/**
 * Determines whether the currently active download corresponds to a given model card.
 */
function isModelCurrentlyDownloading(
  model: ModelInfo,
  isDownloadingModel: boolean,
  progress: HudContext['modelDownloadProgress']
): boolean {
  if (!isDownloadingModel || !progress) return false;
  const progressName = progress.model_name.toLowerCase();
  const baseId = model.id.split('.')[0]?.toLowerCase() ?? '';
  return (
    progressName === model.name.toLowerCase() ||
    (baseId.length > 0 && progressName.includes(baseId)) ||
    progressName.includes(model.filename.toLowerCase())
  );
}

/**
 * YapHubWindow - Local Speech Engine, WASAPI Audio, Hotkey & Telemetry Hub.
 *
 * Adapts dynamically to Light (Paper Mist) and Dark (Obsidian Graphite) theme variables
 * when hosted as a modal inside YapStudio, and locks in Dark theme when rendered standalone
 * unless the user explicitly selected `light` via `localStorage['yap-theme']`.
 */
export const YapHubWindow: React.FC<YapHubWindowProps> = ({
  onClose,
  isStandalone = false,
}) => {
  const [context, setContext] = useState<HudContext>(() => hudStateMachine.getContext());
  const [activeTab, setActiveTab] = useState<HubTab>('models');
  const [isRefreshing, setIsRefreshing] = useState<boolean>(false);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const refreshTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  // Sync standalone Hub window theme with App.tsx's frame unless explicitly set to light
  useEffect(() => {
    if (!isStandalone || typeof window === 'undefined' || typeof document === 'undefined') {
      return;
    }
    try {
      if (window.localStorage.getItem('yap-theme') !== 'light') {
        document.documentElement.classList.add('dark');
        document.body.classList.add('dark');
      }
    } catch {
      document.documentElement.classList.add('dark');
      document.body.classList.add('dark');
    }
  }, [isStandalone]);

  useEffect(() => {
    const unsub = hudStateMachine.subscribe(setContext);
    hudStateMachine.checkModelStatus().catch(() => {});
    return () => {
      unsub();
      if (refreshTimerRef.current) {
        clearTimeout(refreshTimerRef.current);
        refreshTimerRef.current = null;
      }
    };
  }, []);

  const { models, activeModelId, isDownloadingModel, modelDownloadProgress, modelError } = context;
  const activeModel = models.find((m) => m.id === activeModelId) ?? models[0];
  const installedModelsCount = models.filter((m) => m.installed).length;

  const totalInstalledMb = useMemo(
    () => models.filter((m) => m.installed).reduce((acc, m) => acc + m.size_mb, 0),
    [models]
  );

  const telemetry = useMemo(() => {
    const sessionCount = context.history.length;
    const measuredSessions = context.history.filter(
      (item) => item.latency && item.latency.totalMs > 0
    );
    const measuredCount = measuredSessions.length;

    const totals = measuredSessions.reduce(
      (acc, item) => ({
        sttMs: acc.sttMs + (item.latency?.sttMs ?? 0),
        normMs: acc.normMs + (item.latency?.normalizationMs ?? 0),
        injectMs: acc.injectMs + (item.latency?.injectionMs ?? 0),
        totalMs: acc.totalMs + (item.latency?.totalMs ?? 0),
      }),
      { sttMs: 0, normMs: 0, injectMs: 0, totalMs: 0 }
    );

    const hasMeasuredLatency = sessionCount > 0 && measuredCount > 0;
    const activeSizeMb = activeModel?.size_mb ?? 148;

    return {
      sessionCount,
      measuredCount,
      avgSttMs: hasMeasuredLatency ? Math.round(totals.sttMs / measuredCount) : null,
      avgNormMs: hasMeasuredLatency ? Math.round(totals.normMs / measuredCount) : null,
      avgInjectMs: hasMeasuredLatency ? Math.round(totals.injectMs / measuredCount) : null,
      avgTotalMs: hasMeasuredLatency ? Math.round(totals.totalMs / measuredCount) : null,
      estimatedRamMb: activeSizeMb + 65,
    };
  }, [context.history, activeModel?.size_mb]);

  const handleRefresh = async () => {
    if (refreshTimerRef.current) {
      clearTimeout(refreshTimerRef.current);
      refreshTimerRef.current = null;
    }
    setIsRefreshing(true);
    try {
      await hudStateMachine.checkModelStatus();
    } finally {
      refreshTimerRef.current = setTimeout(() => {
        setIsRefreshing(false);
        refreshTimerRef.current = null;
      }, 450);
    }
  };

  const handleStartDownload = (id: string) => {
    hudStateMachine.startModelDownload(id);
  };

  const handleCancelDownload = () => {
    hudStateMachine.cancelModelDownload();
  };

  const handleSwitchModel = (id: string) => {
    setConfirmDeleteId(null);
    hudStateMachine.setActiveModel(id);
  };

  const handleDeleteModel = async (id: string) => {
    await hudStateMachine.deleteModel(id);
    setConfirmDeleteId(null);
  };

  const activeProfile = getModelProfile(activeModel?.id ?? 'large-v3-turbo-q5_0');
  const downloadPercent = modelDownloadProgress
    ? Math.max(0, Math.min(100, modelDownloadProgress.percent))
    : 0;
  const downloadedMb = modelDownloadProgress
    ? (modelDownloadProgress.downloaded_bytes / (1024 * 1024)).toFixed(1)
    : '0.0';
  const totalDownloadMb = modelDownloadProgress
    ? (modelDownloadProgress.total_bytes / (1024 * 1024)).toFixed(1)
    : '0.0';

  const tabs: Array<{
    id: HubTab;
    label: string;
    icon: React.ComponentType<{ className?: string }>;
    badge?: string;
  }> = [
    {
      id: 'models',
      label: 'Speech Models',
      icon: Cpu,
      badge: `${installedModelsCount}/${models.length}`,
    },
    {
      id: 'audio',
      label: 'Audio & WASAPI',
      icon: Radio,
    },
    {
      id: 'hotkeys',
      label: 'Triggers & Profiles',
      icon: Sliders,
    },
    {
      id: 'telemetry',
      label: 'Engine Telemetry',
      icon: Activity,
    },
  ];

  return (
    <div
      className={`w-full ${
        isStandalone ? 'max-w-5xl min-h-[calc(100vh-2rem)]' : 'max-w-4xl max-h-[92vh]'
      } mx-auto bg-yap-bg text-yap-text font-sans border border-yap-border rounded-2xl shadow-2xl overflow-hidden flex flex-col select-none animate-fade-in transition-colors`}
    >
      {/* Top Titlebar */}
      <header
        data-tauri-drag-region
        className="flex items-center justify-between px-6 py-4 border-b border-yap-border bg-yap-sidebar shrink-0"
      >
        <div className="flex items-center gap-3 min-w-0" data-tauri-drag-region>
          <div className="w-8 h-8 rounded-xl bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-teal-700 dark:text-teal-400 flex items-center justify-center shrink-0">
            <Sparkles className="w-4 h-4 stroke-[2.2]" />
          </div>
          <div className="min-w-0">
            <div className="flex items-center gap-2 flex-wrap">
              <h1 className="text-sm font-semibold tracking-tight text-yap-text">Yap Hub</h1>
              <span className="px-2 py-0.5 rounded-md bg-yap-input-bg border border-yap-input-border text-yap-text-muted text-[11px] font-medium">
                Model Manager & Subsystems
              </span>
            </div>
            <p className="text-[11px] text-yap-text-muted truncate">
              Manage local Whisper models, WASAPI capture pipelines, trigger hooks, and runtime telemetry.
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2 shrink-0" data-no-drag="true">
          <button
            type="button"
            onClick={handleRefresh}
            disabled={isRefreshing}
            className="p-1.5 rounded-lg bg-yap-input-bg hover:bg-yap-card-hover text-yap-text-muted hover:text-yap-text transition-colors cursor-pointer border border-yap-input-border disabled:opacity-60"
            title="Refresh engine status"
            aria-label="Refresh engine status"
          >
            <RefreshCw
              className={`w-3.5 h-3.5 ${
                isRefreshing ? 'animate-spin text-teal-700 dark:text-teal-400' : ''
              }`}
            />
          </button>
          {onClose && (
            <button
              type="button"
              onClick={onClose}
              className="p-1.5 rounded-lg bg-yap-input-bg hover:bg-yap-card-hover text-yap-text-muted hover:text-yap-text transition-colors cursor-pointer border border-yap-input-border"
              title="Close Hub"
              aria-label="Close Hub"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          )}
        </div>
      </header>

      {/* Hub Navigation Tabs */}
      <nav
        role="tablist"
        aria-label="Yap Hub sections"
        className="flex items-center gap-2 px-6 py-2.5 border-b border-yap-border bg-yap-sidebar text-xs font-medium overflow-x-auto shrink-0"
      >
        {tabs.map((tab) => {
          const Icon = tab.icon;
          const isActive = activeTab === tab.id;
          return (
            <button
              key={tab.id}
              type="button"
              role="tab"
              aria-selected={isActive}
              onClick={() => setActiveTab(tab.id)}
              className={`flex items-center gap-2 px-3 py-1.5 rounded-lg transition-colors cursor-pointer whitespace-nowrap border ${
                isActive
                  ? 'bg-yap-card text-yap-text border-teal-600/30 dark:border-teal-400/30 font-semibold shadow-sm'
                  : 'text-yap-text-muted hover:text-yap-text hover:bg-yap-card-hover border-transparent'
              }`}
            >
              <Icon
                className={`w-3.5 h-3.5 shrink-0 ${
                  isActive ? 'text-teal-700 dark:text-teal-400' : 'text-yap-text-dim'
                }`}
              />
              <span>{tab.label}</span>
              {tab.badge && (
                <span className="font-mono tabular-nums text-[11px] px-1.5 py-0.5 rounded bg-yap-input-bg border border-yap-input-border text-yap-text-muted">
                  {tab.badge}
                </span>
              )}
            </button>
          );
        })}
      </nav>

      {/* Main Content Body */}
      <div className="flex-1 p-6 overflow-y-auto space-y-6">
        {/* TAB 1: SPEECH MODELS */}
        {activeTab === 'models' && (
          <div className="space-y-6">
            {/* Error Alert Banner */}
            {modelError && (
              <section
                role="alert"
                className="p-4 rounded-xl bg-red-500/10 border border-red-600/30 dark:border-red-400/30 flex flex-col sm:flex-row sm:items-center justify-between gap-3 animate-fade-in"
              >
                <div className="flex items-start gap-2.5">
                  <AlertTriangle className="w-4 h-4 text-red-700 dark:text-red-400 shrink-0 mt-0.5" />
                  <div className="space-y-0.5">
                    <h2 className="text-xs font-semibold text-red-700 dark:text-red-400">
                      Model download error
                    </h2>
                    <p className="text-[11px] text-yap-text-muted">{modelError}</p>
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => handleStartDownload(activeModel?.id ?? activeModelId)}
                  className="px-3 py-1.5 rounded-lg bg-teal-700 hover:bg-teal-800 dark:bg-teal-400 dark:hover:bg-teal-300 text-white dark:text-zinc-950 text-xs font-semibold transition-colors cursor-pointer flex items-center gap-1.5 shrink-0"
                >
                  <RefreshCw className="w-3.5 h-3.5" />
                  <span>Retry Download</span>
                </button>
              </section>
            )}

            {/* Live Global Download Progress Banner */}
            {isDownloadingModel && modelDownloadProgress && (
              <section
                aria-live="polite"
                className="p-4 rounded-xl bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 space-y-3 animate-fade-in"
              >
                <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
                  <div className="flex items-center gap-2.5">
                    <Loader2 className="w-4 h-4 text-teal-700 dark:text-teal-400 animate-spin shrink-0" />
                    <div>
                      <div className="text-xs font-semibold text-yap-text flex items-center gap-2">
                        <span>Downloading {modelDownloadProgress.model_name}</span>
                        <span className="text-teal-700 dark:text-teal-400 font-mono tabular-nums font-semibold">
                          {downloadPercent}%
                        </span>
                      </div>
                      <p className="text-[11px] text-yap-text-muted mt-0.5">
                        Streaming GGML model weights directly to local disk storage.
                      </p>
                    </div>
                  </div>

                  <div className="flex items-center gap-3 self-end sm:self-auto">
                    <div className="text-right font-mono tabular-nums text-[11px]">
                      <div className="text-teal-700 dark:text-teal-400 font-semibold">
                        {modelDownloadProgress.speed_mbps.toFixed(1)} MB/s
                      </div>
                      <div className="text-yap-text-muted text-[10px]">
                        {downloadedMb} / {totalDownloadMb} MB
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={handleCancelDownload}
                      className="px-2.5 py-1.5 rounded-lg bg-red-500/10 hover:bg-red-500/20 border border-red-600/30 dark:border-red-400/30 text-red-700 dark:text-red-400 text-xs font-medium transition-colors cursor-pointer flex items-center gap-1"
                    >
                      <XCircle className="w-3.5 h-3.5" />
                      <span>Cancel</span>
                    </button>
                  </div>
                </div>

                {/* Signal Mint progress bar */}
                <div className="w-full h-2 bg-yap-input-bg rounded-full overflow-hidden border border-yap-border">
                  <div
                    className="h-full bg-teal-600 dark:bg-teal-400 rounded-full transition-all duration-150"
                    style={{ width: `${downloadPercent}%` }}
                  />
                </div>
              </section>
            )}

            {/* Active Whisper Model Summary Card */}
            <section className="p-4 rounded-xl bg-yap-card border border-yap-border flex flex-col sm:flex-row sm:items-center justify-between gap-4">
              <div className="flex items-start sm:items-center gap-3.5 min-w-0">
                <div className="w-10 h-10 rounded-xl bg-teal-500/10 text-teal-700 dark:text-teal-400 border border-teal-600/30 dark:border-teal-400/30 flex items-center justify-center shrink-0">
                  <Cpu className="w-5 h-5" />
                </div>
                <div className="min-w-0 space-y-1">
                  <div className="flex items-center gap-2 flex-wrap">
                    <span className="text-xs font-medium text-yap-text-muted">
                      Active Whisper model
                    </span>
                    {activeModel?.installed ? (
                      <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-teal-500/10 text-teal-700 dark:text-teal-400 text-[11px] font-medium border border-teal-600/30 dark:border-teal-400/30">
                        <Check className="w-3 h-3" />
                        <span>Ready &amp; loaded</span>
                      </span>
                    ) : (
                      <span className="inline-flex items-center px-2 py-0.5 rounded-full bg-yap-input-bg text-yap-text-muted text-[11px] font-medium border border-yap-input-border">
                        Pending download
                      </span>
                    )}
                    <span className="px-2 py-0.5 rounded-md bg-yap-input-bg border border-yap-input-border text-yap-text-muted text-[11px] font-mono">
                      whisper.cpp local
                    </span>
                  </div>

                  <h2 className="text-sm font-semibold text-yap-text truncate">
                    {activeModel?.name ?? 'Whisper Base (English)'}
                  </h2>

                  <div className="text-[11px] text-yap-text-muted flex items-center flex-wrap gap-x-3 gap-y-1 font-mono tabular-nums">
                    <span>Disk: {activeModel?.size_mb ?? 148} MB</span>
                    <span aria-hidden="true">•</span>
                    <span>RAM: {activeProfile.recommendedRam}</span>
                    <span aria-hidden="true">•</span>
                    <span className="text-yap-text">{activeModel?.filename ?? 'ggml-large-v3-turbo-q5_0.bin'}</span>
                  </div>
                </div>
              </div>

              <div className="flex items-center gap-2 shrink-0">
                <button
                  type="button"
                  onClick={handleRefresh}
                  disabled={isRefreshing}
                  className="px-3 py-1.5 rounded-lg bg-yap-input-bg hover:bg-yap-card-hover text-yap-text text-xs font-medium transition-colors border border-yap-input-border flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
                >
                  <RefreshCw className={`w-3 h-3 ${isRefreshing ? 'animate-spin' : ''}`} />
                  <span>Verify Engine</span>
                </button>
              </div>
            </section>

            {/* Available Speech Models Grid */}
            <section className="space-y-3">
              <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2">
                <div>
                  <h2 className="text-xs font-semibold text-yap-text">
                    Available speech models
                  </h2>
                  <p className="text-[11px] text-yap-text-muted">
                    Select a quantized English GGML model tailored to your speed and accuracy budget.
                  </p>
                </div>
                <div className="text-[11px] text-yap-text-muted font-mono tabular-nums">
                  Installed footprint:{' '}
                  <span className="text-yap-text font-semibold">{totalInstalledMb} MB</span>
                </div>
              </div>

              <div className="grid grid-cols-1 md:grid-cols-3 gap-3.5">
                {models.map((model) => {
                  const isCurrentActive = model.id === activeModelId;
                  const isThisDownloading = isModelCurrentlyDownloading(
                    model,
                    isDownloadingModel,
                    modelDownloadProgress
                  );
                  const profile = getModelProfile(model.id);
                  const isOnlyInstalledActive =
                    isCurrentActive && installedModelsCount <= 1;

                  return (
                    <article
                      key={model.id}
                      className={`p-4 rounded-xl border flex flex-col justify-between gap-4 transition-colors ${
                        isCurrentActive
                          ? 'bg-yap-card border-teal-600/40 dark:border-teal-400/40 shadow-sm'
                          : 'bg-yap-card border-yap-border hover:border-yap-text-dim'
                      }`}
                    >
                      {/* Model Card Header */}
                      <div className="space-y-3">
                        <div className="flex items-start justify-between gap-2">
                          <div className="min-w-0">
                            <div className="text-xs font-semibold text-yap-text flex items-center gap-1.5 flex-wrap">
                              <span>{formatShortModelName(model.name)}</span>
                              {model.id === 'large-v3-turbo-q5_0' && (
                                <span className="px-1.5 py-0.5 rounded-md bg-teal-500/10 text-teal-700 dark:text-teal-400 text-[10px] font-medium border border-teal-600/30 dark:border-teal-400/30">
                                  Default
                                </span>
                              )}
                            </div>
                            <div className="text-[11px] text-yap-text-dim font-mono mt-0.5 truncate">
                              {model.filename}
                            </div>
                          </div>

                          {/* Status Badge */}
                          {model.installed ? (
                            <span className="px-2 py-0.5 rounded-full bg-teal-500/10 text-teal-700 dark:text-teal-400 text-[10px] font-medium border border-teal-600/30 dark:border-teal-400/30 shrink-0">
                              Ready
                            </span>
                          ) : isThisDownloading ? (
                            <span className="px-2 py-0.5 rounded-full bg-teal-500/10 text-teal-700 dark:text-teal-400 text-[10px] font-medium border border-teal-600/30 dark:border-teal-400/30 shrink-0 animate-pulse">
                              Downloading
                            </span>
                          ) : (
                            <span className="px-2 py-0.5 rounded-full bg-yap-input-bg text-yap-text-dim border border-yap-input-border text-[10px] font-medium shrink-0">
                              Not installed
                            </span>
                          )}
                        </div>

                        {/* Model Hardware & Latency Specs */}
                        <div className="space-y-1.5 pt-1 text-[11px] text-yap-text-muted">
                          <div className="flex items-center justify-between gap-2">
                            <span>Disk size</span>
                            <span className="font-mono tabular-nums text-yap-text font-medium">
                              {model.size_mb} MB
                            </span>
                          </div>
                          <div className="flex items-center justify-between gap-2">
                            <span>Latency profile</span>
                            <span className="font-mono tabular-nums text-yap-text font-medium">
                              {profile.latencyProfile}
                            </span>
                          </div>
                          <div className="flex items-center justify-between gap-2">
                            <span>Recommended RAM</span>
                            <span className="font-mono tabular-nums text-yap-text font-medium">
                              {profile.recommendedRam}
                            </span>
                          </div>
                        </div>

                        {isCurrentActive && (
                          <div className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-teal-700 dark:text-teal-400 text-[11px] font-medium">
                            <Check className="w-3.5 h-3.5 stroke-[2.2] shrink-0" />
                            <span>Currently active model</span>
                          </div>
                        )}
                      </div>

                      {/* Model Card Actions */}
                      <div className="pt-3 border-t border-yap-border">
                        {isThisDownloading ? (
                          <button
                            type="button"
                            onClick={handleCancelDownload}
                            className="w-full py-2 rounded-lg bg-red-500/10 hover:bg-red-500/20 border border-red-600/30 dark:border-red-400/30 text-red-700 dark:text-red-400 text-xs font-medium transition-colors cursor-pointer flex items-center justify-center gap-1.5"
                          >
                            <XCircle className="w-3.5 h-3.5" />
                            <span>Cancel Download</span>
                          </button>
                        ) : model.installed ? (
                          <div className="flex items-center gap-2">
                            {!isCurrentActive ? (
                              <button
                                type="button"
                                onClick={() => handleSwitchModel(model.id)}
                                className="flex-1 py-1.5 px-3 rounded-lg bg-yap-input-bg hover:bg-yap-card-hover text-yap-text text-xs font-medium transition-colors border border-yap-input-border cursor-pointer flex items-center justify-center gap-1.5"
                              >
                                <Zap className="w-3 h-3 text-teal-700 dark:text-teal-400" />
                                <span>Switch Model</span>
                              </button>
                            ) : (
                              <div className="flex-1 py-1.5 px-3 rounded-lg bg-teal-500/10 text-teal-700 dark:text-teal-400 text-xs font-semibold text-center border border-teal-600/30 dark:border-teal-400/30">
                                Active
                              </div>
                            )}

                            {confirmDeleteId === model.id ? (
                              <div className="flex items-center gap-1">
                                <button
                                  type="button"
                                  onClick={() => handleDeleteModel(model.id)}
                                  className="px-2.5 py-1.5 rounded-lg bg-red-600 hover:bg-red-700 text-white text-[11px] font-semibold cursor-pointer transition-colors"
                                  title="Confirm model deletion"
                                >
                                  Confirm
                                </button>
                                <button
                                  type="button"
                                  onClick={() => setConfirmDeleteId(null)}
                                  className="px-2 py-1.5 rounded-lg bg-yap-input-bg hover:bg-yap-card-hover border border-yap-input-border text-yap-text-muted text-[11px] cursor-pointer transition-colors"
                                >
                                  No
                                </button>
                              </div>
                            ) : (
                              <button
                                type="button"
                                onClick={() => setConfirmDeleteId(model.id)}
                                disabled={isOnlyInstalledActive}
                                className="p-1.5 rounded-lg bg-yap-input-bg hover:bg-red-500/10 text-yap-text-muted hover:text-red-700 dark:hover:text-red-400 border border-yap-input-border hover:border-red-600/30 dark:hover:border-red-400/30 transition-colors cursor-pointer disabled:opacity-35 disabled:cursor-not-allowed"
                                title={
                                  isOnlyInstalledActive
                                    ? 'Cannot delete the only installed active model'
                                    : 'Delete model file from disk'
                                }
                                aria-label={`Delete ${formatShortModelName(model.name)}`}
                              >
                                <Trash2 className="w-3.5 h-3.5" />
                              </button>
                            )}
                          </div>
                        ) : (
                          <button
                            type="button"
                            onClick={() => handleStartDownload(model.id)}
                            disabled={isDownloadingModel}
                            className="w-full py-2 px-3 rounded-lg bg-teal-700 hover:bg-teal-800 dark:bg-teal-400 dark:hover:bg-teal-300 disabled:opacity-40 text-white dark:text-zinc-950 text-xs font-semibold transition-colors cursor-pointer flex items-center justify-center gap-1.5 font-mono tabular-nums"
                          >
                            <Download className="w-3.5 h-3.5 stroke-[2.2]" />
                            <span className="font-sans">Download</span>
                            <span>({model.size_mb} MB)</span>
                          </button>
                        )}
                      </div>
                    </article>
                  );
                })}
              </div>
            </section>

            {/* Offline Architecture Guarantee Card */}
            <section className="p-4 rounded-xl bg-yap-card border border-yap-border flex items-start gap-3">
              <div className="p-2 rounded-xl bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-teal-700 dark:text-teal-400 shrink-0">
                <Shield className="w-4 h-4" />
              </div>
              <div className="space-y-1">
                <div className="text-xs font-semibold text-yap-text flex items-center gap-2 flex-wrap">
                  <span>100% offline local speech architecture</span>
                  <span className="px-2 py-0.5 rounded-md bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-[10px] text-teal-700 dark:text-teal-400 font-medium">
                    Zero outbound audio
                  </span>
                </div>
                <p className="text-[11px] text-yap-text-muted leading-relaxed">
                  Speech recognition runs exclusively on-device via compiled{' '}
                  <code className="font-mono text-yap-text">whisper.cpp</code> GGML inference in local memory.
                  Audio samples never leave your Windows workstation.
                </p>
              </div>
            </section>
          </div>
        )}

        {/* TAB 2: AUDIO & WASAPI */}
        {activeTab === 'audio' && (
          <div className="space-y-4">
            <section className="p-5 rounded-xl bg-yap-card border border-yap-border space-y-4">
              <div className="space-y-1">
                <h2 className="text-xs font-semibold text-yap-text">
                  Audio &amp; WASAPI capture pipeline
                </h2>
                <p className="text-[11px] text-yap-text-muted leading-relaxed">
                  Powered by <code className="font-mono text-yap-text">yap-core</code> WASAPI capture, lock-free{' '}
                  <code className="font-mono text-yap-text">rtrb</code> ring buffering, and{' '}
                  <code className="font-mono text-yap-text">rubato</code> resampling to Whisper&apos;s native format.
                </p>
              </div>

              <div className="space-y-2.5">
                <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2 p-3.5 rounded-xl bg-yap-input-bg border border-yap-input-border">
                  <div className="flex items-center gap-3 min-w-0">
                    <Radio className="w-4 h-4 text-teal-700 dark:text-teal-400 shrink-0" />
                    <div className="min-w-0">
                      <div className="text-xs font-medium text-yap-text truncate">
                        {context.settings.audioDevice || 'Default Communications Endpoint'}
                      </div>
                      <div className="text-[11px] text-yap-text-muted font-mono tabular-nums">
                        WASAPI 16,000 Hz • 32-bit float mono • 480-frame (10 ms) fixed buffer
                      </div>
                    </div>
                  </div>
                  <span className="px-2 py-0.5 rounded-full bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-teal-700 dark:text-teal-400 text-[11px] font-medium self-start sm:self-auto shrink-0">
                    Configured
                  </span>
                </div>

                <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                  <div className="p-3.5 rounded-xl bg-yap-input-bg border border-yap-input-border space-y-1">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-xs font-medium text-yap-text">Thread scheduling</span>
                      <span className="font-mono text-[11px] text-teal-700 dark:text-teal-400 font-semibold">
                        MMCSS &ldquo;Pro Audio&rdquo;
                      </span>
                    </div>
                    <p className="text-[11px] text-yap-text-muted">
                      Dedicated <code className="font-mono text-yap-text">yap-audio-capture</code> multimedia thread for jitter-free frames.
                    </p>
                  </div>

                  <div className="p-3.5 rounded-xl bg-yap-input-bg border border-yap-input-border space-y-1">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-xs font-medium text-yap-text">rtrb SPSC ring buffer</span>
                      <span className="font-mono tabular-nums text-[11px] text-teal-700 dark:text-teal-400 font-semibold">
                        4.0 s / 500 ms pre-roll
                      </span>
                    </div>
                    <p className="text-[11px] text-yap-text-muted">
                      Zero-allocation single-producer, single-consumer stream (<span className="font-mono tabular-nums">4.0 s</span> capacity, <span className="font-mono tabular-nums">500 ms</span> default pre-roll).
                    </p>
                  </div>
                </div>
              </div>
            </section>
          </div>
        )}

        {/* TAB 3: TRIGGERS & PROFILES */}
        {activeTab === 'hotkeys' && (
          <div className="space-y-4">
            <section className="p-5 rounded-xl bg-yap-card border border-yap-border space-y-4">
              <div className="space-y-1">
                <h2 className="text-xs font-semibold text-yap-text">
                  Activation hooks &amp; active profile
                </h2>
                <p className="text-[11px] text-yap-text-muted leading-relaxed">
                  Powered by <code className="font-mono text-yap-text">yap-hotkey</code> Windows low-level hook (<code className="font-mono text-yap-text">WH_KEYBOARD_LL</code>) with wait-free atomic ring queuing.
                </p>
              </div>

              {/* Live Profile Summary */}
              <div className="grid grid-cols-2 sm:grid-cols-4 gap-2.5">
                <div className="p-3 rounded-xl bg-yap-input-bg border border-yap-input-border space-y-1">
                  <div className="text-[11px] text-yap-text-muted">Active hotkey</div>
                  <div className="text-xs font-semibold text-yap-text truncate" title={context.settings.hotkey}>
                    {context.settings.hotkey}
                  </div>
                </div>
                <div className="p-3 rounded-xl bg-yap-input-bg border border-yap-input-border space-y-1">
                  <div className="text-[11px] text-yap-text-muted">Dictation mode</div>
                  <div className="text-xs font-semibold text-teal-700 dark:text-teal-400">
                    {formatDictationMode(context.mode)}
                  </div>
                </div>
                <div className="p-3 rounded-xl bg-yap-input-bg border border-yap-input-border space-y-1">
                  <div className="text-[11px] text-yap-text-muted">Auto-paste</div>
                  <div className="text-xs font-semibold text-yap-text">
                    {context.settings.autoPaste ? 'Enabled (SendInput)' : 'Clipboard only'}
                  </div>
                </div>
                <div className="p-3 rounded-xl bg-yap-input-bg border border-yap-input-border space-y-1">
                  <div className="text-[11px] text-yap-text-muted">Zero retention</div>
                  <div className="text-xs font-semibold text-yap-text">
                    {context.settings.zeroRetention ? 'Enabled' : 'Disabled'}
                  </div>
                </div>
              </div>

              {/* Hook Mechanics Cards */}
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                <div className="p-3.5 rounded-xl bg-yap-input-bg border border-yap-input-border space-y-1.5">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-semibold text-yap-text">
                      Caps Lock push-to-talk
                    </span>
                    <kbd className={KBD_KEYCAP_CLASS}>Caps Lock</kbd>
                  </div>
                  <p className="text-[11px] text-yap-text-muted leading-relaxed">
                    Intercepts <code className="font-mono text-yap-text">VK_CAPITAL</code> via{' '}
                    <code className="font-mono text-yap-text">WH_KEYBOARD_LL</code>. Hold{' '}
                    <span className="font-mono tabular-nums text-yap-text">&gt;= 250 ms</span> to dictate; a quick tap{' '}
                    <span className="font-mono tabular-nums text-yap-text">&lt; 250 ms</span> toggles native Caps Lock.
                  </p>
                </div>

                <div className="p-3.5 rounded-xl bg-yap-input-bg border border-yap-input-border space-y-1.5">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-semibold text-yap-text">
                      Escape session cancel
                    </span>
                    <kbd className={KBD_KEYCAP_CLASS}>Esc</kbd>
                  </div>
                  <p className="text-[11px] text-yap-text-muted leading-relaxed">
                    Press <kbd className={KBD_KEYCAP_CLASS}>Esc</kbd> while armed or recording to immediately abort capture without pasting. Suppressed at OS level during active capture.
                  </p>
                </div>
              </div>
            </section>
          </div>
        )}

        {/* TAB 4: ENGINE TELEMETRY */}
        {activeTab === 'telemetry' && (
          <div className="space-y-4">
            <section className="p-5 rounded-xl bg-yap-card border border-yap-border space-y-4">
              <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2">
                <div>
                  <h2 className="text-xs font-semibold text-yap-text">
                    Engine performance metrics
                  </h2>
                  <p className="text-[11px] text-yap-text-muted">
                    {telemetry.avgTotalMs !== null
                      ? `Live averages computed across ${telemetry.measuredCount} timed dictation ${telemetry.measuredCount === 1 ? 'session' : 'sessions'}.`
                      : 'No timed dictation sessions recorded yet. Target end-to-end SLA budget is < 150 ms.'}
                  </p>
                </div>
                <span className="px-2.5 py-1 rounded-lg bg-teal-500/10 border border-teal-600/30 dark:border-teal-400/30 text-teal-700 dark:text-teal-400 text-[11px] font-mono tabular-nums self-start sm:self-auto">
                  Target SLA &lt; 150 ms
                </span>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
                <div className="p-3.5 rounded-xl bg-yap-input-bg border border-yap-input-border space-y-1">
                  <div className="text-xs font-medium text-yap-text-muted">STT latency</div>
                  <div className="text-lg font-bold text-teal-700 dark:text-teal-400 font-mono tabular-nums">
                    {telemetry.avgSttMs !== null ? `${telemetry.avgSttMs} ms` : '—'}
                  </div>
                  <div className="text-[11px] text-yap-text-dim">Local whisper.cpp inference</div>
                </div>

                <div className="p-3.5 rounded-xl bg-yap-input-bg border border-yap-input-border space-y-1">
                  <div className="text-xs font-medium text-yap-text-muted">Normalization</div>
                  <div className="text-lg font-bold text-yap-text font-mono tabular-nums">
                    {telemetry.avgNormMs !== null ? `${telemetry.avgNormMs} ms` : '—'}
                  </div>
                  <div className="text-[11px] text-yap-text-dim">Tier-1 regex &amp; dictionary</div>
                </div>

                <div className="p-3.5 rounded-xl bg-yap-input-bg border border-yap-input-border space-y-1">
                  <div className="text-xs font-medium text-yap-text-muted">Text injection</div>
                  <div className="text-lg font-bold text-yap-text font-mono tabular-nums">
                    {telemetry.avgInjectMs !== null ? `${telemetry.avgInjectMs} ms` : '—'}
                  </div>
                  <div className="text-[11px] text-yap-text-dim">Win32 SendInput dispatch</div>
                </div>

                <div className="p-3.5 rounded-xl bg-yap-input-bg border border-yap-input-border space-y-1">
                  <div className="text-xs font-medium text-yap-text-muted">Total pipeline</div>
                  <div className="text-lg font-bold text-teal-700 dark:text-teal-400 font-mono tabular-nums">
                    {telemetry.avgTotalMs !== null ? `${telemetry.avgTotalMs} ms` : '—'}
                  </div>
                  <div className="text-[11px] text-yap-text-dim font-mono tabular-nums">
                    Target SLA &lt; 150 ms
                  </div>
                </div>

                <div className="p-3.5 rounded-xl bg-yap-input-bg border border-yap-input-border space-y-1">
                  <div className="text-xs font-medium text-yap-text-muted">Memory footprint</div>
                  <div className="text-lg font-bold text-yap-text font-mono tabular-nums">
                    {telemetry.estimatedRamMb} MB
                  </div>
                  <div className="text-[11px] text-yap-text-dim">Estimated active RAM</div>
                </div>

                <div className="p-3.5 rounded-xl bg-yap-input-bg border border-yap-input-border space-y-1">
                  <div className="text-xs font-medium text-yap-text-muted">Session count</div>
                  <div className="text-lg font-bold text-yap-text font-mono tabular-nums">
                    {telemetry.sessionCount}
                  </div>
                  <div className="text-[11px] text-yap-text-dim">Local history records</div>
                </div>
              </div>
            </section>
          </div>
        )}
      </div>

      {/* Footer */}
      <footer className="px-6 py-3 border-t border-yap-border bg-yap-sidebar flex items-center justify-between text-[11px] text-yap-text-muted shrink-0">
        <div className="flex items-center gap-2 min-w-0">
          <span
            className={`w-2 h-2 rounded-full shrink-0 ${
              activeModel?.installed
                ? 'bg-teal-600 dark:bg-teal-400'
                : 'bg-yap-text-dim'
            }`}
            aria-hidden="true"
          />
          <span className="truncate">
            Whisper engine: {activeModel?.installed ? 'Ready' : 'Pending download'}
          </span>
          <span aria-hidden="true">•</span>
          <span className="font-mono tabular-nums text-yap-text">
            {activeModel?.id ?? activeModelId}
          </span>
        </div>

        {onClose && (
          <button
            type="button"
            onClick={onClose}
            className="px-4 py-1.5 rounded-lg bg-yap-input-bg hover:bg-yap-card-hover text-yap-text text-xs font-medium transition-colors cursor-pointer border border-yap-input-border"
          >
            Done
          </button>
        )}
      </footer>
    </div>
  );
};

export default YapHubWindow;
