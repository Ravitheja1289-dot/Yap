import React, { useState, useEffect } from 'react';
import {
  X,
  Keyboard,
  Mic,
  Cpu,
  Sparkles,
  Check,
  Download,
  Trash2,
  Loader2,
  XCircle,
  Zap,
  ShieldCheck,
  ArrowUpRight,
  HardDrive,
  RefreshCw,
} from 'lucide-react';
import {
  HudStateMachine,
  DictationMode,
  YapSettings,
  HudContext,
  ModelInfo,
} from '../../state/hudStateMachine';
import { AppUpdateInfo } from '../../core/ports/ITauriIpc';
import { defaultTauriIpc } from '../../infrastructure/tauri/TauriIpcClient';

/**
 * Props for the {@link SettingsModal} component.
 */
export interface SettingsModalProps {
  /** Current persisted application settings. */
  settings: YapSettings;
  /** Currently active dictation polishing mode. */
  mode: DictationMode;
  /** Central HUD state machine controller. */
  stateMachine: HudStateMachine;
  /** Callback invoked to close the settings dialog. */
  onClose: () => void;
  /** Optional callback to open the full Yap Model Hub view. */
  onOpenHub?: () => void;
}

interface DictationModeOption {
  value: DictationMode;
  label: string;
}

const DICTATION_MODE_OPTIONS: readonly DictationModeOption[] = [
  { value: 'AUTO_POLISH', label: 'Auto Polish' },
  { value: 'RAW', label: 'Raw' },
  { value: 'CODE', label: 'Code' },
  { value: 'FORMAL', label: 'Formal' },
];

const TRIGGER_KEYS: readonly string[] = [
  'Caps Lock (Hold to Dictate)',
  'Ctrl + Win (Hold to Dictate)',
  'Right Alt (Hold to Dictate)',
  'Right Ctrl (Hold to Dictate)',
  'Ctrl + Space (Toggle)',
];

const DEFAULT_AUDIO_DEVICES: readonly string[] = [
  'Default Mic (System Default)',
];

const RETENTION_OPTIONS: readonly { value: number; label: string }[] = [
  { value: 0, label: 'Indefinite' },
  { value: 7, label: '7 days' },
  { value: 30, label: '30 days' },
  { value: 90, label: '90 days' },
];

function getModelProfileText(model: ModelInfo): string {
  switch (model.id) {
    case 'tiny.en':
      return '~45ms • Ultra-Fast';
    case 'base.en':
      return '~75ms • Balanced';
    case 'small.en':
      return '~140ms • High-Precision';
    case 'large-v3-turbo-q5_0':
      return '~160ms • Best Accuracy & Accents';
    case 'medium.en':
      return '~280ms • Studio English';
    default:
      return `${model.size_mb} MB • Local GGML`;
  }
}

/**
 * Modal dialog for configuring Yap trigger hotkeys, dictation polishing,
 * local privacy/retention policies, and offline Whisper GGML speech models.
 */
