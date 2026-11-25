import React, { useState, useEffect } from 'react';
import {
  Mic,
  Sparkles,
  CheckCircle2,
  ArrowRight,
  Zap,
  Download,
  Loader2,
  HardDrive,
  Cpu,
  XCircle,
  RefreshCw,
} from 'lucide-react';
import { DynamicWaveformCanvas } from '../hud/DynamicWaveformCanvas';
import {
  hudStateMachine,
  HudContext,
} from '../../state/hudStateMachine';

export type OnboardingStep = 1 | 2 | 3 | 4 | 5 | 6;

export const OnboardingWizard: React.FC<{ onComplete: () => void }> = ({ onComplete }) => {
  const [currentStep, setCurrentStep] = useState<OnboardingStep>(1);
  const [selectedHotkey, setSelectedHotkey] = useState<'CapsLock' | 'CtrlSpace'>('CapsLock');
  const [isTestRecording, setIsTestRecording] = useState(false);
  const [playgroundOutput, setPlaygroundOutput] = useState('');
  const [mockFrequencyBands, setMockFrequencyBands] = useState<number[]>([0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1]);

  const [context, setContext] = useState<HudContext>(hudStateMachine.getContext());
  const [selectedModelId, setSelectedModelId] = useState<string>('base.en');

  useEffect(() => {
    return hudStateMachine.subscribe(setContext);
  }, []);

  const activeModel =
    context.models.find((m) => m.id === selectedModelId) ||
    context.models[0];
  const isDownloading = context.isDownloadingModel;
  const progress = context.modelDownloadProgress;
  const percent = progress ? progress.percent : 0;

  const runPracticeRecording = () => {
    setIsTestRecording(true);
    setMockFrequencyBands([0.3, 0.6, 0.9, 0.85, 0.95, 0.7, 0.4, 0.2]);
    setTimeout(() => {
      setIsTestRecording(false);
      setMockFrequencyBands([0.05, 0.05, 0.05, 0.05, 0.05, 0.05, 0.05, 0.05]);
      setPlaygroundOutput("Hello team, our next sprint sync is confirmed for tomorrow morning at 10:00 AM.");
    }, 2400);
  };

  return (
    <div className="w-full max-w-xl mx-auto bg-wf-obsidian/95 border border-white/10 rounded-3xl p-8 shadow-2xl relative overflow-hidden text-white font-sans">
      {/* Background radial warmth */}
      <div className="absolute -top-32 -left-32 w-72 h-72 bg-wf-amber/10 rounded-full blur-3xl pointer-events-none" />
      <div className="absolute -bottom-32 -right-32 w-72 h-72 bg-wf-twilight/10 rounded-full blur-3xl pointer-events-none" />

      {/* Progress Stepper Bar */}
      <div className="flex items-center justify-between mb-8">
        <div className="flex items-center gap-1.5">
          <div className="flex items-center justify-center w-6 h-6 rounded-lg bg-wf-amber/15 border border-wf-amber/30 text-wf-amber">
            <Sparkles className="w-3.5 h-3.5" />
          </div>
          <span className="text-xs font-semibold text-white tracking-wide">yap Setup</span>
        </div>

        <div className="flex items-center gap-1.5">
          {[1, 2, 3, 4, 5, 6].map((s) => (
            <div
              key={s}
              className={`h-1.5 rounded-full transition-all duration-300 ${
                s === currentStep
                  ? 'w-6 bg-wf-amber shadow-[0_0_8px_#FFA024]'
                  : s < currentStep
                  ? 'w-2 bg-wf-emerald'
                  : 'w-2 bg-white/15'
              }`}
            />
          ))}
        </div>
      </div>

      {/* STEP 1: VALUE PROPOSITION */}
      {currentStep === 1 && (
        <div className="text-center space-y-6">
          <div className="inline-flex p-4 rounded-2xl bg-wf-amber/10 border border-wf-amber/25 text-wf-amber shadow-[0_0_20px_rgba(255,160,36,0.25)]">
            <Zap className="w-8 h-8 text-wf-amber" />
          </div>

          <div className="space-y-2">
            <h1 className="text-2xl font-bold tracking-tight text-white">
              Speak 3x Faster Than You Type
            </h1>
            <p className="text-xs text-white/60 leading-relaxed max-w-md mx-auto">
              yap is an ambient, local-first voice dictation system. Press a key anywhere, speak naturally, and cleanly punctuated text flows directly into your active caret with zero latency.
            </p>
          </div>

          <div className="grid grid-cols-3 gap-2.5 pt-2">
            <div className="p-3 rounded-2xl bg-white/[0.03] border border-white/5 text-center">
              <span className="text-wf-amber font-mono text-base font-bold">100%</span>
              <p className="text-[10px] text-white/50 mt-0.5">Local Offline</p>
            </div>
            <div className="p-3 rounded-2xl bg-white/[0.03] border border-white/5 text-center">
              <span className="text-wf-emerald font-mono text-base font-bold">&lt; 350ms</span>
              <p className="text-[10px] text-white/50 mt-0.5">Turnaround SLA</p>
            </div>
            <div className="p-3 rounded-2xl bg-white/[0.03] border border-white/5 text-center">
              <span className="text-wf-twilight font-mono text-base font-bold">Zero</span>
              <p className="text-[10px] text-white/50 mt-0.5">Cloud Footprint</p>
            </div>
          </div>

          <button
            onClick={() => setCurrentStep(2)}
            className="w-full py-3 px-6 rounded-2xl bg-wf-amber hover:bg-wf-amber-deep text-black font-semibold text-xs transition-all shadow-[0_0_20px_rgba(255,160,36,0.3)] flex items-center justify-center gap-2 mt-4"
          >
            Configure Activation Key <ArrowRight className="w-4 h-4" />
          </button>
        </div>
      )}

      {/* STEP 2: HOTKEY SETUP */}
      {currentStep === 2 && (
        <div className="space-y-6">
          <div className="text-center space-y-1">
            <h2 className="text-xl font-bold text-white">Select Your Activation Hotkey</h2>
            <p className="text-xs text-white/50">Push-to-Talk activates only while holding the key down.</p>
          </div>

          <div className="space-y-3">
            <div
              onClick={() => setSelectedHotkey('CapsLock')}
              className={`p-4 rounded-2xl border cursor-pointer transition-all flex items-center justify-between ${
                selectedHotkey === 'CapsLock'
                  ? 'bg-wf-amber/10 border-wf-amber/40 shadow-[0_0_15px_rgba(255,160,36,0.15)]'
                  : 'bg-white/[0.03] border-white/10 hover:border-white/20'
              }`}
            >
              <div className="flex items-center gap-3">
                <kbd className="wf-kbd text-xs px-2.5 py-1">Caps Lock</kbd>
                <div>
                  <div className="text-xs font-semibold text-white">Caps Lock (Recommended)</div>
                  <div className="text-[10px] text-white/50">Hold &gt; 250ms to dictate. Quick tap toggles normal Caps Lock.</div>
                </div>
              </div>
              {selectedHotkey === 'CapsLock' && <CheckCircle2 className="w-4 h-4 text-wf-amber" />}
            </div>

            <div
              onClick={() => setSelectedHotkey('CtrlSpace')}
              className={`p-4 rounded-2xl border cursor-pointer transition-all flex items-center justify-between ${
                selectedHotkey === 'CtrlSpace'
                  ? 'bg-wf-amber/10 border-wf-amber/40 shadow-[0_0_15px_rgba(255,160,36,0.15)]'
                  : 'bg-white/[0.03] border-white/10 hover:border-white/20'
              }`}
            >
              <div className="flex items-center gap-3">
                <div className="flex gap-1">
                  <kbd className="wf-kbd text-xs">Ctrl</kbd>
                  <kbd className="wf-kbd text-xs">Space</kbd>
                </div>
                <div>
                  <div className="text-xs font-semibold text-white">Control + Space</div>
                  <div className="text-[10px] text-white/50">Universal shortcut avoiding Caps Lock modification entirely.</div>
                </div>
              </div>
              {selectedHotkey === 'CtrlSpace' && <CheckCircle2 className="w-4 h-4 text-wf-amber" />}
            </div>
          </div>

          <button
            onClick={() => setCurrentStep(3)}
            className="w-full py-3 px-6 rounded-2xl bg-wf-amber hover:bg-wf-amber-deep text-black font-semibold text-xs transition-all shadow-[0_0_20px_rgba(255,160,36,0.3)] flex items-center justify-center gap-2"
          >
            Next: Audio Hardware Verification <ArrowRight className="w-4 h-4" />
          </button>
        </div>
      )}

      {/* STEP 3: AUDIO HARDWARE & AI MODEL SETUP */}
      {currentStep === 3 && (
        <div className="space-y-4">
          <div className="text-center space-y-1">
            <h2 className="text-xl font-bold text-white">Audio & AI Speech Model Setup</h2>
            <p className="text-xs text-white/50">Verify microphone capture and download your 100% offline Whisper model.</p>
          </div>

          {/* Audio WASAPI verification */}
          <div className="p-3 rounded-2xl bg-white/[0.03] border border-white/10 flex items-center justify-between">
            <div className="flex items-center gap-2.5">
              <div className="p-2 rounded-xl bg-wf-amber/15 text-wf-amber">
                <Mic className="w-4 h-4" />
              </div>
              <div>
                <div className="text-xs font-medium text-white">Default Communications Microphone</div>
                <div className="text-[10px] text-white/50">16,000 Hz • 32-bit Float Mono • MMCSS Pro Audio</div>
              </div>
            </div>
            <span className="px-2 py-0.5 rounded-full bg-emerald-500/20 text-emerald-400 font-mono text-[10px]">
              Ready
            </span>
          </div>

          {/* AI Model Setup Card */}
          <div className="p-4 rounded-2xl bg-white/[0.04] border border-white/10 space-y-3.5 relative overflow-hidden">
            {/* Header: Model title & badges */}
            <div className="flex items-start justify-between gap-3">
              <div className="flex items-center gap-2.5">
                <div className="p-2 rounded-xl bg-sky-500/15 text-sky-400 border border-sky-500/25">
                  <Cpu className="w-4 h-4" />
                </div>
                <div>
                  <div className="text-xs font-semibold text-white flex items-center gap-1.5">
                    <span>Whisper Base (English)</span>
                    <span className="px-1.5 py-0.5 rounded-full bg-amber-500/20 text-amber-300 text-[9px] font-medium border border-amber-500/30">
                      Recommended
                    </span>
                  </div>
                  <div className="text-[10px] text-white/50 mt-0.5 flex items-center gap-2 font-mono">
                    <span>148 MB</span>
                    <span>•</span>
                    <span className="text-emerald-400">100% Offline Speech Recognition</span>
                  </div>
                </div>
              </div>

              {/* Status Badge */}
              {activeModel?.installed ? (
                <div className="flex items-center gap-1 px-2.5 py-1 rounded-full bg-emerald-500/20 border border-emerald-500/30 text-emerald-400 text-[10px] font-semibold shrink-0">
                  <CheckCircle2 className="w-3.5 h-3.5" />
                  <span>✓ Model Ready • 100% Offline Speech Active</span>
                </div>
              ) : isDownloading ? (
                <div className="flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-amber-500/20 border border-amber-500/30 text-amber-300 text-[10px] font-medium shrink-0 animate-pulse">
                  <Loader2 className="w-3 h-3 animate-spin" />
                  <span>Downloading... {percent}%</span>
                </div>
              ) : (
                <div className="px-2 py-0.5 rounded-full bg-zinc-800 text-zinc-400 text-[10px] font-mono shrink-0">
                  Not Installed
                </div>
              )}
            </div>

            {/* Model Architecture / Engine Spec Info */}
            <div className="p-2.5 rounded-xl bg-black/40 border border-white/5 flex items-center justify-between text-[10px] text-white/60">
              <span className="flex items-center gap-1">
                <HardDrive className="w-3 h-3 text-sky-400" />
                <span>Format: ggml-base.en.bin (16-bit Float Quantized)</span>
              </span>
              <span className="text-sky-300 font-mono">AVX2 / Vulkan Native</span>
            </div>

            {/* Model Selector Tabs */}
            <div className="grid grid-cols-3 gap-1.5">
              {context.models.map((m) => (
                <button
                  key={m.id}
                  disabled={isDownloading}
                  onClick={() => {
                    setSelectedModelId(m.id);
                    hudStateMachine.setActiveModel(m.id);
                  }}
                  className={`px-2.5 py-2 rounded-xl text-left transition-all border ${
                    selectedModelId === m.id
                      ? 'bg-white/10 border-amber-400/50 shadow-sm'
                      : 'bg-white/[0.02] border-white/5 hover:border-white/15 text-white/60'
                  }`}
                >
                  <div className="text-[11px] font-medium text-white truncate">{m.name.split('•')[0].trim()}</div>
                  <div className="text-[9px] text-white/40 font-mono mt-0.5 flex items-center justify-between">
                    <span>{m.size_mb} MB</span>
                    {m.installed && <span className="text-emerald-400">Ready</span>}
                  </div>
                </button>
              ))}
            </div>

            {/* Live Progress Bar when downloading */}
            {isDownloading && (
              <div className="space-y-2 p-3 rounded-xl bg-black/50 border border-amber-500/30 animate-fade-in">
                <div className="flex items-center justify-between text-[11px]">
                  <span className="font-semibold text-amber-300 flex items-center gap-1.5">
                    <Loader2 className="w-3 h-3 animate-spin" />
                    <span>Downloading {progress?.model_name || 'AI Model'}</span>
                  </span>
                  <div className="flex items-center gap-2 font-mono text-[10px]">
                    <span className="text-sky-400 font-bold">{progress?.speed_mbps || 12.4} MB/s</span>
                    <span className="text-white/60">
                      {((progress?.downloaded_bytes || 0) / (1024 * 1024)).toFixed(1)} MB / {((progress?.total_bytes || 0) / (1024 * 1024)).toFixed(1)} MB
                    </span>
                    <span className="text-amber-400 font-bold ml-1">{percent}%</span>
                  </div>
                </div>

                {/* Animated gradient progress bar */}
                <div className="w-full h-2.5 bg-black/60 rounded-full overflow-hidden border border-white/10 relative">
                  <div
                    className="h-full bg-gradient-to-r from-amber-500 via-orange-400 to-amber-300 rounded-full transition-all duration-150 relative overflow-hidden"
                    style={{ width: `${percent}%` }}
                  >
                    <div className="absolute inset-0 bg-white/20 animate-pulse" />
                  </div>
                </div>

                <div className="flex justify-end pt-1">
                  <button
                    onClick={() => hudStateMachine.cancelModelDownload()}
                    className="flex items-center gap-1 text-[10px] text-red-400 hover:text-red-300 transition-colors cursor-pointer"
                  >
                    <XCircle className="w-3 h-3" />
                    <span>Cancel Download</span>
                  </button>
                </div>
              </div>
            )}

            {/* Download Action Buttons */}
            {!isDownloading && (
              <div className="flex items-center gap-2 pt-1">
                {!activeModel?.installed ? (
                  <button
                    onClick={() => hudStateMachine.startModelDownload(selectedModelId)}
                    className="w-full py-2.5 px-4 rounded-xl bg-gradient-to-r from-amber-500 to-amber-600 hover:from-amber-400 hover:to-amber-500 text-black font-semibold text-xs transition-all shadow-[0_0_15px_rgba(255,160,36,0.3)] flex items-center justify-center gap-2 cursor-pointer"
                  >
                    <Download className="w-3.5 h-3.5 stroke-[2.5]" />
                    <span>Download & Install AI Model ({activeModel?.size_mb || 148} MB)</span>
                  </button>
                ) : (
                  <div className="w-full flex items-center justify-between p-2 rounded-xl bg-emerald-500/10 border border-emerald-500/20 text-xs">
                    <span className="text-emerald-400 text-[11px] flex items-center gap-1.5 font-medium">
                      <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400" />
                      Model loaded into system memory. Zero cloud latency.
                    </span>
                    <button
                      onClick={() => hudStateMachine.startModelDownload(selectedModelId)}
                      className="text-[10px] text-white/50 hover:text-white flex items-center gap-1 underline transition-colors cursor-pointer"
                      title="Re-download model file"
                    >
                      <RefreshCw className="w-2.5 h-2.5" />
                      <span>Re-verify</span>
                    </button>
                  </div>
                )}
              </div>
            )}
          </div>

          {/* Stepper Navigation Button */}
          <button
            onClick={() => {
              if (!activeModel?.installed && !isDownloading) {
                hudStateMachine.startModelDownload(selectedModelId);
              } else {
                setCurrentStep(4);
              }
            }}
            disabled={isDownloading}
            className={`w-full py-3 px-6 rounded-2xl font-semibold text-xs transition-all flex items-center justify-center gap-2 ${
              isDownloading
                ? 'bg-zinc-800 text-zinc-500 cursor-not-allowed'
                : activeModel?.installed
                ? 'bg-wf-amber hover:bg-wf-amber-deep text-black shadow-[0_0_20px_rgba(255,160,36,0.3)] cursor-pointer'
                : 'bg-white/10 hover:bg-white/20 text-white border border-white/10 cursor-pointer'
            }`}
          >
            {isDownloading ? (
              <>
                <Loader2 className="w-4 h-4 animate-spin" />
                <span>Downloading Speech Model ({percent}%)...</span>
              </>
            ) : activeModel?.installed ? (
              <>
                <span>Next: Try Interactive Dictation</span>
                <ArrowRight className="w-4 h-4" />
              </>
            ) : (
              <>
                <Download className="w-4 h-4" />
                <span>Download Model to Continue</span>
              </>
            )}
          </button>
        </div>
      )}

      {/* STEP 4: INTERACTIVE PRACTICE PLAYGROUND */}
      {currentStep === 4 && (
        <div className="space-y-6">
          <div className="text-center space-y-1">
            <h2 className="text-xl font-bold text-white">Interactive Practice</h2>
            <p className="text-xs text-white/50">Experience the live waveform and smart disfluency cleanup.</p>
          </div>

          {/* Interactive Recording Area */}
          <div className="p-5 rounded-2xl bg-white/[0.03] border border-white/10 space-y-4 text-center">
            <div className="flex items-center justify-center">
              <div className={`p-4 rounded-full transition-all ${isTestRecording ? 'bg-wf-amber/20 shadow-[0_0_25px_#FFA024]' : 'bg-white/5'}`}>
                <DynamicWaveformCanvas
                  isRecording={isTestRecording}
                  frequencyBands={mockFrequencyBands}
                  width={180}
                  height={28}
                />
              </div>
            </div>

            <div className="space-y-2">
              <button
                onClick={runPracticeRecording}
                disabled={isTestRecording}
                className={`px-5 py-2.5 rounded-full text-xs font-semibold transition-all ${
                  isTestRecording
                    ? 'bg-red-500 text-white animate-pulse'
                    : 'bg-white/10 hover:bg-white/20 text-white border border-white/10'
                }`}
              >
                {isTestRecording ? 'Recording Sample Audio...' : 'Click to Test Voice Input'}
              </button>
            </div>

            {/* Output Transcript */}
            {playgroundOutput && (
              <div className="p-3.5 rounded-xl bg-black/40 border border-emerald-500/30 text-left animate-fade-in space-y-1">
                <span className="text-[10px] font-mono text-emerald-400">POLISHED OUTPUT:</span>
                <p className="text-xs text-white/90 leading-relaxed font-sans">{playgroundOutput}</p>
              </div>
            )}
          </div>

          <button
            onClick={() => setCurrentStep(5)}
            className="w-full py-3 px-6 rounded-2xl bg-wf-amber hover:bg-wf-amber-deep text-black font-semibold text-xs transition-all shadow-[0_0_20px_rgba(255,160,36,0.3)] flex items-center justify-center gap-2"
          >
            Next: Review Privacy Guarantees <ArrowRight className="w-4 h-4" />
          </button>
        </div>
      )}

      {/* STEP 5: PRIVACY CONTROLS */}
      {currentStep === 5 && (
        <div className="space-y-6">
          <div className="text-center space-y-1">
            <h2 className="text-xl font-bold text-white">Zero-Trust Local Privacy</h2>
            <p className="text-xs text-white/50">Your voice and dictations never leave your machine.</p>
          </div>

          <div className="space-y-2.5">
            {[
              {
                title: '100% Offline Model Execution',
                desc: 'Whisper.cpp processes speech entirely in RAM with zero outbound cloud network sockets.',
              },
              {
                title: 'UI Automation Password Guard',
                desc: 'Context inspection strictly halts whenever active element is a password field (IsPassword=true).',
              },
              {
                title: 'Process Denylist Protection',
                desc: 'Automatic disabling when focused on password managers (1Password, Bitwarden) and banking apps.',
              },
            ].map((p, idx) => (
              <div key={idx} className="p-3.5 rounded-2xl bg-white/[0.03] border border-white/5 flex items-start gap-3">
                <CheckCircle2 className="w-4 h-4 text-emerald-400 shrink-0 mt-0.5" />
                <div>
                  <div className="text-xs font-semibold text-white">{p.title}</div>
                  <div className="text-[10px] text-white/50 leading-relaxed">{p.desc}</div>
                </div>
              </div>
            ))}
          </div>

          <button
            onClick={() => setCurrentStep(6)}
            className="w-full py-3 px-6 rounded-2xl bg-wf-amber hover:bg-wf-amber-deep text-black font-semibold text-xs transition-all shadow-[0_0_20px_rgba(255,160,36,0.3)] flex items-center justify-center gap-2"
          >
            Finish & Launch yap <ArrowRight className="w-4 h-4" />
          </button>
        </div>
      )}

      {/* STEP 6: READY TO FLOW */}
      {currentStep === 6 && (
        <div className="text-center space-y-6">
          <div className="inline-flex p-4 rounded-2xl bg-emerald-500/10 border border-emerald-500/25 text-emerald-400 shadow-[0_0_20px_rgba(79,191,120,0.25)]">
            <CheckCircle2 className="w-8 h-8 text-emerald-400" />
          </div>

          <div className="space-y-1">
            <h2 className="text-2xl font-bold text-white">You're Ready to Flow</h2>
            <p className="text-xs text-white/60 max-w-sm mx-auto">
              Hold <kbd className="wf-kbd">{selectedHotkey === 'CapsLock' ? 'Caps Lock' : 'Ctrl + Space'}</kbd> anytime anywhere in Windows to dictate effortlessly.
            </p>
          </div>

          <button
            onClick={onComplete}
            className="w-full py-3.5 px-6 rounded-2xl bg-wf-emerald hover:bg-emerald-600 text-black font-semibold text-xs transition-all shadow-[0_0_25px_rgba(79,191,120,0.35)] flex items-center justify-center gap-2"
          >
            Start Dictating Now
          </button>
        </div>
      )}
    </div>
  );
};
