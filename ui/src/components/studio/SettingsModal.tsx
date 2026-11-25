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
} from 'lucide-react';
import {
  HudStateMachine,
  DictationMode,
  YapSettings,
  HudContext,
} from '../../state/hudStateMachine';

interface SettingsModalProps {
  settings: YapSettings;
  mode: DictationMode;
  stateMachine: HudStateMachine;
  onClose: () => void;
  onOpenHub?: () => void;
}

export const SettingsModal: React.FC<SettingsModalProps> = ({
  settings,
  mode,
  stateMachine,
  onClose,
  onOpenHub,
}) => {
  const [context, setContext] = useState<HudContext>(stateMachine.getContext());
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  useEffect(() => {
    return stateMachine.subscribe(setContext);
  }, [stateMachine]);

  const { models, activeModelId, isDownloadingModel, modelDownloadProgress } = context;

  const triggerKeys = [
    'Caps Lock (Hold to Dictate)',
    'Right Alt (Hold to Dictate)',
    'F8 (Toggle Dictation)',
    'Double-Tap Left Ctrl',
  ];

  const audioDevices = [
    'Default Mic (Realtek High Definition)',
    'USB Condenser Microphone (Studio Pro)',
    'Headset Microphone (Bluetooth Audio)',
  ];

  const handleModeChange = (newMode: DictationMode) => {
    stateMachine.transition({ type: 'SET_MODE', mode: newMode });
  };

  const handleUpdateSetting = (partial: Partial<YapSettings>) => {
    stateMachine.transition({ type: 'UPDATE_SETTINGS', settings: partial });
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 backdrop-blur-sm p-4 animate-fade-in select-none">
      <div className="relative w-full max-w-lg max-h-[90vh] overflow-y-auto bg-yap-card border border-yap-border rounded-2xl p-6 sm:p-7 shadow-2xl space-y-5 transition-colors">
        {/* Header */}
        <div className="flex items-center justify-between pb-3.5 border-b border-yap-border">
          <div>
            <h2 className="text-base font-semibold text-yap-text tracking-tight">Yap Settings & Preferences</h2>
            <p className="text-xs text-yap-text-muted mt-0.5">Configure your local audio engine, triggers, and AI models</p>
          </div>
          <button
            onClick={onClose}
            className="p-1.5 rounded-lg bg-yap-card-hover hover:bg-yap-border text-yap-text-muted hover:text-yap-text border border-yap-border transition-colors cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Setting 1: Dictation Mode */}
        <div className="space-y-2">
          <label className="text-xs font-medium text-yap-text flex items-center gap-1.5">
            <Sparkles className="w-3.5 h-3.5 text-yap-text-muted" />
            <span>Default Dictation Mode</span>
          </label>
          <div className="grid grid-cols-2 gap-2">
            {(['AUTO_POLISH', 'RAW', 'CODE', 'FORMAL'] as DictationMode[]).map((m) => (
              <button
                key={m}
                onClick={() => handleModeChange(m)}
                className={`flex items-center justify-between p-2.5 rounded-xl text-xs font-medium transition-all cursor-pointer ${
                  mode === m
                    ? 'bg-yap-badge-bg text-yap-badge-text border border-yap-badge-bg shadow-sm'
                    : 'bg-yap-card-hover hover:bg-yap-border text-yap-text-muted border border-yap-border'
                }`}
              >
                <span>{m.replace('_', ' ')}</span>
                {mode === m && <Check className="w-3.5 h-3.5 text-yap-badge-text" />}
              </button>
            ))}
          </div>
        </div>

        {/* Setting 2: Trigger Hotkey */}
        <div className="space-y-2">
          <label className="text-xs font-medium text-yap-text flex items-center gap-1.5">
            <Keyboard className="w-3.5 h-3.5 text-yap-text-muted" />
            <span>Activation Trigger Key</span>
          </label>
          <select
            value={settings.hotkey}
            onChange={(e) => handleUpdateSetting({ hotkey: e.target.value })}
            className="w-full px-3 py-2 rounded-xl bg-yap-input-bg border border-yap-input-border text-xs text-yap-text focus:outline-none focus:border-yap-border cursor-pointer transition-colors"
          >
            {triggerKeys.map((k) => (
              <option key={k} value={k}>
                {k}
              </option>
            ))}
          </select>
        </div>

        {/* Setting 3: Audio Input Device */}
        <div className="space-y-2">
          <label className="text-xs font-medium text-yap-text flex items-center gap-1.5">
            <Mic className="w-3.5 h-3.5 text-yap-text-muted" />
            <span>Audio Input Device</span>
          </label>
          <select
            value={settings.audioDevice}
            onChange={(e) => handleUpdateSetting({ audioDevice: e.target.value })}
            className="w-full px-3 py-2 rounded-xl bg-yap-input-bg border border-yap-input-border text-xs text-yap-text focus:outline-none focus:border-yap-border cursor-pointer transition-colors"
          >
            {audioDevices.map((d) => (
              <option key={d} value={d}>
                {d}
              </option>
            ))}
          </select>
        </div>

        {/* Setting 4: Real-time Model Management Card (Requirement 4) */}
        <div className="space-y-3 pt-1 border-t border-yap-border">
          <div className="flex items-center justify-between">
            <label className="text-xs font-semibold text-yap-text flex items-center gap-1.5">
              <Cpu className="w-3.5 h-3.5 text-sky-400" />
              <span>Offline Speech Recognition Models</span>
            </label>
            <div className="flex items-center gap-2">
              <span className="text-[10px] font-mono text-yap-text-muted">
                {models.filter((m) => m.installed).length} of {models.length} Installed
              </span>
              {onOpenHub && (
                <button
                  onClick={() => {
                    onClose();
                    onOpenHub();
                  }}
                  className="px-2 py-0.5 rounded-md bg-zinc-800 hover:bg-zinc-700 text-sky-400 text-[10px] font-medium transition-colors cursor-pointer border border-zinc-700"
                >
                  Full Hub ↗
                </button>
              )}
            </div>
          </div>

          {/* Live Progress Bar when downloading */}
          {isDownloadingModel && modelDownloadProgress && (
            <div className="p-3 rounded-xl bg-amber-500/10 border border-amber-500/30 space-y-2 animate-fade-in">
              <div className="flex items-center justify-between text-xs">
                <span className="font-semibold text-amber-300 flex items-center gap-1.5">
                  <Loader2 className="w-3 h-3 animate-spin" />
                  <span>Downloading {modelDownloadProgress.model_name}</span>
                </span>
                <div className="flex items-center gap-2 font-mono text-[10px]">
                  <span className="text-sky-400 font-bold">{modelDownloadProgress.speed_mbps.toFixed(1)} MB/s</span>
                  <span className="text-yap-text-muted">
                    {(modelDownloadProgress.downloaded_bytes / (1024 * 1024)).toFixed(1)} / {(modelDownloadProgress.total_bytes / (1024 * 1024)).toFixed(1)} MB
                  </span>
                  <span className="text-amber-400 font-bold">{modelDownloadProgress.percent}%</span>
                </div>
              </div>

              {/* Progress Bar */}
              <div className="w-full h-2 bg-black/60 rounded-full overflow-hidden border border-white/5 relative">
                <div
                  className="h-full bg-gradient-to-r from-amber-500 via-orange-400 to-amber-300 rounded-full transition-all duration-150 relative overflow-hidden"
                  style={{ width: `${modelDownloadProgress.percent}%` }}
                >
                  <div className="absolute inset-0 bg-white/20 animate-pulse" />
                </div>
              </div>

              <div className="flex justify-end pt-0.5">
                <button
                  onClick={() => stateMachine.cancelModelDownload()}
                  className="flex items-center gap-1 text-[10px] text-red-400 hover:text-red-300 cursor-pointer"
                >
                  <XCircle className="w-3 h-3" />
                  <span>Cancel Download</span>
                </button>
              </div>
            </div>
          )}

          {/* Model Selector and Cards List */}
          <div className="space-y-2">
            {models.map((model) => {
              const isCurrentActive = model.id === activeModelId;
              const isThisDownloading =
                isDownloadingModel &&
                modelDownloadProgress &&
                modelDownloadProgress.model_name.toLowerCase().includes(model.id.split('.')[0]);

              return (
                <div
                  key={model.id}
                  className={`p-3 rounded-xl border transition-all ${
                    isCurrentActive
                      ? 'bg-yap-card-hover border-sky-500/40'
                      : 'bg-yap-input-bg border-yap-input-border'
                  }`}
                >
                  <div className="flex items-center justify-between">
                    <div className="flex items-center gap-2">
                      <div
                        className={`w-2 h-2 rounded-full ${
                          model.installed ? 'bg-emerald-400' : 'bg-zinc-600'
                        }`}
                      />
                      <span className="text-xs font-semibold text-yap-text">
                        {model.name.split('•')[0].trim()}
                      </span>
                      {model.id === 'base.en' && (
                        <span className="px-1.5 py-0.2 rounded-md bg-amber-500/20 text-amber-300 text-[9px] font-medium border border-amber-500/30">
                          Recommended
                        </span>
                      )}
                      <span className="text-[10px] font-mono text-yap-text-muted">
                        ({model.size_mb} MB)
                      </span>
                    </div>

                    {/* Installed Status Badge */}
                    <div className="flex items-center gap-2">
                      {model.installed ? (
                        <span className="px-2 py-0.5 rounded-full bg-emerald-500/15 text-emerald-400 text-[10px] font-mono font-medium border border-emerald-500/25">
                          Ready
                        </span>
                      ) : isThisDownloading ? (
                        <span className="px-2 py-0.5 rounded-full bg-amber-500/15 text-amber-300 text-[10px] font-mono font-medium border border-amber-500/25 animate-pulse">
                          Downloading...
                        </span>
                      ) : (
                        <span className="px-2 py-0.5 rounded-full bg-zinc-800 text-zinc-500 text-[10px] font-mono">
                          Not Installed
                        </span>
                      )}
                    </div>
                  </div>

                  <div className="flex items-center justify-between mt-2 pt-2 border-t border-yap-border text-[11px]">
                    <span className="text-[10px] text-yap-text-muted font-mono">
                      {model.id === 'tiny.en'
                        ? '~45ms • Ultra-Fast'
                        : model.id === 'base.en'
                        ? '~75ms • Balanced'
                        : '~140ms • High-Precision'}
                    </span>

                    {/* Action buttons */}
                    <div className="flex items-center gap-1.5">
                      {model.installed ? (
                        <>
                          {!isCurrentActive ? (
                            <button
                              onClick={() => stateMachine.setActiveModel(model.id)}
                              className="px-2.5 py-1 rounded-lg bg-zinc-800 hover:bg-zinc-700 text-zinc-200 text-[11px] font-medium border border-zinc-700 transition-colors cursor-pointer flex items-center gap-1"
                            >
                              <Zap className="w-2.5 h-2.5 text-amber-400" />
                              <span>Switch Model</span>
                            </button>
                          ) : (
                            <span className="px-2 py-0.5 rounded-md bg-sky-500/15 text-sky-400 text-[10px] font-semibold">
                              ✓ Active
                            </span>
                          )}

                          {confirmDeleteId === model.id ? (
                            <div className="flex items-center gap-1">
                              <button
                                onClick={() => {
                                  stateMachine.deleteModel(model.id);
                                  setConfirmDeleteId(null);
                                }}
                                className="px-2 py-0.5 rounded-md bg-red-600 text-white text-[10px] font-bold cursor-pointer"
                              >
                                Delete
                              </button>
                              <button
                                onClick={() => setConfirmDeleteId(null)}
                                className="px-1.5 py-0.5 rounded-md bg-zinc-800 text-zinc-400 text-[10px] cursor-pointer"
                              >
                                Cancel
                              </button>
                            </div>
                          ) : (
                            <button
                              onClick={() => setConfirmDeleteId(model.id)}
                              disabled={isCurrentActive && models.filter((m) => m.installed).length <= 1}
                              className="p-1 rounded-lg text-zinc-500 hover:text-red-400 hover:bg-red-500/10 transition-colors cursor-pointer disabled:opacity-20 disabled:cursor-not-allowed"
                              title="Delete Model"
                            >
                              <Trash2 className="w-3 h-3" />
                            </button>
                          )}
                        </>
                      ) : (
                        <button
                          onClick={() => stateMachine.startModelDownload(model.id)}
                          disabled={isDownloadingModel}
                          className="px-3 py-1 rounded-lg bg-amber-500 hover:bg-amber-400 disabled:opacity-40 text-black text-[11px] font-semibold transition-all cursor-pointer flex items-center gap-1"
                        >
                          <Download className="w-3 h-3 stroke-[2.5]" />
                          <span>Download Model</span>
                        </button>
                      )}
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        </div>

        {/* Setting 5: Toggles */}
        <div className="space-y-3 pt-2 border-t border-yap-border">
          <div className="flex items-center justify-between">
            <div className="flex flex-col">
              <span className="text-xs font-medium text-yap-text">Auto-Paste into Target Window</span>
              <span className="text-[11px] text-yap-text-dim">Injects text directly into active foreground application</span>
            </div>
            <input
              type="checkbox"
              checked={settings.autoPaste}
              onChange={(e) => handleUpdateSetting({ autoPaste: e.target.checked })}
              className="w-4 h-4 accent-yap-badge-bg rounded cursor-pointer"
            />
          </div>

          <div className="flex items-center justify-between">
            <div className="flex flex-col">
              <span className="text-xs font-medium text-yap-text">Audio Chimes Feedback</span>
              <span className="text-[11px] text-yap-text-dim">Play subtle auditory cues on start, end, and paste</span>
            </div>
            <input
              type="checkbox"
              checked={settings.soundEffects}
              onChange={(e) => handleUpdateSetting({ soundEffects: e.target.checked })}
              className="w-4 h-4 accent-yap-badge-bg rounded cursor-pointer"
            />
          </div>

          <div className="flex items-center justify-between">
            <div className="flex flex-col">
              <span className="text-xs font-medium text-yap-text">Launch on Startup</span>
              <span className="text-[11px] text-yap-text-dim">Automatically start Yap in the background when you sign in</span>
            </div>
            <input
              type="checkbox"
              checked={Boolean(settings.launchOnStartup)}
              onChange={(e) => handleUpdateSetting({ launchOnStartup: e.target.checked })}
              className="w-4 h-4 accent-yap-badge-bg rounded cursor-pointer"
            />
          </div>

          <div className="flex items-center justify-between">
            <div className="flex flex-col">
              <span className="text-xs font-medium text-yap-text">Zero Retention (Ephemeral Mode)</span>
              <span className="text-[11px] text-yap-text-dim">Never persist dictated transcripts to local disk history</span>
            </div>
            <input
              type="checkbox"
              checked={Boolean(settings.zeroRetention)}
              onChange={(e) => handleUpdateSetting({ zeroRetention: e.target.checked })}
              className="w-4 h-4 accent-yap-badge-bg rounded cursor-pointer"
            />
          </div>

          <div className="flex items-center justify-between gap-4">
            <div className="flex flex-col">
              <span className="text-xs font-medium text-yap-text">History Retention</span>
              <span className="text-[11px] text-yap-text-dim">Automatically prune transcripts older than selected days</span>
            </div>
            <select
              value={settings.retentionDays ?? 0}
              disabled={Boolean(settings.zeroRetention)}
              onChange={(e) => handleUpdateSetting({ retentionDays: Number(e.target.value) })}
              className="px-2.5 py-1.5 rounded-xl bg-yap-input-bg border border-yap-input-border text-xs text-yap-text focus:outline-none focus:border-yap-border cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed transition-colors"
            >
              <option value={0}>Indefinite</option>
              <option value={7}>7 days</option>
              <option value={30}>30 days</option>
              <option value={90}>90 days</option>
            </select>
          </div>
        </div>

        {/* Footer */}
        <div className="flex justify-end pt-2">
          <button
            onClick={onClose}
            className="px-5 py-2 rounded-xl bg-yap-badge-bg hover:opacity-90 text-yap-badge-text text-xs font-semibold shadow-sm transition-colors cursor-pointer"
          >
            Done
          </button>
        </div>
      </div>
    </div>
  );
};
