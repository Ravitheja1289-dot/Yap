import React, { useState } from 'react';
import { Mic, Shield, Download, Keyboard, Sparkles, CheckCircle2, ArrowRight, Play, Volume2 } from 'lucide-react';

export type OnboardingStep = 1 | 2 | 3 | 4 | 5 | 6;

export const OnboardingWizard: React.FC<{ onComplete: () => void }> = ({ onComplete }) => {
  const [currentStep, setCurrentStep] = useState<OnboardingStep>(1);
  const [micGranted, setMicGranted] = useState(false);
  const [accessibilityGranted, setAccessibilityGranted] = useState(false);
  const [selectedModel, setSelectedModel] = useState<'base' | 'small' | 'turbo'>('turbo');
  const [downloadProgress, setDownloadProgress] = useState(100);
  const [selectedHotkey, setSelectedHotkey] = useState('CapsLock');
  const [playgroundInput, setPlaygroundInput] = useState('');
  const [isTestRecording, setIsTestRecording] = useState(false);

  const simulatePlaygroundTest = () => {
    setIsTestRecording(true);
    setTimeout(() => {
      setIsTestRecording(false);
      // Simulate raw: "Hello world, um let me test this" -> polished: "Hello world, let me test this."
      setPlaygroundInput("Hello world, let me test this.");
    }, 2000);
  };

  return (
    <div className="flex items-center justify-center min-h-screen bg-slate-950 text-white p-6 font-sans">
      <div className="w-full max-w-xl bg-slate-900/80 backdrop-blur-2xl border border-white/10 rounded-3xl p-8 shadow-2xl relative overflow-hidden">
        {/* Glow ambient background circles */}
        <div className="absolute -top-24 -left-24 w-64 h-64 bg-sky-500/10 rounded-full blur-3xl pointer-events-none" />
        <div className="absolute -bottom-24 -right-24 w-64 h-64 bg-purple-500/10 rounded-full blur-3xl pointer-events-none" />

        {/* Progress indicator dots */}
        <div className="flex items-center justify-center gap-2 mb-8">
          {[1, 2, 3, 4, 5, 6].map(step => (
            <div
              key={step}
              className={`h-1.5 rounded-full transition-all duration-300 ${
                step === currentStep
                  ? 'w-8 bg-sky-400'
                  : step < currentStep
                  ? 'w-3 bg-emerald-400'
                  : 'w-3 bg-white/20'
              }`}
            />
          ))}
        </div>

        {/* STEP 1: Welcome & Value Prop */}
        {currentStep === 1 && (
          <div className="text-center space-y-6">
            <div className="inline-flex p-4 rounded-2xl bg-sky-500/10 border border-sky-500/20 text-sky-400">
              <Sparkles className="w-8 h-8" />
            </div>
            <div>
              <h1 className="text-3xl font-bold tracking-tight text-white mb-2">
                Speak 3x Faster Than You Type
              </h1>
              <p className="text-sm text-slate-400 leading-relaxed max-w-md mx-auto">
                Welcome to WhisperFlow. Dictate naturally into any app with zero lag, instant filler word removal, and 100% local, private AI models.
              </p>
            </div>
            <button
              onClick={() => setCurrentStep(2)}
              className="w-full py-3.5 px-6 rounded-xl bg-gradient-to-r from-sky-500 to-indigo-600 hover:from-sky-400 hover:to-indigo-500 font-medium transition-all shadow-lg shadow-sky-500/25 flex items-center justify-center gap-2"
            >
              Get Started <ArrowRight className="w-4 h-4" />
            </button>
          </div>
        )}

        {/* STEP 2: System Permissions */}
        {currentStep === 2 && (
          <div className="space-y-6">
            <div className="text-center">
              <h2 className="text-2xl font-bold text-white mb-1">Grant System Permissions</h2>
              <p className="text-xs text-slate-400">WhisperFlow requires microphone and input simulation access.</p>
            </div>
            <div className="space-y-3">
              <div className="flex items-center justify-between p-4 rounded-2xl bg-white/5 border border-white/10">
                <div className="flex items-center gap-3">
                  <Mic className="w-5 h-5 text-sky-400" />
                  <div>
                    <div className="text-sm font-medium">Microphone Access</div>
                    <div className="text-xs text-slate-400">For high-definition 16kHz local audio capture</div>
                  </div>
                </div>
                <button
                  onClick={() => setMicGranted(true)}
                  className={`px-3 py-1.5 rounded-lg text-xs font-medium transition-colors ${
                    micGranted ? 'bg-emerald-500/20 text-emerald-400 border border-emerald-500/30' : 'bg-sky-500 text-white'
                  }`}
                >
                  {micGranted ? 'Granted ✓' : 'Enable'}
                </button>
              </div>

              <div className="flex items-center justify-between p-4 rounded-2xl bg-white/5 border border-white/10">
                <div className="flex items-center gap-3">
                  <Shield className="w-5 h-5 text-purple-400" />
                  <div>
                    <div className="text-sm font-medium">Text Injection Access</div>
                    <div className="text-xs text-slate-400">To paste formatted text directly into your active cursor</div>
                  </div>
                </div>
                <button
                  onClick={() => setAccessibilityGranted(true)}
                  className={`px-3 py-1.5 rounded-lg text-xs font-medium transition-colors ${
                    accessibilityGranted ? 'bg-emerald-500/20 text-emerald-400 border border-emerald-500/30' : 'bg-sky-500 text-white'
                  }`}
                >
                  {accessibilityGranted ? 'Granted ✓' : 'Enable'}
                </button>
              </div>
            </div>

            <button
              disabled={!micGranted || !accessibilityGranted}
              onClick={() => setCurrentStep(3)}
              className="w-full py-3.5 px-6 rounded-xl bg-gradient-to-r from-sky-500 to-indigo-600 disabled:opacity-40 font-medium transition-all shadow-lg flex items-center justify-center gap-2"
            >
              Continue to Model Setup <ArrowRight className="w-4 h-4" />
            </button>
          </div>
        )}

        {/* STEP 3: Local Model Selection */}
        {currentStep === 3 && (
          <div className="space-y-6">
            <div className="text-center">
              <h2 className="text-2xl font-bold text-white mb-1">Choose Your Local Engine</h2>
              <p className="text-xs text-slate-400">Runs 100% offline on your machine with zero cloud subscriptions.</p>
            </div>
            <div className="grid grid-cols-3 gap-3">
              {[
                { id: 'base', name: 'Whisper Base', desc: 'Fastest CPU', mem: '75 MB' },
                { id: 'small', name: 'Whisper Small', desc: 'Balanced', mem: '240 MB' },
                { id: 'turbo', name: 'Whisper Turbo', desc: 'Highest Accuracy', mem: '750 MB' },
              ].map(m => (
                <div
                  key={m.id}
                  onClick={() => setSelectedModel(m.id as any)}
                  className={`p-4 rounded-2xl border cursor-pointer transition-all ${
                    selectedModel === m.id
                      ? 'bg-sky-500/10 border-sky-400 shadow-lg shadow-sky-500/10'
                      : 'bg-white/5 border-white/10 hover:border-white/20'
                  }`}
                >
                  <div className="text-sm font-bold text-white">{m.name}</div>
                  <div className="text-[11px] text-slate-400 mt-1">{m.desc}</div>
                  <div className="text-[10px] text-sky-400 font-mono mt-2">{m.mem}</div>
                </div>
              ))}
            </div>

            <div className="p-4 rounded-2xl bg-white/5 border border-white/10">
              <div className="flex justify-between text-xs text-slate-300 mb-1.5">
                <span>Model Engine: Ready</span>
                <span>{downloadProgress}%</span>
              </div>
              <div className="w-full h-2 rounded-full bg-white/10 overflow-hidden">
                <div className="h-full bg-emerald-400 rounded-full transition-all" style={{ width: `${downloadProgress}%` }} />
              </div>
            </div>

            <button
              onClick={() => setCurrentStep(4)}
              className="w-full py-3.5 px-6 rounded-xl bg-gradient-to-r from-sky-500 to-indigo-600 font-medium transition-all shadow-lg flex items-center justify-center gap-2"
            >
              Continue to Hotkey Configuration <ArrowRight className="w-4 h-4" />
            </button>
          </div>
        )}

        {/* STEP 4: Hotkey Selection */}
        {currentStep === 4 && (
          <div className="space-y-6">
            <div className="text-center">
              <h2 className="text-2xl font-bold text-white mb-1">Pick Your Dictation Hotkey</h2>
              <p className="text-xs text-slate-400">Hold to speak, release to instantly paste into your cursor.</p>
            </div>
            <div className="space-y-3">
              {[
                { id: 'CapsLock', label: 'Caps Lock (Recommended)', sub: 'Hold to talk, double-tap to lock uppercase' },
                { id: 'AltSpace', label: 'Alt + Space', sub: 'Traditional push-to-talk chord' },
                { id: 'RightControl', label: 'Right Control', sub: 'Single-key dedicated switch' },
              ].map(k => (
                <div
                  key={k.id}
                  onClick={() => setSelectedHotkey(k.id)}
                  className={`p-4 rounded-2xl border cursor-pointer transition-all flex items-center justify-between ${
                    selectedHotkey === k.id
                      ? 'bg-sky-500/10 border-sky-400'
                      : 'bg-white/5 border-white/10 hover:border-white/20'
                  }`}
                >
                  <div>
                    <div className="text-sm font-medium text-white">{k.label}</div>
                    <div className="text-xs text-slate-400">{k.sub}</div>
                  </div>
                  {selectedHotkey === k.id && <CheckCircle2 className="w-5 h-5 text-sky-400" />}
                </div>
              ))}
            </div>

            <button
              onClick={() => setCurrentStep(5)}
              className="w-full py-3.5 px-6 rounded-xl bg-gradient-to-r from-sky-500 to-indigo-600 font-medium transition-all shadow-lg flex items-center justify-center gap-2"
            >
              Try the Interactive Playground <ArrowRight className="w-4 h-4" />
            </button>
          </div>
        )}

        {/* STEP 5: Interactive Dictation Playground */}
        {currentStep === 5 && (
          <div className="space-y-6">
            <div className="text-center">
              <h2 className="text-2xl font-bold text-white mb-1">Interactive Test Playground</h2>
              <p className="text-xs text-slate-400">Click the button below and speak: <br/><span className="text-sky-300 italic">"Hello world, um let me test this"</span></p>
            </div>

            <div className="relative">
              <textarea
                value={playgroundInput}
                onChange={e => setPlaygroundInput(e.target.value)}
                placeholder="Transcribed text will materialize here..."
                rows={3}
                className="w-full p-4 rounded-2xl bg-black/40 border border-white/10 text-white placeholder-white/30 focus:outline-none focus:border-sky-500 text-sm resize-none"
              />
              <button
                onClick={simulatePlaygroundTest}
                className={`absolute bottom-3 right-3 px-3 py-1.5 rounded-xl text-xs font-medium flex items-center gap-2 transition-all ${
                  isTestRecording
                    ? 'bg-red-500 text-white animate-pulse'
                    : 'bg-white/10 hover:bg-white/20 text-white'
                }`}
              >
                <Mic className="w-3.5 h-3.5" />
                {isTestRecording ? 'Listening...' : 'Simulate Voice Test'}
              </button>
            </div>

            <button
              disabled={!playgroundInput}
              onClick={() => setCurrentStep(6)}
              className="w-full py-3.5 px-6 rounded-xl bg-gradient-to-r from-sky-500 to-indigo-600 disabled:opacity-40 font-medium transition-all shadow-lg flex items-center justify-center gap-2"
            >
              Complete Setup <ArrowRight className="w-4 h-4" />
            </button>
          </div>
        )}

        {/* STEP 6: Completion & System Tray */}
        {currentStep === 6 && (
          <div className="text-center space-y-6">
            <div className="inline-flex p-4 rounded-full bg-emerald-500/10 border border-emerald-500/20 text-emerald-400">
              <CheckCircle2 className="w-10 h-10" />
            </div>
            <div>
              <h2 className="text-2xl font-bold text-white mb-2">You're All Set!</h2>
              <p className="text-xs text-slate-400 max-w-sm mx-auto leading-relaxed">
                WhisperFlow is now minimized to your system tray. Press and hold <span className="text-sky-400 font-mono">{selectedHotkey}</span> anywhere to talk.
              </p>
            </div>
            <button
              onClick={onComplete}
              className="w-full py-3.5 px-6 rounded-xl bg-gradient-to-r from-emerald-500 to-teal-600 font-medium transition-all shadow-lg shadow-emerald-500/25 flex items-center justify-center gap-2"
            >
              Launch WhisperFlow
            </button>
          </div>
        )}
      </div>
    </div>
  );
};
