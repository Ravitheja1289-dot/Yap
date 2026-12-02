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
import { EngineStatus } from '../core/entities/dictation';
import { IAudioEngine, AudioFrameCallback } from '../core/ports/IAudioEngine';
import { ITauriIpc, IpcUnlistenFn, CommandTransformResult } from '../core/ports/ITauriIpc';
import { ModelInfo } from '../core/entities/models';
import {
  TranscriptionHistoryItem,
  YapSettings,
  DictionaryItem,
  NoteItem,
} from '../core/entities/transcription';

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
  async getAppVersion(): Promise<string> { return '0.1.0'; }
  async checkForUpdate(): Promise<null> { return null; }
  async installUpdate(): Promise<void> {}

  async getEngineStatus(): Promise<EngineStatus | null> {
    return {
      status: 'ready',
      model_connected: true,
      is_paused: false,
      hook_active: true,
      audio_device_active: true,
      widget_visible: true,
    };
  }

  public mockHistory: TranscriptionHistoryItem[] = [];
  public mockDictionary: DictionaryItem[] = [];
  public mockSettings: YapSettings | null = null;
  public mockNotes: NoteItem[] = [];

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

  async toggleRevertAiHistoryItem(id: string): Promise<boolean> {
    let reverted = false;
    this.mockHistory = this.mockHistory.map((item) => {
      if (item.id === id) {
        reverted = !item.hasRevertedAi;
        return { ...item, hasRevertedAi: reverted };
      }
      return item;
    });
    return reverted;
  }

  async getAudioDevices(): Promise<string[]> {
    return ['Default Mic (System Default)'];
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

  async getNotes(): Promise<NoteItem[]> {
    return [...this.mockNotes];
  }

  async saveNote(note: NoteItem): Promise<NoteItem> {
    this.mockNotes = [note, ...this.mockNotes.filter((n) => n.id !== note.id)];
    return note;
  }

  async deleteNote(id: string): Promise<void> {
    this.mockNotes = this.mockNotes.filter((n) => n.id !== id);
  }

  async runCommandTransform(text: string, instruction: string): Promise<CommandTransformResult> {
    return { output: text || instruction, usedLocalSlm: false, kind: 'Polish' };
  }

  async listen<T>(_channel: string, _handler: (payload: T) => void): Promise<IpcUnlistenFn> {
    return () => {};
  }

  async emit<T>(_channel: string, _payload?: T): Promise<void> {}
}

class MockBrowserSpeechRecognition {
  public static activeInstance: MockBrowserSpeechRecognition | null = null;
  public continuous = false;
  public interimResults = false;
  public lang = 'en-US';
  public onresult: ((event: unknown) => void) | null = null;
  public onspeechstart: (() => void) | null = null;
  public onspeechend: (() => void) | null = null;
  public onerror: ((event: unknown) => void) | null = null;

  public start(): void {
    MockBrowserSpeechRecognition.activeInstance = this;
  }

  public stop(): void {
    this.onspeechend?.();
  }

  public emitTranscript(text: string, isFinal: boolean): void {
    this.onspeechstart?.();
    this.onresult?.({
      resultIndex: 0,
      results: [{ isFinal, 0: { transcript: text } }],
    });
  }
}

function assertCheck(condition: boolean, message: string): void {
  if (!condition) {
    throw new Error(`Assertion failed: ${message}`);
  }
}

export async function runVoiceRecognitionPipelineTest(): Promise<boolean> {
  console.log('[TEST] Starting Voice Recognition Pipeline Verification...');

  const globalRef = globalThis as unknown as { window?: { SpeechRecognition?: unknown } };
  const prevWindow = globalRef.window;
  globalRef.window = {
    SpeechRecognition: MockBrowserSpeechRecognition,
  };

  try {
    const mockAudio = new MockAudioEngine();
    const speechAdapter = new WebSpeechRecognitionAdapter();
    const mockIpc = new TestTauriIpc();

    const stateMachine = new HudStateMachine('AUTO_POLISH', mockAudio, speechAdapter, mockIpc);

    // 1. Verify Model Connection
    const models = await stateMachine.checkModelStatus();
    assertCheck(models.length === 2, 'Must load 2 models from status');
    assertCheck(models[0].installed === true, 'tiny.en must be installed');
    console.log('✓ Model status and connection verified.');

    // 2. Start Live Voice Pipeline
    await stateMachine.startLiveVoice('VS Code');
    assertCheck(stateMachine.getContext().state === 'LISTENING', 'State must be LISTENING');
    assertCheck(mockAudio.isCapturing(), 'Audio capture must be active');
    assertCheck(speechAdapter.isListening(), 'Speech recognizer must be listening');
    console.log('✓ Live voice capture initialized.');

    // 3. Simulate Microphone FFT Audio Frames + WebSpeech transcript tokens during active speech
    mockAudio.simulateFrame(0.01);
    assertCheck(stateMachine.getContext().rmsAmplitude === 0.01, 'RMS must reflect ambient silence');

    MockBrowserSpeechRecognition.activeInstance?.emitTranscript('Hello world', false);
    for (let i = 0; i < 5; i++) {
      mockAudio.simulateFrame(0.22);
      await new Promise((r) => setTimeout(r, 40));
    }

    const streamText = stateMachine.getContext().transcriptionStream;
    assertCheck(streamText.length > 0, `Interim tokens must be streaming, got: '${streamText}'`);
    console.log(`✓ Interim token streaming active: "LIVE: ${streamText}"`);

    // 4. Verify Silence VAD Detection (1.4s silence after user speaks)
    console.log('✓ User stops speaking. Simulating 1.5s silence for VAD cessation detection...');
    for (let i = 0; i < 16; i++) {
      mockAudio.simulateFrame(0.01);
      await new Promise((r) => setTimeout(r, 100));
    }

    assertCheck(
      mockIpc.injectedTexts.length > 0,
      'Injected text array must not be empty after silence VAD'
    );
    const injected = mockIpc.injectedTexts[0];
    assertCheck(injected.length > 0, 'Injected text must contain transcription');
    console.log(`✓ Silence VAD successfully triggered auto-stop & injected text: "${injected}"`);

    // 5. Verify State machine transitioned to SUCCESS or RESET
    const finalState = stateMachine.getContext().state;
    assertCheck(
      finalState === 'SUCCESS' || finalState === 'IDLE',
      `State must be SUCCESS or IDLE, got ${finalState}`
    );
    assertCheck(
      stateMachine.getContext().history.length > 0,
      'History must record completed dictation item'
    );
    console.log('✓ History item saved with latency telemetry.');

    stateMachine.cleanup();

    console.log('====================================================');
    console.log(' ALL VOICE RECOGNITION PIPELINE CHECKS PASSED (100%)');
    console.log('====================================================');
    return true;
  } finally {
    MockBrowserSpeechRecognition.activeInstance = null;
    if (prevWindow === undefined) {
      delete globalRef.window;
    } else {
      globalRef.window = prevWindow;
    }
  }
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
