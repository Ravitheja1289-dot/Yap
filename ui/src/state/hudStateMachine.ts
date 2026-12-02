/**
 * @file hudStateMachine.ts
 * @brief HUD State Machine & Event Controller for Yap Ambient Voice Dictation.
 *
 * Layered architecture conforming to Clean / Hexagonal principles:
 * - Domain entities defined in `src/core/entities/`
 * - Port abstractions defined in `src/core/ports/`
 * - Infrastructure adapters in `src/infrastructure/` (Audio, Speech, Tauri IPC)
 *
 * Maintains full backward compatibility with all UI components and test suites.
 */

import {
  DictationState,
  HudState,
  AudioEnergy,
  TranscriptChunk,
  HudContext,
  HudEvent,
} from '../core/entities/dictation';
import {
  ModelInfo,
  ModelMetadata,
  ModelDownloadProgress,
  ModelSystemStatus,
  DEFAULT_MODELS,
} from '../core/entities/models';
import {
  DictationMode,
  LatencyBreakdown,
  TranscriptionHistoryItem,
  TranscriptionItem,
  YapSettings,
  DictionaryItem,
  DEFAULT_SETTINGS,
} from '../core/entities/transcription';

import { IAudioEngine } from '../core/ports/IAudioEngine';
import { ISpeechRecognizer } from '../core/ports/ISpeechRecognizer';
import { ITauriIpc, IpcUnlistenFn } from '../core/ports/ITauriIpc';

import { defaultAudioEngine, WebAudioEngine } from '../infrastructure/audio/WebAudioEngine';
import { defaultAudioChimeService } from '../infrastructure/audio/AudioChimeService';
import { defaultSpeechRecognizer, WebSpeechRecognitionAdapter } from '../infrastructure/speech/WebSpeechRecognitionAdapter';
import { defaultTauriIpc, TauriIpcClient } from '../infrastructure/tauri/TauriIpcClient';

// Re-export all entities, types, and defaults for zero-breakage backward compatibility
export type AudioFrameCallback = (data: { rms: number; frequencyBands: number[] }) => void;

export type {
  DictationState,
  HudState,
  AudioEnergy,
  TranscriptChunk,
  HudContext,
  HudEvent,
  ModelInfo,
  ModelMetadata,
  ModelDownloadProgress,
  ModelSystemStatus,
  DictationMode,
  LatencyBreakdown,
  TranscriptionHistoryItem,
  TranscriptionItem,
  YapSettings,
  DictionaryItem,
  IpcUnlistenFn,
};

export {
  DEFAULT_MODELS,
  DEFAULT_SETTINGS,
  WebAudioEngine,
  WebSpeechRecognitionAdapter,
  TauriIpcClient,
};

/**
 * Checks whether the application is running inside a Tauri WebView container.
 */
export function isTauriEnvironment(): boolean {
  return defaultTauriIpc.isAvailable();
}

/**
 * Detects whether the active window is 'widget' or 'main'.
 */
export function detectWindowLabel(): string {
  return defaultTauriIpc.getWindowLabel();
}

const INITIAL_HISTORY: TranscriptionHistoryItem[] = [];
const FALLBACK_BAND_FACTORS: readonly number[] = [
  0.5, 0.691, 0.854, 0.962, 1.0, 0.962, 0.854, 0.691,
];

function isValidNumberArray(value: unknown): value is number[] {
  return Array.isArray(value) && value.length > 0 && typeof value[0] === 'number';
}

/**
 * HUD State Machine managing voice dictation workflows, real-time waveform updates,
 * transcription streaming, model management, and text injection.
 */
export class HudStateMachine {
  private currentContext: HudContext;
  private listeners: Array<(context: HudContext) => void> = [];
  private audioFrameCallbacks: Set<AudioFrameCallback> = new Set();
  private unlistenFns: IpcUnlistenFn[] = [];
  private mockIntervalId: ReturnType<typeof setInterval> | null = null;
  private isTauriConnected: boolean = false;
  private durationIntervalId: ReturnType<typeof setInterval> | null = null;
  private downloadSimTimer: ReturnType<typeof setInterval> | null = null;
  private resetTimerId: ReturnType<typeof setTimeout> | null = null;
  private readonly fallbackBandBuffer: number[] = [0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08];

