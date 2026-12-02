/**
 * @file test_clean_architecture.ts
 * @brief Verification suite for Ports & Adapters (Hexagonal Architecture) in UI state layer.
 *
 * Validates dependency injection, mock implementations of IAudioEngine, ISpeechRecognizer,
 * and ITauriIpc, along with core state machine transitions and text normalization.
 */

import { AudioEnergy, EngineStatus } from '../core/entities/dictation';
import { ModelInfo } from '../core/entities/models';
import {
  TranscriptionHistoryItem,
  YapSettings,
  DictionaryItem,
  NoteItem,
} from '../core/entities/transcription';
import { IAudioEngine, AudioFrameCallback } from '../core/ports/IAudioEngine';
import { ISpeechRecognizer, SpeechRecognizerCallbacks } from '../core/ports/ISpeechRecognizer';
import { ITauriIpc, IpcUnlistenFn, CommandTransformResult } from '../core/ports/ITauriIpc';
import { HudStateMachine } from './hudStateMachine';

class MockAudioEngine implements IAudioEngine {
  public capturing = false;
  private energy: AudioEnergy = { rms: 0.5, frequencyBands: [0.2, 0.4, 0.6, 0.8, 0.7, 0.5, 0.3, 0.1] };
  private callback?: AudioFrameCallback;

  async startCapture(onFrame?: AudioFrameCallback): Promise<void> {
    this.capturing = true;
    this.callback = onFrame;
    if (this.callback) this.callback(this.energy);
  }

  stopCapture(): void {
    this.capturing = false;
  }

  isCapturing(): boolean {
    return this.capturing;
  }

  getEnergy(): AudioEnergy {
    return this.energy;
  }

  onFrame(callback: AudioFrameCallback): () => void {
    this.callback = callback;
    return () => {
      this.callback = undefined;
    };
  }
}

class MockSpeechRecognizer implements ISpeechRecognizer {
  public listening = false;
  public mockTranscript = 'hello world period this is next js and yap flow';
  async start(callbacks: SpeechRecognizerCallbacks): Promise<void> {
    this.listening = true;
    if (callbacks.onPartialTranscript) {
      callbacks.onPartialTranscript({ text: 'hello world', isFinal: false });
    }
  }

  async stop(): Promise<string> {
    this.listening = false;
    return this.mockTranscript;
  }

  cancel(): void {
    this.listening = false;
  }

  isListening(): boolean {
    return this.listening;
  }

  getTranscript(): string {
    return this.mockTranscript;
  }
}

class MockTauriIpc implements ITauriIpc {
  public injectedTexts: string[] = [];
  public dictationStarted = false;
  public dictationStopped = false;
  public widgetVisible = true;

  isAvailable(): boolean {
    return false;
  }

  getWindowLabel(): string {
    return 'main';
  }

  async injectText(text: string): Promise<boolean> {
    this.injectedTexts.push(text);
    return true;
  }

  async startDictation(): Promise<void> {
    this.dictationStarted = true;
  }

  async stopDictation(): Promise<void> {
    this.dictationStopped = true;
  }

  async toggleDictation(): Promise<void> {
    if (this.dictationStarted && !this.dictationStopped) {
      this.dictationStopped = true;
    } else {
      this.dictationStarted = true;
      this.dictationStopped = false;
    }
  }

  async setDictationMode(): Promise<void> {
    // mock no-op
  }

  async toggleWidget(show?: boolean): Promise<boolean> {
    this.widgetVisible = show !== undefined ? show : !this.widgetVisible;
    return this.widgetVisible;
  }

  async showHud(): Promise<void> {
    this.widgetVisible = true;
  }

  async hideHud(): Promise<void> {
    this.widgetVisible = false;
  }

  async openMainWindow(): Promise<void> {
    // mock no-op
  }

  async getModelStatus(): Promise<{ models: ModelInfo[]; activeModelId?: string } | null> {
    return {
      models: [
        { id: 'mock-1', name: 'Mock Whisper', filename: 'mock.bin', size_mb: 50, installed: true },
      ],
      activeModelId: 'mock-1',
    };
  }

  async startModelDownload(): Promise<void> {}
  async cancelModelDownload(): Promise<void> {}
  async deleteModel(): Promise<void> {}
  async setActiveModel(): Promise<void> {}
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
      widget_visible: this.widgetVisible,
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

export async function runCleanArchitectureTest(): Promise<boolean> {
  const mockAudio = new MockAudioEngine();
  const mockSpeech = new MockSpeechRecognizer();
  const mockIpc = new MockTauriIpc();

  // 1. Dependency Injection in HudStateMachine
  const sm = new HudStateMachine('AUTO_POLISH', mockAudio, mockSpeech, mockIpc);
  console.assert(sm.getContext().state === 'IDLE', 'State must start IDLE');

  // 2. Start Live Voice
  await sm.startLiveVoice('Test App');
  console.assert(sm.getContext().state === 'LISTENING', 'State must be LISTENING');
  console.assert(mockAudio.isCapturing() === true, 'AudioEngine must be capturing');
  console.assert(mockSpeech.isListening() === true, 'SpeechRecognizer must be listening');

  // 3. Audio frame update via mock
  sm.transition({ type: 'AUDIO_FRAME', rms: 0.8, frequencyBands: [0.8, 0.8, 0.8, 0.8, 0.8, 0.8, 0.8, 0.8] });
  console.assert(sm.getContext().rmsAmplitude === 0.8, 'RMS must update');

  // 4. Normalization verification
  const normalized = sm.normalizeSpokenText(mockSpeech.mockTranscript, 'AUTO_POLISH');
  console.assert(normalized.includes('Hello world.'), `Punctuation must normalize: ${normalized}`);
  console.assert(normalized.includes('Next.js'), `Dictionary Next.js must normalize: ${normalized}`);
  console.assert(normalized.includes('Yap'), `Dictionary Yap must normalize: ${normalized}`);

  // 5. Stop and Finalize
  await sm.stopLiveVoiceAndFinalize();
  console.assert(mockAudio.isCapturing() === false, 'AudioEngine must stop capture');
  console.assert(mockSpeech.isListening() === false, 'SpeechRecognizer must stop listening');
  console.assert(mockIpc.injectedTexts.length > 0, 'Text must be injected via ITauriIpc');
  console.assert(sm.getContext().state === 'SUCCESS', 'State must transition to SUCCESS');

  // 6. IPC Toggle Widget
  await sm.toggleWidgetWindow(false);
  console.assert(sm.getContext().isWidgetVisible === false, 'Widget must be invisible');

  return true;
}
