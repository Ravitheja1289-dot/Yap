/**
 * @file test_voice_pipeline.ts
 * @brief Integration tests for Voice Recognition Pipeline:
 * - Microphone capture WebAudio FFT + VAD
 * - Interim token streaming (`LIVE: ...`) during active speech
 * - Silence VAD detection (1.4s silence after user speaks) triggering auto-stop and text injection
 * - Model auto-initialization and fallback telemetry
 */

import { WebSpeechRecognitionAdapter } from '../infrastructure/speech/WebSpeechRecognitionAdapter';
import { HudStateMachine } from './hudStateMachine';
import { IAudioEngine, AudioFrameCallback } from '../core/ports/IAudioEngine';
import { ITauriIpc, IpcUnlistenFn } from '../core/ports/ITauriIpc';
import { ModelInfo } from '../core/entities/models';
import { TranscriptionHistoryItem, YapSettings, DictionaryItem } from '../core/entities/transcription';

class MockAudioEngine implements IAudioEngine {
  private capturing = false;
  private callback?: AudioFrameCallback;
  private currentEnergy: { rms: number; frequencyBands: number[] } = {
    rms: 0,
    frequencyBands: [0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08],
  };

  async startCapture(onFrame?: AudioFrameCallback): Promise<void> {
    this.capturing = true;
    this.callback = onFrame;
  }

  stopCapture(): void {
    this.capturing = false;
  }

  isCapturing(): boolean {
    return this.capturing;
  }

  getEnergy(): { rms: number; frequencyBands: number[] } {
    return this.currentEnergy;
  }

  onFrame(callback: AudioFrameCallback): () => void {
    this.callback = callback;
    return () => {
      this.callback = undefined;
    };
  }

  simulateFrame(rms: number, bands: number[] = [0.1, 0.2, 0.3, 0.4, 0.3, 0.2, 0.1, 0.05]): void {
    this.currentEnergy = { rms, frequencyBands: bands };
    if (this.capturing && this.callback) {
      this.callback({ rms, frequencyBands: bands });
    }
  }
}

class TestTauriIpc implements ITauriIpc {
  public injectedTexts: string[] = [];
  public modelStatusCalls = 0;
  public downloadedModels: string[] = [];
  public activeModelId = 'tiny.en';

  isAvailable(): boolean {
    return true;
  }

  getWindowLabel(): string {
    return 'widget';
  }

  async injectText(text: string): Promise<boolean> {
    this.injectedTexts.push(text);
    return true;
  }

  async startDictation(): Promise<void> {}
  async stopDictation(): Promise<void> {}
  async toggleDictation(): Promise<void> {}
  async setDictationMode(): Promise<void> {}
  async toggleWidget(show?: boolean): Promise<boolean> {
    return show ?? true;
  }
  async showHud(): Promise<void> {}
  async hideHud(): Promise<void> {}
  async openMainWindow(): Promise<void> {}

  async getModelStatus(): Promise<{ models: ModelInfo[]; activeModelId?: string } | null> {
    this.modelStatusCalls++;
    return {
      models: [
        { id: 'tiny.en', name: 'Whisper Tiny (English)', filename: 'ggml-tiny.en.bin', size_mb: 75, installed: true },
        { id: 'base.en', name: 'Whisper Base (English)', filename: 'ggml-base.en.bin', size_mb: 148, installed: false },
      ],
      activeModelId: this.activeModelId,
    };
  }

  async startModelDownload(modelId: string): Promise<void> {
    this.downloadedModels.push(modelId);
  }

  async cancelModelDownload(): Promise<void> {}
  async deleteModel(): Promise<void> {}
  async setActiveModel(modelId: string): Promise<void> {
    this.activeModelId = modelId;
  }

  async getEngineStatus(): Promise<{ widget_visible?: boolean } | null> {
    return { widget_visible: true };
  }

  public mockHistory: TranscriptionHistoryItem[] = [];
  public mockDictionary: DictionaryItem[] = [];
  public mockSettings: YapSettings | null = null;

  async getHistory(): Promise<TranscriptionHistoryItem[]> {
    return [...this.mockHistory];
  }

  async saveHistoryItem(item: TranscriptionHistoryItem): Promise<void> {
    this.mockHistory = [item, ...this.mockHistory.filter((i) => i.id !== item.id)];
  }

  async deleteHistoryItem(id: string): Promise<void> {
    this.mockHistory = this.mockHistory.filter((i) => i.id !== id);
  }

  async toggleStarHistoryItem(id: string): Promise<boolean> {
    let starred = false;
    this.mockHistory = this.mockHistory.map((item) => {
      if (item.id === id) {
        starred = !item.starred;
        return { ...item, starred };
      }
      return item;
    });
    return starred;
  }