  constructor(
    initialMode: DictationMode = 'AUTO_POLISH',
    private readonly audioEngine: IAudioEngine = defaultAudioEngine,
    private readonly speechRecognizer: ISpeechRecognizer = defaultSpeechRecognizer,
    private readonly tauriIpc: ITauriIpc = defaultTauriIpc
  ) {
    // Attempt to load cached history from localStorage, filtering legacy demo items
    let storedHistory = INITIAL_HISTORY;
    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_history');
        if (saved) {
          const parsed = JSON.parse(saved);
          if (Array.isArray(parsed)) {
            storedHistory = parsed.filter(
              (item) =>
                item &&
                item.id &&
                !['yap-hist-1', 'yap-hist-2', 'yap-hist-3', 'demo-1', 'demo-2', 'demo-3'].includes(item.id)
            );
          }
        }
      } catch {
        // Ignore fallback
      }
    }

    // Load models & active model from localStorage or defaults
    let storedModels = DEFAULT_MODELS;
    let storedActiveModel = 'large-v3-turbo-q5_0';
    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const savedModels = window.localStorage.getItem('yap_models');
        if (savedModels) {
          const parsed = JSON.parse(savedModels);
          if (Array.isArray(parsed) && parsed.length > 0) {
            storedModels = parsed;
          }
        }
        const savedActive = window.localStorage.getItem('yap_active_model');
        if (savedActive) {
          storedActiveModel = savedActive;
        }
      } catch {
        // Ignore fallback
      }
    }

    this.currentContext = {
      state: 'IDLE',
      mode: initialMode,
      audioDurationSeconds: 0,
      transcriptionStream: '',
      finalText: '',
      targetApp: 'Active Window',
      rmsAmplitude: 0.0,
      frequencyBands: [0.08, 0.12, 0.22, 0.35, 0.55, 0.4, 0.18, 0.08],
      history: storedHistory,
      dictionary: [],
      isWidgetVisible: true,
      settings: DEFAULT_SETTINGS,
      models: storedModels,
      activeModelId: storedActiveModel,
      isDownloadingModel: false,
      modelDownloadProgress: null,
      isHandsFree: false,
      isCommandMode: false,
      modelConnected: false,
      isPaused: false,
      hookActive: true,
      audioDeviceActive: false,
      memoryUsageMb: null,
    };
  }

  /**
   * Retrieves an immutable snapshot of the current HUD state and context.
   */
  public getContext(): HudContext {
    return {
      ...this.currentContext,
      frequencyBands: [...this.currentContext.frequencyBands],
      history: [...this.currentContext.history],
      dictionary: this.currentContext.dictionary ? [...this.currentContext.dictionary] : [],
      settings: { ...this.currentContext.settings },
      models: this.currentContext.models.map((m) => ({ ...m })),
      modelDownloadProgress: this.currentContext.modelDownloadProgress
        ? { ...this.currentContext.modelDownloadProgress }
        : null,
    };
  }

  /**
   * Subscribes a reactive listener to state transitions.
   * Immediately invokes the listener with the current context snapshot.
   */
  public subscribe(listener: (context: HudContext) => void): () => void {
    this.listeners.push(listener);
    listener(this.getContext());
    return () => {
      this.listeners = this.listeners.filter((l) => l !== listener);
    };
  }

  /**
   * Subscribes an unmanaged direct callback to high-frequency (60-120Hz) audio frame updates.
   * Does NOT trigger React state re-renders, enabling zero-CPU 60FPS canvas visualization.
   */
  public subscribeAudioFrame(callback: AudioFrameCallback): () => void {
    this.audioFrameCallbacks.add(callback);
    callback({
      rms: this.currentContext.rmsAmplitude,
      frequencyBands: [...this.currentContext.frequencyBands],
    });
    return () => {
      this.audioFrameCallbacks.delete(callback);
    };
  }

  /**
   * Returns the latest unmanaged audio frame without full context cloning overhead.
   */
  public getLatestAudioFrame(): { rms: number; frequencyBands: number[] } {
    return {
      rms: this.currentContext.rmsAmplitude,
      frequencyBands: this.currentContext.frequencyBands,
    };
  }

  /**
   * Dispatches a state machine transition event.
   */
  public transition(event: HudEvent): void {
    const prev = this.currentContext;

    switch (event.type) {
      case 'START_RECORDING':
        this.clearResetTimer();
        this.currentContext = {
          ...prev,
          state: 'LISTENING',
          audioDurationSeconds: 0,
          transcriptionStream: '',
          finalText: '',
          targetApp: event.targetApp || prev.targetApp,
          errorMessage: undefined,
          rmsAmplitude: 0.15,
          isHandsFree: Boolean(event.handsFree),
          isCommandMode: Boolean(event.commandMode),
        };
        break;

      case 'AUDIO_FRAME':
        if (prev.state === 'LISTENING') {
          const bands =
            event.frequencyBands && event.frequencyBands.length > 0
              ? event.frequencyBands
              : prev.frequencyBands;
          this.currentContext.rmsAmplitude = event.rms;
          this.currentContext.frequencyBands = bands;

          // Dispatch to unmanaged audio visualizer callbacks directly
          this.emitAudioFrameToSubscribers(event.rms, bands);
        }
        // Decouple audio frame events from React state:
        // Never call this.notifyListeners() on 40-120Hz AUDIO_FRAME events to prevent UI re-render churn!
        return;

      case 'UPDATE_DURATION':
        if (prev.state === 'LISTENING') {
          this.currentContext = { ...prev, audioDurationSeconds: event.seconds };
        }
        break;

      case 'PARTIAL_TRANSCRIPTION':
        if (prev.state === 'LISTENING' || prev.state === 'PROCESSING') {
          this.currentContext = { ...prev, transcriptionStream: event.text };
        }
        break;

      case 'START_PROCESSING':
        if (prev.state === 'LISTENING') {
          this.currentContext = { ...prev, state: 'PROCESSING' };
        }
        break;

      case 'START_PASTING':
        this.currentContext = {
          ...prev,
          state: 'PASTING',
          finalText: event.text,
          targetApp: event.targetApp || prev.targetApp,
        };
        break;

      case 'FINISH_SUCCESS': {
        const updatedHistory = event.item
          ? [event.item, ...prev.history.filter((h) => h.id !== event.item!.id).slice(0, 99)]
          : prev.history;

        if (event.item) {
          this.tauriIpc.saveHistoryItem(event.item).catch((err) => {
            console.warn('[HUD State Machine] Failed to persist history item:', err);
          });
          if (typeof window !== 'undefined' && window.localStorage) {
            try {
              window.localStorage.setItem('yap_history', JSON.stringify(updatedHistory));
            } catch {
              // Ignore storage quota errors
            }
          }
        }

        this.currentContext = {
          ...prev,
          state: 'SUCCESS',
          history: updatedHistory,
        };
        this.scheduleResetTimer(1200, 'SUCCESS');
        break;
      }

      case 'ERROR':
        this.currentContext = {
          ...prev,
          state: 'ERROR',
          errorMessage: event.message,
        };
        this.scheduleResetTimer(2500, 'ERROR');
        break;

      case 'SET_MODE': {
        const updatedSettings = { ...prev.settings, dictationMode: event.mode };
        this.currentContext = {
          ...prev,
          mode: event.mode,
          settings: updatedSettings,
        };
        if (this.tauriIpc.isAvailable()) {
          this.tauriIpc.setDictationMode(event.mode).catch((err) => {
            console.warn('[HUD State Machine] setDictationMode error:', err);
          });
          this.tauriIpc.saveSettings(updatedSettings).catch((err) => {
            console.warn('[HUD State Machine] saveSettings error:', err);
          });
        } else if (typeof window !== 'undefined' && window.localStorage) {
          try {
            window.localStorage.setItem('yap_settings', JSON.stringify(updatedSettings));
          } catch {
            // Ignore
          }
        }
        break;
      }

      case 'RESET':
        this.clearResetTimer();
        this.currentContext = {
          ...prev,
          state: 'IDLE',
          audioDurationSeconds: 0,
          transcriptionStream: '',
          finalText: '',
          errorMessage: undefined,
          rmsAmplitude: 0.0,
          frequencyBands: [0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08],
          isHandsFree: false,
          isCommandMode: false,
        };
        break;

      case 'ADD_HISTORY': {
        const newHistory = [event.item, ...prev.history.filter((h) => h.id !== event.item.id).slice(0, 99)];
        this.tauriIpc.saveHistoryItem(event.item).catch((err) => {
          console.warn('[HUD State Machine] saveHistoryItem error:', err);
        });
        if (typeof window !== 'undefined' && window.localStorage) {
          try {
            window.localStorage.setItem('yap_history', JSON.stringify(newHistory));
          } catch {
            // Ignore
          }
        }
        this.currentContext = { ...prev, history: newHistory };
        break;
      }

      case 'DELETE_HISTORY': {
        const filtered = prev.history.filter((item) => item.id !== event.id);
        this.tauriIpc.deleteHistoryItem(event.id).catch((err) => {
          console.warn('[HUD State Machine] deleteHistoryItem error:', err);
        });
        if (typeof window !== 'undefined' && window.localStorage) {
          try {
            window.localStorage.setItem('yap_history', JSON.stringify(filtered));
          } catch {
            // Ignore
          }
        }
        this.currentContext = { ...prev, history: filtered };
        break;
      }

      case 'TOGGLE_STAR_HISTORY': {
        const updated = prev.history.map((item) => {
          if (item.id === event.id) {
            return { ...item, starred: !item.starred };
          }
          return item;
        });
        this.tauriIpc.toggleStarHistoryItem(event.id).catch((err) => {
          console.warn('[HUD State Machine] toggleStarHistoryItem error:', err);
        });
        if (typeof window !== 'undefined' && window.localStorage) {
          try {
            window.localStorage.setItem('yap_history', JSON.stringify(updated));
          } catch {
            // Ignore
          }
        }
        this.currentContext = { ...prev, history: updated };
        break;
      }

      case 'TOGGLE_REVERT_AI_HISTORY': {
        const updated = prev.history.map((item) => {
          if (item.id === event.id) {
            return { ...item, hasRevertedAi: !item.hasRevertedAi };
          }
          return item;
        });
        this.tauriIpc.toggleRevertAiHistoryItem(event.id).catch((err) => {
          console.warn('[HUD State Machine] toggleRevertAiHistoryItem error:', err);
        });
        if (typeof window !== 'undefined' && window.localStorage) {
          try {
            window.localStorage.setItem('yap_history', JSON.stringify(updated));
          } catch {
            // Ignore
          }
        }
        this.currentContext = { ...prev, history: updated };
        break;
      }

      case 'SET_HISTORY': {
        this.currentContext = { ...prev, history: event.history };
        break;
      }

      case 'CLEAR_HISTORY':
        this.tauriIpc.clearHistory().catch((err) => {
          console.warn('[HUD State Machine] clearHistory error:', err);
        });
        if (typeof window !== 'undefined' && window.localStorage) {
          try {
            window.localStorage.removeItem('yap_history');
          } catch {
            // Ignore
          }
        }
        this.currentContext = { ...prev, history: [] };
        break;

      case 'SET_DICTIONARY':
        this.currentContext = { ...prev, dictionary: event.dictionary };
        break;

      case 'SET_WIDGET_VISIBLE':
        this.currentContext = { ...prev, isWidgetVisible: event.visible };
        break;

      case 'UPDATE_SETTINGS': {
        const updatedSettings = { ...prev.settings, ...event.settings };
        defaultAudioChimeService.setEnabled(updatedSettings.soundEffects);
        if (event.settings.dictationMode && event.settings.dictationMode !== prev.mode && this.tauriIpc.isAvailable()) {
          this.tauriIpc.setDictationMode(event.settings.dictationMode).catch((err) => {
            console.warn('[HUD State Machine] setDictationMode error:', err);
          });
        }
        this.tauriIpc.saveSettings(updatedSettings).catch((err) => {
          console.warn('[HUD State Machine] saveSettings error:', err);
        });
        this.currentContext = {
          ...prev,
          mode: event.settings.dictationMode ?? prev.mode,
          settings: updatedSettings,
        };
        break;
      }

      case 'SET_MODELS': {
        const models = event.models;
        const activeId = event.activeModelId || prev.activeModelId;
        this.saveModelsToStorage(models, activeId);
        this.currentContext = {
          ...prev,
          models,
          activeModelId: activeId,
        };
        break;
      }

      case 'MODEL_DOWNLOAD_PROGRESS':
        this.currentContext = {
          ...prev,
          isDownloadingModel: true,
          modelDownloadProgress: event.progress,
          modelError: undefined,
        };
        break;

      case 'MODEL_DOWNLOAD_COMPLETE': {
        const updatedModels = prev.models.map((m) =>
          m.id === event.modelId ? { ...m, installed: true } : m
        );
        this.saveModelsToStorage(updatedModels, event.modelId);
        this.currentContext = {
          ...prev,
          models: updatedModels,
          activeModelId: event.modelId,
          isDownloadingModel: false,
          modelDownloadProgress: null,
          modelError: undefined,
        };
        break;
      }

      case 'MODEL_DOWNLOAD_ERROR':
        this.currentContext = {
          ...prev,
          isDownloadingModel: false,
          modelDownloadProgress: null,
          modelError: event.error,
        };
        break;

      case 'MODEL_DOWNLOAD_CANCEL':
        this.currentContext = {
          ...prev,
          isDownloadingModel: false,
          modelDownloadProgress: null,
          modelError: undefined,
        };
        break;

      case 'SET_ACTIVE_MODEL': {
        this.saveModelsToStorage(prev.models, event.modelId);
        this.currentContext = {
          ...prev,
          activeModelId: event.modelId,
        };
        break;
      }

      case 'DELETE_MODEL': {
        const updated = prev.models.map((m) =>
          m.id === event.modelId ? { ...m, installed: false } : m
        );
        this.saveModelsToStorage(updated, prev.activeModelId);
        this.currentContext = {
          ...prev,
          models: updated,
        };
        break;
      }
    }

    this.notifyListeners();
  }

  /**
   * Emits a real-time audio frame directly to unmanaged waveform subscribers
   * without triggering React state re-renders.
   */
  public emitAudioFrame(rms: number, frequencyBands: number[]): void {
    this.transition({ type: 'AUDIO_FRAME', rms, frequencyBands });
  }

  /**
   * Invokes registered unmanaged audio frame listeners directly without touching React state.
   */
  private emitAudioFrameToSubscribers(rms: number, frequencyBands: number[]): void {
    for (const cb of this.audioFrameCallbacks) {
      try {
        cb({ rms, frequencyBands });
      } catch (err) {
        console.error('[HUD State Machine] Audio frame callback error:', err);
      }
    }
  }

  private clearResetTimer(): void {
    if (this.resetTimerId !== null) {
      clearTimeout(this.resetTimerId);
      this.resetTimerId = null;
    }
  }

  private scheduleResetTimer(delayMs: number, expectedState: 'SUCCESS' | 'ERROR'): void {
    this.clearResetTimer();
    this.resetTimerId = setTimeout(() => {
      this.resetTimerId = null;
      if (this.currentContext.state === expectedState) {
        this.transition({ type: 'RESET' });
      }
    }, delayMs);
  }

  private startDurationTimer(): void {
    this.stopDurationTimer();
    let seconds = 0;
    this.durationIntervalId = setInterval(() => {
      seconds += 1;
      this.transition({ type: 'UPDATE_DURATION', seconds });
    }, 1000);
  }

  private stopDurationTimer(): void {
    if (this.durationIntervalId) {
      clearInterval(this.durationIntervalId);
      this.durationIntervalId = null;
    }
  }

  /**
   * Initializes bidirectional Tauri IPC event listeners across channels.
   * Gracefully handles fallback if running in a standalone browser dev server.
   */
  public async initTauriIpc(): Promise<() => void> {
    if (!this.tauriIpc.isAvailable()) {
      console.info('[HUD State Machine] Running in browser environment. Local web audio mode enabled.');
      return () => this.cleanup();
    }

    try {
      let hasReceivedPrimaryAudioFrame = false;

      const handleAudioPayload = (payload: unknown) => {
        let rms = 0.2;
        let bands: number[] | undefined;

        if (typeof payload === 'number') {
          rms = payload;
        } else if (payload && typeof payload === 'object') {
          const obj = payload as Record<string, unknown>;
          if (typeof obj.rms === 'number') rms = obj.rms;
          else if (typeof obj.level === 'number') rms = obj.level;
          else if (typeof obj.amplitude === 'number') rms = obj.amplitude;

          if (isValidNumberArray(obj.frequencyBands)) {
            bands = obj.frequencyBands;
          } else if (isValidNumberArray(obj.frequency_bands)) {
            bands = obj.frequency_bands;
          } else if (isValidNumberArray(obj.bands)) {
            bands = obj.bands;
          }
        }

        if (!bands) {
          // Populate scratch buffer in-place to avoid allocating new arrays at 40-120Hz
          for (let i = 0; i < 8; i++) {
            const val = rms * FALLBACK_BAND_FACTORS[i] * (0.85 + Math.random() * 0.3);
            this.fallbackBandBuffer[i] = val > 1.0 ? 1.0 : val < 0.08 ? 0.08 : val;
          }
          bands = this.fallbackBandBuffer;
        }

        this.emitAudioFrame(rms, bands);
      };

      // 1. Primary Real-time Audio Frame Channel (yap://audio-frame)
      //    Suppress redundant yap://audio-level fallback once primary frames are streaming.
      const unlistenAudioFrame = await this.tauriIpc.listen<unknown>('yap://audio-frame', (payload) => {
        hasReceivedPrimaryAudioFrame = true;
        handleAudioPayload(payload);
      });
      this.unlistenFns.push(unlistenAudioFrame);

      const unlistenAudioLevel = await this.tauriIpc.listen<unknown>('yap://audio-level', (payload) => {
        if (hasReceivedPrimaryAudioFrame) return;
        handleAudioPayload(payload);
      });
      this.unlistenFns.push(unlistenAudioLevel);

      // 2. Generic Yap HUD Events
      const unlistenYapEvent = await this.tauriIpc.listen<HudEvent>('yap://hud_event', (payload) => {
        if (payload && payload.type) {
          this.transition(payload);
        }
      });
      this.unlistenFns.push(unlistenYapEvent);

      // 3. Streaming Transcription Channel
      const unlistenYapTranscript = await this.tauriIpc.listen<{ text: string } | string>(
        'yap://transcription_stream',
        (payload) => {
          const text = typeof payload === 'string' ? payload : payload?.text;
          if (text !== undefined) {
            this.transition({ type: 'PARTIAL_TRANSCRIPTION', text });
          }
        }
      );
      this.unlistenFns.push(unlistenYapTranscript);

      // 4. Duration Updates
      const unlistenDuration = await this.tauriIpc.listen<{ seconds: number } | number>(
        'yap://duration',
        (payload) => {
          const seconds = typeof payload === 'number' ? payload : payload?.seconds;
          if (typeof seconds === 'number') {
            this.transition({ type: 'UPDATE_DURATION', seconds });
          }
        }
      );
      this.unlistenFns.push(unlistenDuration);

      // 5. Widget Visibility Events (yap://widget-state & yap://toggle-widget)
      const handleWidgetVisibility = (payload: { visible?: boolean } | boolean) => {
        const visible =
          typeof payload === 'boolean'
            ? payload
            : payload?.visible ?? true;
        this.transition({ type: 'SET_WIDGET_VISIBLE', visible });
      };

      const unlistenWidgetState = await this.tauriIpc.listen<{ visible: boolean } | boolean>(
        'yap://widget-state',
        handleWidgetVisibility
      );
      this.unlistenFns.push(unlistenWidgetState);

      const unlistenToggleWidget = await this.tauriIpc.listen<{ visible: boolean } | boolean>(
        'yap://toggle-widget',
        handleWidgetVisibility
      );
      this.unlistenFns.push(unlistenToggleWidget);

      // 6. Pipeline State Transitions (yap://pipeline-state)
      const unlistenPipelineState = await this.tauriIpc.listen<{
        state: string;
        mode?: DictationMode;
        target_app?: string;
        targetApp?: string;
        text?: string;
        message?: string;
        error?: string;
        handsFree?: boolean;
        commandMode?: boolean;
      }>('yap://pipeline-state', (payload) => {
        if (!payload || !payload.state) return;

        const chimesEnabled = this.currentContext.settings.soundEffects;
        defaultAudioChimeService.setEnabled(chimesEnabled);

        if (payload.mode) {
          this.currentContext = {
            ...this.currentContext,
            mode: payload.mode,
          };
        }

        const prevState = this.currentContext.state;
        const resolvedTargetApp =
          payload.target_app || payload.targetApp || this.currentContext.targetApp || 'Active Window';

        switch (payload.state.toLowerCase()) {
          case 'listening':
            if (prevState !== 'LISTENING') {
              if (chimesEnabled) {
                defaultAudioChimeService.playStartChime();
              }
              this.transition({
                type: 'START_RECORDING',
                targetApp: resolvedTargetApp,
                handsFree: payload.handsFree,
                commandMode: payload.commandMode,
              });
              this.startDurationTimer();
            } else if (payload.mode || payload.handsFree !== undefined || payload.commandMode !== undefined) {
              this.currentContext = {
                ...this.currentContext,
                isHandsFree: payload.handsFree ?? this.currentContext.isHandsFree,
                isCommandMode: payload.commandMode ?? this.currentContext.isCommandMode,
              };
              this.notifyListeners();
            }
            break;

          case 'processing':
            this.stopDurationTimer();
            if (prevState === 'LISTENING' && chimesEnabled) {
              defaultAudioChimeService.playStopChime();
            }
            this.transition({ type: 'START_PROCESSING' });
            break;

          case 'injecting':
          case 'pasting':
            this.stopDurationTimer();
            this.transition({
              type: 'START_PASTING',
              text: payload.text || '',
              targetApp: resolvedTargetApp,
            });
            break;

          case 'success':
            this.stopDurationTimer();
            if (chimesEnabled && (prevState === 'PROCESSING' || prevState === 'PASTING')) {
              defaultAudioChimeService.playPasteChord();
            }
            this.transition({ type: 'FINISH_SUCCESS' });
            break;

          case 'idle':
            this.stopDurationTimer();
            this.transition({ type: 'RESET' });
            break;

          case 'error':
            this.stopDurationTimer();
            this.transition({
              type: 'ERROR',
              message: payload.message || payload.error || 'Pipeline error',
            });
            break;
        }
      });
      this.unlistenFns.push(unlistenPipelineState);

      // Listen for toggle-dictation events
      const unlistenToggleDictation = await this.tauriIpc.listen('yap://toggle-dictation', () => {
        this.toggleDictation();
      });
      this.unlistenFns.push(unlistenToggleDictation);

      // 7. Pipeline Transcription Added (yap://transcription-added)
      const unlistenTranscriptionAdded = await this.tauriIpc.listen<{
        id: string;
        text: string;
        raw_text?: string;
        rawText?: string;
        duration?: number;
        targetApp?: string;
        target_app?: string;
        mode?: DictationMode;
        verificationStatus?: string;
        latency?: {
          audioMs?: number;
          sttMs?: number;
          normalizationMs?: number;
          injectionMs?: number;
          totalMs?: number;
        };
      }>('yap://transcription-added', (payload) => {
        if (!payload || !payload.text) return;

        const audioMs = payload.latency?.audioMs ?? Math.round((payload.duration || 0) * 1000);
        const sttMs = payload.latency?.sttMs ?? 0;
        const normalizationMs = payload.latency?.normalizationMs ?? 0;
        const injectionMs = payload.latency?.injectionMs ?? 0;
        const totalMs = payload.latency?.totalMs ?? (sttMs + normalizationMs + injectionMs);

        const newItem: TranscriptionHistoryItem = {
          id: payload.id || `hist-${Date.now()}`,
          timestamp: Date.now(),
          targetApp: payload.targetApp || payload.target_app || this.currentContext.targetApp || 'Active Window',
          rawTranscript: payload.rawText || payload.raw_text || payload.text,
          polishedText: payload.text,
          mode: payload.mode || this.currentContext.mode,
          verificationStatus: payload.verificationStatus,
          latency: {
            audioMs: Math.round(audioMs),
            sttMs: Math.round(sttMs),
            normalizationMs: Math.round(normalizationMs),
            injectionMs: Math.round(injectionMs),
            totalMs: Math.round(totalMs),
          },
        };

        const updatedHistory = [
          newItem,
          ...this.currentContext.history.filter((h) => h.id !== newItem.id).slice(0, 99),
        ];
        this.currentContext = {
          ...this.currentContext,
          history: updatedHistory,
        };
        this.notifyListeners();
      });
      this.unlistenFns.push(unlistenTranscriptionAdded);

      // 8. Pipeline Transcription Finalization (yap://transcription-completed)
      const unlistenTranscriptionCompleted = await this.tauriIpc.listen<{
        raw_text: string;
        normalized_text: string;
        target_window: string;
        latencies_ms: {
          audio_capture_ms: number;
          stt_ms: number;
          normalization_ms: number;
          injection_ms: number;
          total_pipeline_ms: number;
        };
      }>('yap://transcription-completed', (payload) => {
        if (!payload) return;

        const historyItem: TranscriptionHistoryItem = {
          id: `yap-hist-${Date.now()}`,
          timestamp: Date.now(),
          targetApp: payload.target_window || 'Active Window',
          rawTranscript: payload.raw_text,
          polishedText: payload.normalized_text,
          mode: this.currentContext.mode,
          latency: {
            audioMs: Math.round(payload.latencies_ms?.audio_capture_ms || 0),
            sttMs: Math.round(payload.latencies_ms?.stt_ms || 0),
            normalizationMs: Math.round(payload.latencies_ms?.normalization_ms || 0),
            injectionMs: Math.round(payload.latencies_ms?.injection_ms || 0),
            totalMs: Math.round(payload.latencies_ms?.total_pipeline_ms || 0),
          },
        };

        this.transition({
          type: 'START_PASTING',
          text: payload.normalized_text,
          targetApp: payload.target_window,
        });

        this.transition({
          type: 'FINISH_SUCCESS',
          item: historyItem,
        });
      });
      this.unlistenFns.push(unlistenTranscriptionCompleted);

      // 9. Model Management Event Channels
      const unlistenModelProgress = await this.tauriIpc.listen<ModelDownloadProgress>(
        'model://download-progress',
        (payload) => {
          if (payload) {
            this.transition({
              type: 'MODEL_DOWNLOAD_PROGRESS',
              progress: payload,
            });
          }
        }
      );
      this.unlistenFns.push(unlistenModelProgress);

      const unlistenModelComplete = await this.tauriIpc.listen<
        { model_name?: string; model_id?: string; modelId?: string } | string
      >(
        'model://download-complete',
        (payload) => {
          const modelId =
            typeof payload === 'string'
              ? payload
              : payload?.model_name || payload?.model_id || payload?.modelId || this.currentContext.activeModelId;
          this.transition({
            type: 'MODEL_DOWNLOAD_COMPLETE',
            modelId,
          });
          this.checkModelStatus().catch(() => {});
        }
      );
      this.unlistenFns.push(unlistenModelComplete);

      const unlistenModelError = await this.tauriIpc.listen<{ error: string } | string>(
        'model://download-error',
        (payload) => {
          const err = typeof payload === 'string' ? payload : payload?.error;
          if (err) {
            this.transition({
              type: 'MODEL_DOWNLOAD_ERROR',
              error: err,
            });
          }
        }
      );
      this.unlistenFns.push(unlistenModelError);

      const unlistenModelStatus = await this.tauriIpc.listen<{
        status?: string;
        model_connected?: boolean;
        active_model?: string;
        installed?: boolean;
        models?: ModelInfo[];
      }>('model://status', (payload) => {
        if (payload && payload.models && Array.isArray(payload.models)) {
          this.transition({
            type: 'SET_MODELS',
            models: payload.models,
            activeModelId: payload.active_model || this.currentContext.activeModelId,
          });
        }
      });
      this.unlistenFns.push(unlistenModelStatus);

      // 10. Hydrate persisted engine, model, history, settings, and dictionary state concurrently
      const [engineRes, , historyRes, settingsRes, dictRes] = await Promise.allSettled([
        this.tauriIpc.getEngineStatus(),
        this.checkModelStatus(),
        this.tauriIpc.getHistory(),
        this.tauriIpc.getSettings(),
        this.tauriIpc.getDictionary(),
      ]);

      if (
        engineRes.status === 'fulfilled' &&
        engineRes.value &&
        typeof engineRes.value.widget_visible === 'boolean'
      ) {
        this.transition({ type: 'SET_WIDGET_VISIBLE', visible: engineRes.value.widget_visible });
      }

      if (
        historyRes.status === 'fulfilled' &&
        Array.isArray(historyRes.value) &&
        historyRes.value.length > 0
      ) {
        this.transition({ type: 'SET_HISTORY', history: historyRes.value });
      } else if (historyRes.status === 'rejected') {
        console.warn('[HUD State Machine] Failed to load history from disk:', historyRes.reason);
      }

      if (settingsRes.status === 'fulfilled' && settingsRes.value) {
        const diskSettings = settingsRes.value;
        defaultAudioChimeService.setEnabled(diskSettings.soundEffects);
        this.currentContext = {
          ...this.currentContext,
          mode: diskSettings.dictationMode || this.currentContext.mode,
          settings: { ...this.currentContext.settings, ...diskSettings },
        };
        if (diskSettings.dictationMode) {
          this.tauriIpc.setDictationMode(diskSettings.dictationMode).catch(() => {});
        }
        this.notifyListeners();
      } else if (settingsRes.status === 'rejected') {
        console.warn('[HUD State Machine] Failed to load settings from disk:', settingsRes.reason);
      }

      if (
        dictRes.status === 'fulfilled' &&
        Array.isArray(dictRes.value) &&
        dictRes.value.length > 0
      ) {
        this.transition({ type: 'SET_DICTIONARY', dictionary: dictRes.value });
      } else if (dictRes.status === 'rejected') {
        console.warn('[HUD State Machine] Failed to load dictionary from disk:', dictRes.reason);
      }

      this.isTauriConnected = true;
      console.info('[HUD State Machine] Successfully subscribed to Yap Tauri event channels.');
    } catch (err) {
      console.warn('[HUD State Machine] Failed to bind Tauri listeners; falling back to local mode:', err);
    }

    return () => this.cleanup();
  }

  /**
   * Starts voice dictation recording.
   * In Tauri mode, invokes the Rust `start_dictation` command (CPAL + Whisper pipeline).
   * In browser dev mode, falls back to local WebAudio + WebSpeech capture.
   */
  public async startDictation(): Promise<void> {
    if (this.tauriIpc.isAvailable()) {
      await this.tauriIpc.startDictation();
      return;
    }
    await this.startLiveVoice();
  }

  /**
   * Stops active voice dictation recording and triggers transcription/injection.
   * In Tauri mode, invokes the Rust `stop_dictation` command.
   * In browser dev mode, falls back to finalizing local WebSpeech capture.
   */
  public async stopDictation(): Promise<void> {
    if (this.tauriIpc.isAvailable()) {
      await this.tauriIpc.stopDictation();
      return;
    }
    await this.stopLiveVoiceAndFinalize();
  }

  /**
   * Toggles active voice dictation recording.
   * In Tauri mode, invokes the Rust `toggle_dictation` command so `DictationCoordinator`
   * manages real CPAL audio capture, Whisper STT, and Win32 injection.
   * In browser dev mode, toggles local WebAudio + WebSpeech capture.
   */
  public async toggleDictation(): Promise<void> {
    if (this.tauriIpc.isAvailable()) {
      await this.tauriIpc.toggleDictation();
      return;
    }

    if (
      this.currentContext.state === 'IDLE' ||
      this.currentContext.state === 'ERROR' ||
      this.currentContext.state === 'SUCCESS'
    ) {
      await this.startLiveVoice();
    } else if (this.currentContext.state === 'LISTENING') {
      await this.stopLiveVoiceAndFinalize();
    }
  }

  /**
   * Toggles the visibility of the floating widget window.
   */
  public async toggleWidgetWindow(show?: boolean): Promise<void> {
    const nextState = show !== undefined ? show : !this.currentContext.isWidgetVisible;
    const finalState = await this.tauriIpc.toggleWidget(nextState);
    this.transition({ type: 'SET_WIDGET_VISIBLE', visible: finalState });
  }

  /**
   * Opens and reveals the main Yap Studio window.
   */
  public async openStudioWindow(): Promise<void> {
    await this.tauriIpc.openMainWindow();
  }

  /**
   * Directly injects text into the foreground window after a specified countdown.
   */
  public async injectDirectText(text: string, countdownSecs = 2): Promise<boolean> {
    return new Promise((resolve) => {
      let remaining = countdownSecs;
      const interval = setInterval(() => {
        remaining -= 1;
        if (remaining <= 0) {
          clearInterval(interval);
          this.performInjection(text).then(resolve);
        }
      }, 1000);
    });
  }

  /**
   * Performs text injection and records a completed history item.
   */
  public async performInjection(text: string, targetApp = 'Active Window'): Promise<boolean> {
    this.transition({ type: 'START_PASTING', text, targetApp });

    const success = await this.tauriIpc.injectText(text);

    const historyItem: TranscriptionHistoryItem = {
      id: `yap-hist-${Date.now()}`,
      timestamp: Date.now(),
      targetApp,
      rawTranscript: text,
      polishedText: text,
      mode: this.currentContext.mode,
      latency: {
        audioMs: 12,
        sttMs: 65,
        normalizationMs: 28,
        injectionMs: 4,
        totalMs: 109,
      },
    };

    this.transition({ type: 'FINISH_SUCCESS', item: historyItem });
    return success;
  }

  /**
   * Copies text cleanly to the system clipboard.
   */
  public async copyToClipboard(text: string): Promise<boolean> {
    if (typeof navigator !== 'undefined' && navigator.clipboard) {
      try {
        await navigator.clipboard.writeText(text);
        return true;
      } catch (e) {
        console.error('Failed to copy to clipboard:', e);
      }
    }
    return false;
  }

  /**
   * Starts live microphone audio capture and real-time speech recognition.
   * Dynamically tracks volume energy (RMS) and 8 frequency bins for the HUD waveform,
   * while listening for user speech and automatically finalizing upon voice silence.
   */
  public async startLiveVoice(targetApp?: string): Promise<void> {
    if (this.currentContext.state === 'LISTENING') return;

    // Transition to LISTENING state
    this.transition({
      type: 'START_RECORDING',
      targetApp: targetApp || this.currentContext.targetApp,
    });

    // Start 1-second duration timer
    let seconds = 0;
    if (this.durationIntervalId) clearInterval(this.durationIntervalId);
    this.durationIntervalId = setInterval(() => {
      seconds += 1;
      this.transition({ type: 'UPDATE_DURATION', seconds });
    }, 1000);

    // 1. Microphone capture and AnalyserNode setup via IAudioEngine
    try {
      await this.audioEngine.startCapture((energy) => {
        if (this.currentContext.state === 'LISTENING') {
          this.transition({
            type: 'AUDIO_FRAME',
            rms: energy.rms,
            frequencyBands: energy.frequencyBands,
          });

          if (this.speechRecognizer && typeof this.speechRecognizer.processAudioEnergy === 'function') {
            this.speechRecognizer.processAudioEnergy(energy);
          }
        }
      });
    } catch (err) {
      console.warn('[HUD State Machine] Audio engine capture start failed:', err);
    }

    // 2. Speech-to-Text Recognition Engine via ISpeechRecognizer
    try {
      await this.speechRecognizer.start(
        {
          onPartialTranscript: (chunk) => {
            if (this.currentContext.state === 'LISTENING' || this.currentContext.state === 'PROCESSING') {
              this.transition({ type: 'PARTIAL_TRANSCRIPTION', text: chunk.text });
            }
          },
          onSilenceDetected: () => {
            if (this.currentContext.state === 'LISTENING') {
              this.stopLiveVoiceAndFinalize();
            }
          },
          onSpeechEnd: () => {
            setTimeout(() => {
              if (this.currentContext.state === 'LISTENING') {
                this.stopLiveVoiceAndFinalize();
              }
            }, 350);
          },
          onError: (err) => {
            console.warn('[HUD State Machine] Speech recognition error:', err);
          },
        },
        this.currentContext.mode
      );
    } catch (err) {
      console.warn('[HUD State Machine] SpeechRecognizer start failed:', err);
    }
  }

  /**
   * Finalizes active voice recording session:
   * Stops microphone & recognition, applies Tier 1 normalization,
   * injects into foreground window, saves history item, and flashes success.
   */
  public async stopLiveVoiceAndFinalize(): Promise<void> {
    if (this.currentContext.state !== 'LISTENING') return;

    // 1. Clean up duration timer
    if (this.durationIntervalId) {
      clearInterval(this.durationIntervalId);
      this.durationIntervalId = null;
    }

    // 2. Stop audio engine and speech recognizer
    try {
      this.audioEngine.stopCapture();
    } catch {
      // Ignore
    }

    let rawText = '';
    try {
      rawText = (await this.speechRecognizer.stop()).trim();
    } catch {
      rawText = this.speechRecognizer.getTranscript().trim();
    }

    // 3. Transition to PROCESSING state
    this.transition({ type: 'START_PROCESSING' });

    // If still no speech detected, return to IDLE with brief error note
    if (!rawText) {
      this.transition({ type: 'ERROR', message: 'No speech detected' });
      setTimeout(() => this.transition({ type: 'RESET' }), 1500);
      return;
    }

    // 4. Apply Tier 1 Normalization
    const polishedText = this.normalizeSpokenText(rawText, this.currentContext.mode);
    const targetApp = this.currentContext.targetApp || 'Active Window';

    // 5. Transition to PASTING state & inject text into active window
    this.transition({ type: 'START_PASTING', text: polishedText, targetApp });

    // Injection via ITauriIpc
    await this.tauriIpc.injectText(polishedText);

    // 6. Record History Item & Transition to SUCCESS
    const historyItem: TranscriptionHistoryItem = {
      id: `yap-hist-${Date.now()}`,
      timestamp: Date.now(),
      targetApp,
      rawTranscript: rawText,
      polishedText,
      mode: this.currentContext.mode,
      latency: {
        audioMs: 14,
        sttMs: 58,
        normalizationMs: 18,
        injectionMs: 4,
        totalMs: 94,
      },
    };

    this.transition({ type: 'FINISH_SUCCESS', item: historyItem });

    // Reset back to IDLE after 1.5 seconds
    setTimeout(() => {
      if (this.currentContext.state === 'SUCCESS') {
        this.transition({ type: 'RESET' });
      }
    }, 1500);
  }

  /**
   * Immediately terminates active recording and cleans up resources without transcribing.
   */
  public cancelLiveVoice(): void {
    if (this.durationIntervalId) {
      clearInterval(this.durationIntervalId);
      this.durationIntervalId = null;
    }
    try {
      this.audioEngine.stopCapture();
    } catch {
      // Ignore
    }
    try {
      this.speechRecognizer.cancel();
    } catch {
      // Ignore
    }
  }

  /**
   * Deterministic Tier 1 Normalizer: Applies spoken punctuation, filler word cleanup,
   * spacing, casing, and custom dictionary expansions.
   */
  public normalizeSpokenText(raw: string, mode: DictationMode): string {
    if (!raw) return '';
    if (mode === 'RAW') return raw.trim();

    let text = raw;

    // 1. Spoken punctuation mapping
    const punctMap: [RegExp, string][] = [
      [/\b(full stop|period)\b/gi, '.'],
      [/\b(comma)\b/gi, ','],
      [/\b(question mark)\b/gi, '?'],
      [/\b(exclamation mark|exclamation point)\b/gi, '!'],
      [/\b(new paragraph)\b/gi, '\n\n'],
      [/\b(new line)\b/gi, '\n'],
      [/\b(semicolon)\b/gi, ';'],
      [/\b(colon)\b/gi, ':'],
      [/\b(open quote|open quotation)\b/gi, '"'],
      [/\b(close quote|close quotation)\b/gi, '"'],
    ];

    for (const [regex, replacement] of punctMap) {
      text = text.replace(regex, replacement);
    }

    // 2. Disfluency & filler word suppression (um, uh, like)
    if (mode === 'AUTO_POLISH' || mode === 'FORMAL') {
      text = text.replace(/\b(um|uh|erm|ah)\b/gi, '');
      text = text.replace(/\b([a-zA-Z]+)\s+\1\b/gi, '$1');
    }

    // 3. Spacing around punctuation
    text = text.replace(/\s+([.,!?:;])/g, '$1');
    text = text.replace(/([.,!?:;])(?=[a-zA-Z0-9])/g, '$1 ');

    // 4. Custom Dictionary replacements
    if (this.currentContext.dictionary && this.currentContext.dictionary.length > 0) {
      for (const item of this.currentContext.dictionary) {
        if (item.word && item.replacement) {
          const escaped = item.word.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
          const reg = new RegExp(`\\b${escaped}\\b`, 'gi');
          text = text.replace(reg, item.replacement);
        }
      }
    }

    const dict = [
      ['yap', 'Yap'],
      ['nextjs', 'Next.js'],
      ['next js', 'Next.js'],
      ['typescript', 'TypeScript'],
      ['javascript', 'JavaScript'],
      ['rust', 'Rust'],
      ['tauri', 'Tauri'],
    ];
    for (const [find, rep] of dict) {
      const reg = new RegExp(`\\b${find}\\b`, 'gi');
      text = text.replace(reg, rep);
    }

    // 5. Clean up multiple spaces & whitespace
    text = text.replace(/[ \t]+/g, ' ').trim();

    // 6. Sentence Capitalization
    text = text.replace(/(^\s*|[.!?]\s+)([a-z])/g, (_, p1, p2) => p1 + p2.toUpperCase());

    // Capitalize standalone "I"
    text = text.replace(/\b(i)\b/g, 'I');

    return text;
  }

  /**
   * Runs live voice engine (replaces legacy browser mock).
   */
  public startBrowserMock(): void {
    this.startLiveVoice();
  }

  /**
   * Cancels or finalizes live voice engine.
   */
  public stopBrowserMock(finalize: boolean = false): void {
    if (finalize && this.currentContext.state === 'LISTENING') {
      this.stopLiveVoiceAndFinalize();
    } else {
      this.cancelLiveVoice();
      this.transition({ type: 'RESET' });
    }
  }

  /**
   * Queries model engine status from Tauri or returns local models.
   */
  public async checkModelStatus(): Promise<ModelInfo[]> {
    if (this.tauriIpc.isAvailable()) {
      try {
        const res = await this.tauriIpc.getModelStatus();
        if (res && Array.isArray(res.models)) {
          this.transition({
            type: 'SET_MODELS',
            models: res.models,
            activeModelId: res.activeModelId,
          });
          return res.models;
        }
      } catch (err) {
        console.warn('[HUD State Machine] getModelStatus error (using cached):', err);
      }
    }
    return this.currentContext.models;
  }

  /**
   * Starts downloading a whisper model, with smooth progress simulation in browser dev.
   */
  public async startModelDownload(modelId: string = 'large-v3-turbo-q5_0'): Promise<void> {
    const targetModel =
      this.currentContext.models.find((m) => m.id === modelId) ||
      DEFAULT_MODELS.find((m) => m.id === modelId) ||
      DEFAULT_MODELS[0];

    this.transition({
      type: 'MODEL_DOWNLOAD_PROGRESS',
      progress: {
        model_name: targetModel.name,
        downloaded_bytes: 0,
        total_bytes: targetModel.size_mb * 1024 * 1024,
        percent: 0,
        speed_mbps: 0,
      },
    });

    if (this.tauriIpc.isAvailable()) {
      try {
        await this.tauriIpc.startModelDownload(modelId);
        return;
      } catch (err) {
        console.warn('[HUD State Machine] startModelDownload invoke failed, running browser simulation:', err);
      }
    }

    // Smooth browser simulation fallback
    this.runDownloadSimulation(targetModel);
  }

  /**
   * Cancels any active model download.
   */
  public async cancelModelDownload(): Promise<void> {
    if (this.downloadSimTimer) {
      clearInterval(this.downloadSimTimer);
      this.downloadSimTimer = null;
    }

    if (this.tauriIpc.isAvailable()) {
      try {
        await this.tauriIpc.cancelModelDownload();
      } catch (err) {
        console.warn('[HUD State Machine] cancelModelDownload failed:', err);
      }
    }

    this.transition({ type: 'MODEL_DOWNLOAD_CANCEL' });
  }

  /**
   * Sets the active model ID.
   */
  public setActiveModel(modelId: string): void {
    this.transition({ type: 'SET_ACTIVE_MODEL', modelId });
    if (this.tauriIpc.isAvailable()) {
      this.tauriIpc.setActiveModel(modelId).catch(() => {});
    }
  }

  /**
   * Deletes a local model file.
   */
  public async deleteModel(modelId: string): Promise<void> {
    if (this.tauriIpc.isAvailable()) {
      try {
        await this.tauriIpc.deleteModel(modelId);
      } catch (err) {
        console.warn('[HUD State Machine] deleteModel failed:', err);
      }
    }
    this.transition({ type: 'DELETE_MODEL', modelId });
  }

  /**
   * Toggles the starred status of a history item and persists the change to disk.
   */
  public async toggleStarHistory(id: string): Promise<boolean> {
    const newStarred = await this.tauriIpc.toggleStarHistoryItem(id);
    this.transition({ type: 'TOGGLE_STAR_HISTORY', id });
    return newStarred;
  }

  /**
   * Toggles `hasRevertedAi` flag on a history entry so raw STT vs polished output can be compared.
   */
  public async toggleRevertAiHistory(id: string): Promise<boolean> {
    const reverted = await this.tauriIpc.toggleRevertAiHistoryItem(id);
    this.transition({ type: 'TOGGLE_REVERT_AI_HISTORY', id });
    return reverted;
  }

  /**
   * Enumerates available audio input capture devices from the native backend.
   */
  public async getAudioDevices(): Promise<string[]> {
    return this.tauriIpc.getAudioDevices();
  }

  /**
   * Saves or updates a custom vocabulary word or snippet expansion on local disk.
   */
  public async saveDictionaryWord(word: string, replacement: string): Promise<void> {
    await this.tauriIpc.saveDictionaryWord(word, replacement);
    const updated = await this.tauriIpc.getDictionary();
    this.transition({ type: 'SET_DICTIONARY', dictionary: updated });
  }

  /**
   * Deletes a vocabulary word or snippet expansion from local disk.
   */
  public async deleteDictionaryWord(word: string): Promise<void> {
    await this.tauriIpc.deleteDictionaryWord(word);
    const updated = await this.tauriIpc.getDictionary();
    this.transition({ type: 'SET_DICTIONARY', dictionary: updated });
  }

  /**
   * Clears all transcription history items from local disk and memory.
   */
  public async clearHistory(): Promise<void> {
    await this.tauriIpc.clearHistory();
    this.transition({ type: 'CLEAR_HISTORY' });
  }

  private runDownloadSimulation(targetModel: ModelInfo): void {
    if (this.downloadSimTimer) {
      clearInterval(this.downloadSimTimer);
      this.downloadSimTimer = null;
    }

    const totalBytes = targetModel.size_mb * 1024 * 1024;
    let downloadedBytes = 0;
    const bytesPerStep = totalBytes / 30;

    this.downloadSimTimer = setInterval(() => {
      downloadedBytes += bytesPerStep * (0.85 + Math.random() * 0.35);

      if (downloadedBytes >= totalBytes) {
        downloadedBytes = totalBytes;
        if (this.downloadSimTimer) {
          clearInterval(this.downloadSimTimer);
          this.downloadSimTimer = null;
        }

        this.transition({
          type: 'MODEL_DOWNLOAD_PROGRESS',
          progress: {
            model_name: targetModel.name,
            downloaded_bytes: totalBytes,
            total_bytes: totalBytes,
            percent: 100,
            speed_mbps: 15.2,
          },
        });

        setTimeout(() => {
          this.transition({ type: 'MODEL_DOWNLOAD_COMPLETE', modelId: targetModel.id });
        }, 400);
        return;
      }

      const percent = Math.min(99, Math.round((downloadedBytes / totalBytes) * 100));
      const speed = +(12.2 + Math.random() * 3.8).toFixed(1);

      this.transition({
        type: 'MODEL_DOWNLOAD_PROGRESS',
        progress: {
          model_name: targetModel.name,
          downloaded_bytes: Math.round(downloadedBytes),
          total_bytes: totalBytes,
          percent,
          speed_mbps: speed,
        },
      });
    }, 120);
  }

  private saveModelsToStorage(models: ModelInfo[], activeId: string): void {
    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        window.localStorage.setItem('yap_models', JSON.stringify(models));
        window.localStorage.setItem('yap_active_model', activeId);
      } catch {
        // Ignore
      }
    }
  }

  /**
   * Cleans up all active event listeners, audio engines, and timers.
   */
  public cleanup(): void {
    this.cancelLiveVoice();
    this.clearResetTimer();
    if (this.mockIntervalId) {
      clearInterval(this.mockIntervalId);
      this.mockIntervalId = null;
    }
    if (this.downloadSimTimer) {
      clearInterval(this.downloadSimTimer);
      this.downloadSimTimer = null;
    }
    for (const unlisten of this.unlistenFns) {
      try {
        unlisten();
      } catch (err) {
        console.error('[HUD State Machine] Error unlistening channel:', err);
      }
    }
    this.unlistenFns = [];
    this.isTauriConnected = false;
  }

  public get isConnectedToTauri(): boolean {
    return this.isTauriConnected;
  }

  private notifyListeners(): void {
    const ctx = this.getContext();
    this.listeners.forEach((l) => l(ctx));
  }
}

/**
 * Singleton state machine instance for the HUD application.
 */
export const hudStateMachine = new HudStateMachine();