export const SettingsModal: React.FC<SettingsModalProps> = ({
  settings,
  mode,
  stateMachine,
  onClose,
  onOpenHub,
}) => {
  const [context, setContext] = useState<HudContext>(() => stateMachine.getContext());
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [detectedAudioDevices, setDetectedAudioDevices] = useState<string[]>([...DEFAULT_AUDIO_DEVICES]);
  const [appVersion, setAppVersion] = useState<string>('0.1.0');
  const [updateStatus, setUpdateStatus] = useState<'idle' | 'checking' | 'up_to_date' | 'available' | 'installing' | 'error'>('idle');
  const [availableUpdate, setAvailableUpdate] = useState<AppUpdateInfo | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);

  useEffect(() => {
    return stateMachine.subscribe(setContext);
  }, [stateMachine]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;

    defaultTauriIpc.getAppVersion().then((v) => {
      if (active) setAppVersion(v);
    }).catch(() => {});

    defaultTauriIpc.listen<AppUpdateInfo>('yap://update_available', (info) => {
      if (!active || !info?.version) return;
      setAvailableUpdate(info);
      setUpdateStatus('available');
      setUpdateError(null);
    }).then((fn) => {
      if (active) unlisten = fn;
      else fn();
    }).catch(() => {});

    return () => {
      active = false;
      if (unlisten) unlisten();
    };
  }, []);

  useEffect(() => {
    let active = true;
    stateMachine
      .getAudioDevices()
      .then((devices) => {
        if (!active || !Array.isArray(devices) || devices.length === 0) return;
        setDetectedAudioDevices(
          devices.includes('Default Mic (System Default)')
            ? devices
            : ['Default Mic (System Default)', ...devices]
        );
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [stateMachine]);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        onClose();
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => {
      window.removeEventListener('keydown', handleKeyDown);
    };
  }, [onClose]);

  const {
    models,
    activeModelId,
    isDownloadingModel,
    modelDownloadProgress,
    modelError,
  } = context;

  const installedCount = models.filter((m) => m.installed).length;
  const triggerOptions = TRIGGER_KEYS.includes(settings.hotkey)
    ? TRIGGER_KEYS
    : [settings.hotkey, ...TRIGGER_KEYS];
  const audioDeviceOptions = detectedAudioDevices.includes(settings.audioDevice)
    ? detectedAudioDevices
    : [settings.audioDevice, ...detectedAudioDevices];

  const handleModeChange = (newMode: DictationMode) => {
    stateMachine.transition({ type: 'SET_MODE', mode: newMode });
  };

  const handleUpdateSetting = (partial: Partial<YapSettings>) => {
    stateMachine.transition({ type: 'UPDATE_SETTINGS', settings: partial });
  };

  const handleCheckForUpdates = async () => {
    setUpdateStatus('checking');
    setUpdateError(null);
    try {
      const info = await defaultTauriIpc.checkForUpdate();
      if (info && info.version) {
        setAvailableUpdate(info);
        setUpdateStatus('available');
      } else {
        setAvailableUpdate(null);
        setUpdateStatus('up_to_date');
      }
    } catch (err) {
      setUpdateError(err instanceof Error ? err.message : String(err));
      setUpdateStatus('error');
    }
  };

  const handleInstallUpdate = async () => {
    setUpdateStatus('installing');
    setUpdateError(null);
    try {
      await defaultTauriIpc.installUpdate();
    } catch (err) {
      setUpdateError(err instanceof Error ? err.message : String(err));
      setUpdateStatus('error');
    }
  };

  return (
    <div
      onClick={onClose}
      className="fixed inset-0 z-50 flex items-center justify-center bg-zinc-950/50 dark:bg-black/75 backdrop-blur-sm p-4 animate-fade-in select-none"
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="settings-modal-title"
        onClick={(e) => e.stopPropagation()}
        className="relative w-full max-w-xl max-h-[90vh] overflow-y-auto bg-yap-card border border-yap-border rounded-2xl p-6 sm:p-7 shadow-2xl space-y-5 text-yap-text transition-colors"
      >
        {/* Header */}
        <div className="flex items-start justify-between gap-4 pb-3.5 border-b border-yap-border">
          <div>
            <h2
              id="settings-modal-title"
              className="text-base font-semibold text-yap-text tracking-tight"
            >
              Yap Settings &amp; Preferences
            </h2>
            <p className="text-xs text-yap-text-muted mt-0.5">
              Configure triggers, local privacy policies, and offline speech models
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close settings"
            className="p-1.5 rounded-lg bg-yap-input-bg hover:bg-yap-card-hover text-yap-text-muted hover:text-yap-text border border-yap-input-border transition-colors cursor-pointer shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-teal-600/40 dark:focus-visible:ring-teal-400/40"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Section 1: Trigger & Dictation */}
        <section className="rounded-xl bg-yap-input-bg border border-yap-input-border p-4 space-y-4">
          <div className="flex items-center gap-2 pb-2 border-b border-yap-border">
            <Sparkles className="w-3.5 h-3.5 text-teal-700 dark:text-teal-400 shrink-0" />
            <h3 className="text-xs font-semibold text-yap-text">Trigger &amp; Dictation</h3>
          </div>

          {/* Default dictation mode selector */}
          <div className="space-y-2">
            <span className="text-xs font-medium text-yap-text block">
              Default dictation mode
            </span>
            <div className="grid grid-cols-2 gap-2">
              {DICTATION_MODE_OPTIONS.map((option) => {
                const isSelected = mode === option.value;
                return (
                  <button
                    key={option.value}
                    type="button"
                    aria-pressed={isSelected}
                    onClick={() => handleModeChange(option.value)}
                    className={`flex items-center justify-between px-3 py-2 rounded-xl text-xs font-medium border transition-colors cursor-pointer ${
                      isSelected
                        ? 'bg-teal-500/10 text-teal-700 dark:text-teal-400 border-teal-600/35 dark:border-teal-400/35 shadow-sm'
                        : 'bg-yap-card hover:bg-yap-card-hover text-yap-text-muted hover:text-yap-text border-yap-border'
                    }`}
                  >
                    <span>{option.label}</span>
                    {isSelected && (
                      <Check className="w-3.5 h-3.5 text-teal-700 dark:text-teal-400 shrink-0" />
                    )}
                  </button>
                );
              })}
            </div>
          </div>

          {/* Activation trigger key */}
          <div className="space-y-1.5">
            <label
              htmlFor="yap-trigger-key"
              className="text-xs font-medium text-yap-text flex items-center gap-1.5"
            >
              <Keyboard className="w-3.5 h-3.5 text-yap-text-muted shrink-0" />
              <span>Activation trigger key</span>
            </label>
            <select
              id="yap-trigger-key"
              value={settings.hotkey}
              onChange={(e) => handleUpdateSetting({ hotkey: e.target.value })}
              className="w-full h-9 px-3 rounded-xl bg-yap-card border border-yap-border text-xs leading-none text-yap-text focus:outline-none focus:border-teal-600/50 dark:focus:border-teal-400/50 cursor-pointer transition-colors"
            >
              {triggerOptions.map((keyOption) => (
                <option key={keyOption} value={keyOption}>
                  {keyOption}
                </option>
              ))}
            </select>
          </div>

          {/* Audio input device select */}
          <div className="space-y-1.5">
            <label
              htmlFor="yap-audio-device"
              className="text-xs font-medium text-yap-text flex items-center gap-1.5"
            >
              <Mic className="w-3.5 h-3.5 text-yap-text-muted shrink-0" />
              <span>Audio input device</span>
            </label>
            <select
              id="yap-audio-device"
              value={settings.audioDevice}
              onChange={(e) => handleUpdateSetting({ audioDevice: e.target.value })}
              className="w-full h-9 px-3 rounded-xl bg-yap-card border border-yap-border text-xs leading-none text-yap-text focus:outline-none focus:border-teal-600/50 dark:focus:border-teal-400/50 cursor-pointer transition-colors"
            >
              {audioDeviceOptions.map((device) => (
                <option key={device} value={device}>
                  {device}
                </option>
              ))}
            </select>
          </div>

          {/* Toggles */}
          <div className="space-y-3 pt-2 border-t border-yap-border">
            <label className="flex items-center justify-between gap-4 cursor-pointer">
              <span className="flex flex-col">
                <span className="text-xs font-medium text-yap-text">
                  Auto-paste into target window
                </span>
                <span className="text-[11px] text-yap-text-dim">
                  Injects text directly into the active foreground application
                </span>
              </span>
              <input
                type="checkbox"
                checked={settings.autoPaste}
                onChange={(e) => handleUpdateSetting({ autoPaste: e.target.checked })}
                className="w-4 h-4 accent-teal-600 dark:accent-teal-400 rounded cursor-pointer shrink-0"
              />
            </label>

            <label className="flex items-center justify-between gap-4 cursor-pointer">
              <span className="flex flex-col">
                <span className="text-xs font-medium text-yap-text">
                  Audio chimes feedback
                </span>
                <span className="text-[11px] text-yap-text-dim">
                  Play subtle auditory cues on start, stop, and injection
                </span>
              </span>
              <input
                type="checkbox"
                checked={settings.soundEffects}
                onChange={(e) => handleUpdateSetting({ soundEffects: e.target.checked })}
                className="w-4 h-4 accent-teal-600 dark:accent-teal-400 rounded cursor-pointer shrink-0"
              />
            </label>

            <label className="flex items-center justify-between gap-4 cursor-pointer">
              <span className="flex flex-col">
                <span className="text-xs font-medium text-yap-text">
                  Launch on startup
                </span>
                <span className="text-[11px] text-yap-text-dim">
                  Automatically start Yap in the background when you sign in
                </span>
              </span>
              <input
                type="checkbox"
                checked={Boolean(settings.launchOnStartup)}
                onChange={(e) => handleUpdateSetting({ launchOnStartup: e.target.checked })}
                className="w-4 h-4 accent-teal-600 dark:accent-teal-400 rounded cursor-pointer shrink-0"
              />
            </label>
          </div>
        </section>

        {/* Section 2: Privacy & Retention */}
        <section className="rounded-xl bg-yap-input-bg border border-yap-input-border p-4 space-y-3.5">
          <div className="flex items-center gap-2 pb-2 border-b border-yap-border">
            <ShieldCheck className="w-3.5 h-3.5 text-teal-700 dark:text-teal-400 shrink-0" />
            <h3 className="text-xs font-semibold text-yap-text">Privacy &amp; Retention</h3>
          </div>

          <label className="flex items-center justify-between gap-4 cursor-pointer">
            <span className="flex flex-col">
              <span className="text-xs font-medium text-yap-text">
                Zero retention (ephemeral mode)
              </span>
              <span className="text-[11px] text-yap-text-dim">
                Never persist dictated transcripts to local disk history
              </span>
            </span>
            <input
              type="checkbox"
              checked={Boolean(settings.zeroRetention)}
              onChange={(e) => handleUpdateSetting({ zeroRetention: e.target.checked })}
              className="w-4 h-4 accent-teal-600 dark:accent-teal-400 rounded cursor-pointer shrink-0"
            />
          </label>

          <div className="flex items-center justify-between gap-4">
            <label htmlFor="yap-retention-days" className="flex flex-col">
              <span className="text-xs font-medium text-yap-text">History retention</span>
              <span className="text-[11px] text-yap-text-dim">
                Automatically prune transcripts older than selected days
              </span>
            </label>
            <select
              id="yap-retention-days"
              value={settings.retentionDays ?? 0}
              disabled={Boolean(settings.zeroRetention)}
              onChange={(e) => handleUpdateSetting({ retentionDays: Number(e.target.value) })}
              className="px-2.5 py-1.5 rounded-xl bg-yap-card border border-yap-border text-xs font-mono tabular-nums text-yap-text focus:outline-none focus:border-teal-600/50 dark:focus:border-teal-400/50 cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed transition-colors shrink-0"
            >
              {RETENTION_OPTIONS.map((opt) => (
                <option key={opt.value} value={opt.value}>
                  {opt.label}
                </option>
              ))}
            </select>
          </div>

          <div className="flex items-center gap-2 px-3 py-2 rounded-lg bg-teal-500/10 border border-teal-600/35 dark:border-teal-400/35 text-[11px] font-medium text-teal-700 dark:text-teal-400">
            <HardDrive className="w-3.5 h-3.5 shrink-0" />
            <span>Local disk storage only • Zero cloud sync</span>
          </div>
        </section>

        {/* Section 3: Models & Shortcuts */}
        <section className="rounded-xl bg-yap-input-bg border border-yap-input-border p-4 space-y-3.5">
          <div className="flex items-center justify-between gap-3 pb-2 border-b border-yap-border">
            <div className="flex items-center gap-2">
              <Cpu className="w-3.5 h-3.5 text-teal-700 dark:text-teal-400 shrink-0" />
              <h3 className="text-xs font-semibold text-yap-text">Models &amp; Shortcuts</h3>
            </div>
            <div className="flex items-center gap-2.5">
              <span className="text-[11px] font-mono tabular-nums text-yap-text-muted">
                {installedCount} of {models.length} installed
              </span>
              {onOpenHub && (
                <button
                  type="button"
                  onClick={() => {
                    onClose();
                    onOpenHub();
                  }}
                  className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-yap-card hover:bg-yap-card-hover text-teal-700 dark:text-teal-400 text-[11px] font-medium border border-yap-border hover:border-teal-600/35 dark:hover:border-teal-400/35 transition-colors cursor-pointer"
                >
                  <span>Open Hub</span>
                  <ArrowUpRight className="w-3 h-3" />
                </button>
              )}
            </div>
          </div>

          {/* Model Error Banner */}
          {modelError && (
            <div className="p-2.5 rounded-xl bg-red-500/10 border border-red-500/25 text-xs text-red-600 dark:text-red-400">
              {modelError}
            </div>
          )}

          {/* Active Download Progress Banner */}
          {isDownloadingModel && modelDownloadProgress && (
            <div className="p-3 rounded-xl bg-teal-500/10 border border-teal-600/35 dark:border-teal-400/35 space-y-2 animate-fade-in">
              <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                <span className="font-semibold text-teal-700 dark:text-teal-400 flex items-center gap-1.5">
                  <Loader2 className="w-3.5 h-3.5 animate-spin shrink-0" />
                  <span>Downloading {modelDownloadProgress.model_name}</span>
                </span>
                <div className="flex items-center gap-2 font-mono tabular-nums text-[11px]">
                  <span className="text-teal-700 dark:text-teal-400 font-semibold">
                    {modelDownloadProgress.speed_mbps.toFixed(1)} MB/s
                  </span>
                  <span className="text-yap-text-muted">
                    {(modelDownloadProgress.downloaded_bytes / (1024 * 1024)).toFixed(1)} /{' '}
                    {(modelDownloadProgress.total_bytes / (1024 * 1024)).toFixed(1)} MB
                  </span>
                  <span className="text-yap-text font-semibold">
                    {modelDownloadProgress.percent}%
                  </span>
                </div>
              </div>

              <div className="w-full h-2 bg-yap-card rounded-full overflow-hidden border border-yap-border">
                <div
                  className="h-full bg-teal-600 dark:bg-teal-400 rounded-full transition-all duration-150"
                  style={{
                    width: `${Math.max(0, Math.min(100, modelDownloadProgress.percent))}%`,
                  }}
                />
              </div>

              <div className="flex justify-end pt-0.5">
                <button
                  type="button"
                  onClick={() => void stateMachine.cancelModelDownload()}
                  className="inline-flex items-center gap-1 text-[11px] font-medium text-red-600 hover:text-red-700 dark:text-red-400 dark:hover:text-red-300 transition-colors cursor-pointer"
                >
                  <XCircle className="w-3.5 h-3.5" />
                  <span>Cancel Download</span>
                </button>
              </div>
            </div>
          )}

          {/* Speech Recognition Model Rows */}
          <div className="space-y-2">
            {models.map((model) => {
              const isCurrentActive = model.id === activeModelId;
              const modelFamily = (model.id.split('.')[0] ?? model.id).toLowerCase();
              const isThisDownloading = Boolean(
                isDownloadingModel &&
                  modelDownloadProgress &&
                  modelDownloadProgress.model_name.toLowerCase().includes(modelFamily)
              );

              return (
                <div
                  key={model.id}
                  className={`p-3 rounded-xl border transition-colors ${
                    isCurrentActive
                      ? 'bg-teal-500/10 border-teal-600/35 dark:border-teal-400/35'
                      : 'bg-yap-card border-yap-border'
                  }`}
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex flex-wrap items-center gap-2 min-w-0">
                      <span
                        className={`w-2 h-2 rounded-full shrink-0 ${
                          model.installed
                            ? 'bg-teal-600 dark:bg-teal-400'
                            : isThisDownloading
                            ? 'bg-teal-500 animate-pulse'
                            : 'bg-yap-text-dim'
                        }`}
                      />
                      <span className="text-xs font-semibold text-yap-text truncate">
                        {model.name.split('•')[0]?.trim() ?? model.name}
                      </span>
                      <span className="text-[10px] font-mono text-yap-text-dim">
                        {model.filename}
                      </span>
                      {model.id === 'large-v3-turbo-q5_0' && (
                        <span className="px-1.5 py-0.5 rounded-md bg-teal-500/10 text-teal-700 dark:text-teal-400 text-[10px] font-medium border border-teal-600/30 dark:border-teal-400/30">
                          Recommended
                        </span>
                      )}
                      <span className="text-[10px] font-mono tabular-nums text-yap-text-muted">
                        ({model.size_mb} MB)
                      </span>
                    </div>

                    {/* Status Badge */}
                    <div className="shrink-0">
                      {model.installed ? (
                        <span className="px-2 py-0.5 rounded-full bg-teal-500/10 text-teal-700 dark:text-teal-400 text-[10px] font-mono font-medium border border-teal-600/30 dark:border-teal-400/30">
                          Ready
                        </span>
                      ) : isThisDownloading ? (
                        <span className="px-2 py-0.5 rounded-full bg-teal-500/10 text-teal-700 dark:text-teal-400 text-[10px] font-mono font-medium border border-teal-600/30 dark:border-teal-400/30 animate-pulse">
                          Downloading...
                        </span>
                      ) : (
                        <span className="px-2 py-0.5 rounded-full bg-yap-input-bg text-yap-text-dim text-[10px] font-mono border border-yap-input-border">
                          Not installed
                        </span>
                      )}
                    </div>
                  </div>

                  <div className="flex items-center justify-between gap-2 mt-2 pt-2 border-t border-yap-border text-[11px]">
                    <span className="text-[11px] text-yap-text-muted font-mono tabular-nums">
                      {getModelProfileText(model)}
                    </span>

                    {/* Action buttons */}
                    <div className="flex items-center gap-1.5">
                      {model.installed ? (
                        <>
                          {!isCurrentActive ? (
                            <button
                              type="button"
                              onClick={() => {
                                setConfirmDeleteId(null);
                                stateMachine.setActiveModel(model.id);
                              }}
                              className="px-2.5 py-1 rounded-lg bg-yap-input-bg hover:bg-yap-card-hover text-yap-text text-[11px] font-medium border border-yap-input-border transition-colors cursor-pointer inline-flex items-center gap-1"
                            >
                              <Zap className="w-3 h-3 text-teal-700 dark:text-teal-400" />
                              <span>Switch Model</span>
                            </button>
                          ) : (
                            <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md bg-teal-500/10 text-teal-700 dark:text-teal-400 border border-teal-600/30 dark:border-teal-400/30 text-[10px] font-semibold">
                              <Check className="w-3 h-3" />
                              <span>Active</span>
                            </span>
                          )}

                          {confirmDeleteId === model.id ? (
                            <div className="flex items-center gap-1">
                              <button
                                type="button"
                                onClick={() => {
                                  void stateMachine.deleteModel(model.id);
                                  setConfirmDeleteId(null);
                                }}
                                className="px-2 py-0.5 rounded-md bg-red-600 hover:bg-red-700 text-white text-[10px] font-semibold cursor-pointer transition-colors"
                              >
                                Delete
                              </button>
                              <button
                                type="button"
                                onClick={() => setConfirmDeleteId(null)}
                                className="px-2 py-0.5 rounded-md bg-yap-input-bg hover:bg-yap-card-hover text-yap-text-muted border border-yap-input-border text-[10px] cursor-pointer transition-colors"
                              >
                                Cancel
                              </button>
                            </div>
                          ) : (
                            <button
                              type="button"
                              onClick={() => setConfirmDeleteId(model.id)}
                              disabled={isCurrentActive && installedCount <= 1}
                              aria-label={`Delete ${model.filename}`}
                              title="Delete model"
                              className="p-1 rounded-lg text-yap-text-dim hover:text-red-600 dark:hover:text-red-400 hover:bg-red-500/10 transition-colors cursor-pointer disabled:opacity-25 disabled:cursor-not-allowed"
                            >
                              <Trash2 className="w-3.5 h-3.5" />
                            </button>
                          )}
                        </>
                      ) : (
                        <button
                          type="button"
                          onClick={() => void stateMachine.startModelDownload(model.id)}
                          disabled={isDownloadingModel}
                          className="px-3 py-1 rounded-lg bg-teal-600 hover:bg-teal-700 text-white dark:bg-teal-400 dark:hover:bg-teal-300 dark:text-zinc-950 disabled:opacity-40 disabled:cursor-not-allowed text-[11px] font-semibold transition-colors cursor-pointer inline-flex items-center gap-1"
                        >
                          <Download className="w-3 h-3 stroke-[2.5]" />
                          <span>{isThisDownloading ? 'Downloading...' : 'Download'}</span>
                        </button>
                      )}
                    </div>
                  </div>
                </div>
              );
            })}
          </div>

          {/* Keyboard Shortcuts Summary Row */}
          <div className="pt-2 border-t border-yap-border flex flex-wrap items-center justify-between gap-2 text-[11px] text-yap-text-muted">
            <span className="inline-flex items-center gap-1.5">
              <kbd className="px-1.5 py-0.5 rounded-md bg-yap-card border border-yap-border border-b-2 font-mono text-[10px] font-medium text-yap-text shadow-sm">
                Caps Lock
              </kbd>
              <span className="font-mono tabular-nums">hold &gt;250ms</span>
            </span>
            <span className="inline-flex items-center gap-1.5">
              <kbd className="px-1.5 py-0.5 rounded-md bg-yap-card border border-yap-border border-b-2 font-mono text-[10px] font-medium text-yap-text shadow-sm">
                Esc
              </kbd>
              <span>cancel</span>
            </span>
            <span className="inline-flex items-center gap-1.5">
              <kbd className="px-1.5 py-0.5 rounded-md bg-yap-card border border-yap-border border-b-2 font-mono text-[10px] font-medium text-yap-text shadow-sm">
                F11
              </kbd>
              <span>fullscreen</span>
            </span>
          </div>
        </section>

        {/* Section 4: Software Updates */}
        <section className="rounded-xl bg-yap-input-bg border border-yap-input-border p-4 space-y-3">
          <div className="flex items-center justify-between gap-3 pb-2 border-b border-yap-border">
            <div className="flex items-center gap-2">
              <RefreshCw className="w-3.5 h-3.5 text-teal-700 dark:text-teal-400 shrink-0" />
              <h3 className="text-xs font-semibold text-yap-text">Software Updates</h3>
            </div>
            <span className="px-2 py-0.5 rounded-md bg-yap-card border border-yap-border text-[11px] font-mono tabular-nums text-yap-text-muted">
              v{appVersion}
            </span>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="min-w-0 flex-1">
              {updateStatus === 'idle' && (
                <p className="text-xs text-yap-text-muted">
                  Check GitHub Releases for the latest signed OTA update.
                </p>
              )}
              {updateStatus === 'checking' && (
                <p className="text-xs text-teal-700 dark:text-teal-400 flex items-center gap-1.5">
                  <Loader2 className="w-3.5 h-3.5 animate-spin shrink-0" />
                  <span>Checking for updates...</span>
                </p>
              )}
              {updateStatus === 'up_to_date' && (
                <p className="text-xs text-teal-700 dark:text-teal-400 flex items-center gap-1.5 font-medium">
                  <Check className="w-3.5 h-3.5 shrink-0" />
                  <span>You&apos;re on the latest version (v{appVersion}).</span>
                </p>
              )}
              {updateStatus === 'available' && availableUpdate && (
                <div className="space-y-1">
                  <p className="text-xs font-semibold text-teal-700 dark:text-teal-400">
                    Update available: v{availableUpdate.version}
                  </p>
                  {availableUpdate.body && (
                    <p className="text-[11px] text-yap-text-muted line-clamp-2">
                      {availableUpdate.body}
                    </p>
                  )}
                </div>
              )}
              {updateStatus === 'installing' && (
                <p className="text-xs text-teal-700 dark:text-teal-400 flex items-center gap-1.5 font-medium">
                  <Loader2 className="w-3.5 h-3.5 animate-spin shrink-0" />
                  <span>Downloading &amp; installing update... Yap will restart automatically.</span>
                </p>
              )}
              {updateStatus === 'error' && (
                <p className="text-xs text-red-600 dark:text-red-400">
                  {updateError ?? 'Unable to check for updates.'}
                </p>
              )}
            </div>

            <div className="flex items-center gap-2 shrink-0">
              {updateStatus === 'available' && (
                <button
                  type="button"
                  onClick={() => void handleInstallUpdate()}
                  className="px-3 py-1.5 rounded-lg bg-teal-600 hover:bg-teal-700 text-white dark:bg-teal-400 dark:hover:bg-teal-300 dark:text-zinc-950 text-[11px] font-semibold transition-colors cursor-pointer inline-flex items-center gap-1.5"
                >
                  <Download className="w-3 h-3 stroke-[2.5]" />
                  <span>Update &amp; Restart</span>
                </button>
              )}
              <button
                type="button"
                onClick={() => void handleCheckForUpdates()}
                disabled={updateStatus === 'checking' || updateStatus === 'installing'}
                className="px-3 py-1.5 rounded-lg bg-yap-card hover:bg-yap-card-hover text-yap-text text-[11px] font-medium border border-yap-border disabled:opacity-40 disabled:cursor-not-allowed transition-colors cursor-pointer inline-flex items-center gap-1.5"
              >
                <RefreshCw className={`w-3 h-3 ${updateStatus === 'checking' ? 'animate-spin' : ''}`} />
                <span>Check for Updates</span>
              </button>
            </div>
          </div>
        </section>

        {/* Footer */}
        <div className="flex justify-end pt-1">
          <button
            type="button"
            onClick={onClose}
            className="px-5 py-2 rounded-xl bg-yap-badge-bg hover:opacity-90 text-yap-badge-text text-xs font-semibold shadow-sm transition-opacity cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-teal-600/40 dark:focus-visible:ring-teal-400/40"
          >
            Done
          </button>
        </div>
      </div>
    </div>
  );
};