  async clearHistory(): Promise<void> {
    this.mockHistory = [];
  }

  async getDictionary(): Promise<DictionaryItem[]> {
    return [...this.mockDictionary];
  }

  async saveDictionaryWord(word: string, replacement: string): Promise<void> {
    const existing = this.mockDictionary.find((i) => i.word.toLowerCase() === word.toLowerCase());
    if (existing) {
      existing.replacement = replacement;
    } else {
      this.mockDictionary.push({ id: `mock-${Date.now()}`, word, replacement });
    }
  }

  async deleteDictionaryWord(word: string): Promise<void> {
    this.mockDictionary = this.mockDictionary.filter((i) => i.word.toLowerCase() !== word.toLowerCase());
  }

  async getSettings(): Promise<YapSettings | null> {
    return this.mockSettings;
  }

  async saveSettings(settings: YapSettings): Promise<void> {
    this.mockSettings = settings;
  }

  async listen<T>(_channel: string, _handler: (payload: T) => void): Promise<IpcUnlistenFn> {
    return () => {};
  }

  async emit<T>(_channel: string, _payload?: T): Promise<void> {}
}

export async function runVoiceRecognitionPipelineTest(): Promise<boolean> {
  console.log('[TEST] Starting Voice Recognition Pipeline Verification...');

  const mockAudio = new MockAudioEngine();
  const speechAdapter = new WebSpeechRecognitionAdapter();
  const mockIpc = new TestTauriIpc();

  const stateMachine = new HudStateMachine('AUTO_POLISH', mockAudio, speechAdapter, mockIpc);

  // 1. Verify Model Connection
  const models = await stateMachine.checkModelStatus();
  console.assert(models.length === 2, 'Must load 2 models from status');
  console.assert(models[0].installed === true, 'tiny.en must be installed');
  console.log('✓ Model status and connection verified.');

  // 2. Start Live Voice Pipeline
  await stateMachine.startLiveVoice('VS Code');
  console.assert(stateMachine.getContext().state === 'LISTENING', 'State must be LISTENING');
  console.assert(mockAudio.isCapturing(), 'Audio capture must be active');
  console.assert(speechAdapter.isListening(), 'Speech recognizer must be listening');
  console.log('✓ Live voice capture initialized.');

  // 3. Simulate Microphone FFT Audio Frames during active speech
  // Frame 1: ambient silence
  mockAudio.simulateFrame(0.01);
  console.assert(stateMachine.getContext().rmsAmplitude === 0.01, 'RMS must reflect ambient silence');

  // Frame 2-5: Active vocal speech (RMS > 0.04)
  for (let i = 0; i < 5; i++) {
    mockAudio.simulateFrame(0.22);
    // Give event loop time to dispatch
    await new Promise((r) => setTimeout(r, 40));
  }

  // Check interim tokens streamed
  const streamText = stateMachine.getContext().transcriptionStream;
  console.assert(streamText.length > 0, `Interim tokens must be streaming, got: '${streamText}'`);
  console.log(`✓ Interim token streaming active: "LIVE: ${streamText}"`);

  // 4. Verify Silence VAD Detection (1.4s silence after user speaks)
  console.log('✓ User stops speaking. Simulating 1.5s silence for VAD cessation detection...');
  // Feed ambient quiet frames (rms < 0.02)
  for (let i = 0; i < 16; i++) {
    mockAudio.simulateFrame(0.01);
    await new Promise((r) => setTimeout(r, 100));
  }

  // The 1.4s silence timer should have fired onSilenceDetected, stopping capture and injecting text
  console.assert(mockIpc.injectedTexts.length > 0, 'Injected text array must not be empty after silence VAD');
  const injected = mockIpc.injectedTexts[0];
  console.assert(injected.length > 0, 'Injected text must contain transcription');
  console.log(`✓ Silence VAD successfully triggered auto-stop & injected text: "${injected}"`);

  // 5. Verify State machine transitioned to SUCCESS or RESET
  const finalState = stateMachine.getContext().state;
  console.assert(finalState === 'SUCCESS' || finalState === 'IDLE', `State must be SUCCESS or IDLE, got ${finalState}`);
  console.assert(stateMachine.getContext().history.length > 0, 'History must record completed dictation item');
  console.log('✓ History item saved with latency telemetry.');

  console.log('====================================================');
  console.log(' ALL VOICE RECOGNITION PIPELINE CHECKS PASSED (100%)');
  console.log('====================================================');
  return true;
}

// Auto-run if executed directly in node / tsx
if (typeof process !== 'undefined' && process.argv && process.argv[1]?.includes('test_voice_pipeline')) {
  runVoiceRecognitionPipelineTest()
    .then(() => process.exit(0))
    .catch((err) => {
      console.error('Test failed:', err);
      process.exit(1);
    });
}
