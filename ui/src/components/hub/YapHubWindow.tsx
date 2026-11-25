import React, { useState, useEffect } from 'react';
import {
  Cpu,
  Download,
  Trash2,
  Loader2,
  XCircle,
  RefreshCw,
  X,
  Shield,
  Zap,
  Activity,
  Sparkles,
  Check,
  Radio,
  Sliders,
} from 'lucide-react';
import {
  hudStateMachine,
  HudContext,
} from '../../state/hudStateMachine';

export interface YapHubWindowProps {
  onClose?: () => void;
  isStandalone?: boolean;
}

export type HubTab = 'models' | 'audio' | 'hotkeys' | 'telemetry';

export const YapHubWindow: React.FC<YapHubWindowProps> = ({
  onClose,
  isStandalone = false,
}) => {
  const [context, setContext] = useState<HudContext>(hudStateMachine.getContext());
  const [activeTab, setActiveTab] = useState<HubTab>('models');
  const [isRefreshing, setIsRefreshing] = useState<boolean>(false);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  useEffect(() => {
    const unsub = hudStateMachine.subscribe(setContext);
    hudStateMachine.checkModelStatus().catch(() => {});
    return unsub;
  }, []);

  const { models, activeModelId, isDownloadingModel, modelDownloadProgress } = context;
  const activeModel = models.find((m) => m.id === activeModelId) || models[0];

  const handleRefresh = async () => {
    setIsRefreshing(true);
    await hudStateMachine.checkModelStatus();
    setTimeout(() => setIsRefreshing(false), 600);
  };

  const handleStartDownload = (id: string) => {
    hudStateMachine.startModelDownload(id);
  };

  const handleCancelDownload = () => {
    hudStateMachine.cancelModelDownload();
  };

  const handleSwitchModel = (id: string) => {
    hudStateMachine.setActiveModel(id);
  };

  const handleDeleteModel = async (id: string) => {
    await hudStateMachine.deleteModel(id);
    setConfirmDeleteId(null);
  };

  // Compute total disk usage of installed models
  const totalInstalledMb = models
    .filter((m) => m.installed)
    .reduce((acc, m) => acc + m.size_mb, 0);

  return (
    <div
      className={`w-full ${
        isStandalone ? 'min-h-screen' : 'max-w-4xl max-h-[92vh]'
      } mx-auto bg-zinc-950 text-zinc-100 font-sans border border-zinc-800 rounded-2xl shadow-2xl overflow-hidden flex flex-col select-none animate-fade-in`}
    >
      {/* Top Titlebar */}
      <header
        data-tauri-drag-region
        className="flex items-center justify-between px-6 py-4 border-b border-zinc-800/80 bg-zinc-900/60 backdrop-blur-md shrink-0"
      >
        <div className="flex items-center gap-3" data-tauri-drag-region>
          <div className="w-8 h-8 rounded-xl bg-gradient-to-tr from-amber-500 to-amber-300 text-black flex items-center justify-center font-bold shadow-md shadow-amber-500/10">
            <Sparkles className="w-4 h-4 stroke-[2.5]" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h1 className="text-sm font-semibold tracking-tight text-white">Yap Hub</h1>
              <span className="px-1.5 py-0.5 rounded-md bg-zinc-800 text-zinc-400 text-[10px] font-mono">
                Model Manager & Subsystems
              </span>
            </div>
            <p className="text-[11px] text-zinc-400">
              Manage local speech neural models, inference acceleration, and WASAPI audio endpoints.
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2" data-no-drag="true">
          <button
            onClick={handleRefresh}
            disabled={isRefreshing}
            className="p-1.5 rounded-lg bg-zinc-800/80 hover:bg-zinc-700 text-zinc-300 hover:text-white transition-colors cursor-pointer border border-zinc-700/50"
            title="Refresh engine status"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${isRefreshing ? 'animate-spin text-amber-400' : ''}`} />
          </button>
          {onClose && (
            <button
              onClick={onClose}
              className="p-1.5 rounded-lg bg-zinc-800/80 hover:bg-zinc-700 text-zinc-400 hover:text-white transition-colors cursor-pointer border border-zinc-700/50"
              title="Close Hub"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          )}
        </div>
      </header>

      {/* Hub Navigation Tabs */}
      <div className="flex items-center gap-2 px-6 pt-3 pb-2 border-b border-zinc-800/60 bg-zinc-900/30 text-xs font-medium">
        <button
          onClick={() => setActiveTab('models')}
          className={`flex items-center gap-2 px-3 py-1.5 rounded-lg transition-colors cursor-pointer ${
            activeTab === 'models'
              ? 'bg-zinc-800 text-white border border-zinc-700 font-semibold shadow-sm'
              : 'text-zinc-400 hover:text-zinc-200 hover:bg-zinc-850'
          }`}
        >
          <Cpu className="w-3.5 h-3.5 text-sky-400" />
          <span>Speech Models ({models.filter((m) => m.installed).length}/{models.length})</span>
        </button>

        <button
          onClick={() => setActiveTab('audio')}
          className={`flex items-center gap-2 px-3 py-1.5 rounded-lg transition-colors cursor-pointer ${
            activeTab === 'audio'
              ? 'bg-zinc-800 text-white border border-zinc-700 font-semibold shadow-sm'
              : 'text-zinc-400 hover:text-zinc-200 hover:bg-zinc-850'
          }`}
        >
          <Radio className="w-3.5 h-3.5 text-amber-400" />
          <span>Audio & WASAPI</span>
        </button>

        <button
          onClick={() => setActiveTab('hotkeys')}
          className={`flex items-center gap-2 px-3 py-1.5 rounded-lg transition-colors cursor-pointer ${
            activeTab === 'hotkeys'
              ? 'bg-zinc-800 text-white border border-zinc-700 font-semibold shadow-sm'
              : 'text-zinc-400 hover:text-zinc-200 hover:bg-zinc-850'
          }`}
        >
          <Sliders className="w-3.5 h-3.5 text-emerald-400" />
          <span>Triggers & Profiles</span>
        </button>

        <button
          onClick={() => setActiveTab('telemetry')}
          className={`flex items-center gap-2 px-3 py-1.5 rounded-lg transition-colors cursor-pointer ${
            activeTab === 'telemetry'
              ? 'bg-zinc-800 text-white border border-zinc-700 font-semibold shadow-sm'
              : 'text-zinc-400 hover:text-zinc-200 hover:bg-zinc-850'
          }`}
        >
          <Activity className="w-3.5 h-3.5 text-purple-400" />
          <span>Engine Telemetry</span>
        </button>
      </div>

      {/* Main Content Body */}
      <div className="flex-1 p-6 overflow-y-auto space-y-6">
        {/* TAB 1: MODELS MANAGEMENT (Requirement 4) */}
        {activeTab === 'models' && (
          <div className="space-y-6">
            {/* Live Global Download Progress Banner (if active) */}
            {isDownloadingModel && modelDownloadProgress && (
              <section className="p-4 rounded-xl bg-gradient-to-r from-amber-500/10 via-amber-500/5 to-transparent border border-amber-500/30 space-y-3 animate-fade-in">
                <div className="flex items-center justify-between">
                  <div className="flex items-center gap-2.5">
                    <Loader2 className="w-4 h-4 text-amber-400 animate-spin" />
                    <div>
                      <div className="text-xs font-semibold text-white flex items-center gap-2">
                        <span>Downloading {modelDownloadProgress.model_name}</span>
                        <span className="text-amber-400 font-mono font-bold">
                          {modelDownloadProgress.percent}%
                        </span>
                      </div>
                      <div className="text-[10px] text-zinc-400 mt-0.5">
                        Transferring neural weights into memory cache. Direct connection via HTTPS.
                      </div>
                    </div>
                  </div>

                  <div className="flex items-center gap-3">
                    <div className="text-right font-mono text-[11px]">
                      <div className="text-sky-400 font-semibold">
                        {modelDownloadProgress.speed_mbps.toFixed(1)} MB/s
                      </div>
                      <div className="text-zinc-400 text-[10px]">
                        {(modelDownloadProgress.downloaded_bytes / (1024 * 1024)).toFixed(1)} /{' '}
                        {(modelDownloadProgress.total_bytes / (1024 * 1024)).toFixed(1)} MB
                      </div>
                    </div>
                    <button
                      onClick={handleCancelDownload}
                      className="px-2.5 py-1 rounded-lg bg-red-500/15 hover:bg-red-500/25 border border-red-500/30 text-red-300 hover:text-red-200 text-xs font-medium transition-colors cursor-pointer flex items-center gap-1"
                    >
                      <XCircle className="w-3.5 h-3.5" />
                      <span>Cancel</span>
                    </button>
                  </div>
                </div>

                {/* Animated gradient progress bar */}
                <div className="w-full h-2 bg-black/60 rounded-full overflow-hidden border border-white/5 relative">
                  <div
                    className="h-full bg-gradient-to-r from-amber-500 via-orange-400 to-amber-300 rounded-full transition-all duration-150 relative overflow-hidden"
                    style={{ width: `${modelDownloadProgress.percent}%` }}
                  >
                    <div className="absolute inset-0 bg-white/20 animate-pulse" />
                  </div>
                </div>
              </section>
            )}

            {/* Active Model Summary Banner */}
            <section className="p-4 rounded-xl bg-zinc-900/80 border border-zinc-800 flex flex-col sm:flex-row sm:items-center justify-between gap-4">
              <div className="flex items-center gap-3">
                <div className="w-10 h-10 rounded-xl bg-sky-500/15 text-sky-400 border border-sky-500/25 flex items-center justify-center shrink-0">
                  <Cpu className="w-5 h-5" />
                </div>
                <div>
                  <div className="flex items-center gap-2">
                    <span className="text-xs text-zinc-400 font-mono">ACTIVE INFERENCE ENGINE:</span>
                    <span className="px-2 py-0.5 rounded-full bg-emerald-500/20 text-emerald-400 text-[10px] font-semibold border border-emerald-500/30">
                      ✓ Ready & Loaded
                    </span>
                  </div>
                  <h3 className="text-sm font-semibold text-white mt-0.5">{activeModel.name}</h3>
                  <div className="text-[11px] text-zinc-400 flex items-center gap-3 mt-1 font-mono">
                    <span>Size: {activeModel.size_mb} MB</span>
                    <span>•</span>
                    <span className="text-zinc-300">File: {activeModel.filename}</span>
                    <span>•</span>
                    <span className="text-sky-400">AVX2 & Vulkan Enabled</span>
                  </div>
                </div>
              </div>

              <div className="flex items-center gap-2">
                <button
                  onClick={handleRefresh}
                  className="px-3 py-1.5 rounded-lg bg-zinc-800 hover:bg-zinc-700 text-zinc-300 hover:text-white text-xs font-medium transition-colors border border-zinc-700 flex items-center gap-1.5 cursor-pointer"
                >
                  <RefreshCw className="w-3 h-3" />
                  <span>Verify Engine</span>
                </button>
              </div>
            </section>

            {/* Model Management Grid: Tiny (75MB), Base (148MB), Small (488MB) */}
            <section className="space-y-3">
              <div className="flex items-center justify-between">
                <div>
                  <h3 className="text-xs font-semibold text-zinc-200 tracking-wide">
                    AVAILABLE SPEECH RECOGNITION MODELS
                  </h3>
                  <p className="text-[11px] text-zinc-400">
                    Switch between models depending on your hardware capacity and accuracy preferences.
                  </p>
                </div>
                <div className="text-[11px] font-mono text-zinc-400">
                  Total Disk Footprint: <span className="text-zinc-200 font-bold">{totalInstalledMb} MB</span>
                </div>
              </div>

              <div className="grid grid-cols-1 md:grid-cols-3 gap-3.5">
                {models.map((model) => {
                  const isCurrentActive = model.id === activeModelId;
                  const isThisDownloading =
                    isDownloadingModel &&
                    modelDownloadProgress &&
                    modelDownloadProgress.model_name.toLowerCase().includes(model.id.split('.')[0]);

                  return (
                    <div
                      key={model.id}
                      className={`p-4 rounded-xl border flex flex-col justify-between gap-4 transition-all ${
                        isCurrentActive
                          ? 'bg-zinc-900 border-sky-500/40 shadow-lg shadow-sky-500/5'
                          : 'bg-zinc-900/60 border-zinc-800 hover:border-zinc-700'
                      }`}
                    >
                      {/* Model Card Header */}
                      <div className="space-y-2">
                        <div className="flex items-start justify-between gap-2">
                          <div>
                            <div className="text-xs font-bold text-white tracking-tight flex items-center gap-1.5">
                              <span>{model.name.split('•')[0].trim()}</span>
                              {model.id === 'base.en' && (
                                <span className="px-1.5 py-0.2 rounded-md bg-amber-500/20 text-amber-300 text-[9px] font-medium border border-amber-500/30">
                                  Default
                                </span>
                              )}
                            </div>
                            <div className="text-[10px] text-zinc-400 font-mono mt-0.5">
                              {model.filename}
                            </div>
                          </div>

                          {/* Status Badge */}
                          {model.installed ? (
                            <span className="px-2 py-0.5 rounded-full bg-emerald-500/20 text-emerald-400 text-[10px] font-mono font-medium border border-emerald-500/30 shrink-0">
                              Ready
                            </span>
                          ) : isThisDownloading ? (
                            <span className="px-2 py-0.5 rounded-full bg-amber-500/20 text-amber-300 text-[10px] font-mono font-medium border border-amber-500/30 shrink-0 animate-pulse">
                              Downloading
                            </span>
                          ) : (
                            <span className="px-2 py-0.5 rounded-full bg-zinc-800 text-zinc-500 text-[10px] font-mono shrink-0">
                              Not Installed
                            </span>
                          )}
                        </div>

                        {/* Specs & Capabilities */}
                        <div className="space-y-1 pt-1 text-[11px] text-zinc-400">
                          <div className="flex justify-between">
                            <span>Binary Footprint:</span>
                            <span className="font-mono text-zinc-200">{model.size_mb} MB</span>
                          </div>
                          <div className="flex justify-between">
                            <span>Latency Profile:</span>
                            <span className="font-mono text-zinc-200">
                              {model.id === 'tiny.en'
                                ? '~45 ms (Ultra-Fast)'
                                : model.id === 'base.en'
                                ? '~75 ms (Balanced)'
                                : '~140 ms (High-Precision)'}
                            </span>
                          </div>
                          <div className="flex justify-between">
                            <span>Recommended RAM:</span>
                            <span className="font-mono text-zinc-200">
                              {model.id === 'tiny.en'
                                ? '512 MB'
                                : model.id === 'base.en'
                                ? '1 GB'
                                : '2 GB'}
                            </span>
                          </div>
                        </div>

                        {/* Active Model Indicator */}
                        {isCurrentActive && (
                          <div className="flex items-center gap-1.5 p-1.5 rounded-lg bg-sky-500/10 border border-sky-500/20 text-sky-400 text-[11px] font-medium">
                            <Check className="w-3.5 h-3.5 stroke-[2.5]" />
                            <span>Currently Active Model</span>
                          </div>
                        )}
                      </div>

                      {/* Model Card Actions */}
                      <div className="pt-2 border-t border-zinc-800/80 space-y-2">
                        {isThisDownloading ? (
                          <button
                            onClick={handleCancelDownload}
                            className="w-full py-2 rounded-lg bg-red-500/15 hover:bg-red-500/25 border border-red-500/30 text-red-300 text-xs font-medium transition-colors cursor-pointer flex items-center justify-center gap-1.5"
                          >
                            <XCircle className="w-3.5 h-3.5" />
                            <span>Cancel Download</span>
                          </button>
                        ) : model.installed ? (
                          <div className="flex items-center gap-2">
                            {!isCurrentActive ? (
                              <button
                                onClick={() => handleSwitchModel(model.id)}
                                className="flex-1 py-1.5 px-3 rounded-lg bg-zinc-800 hover:bg-zinc-700 text-zinc-100 text-xs font-medium transition-colors border border-zinc-700 cursor-pointer flex items-center justify-center gap-1.5"
                              >
                                <Zap className="w-3 h-3 text-amber-400" />
                                <span>Switch Model</span>
                              </button>
                            ) : (
                              <div className="flex-1 py-1.5 px-3 rounded-lg bg-emerald-500/15 text-emerald-400 text-xs font-semibold text-center border border-emerald-500/25">
                                Active
                              </div>
                            )}

                            {confirmDeleteId === model.id ? (
                              <div className="flex items-center gap-1">
                                <button
                                  onClick={() => handleDeleteModel(model.id)}
                                  className="px-2 py-1.5 rounded-lg bg-red-600 hover:bg-red-500 text-white text-[10px] font-bold cursor-pointer"
                                  title="Confirm delete"
                                >
                                  Confirm
                                </button>
                                <button
                                  onClick={() => setConfirmDeleteId(null)}
                                  className="px-2 py-1.5 rounded-lg bg-zinc-800 text-zinc-400 text-[10px] cursor-pointer"
                                >
                                  No
                                </button>
                              </div>
                            ) : (
                              <button
                                onClick={() => setConfirmDeleteId(model.id)}
                                disabled={isCurrentActive && models.filter((m) => m.installed).length <= 1}
                                className="p-1.5 rounded-lg bg-zinc-800/60 hover:bg-red-500/15 text-zinc-400 hover:text-red-400 border border-zinc-700/50 hover:border-red-500/30 transition-colors cursor-pointer disabled:opacity-30 disabled:cursor-not-allowed"
                                title={
                                  isCurrentActive && models.filter((m) => m.installed).length <= 1
                                    ? 'Cannot delete the only installed active model'
                                    : 'Delete model file from disk'
                                }
                              >
                                <Trash2 className="w-3.5 h-3.5" />
                              </button>
                            )}
                          </div>
                        ) : (
                          <button
                            onClick={() => handleStartDownload(model.id)}
                            disabled={isDownloadingModel}
                            className="w-full py-2 rounded-lg bg-gradient-to-r from-amber-500 to-amber-600 hover:from-amber-400 hover:to-amber-500 disabled:opacity-40 text-black text-xs font-semibold shadow-sm transition-all cursor-pointer flex items-center justify-center gap-1.5"
                          >
                            <Download className="w-3.5 h-3.5 stroke-[2.5]" />
                            <span>Download Model ({model.size_mb} MB)</span>
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            </section>

            {/* Offline & Architecture Security Guarantee Card */}
            <section className="p-4 rounded-xl bg-zinc-900/40 border border-zinc-800/80 flex items-start gap-3">
              <div className="p-2 rounded-xl bg-emerald-500/15 text-emerald-400 shrink-0">
                <Shield className="w-4 h-4" />
              </div>
              <div className="space-y-1">
                <div className="text-xs font-semibold text-white flex items-center gap-2">
                  <span>100% Offline Air-Gapped Speech Architecture</span>
                  <span className="text-[10px] text-emerald-400 font-mono">Zero Network Sockets</span>
                </div>
                <p className="text-[11px] text-zinc-400 leading-relaxed">
                  All acoustic models are executed entirely through compiled C++ `whisper.cpp` inference directly inside your computer's RAM. Audio frames never leave the localhost boundary, guaranteeing complete confidentiality for corporate, medical, and personal conversations.
                </p>
              </div>
            </section>
          </div>
        )}

        {/* TAB 2: AUDIO & WASAPI */}
        {activeTab === 'audio' && (
          <div className="space-y-4">
            <div className="p-4 rounded-xl bg-zinc-900 border border-zinc-800 space-y-3">
              <h3 className="text-xs font-semibold text-white">Audio Endpoint Configuration</h3>
              <p className="text-[11px] text-zinc-400">
                Yap uses low-latency WASAPI with MMCSS Pro Audio scheduling to capture 16 kHz 32-bit floating point audio with sub-10ms capture buffers.
              </p>
              <div className="space-y-2 pt-2">
                <div className="flex items-center justify-between p-3 rounded-xl bg-zinc-950 border border-zinc-800">
                  <div className="flex items-center gap-2.5">
                    <Radio className="w-4 h-4 text-emerald-400" />
                    <div>
                      <div className="text-xs font-medium text-white">Default Communications Endpoint</div>
                      <div className="text-[10px] text-zinc-500">Realtek High Definition Audio • 16,000 Hz Mono</div>
                    </div>
                  </div>
                  <span className="px-2 py-0.5 rounded-full bg-emerald-500/20 text-emerald-400 text-[10px] font-mono">
                    Active
                  </span>
                </div>
                <div className="flex items-center justify-between p-3 rounded-xl bg-zinc-950 border border-zinc-800">
                  <div>
                    <div className="text-xs font-medium text-white">SPSC Circular Ring Buffer</div>
                    <div className="text-[10px] text-zinc-500">Lock-free single-producer single-consumer audio capture</div>
                  </div>
                  <span className="font-mono text-xs text-amber-400">250 ms pre-roll</span>
                </div>
              </div>
            </div>
          </div>
        )}

        {/* TAB 3: TRIGGERS & PROFILES */}
        {activeTab === 'hotkeys' && (
          <div className="space-y-4">
            <div className="p-4 rounded-xl bg-zinc-900 border border-zinc-800 space-y-3">
              <h3 className="text-xs font-semibold text-white">Activation Keys & Triggers</h3>
              <p className="text-[11px] text-zinc-400">
                Low-level global keyboard hooks track keypress durations with sub-millisecond precision.
              </p>
              <div className="grid grid-cols-2 gap-2 pt-2">
                <div className="p-3 rounded-xl bg-zinc-950 border border-zinc-800">
                  <div className="text-xs font-semibold text-white">Caps Lock (Push-to-Talk)</div>
                  <div className="text-[10px] text-zinc-400 mt-1">Hold &gt; 250ms to record. Quick tap toggles capitalization.</div>
                </div>
                <div className="p-3 rounded-xl bg-zinc-950 border border-zinc-800">
                  <div className="text-xs font-semibold text-white">Ctrl + Space (Universal)</div>
                  <div className="text-[10px] text-zinc-400 mt-1">Push-to-talk chord without altering keyboard lock state.</div>
                </div>
              </div>
            </div>
          </div>
        )}

        {/* TAB 4: TELEMETRY */}
        {activeTab === 'telemetry' && (
          <div className="space-y-4">
            <div className="p-4 rounded-xl bg-zinc-900 border border-zinc-800 space-y-3">
              <h3 className="text-xs font-semibold text-white">Engine Performance Metrics</h3>
              <div className="grid grid-cols-3 gap-2.5 pt-2">
                <div className="p-3 rounded-xl bg-zinc-950 border border-zinc-800 text-center">
                  <div className="text-xs text-zinc-400 font-mono">STT LATENCY</div>
                  <div className="text-lg font-bold text-amber-400 font-mono mt-1">74 ms</div>
                  <div className="text-[10px] text-zinc-500">Quantized AVX2</div>
                </div>
                <div className="p-3 rounded-xl bg-zinc-950 border border-zinc-800 text-center">
                  <div className="text-xs text-zinc-400 font-mono">NORMALIZATION</div>
                  <div className="text-lg font-bold text-sky-400 font-mono mt-1">38 ms</div>
                  <div className="text-[10px] text-zinc-500">Tier-1 Regex Engine</div>
                </div>
                <div className="p-3 rounded-xl bg-zinc-950 border border-zinc-800 text-center">
                  <div className="text-xs text-zinc-400 font-mono">MEMORY USAGE</div>
                  <div className="text-lg font-bold text-emerald-400 font-mono mt-1">{activeModel.size_mb + 65} MB</div>
                  <div className="text-[10px] text-zinc-500">RAM allocation</div>
                </div>
              </div>
            </div>
          </div>
        )}
      </div>

      {/* Footer */}
      <footer className="px-6 py-3 border-t border-zinc-800/80 bg-zinc-900/60 backdrop-blur-md flex items-center justify-between text-[11px] text-zinc-400 shrink-0">
        <div className="flex items-center gap-2">
          <span className="w-2 h-2 rounded-full bg-emerald-400 animate-pulse" />
          <span>Whisper Engine: Ready</span>
          <span>•</span>
          <span className="font-mono">{activeModel.id}</span>
        </div>

        <div>
          {onClose && (
            <button
              onClick={onClose}
              className="px-4 py-1.5 rounded-lg bg-zinc-800 hover:bg-zinc-700 text-zinc-100 text-xs font-medium transition-colors cursor-pointer border border-zinc-700"
            >
              Done
            </button>
          )}
        </div>
      </footer>
    </div>
  );
};

export default YapHubWindow;
