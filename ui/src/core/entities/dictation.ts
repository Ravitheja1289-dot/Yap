/**
 * @file dictation.ts
 * @brief Domain entities and event definitions for ambient voice dictation and HUD visualization.
 *
 * Defines the primary states of the dictation lifecycle, engine telemetry, audio energy metrics,
 * transcript streaming chunks, and reactive HUD events.
 */

import { ModelInfo, ModelDownloadProgress } from './models';
import { DictationMode, TranscriptionHistoryItem, YapSettings, DictionaryItem } from './transcription';

/**
 * High-level state of the ambient voice dictation lifecycle.
 */
export type DictationState = 'IDLE' | 'LISTENING' | 'PROCESSING' | 'PASTING' | 'SUCCESS' | 'ERROR';

/**
 * Backward-compatible alias for the HUD state machine.
 */
export type HudState = DictationState;

/**
 * Re-export DictationMode for convenience from dictation entities.
 */
export type { DictationMode } from './transcription';

/**
 * Native dictation engine status telemetry returned by `get_engine_status`.
 */
export interface EngineStatus {
  status: 'ready' | 'paused' | 'no_model';
  stt_status?: string;
  model_connected: boolean;
  is_paused: boolean;
  hook_active: boolean;
  audio_device_active: boolean;
  active_mode?: DictationMode | string;
  widget_visible?: boolean;
  working_set_mb?: number | null;
  private_memory_mb?: number | null;
  hotkey?: string;
  model?: string;
  active_model?: string;
  audio_device?: string;
  silence_threshold?: number;
  vad_hangover_ms?: number;
  auto_paste?: boolean;
  dropped_key_events?: number;
}

/**
 * Real-time audio energy snapshot computed from the microphone stream.
 */
export interface AudioEnergy {
  /** Root Mean Square volume amplitude normalized to [0.0, 1.0]. */
  rms: number;
  /** Normalized frequency bands (typically 8 to 16 bands) in range [0.0, 1.0]. */
  frequencyBands: number[];
}

/**
 * Live speech recognition streaming chunk.
 */
export interface TranscriptChunk {
  /** Text content of the recognized chunk. */
  text: string;
  /** Whether the chunk has been finalized by the speech recognition engine. */
  isFinal: boolean;
  /** Epoch timestamp in milliseconds. */
  timestamp?: number;
  /** Confidence score between [0.0, 1.0] if provided by the recognizer. */
  confidence?: number;
}

/**
 * Reactive state machine context capturing the complete HUD and dictation state.
 */
export interface HudContext {
  state: HudState;
  mode: DictationMode;
  audioDurationSeconds: number;
  transcriptionStream: string;
  finalText: string;
  targetApp: string;
  errorMessage?: string;
  rmsAmplitude: number;
  frequencyBands: number[];
  history: TranscriptionHistoryItem[];
  dictionary?: DictionaryItem[];
  isWidgetVisible: boolean;
  settings: YapSettings;
  models: ModelInfo[];
  activeModelId: string;
  isDownloadingModel: boolean;
  modelDownloadProgress: ModelDownloadProgress | null;
  modelError?: string;
  isHandsFree?: boolean;
  isCommandMode?: boolean;
  modelConnected: boolean;
  isPaused: boolean;
  hookActive: boolean;
  audioDeviceActive: boolean;
  memoryUsageMb: number | null;
}

/**
 * Discrete transition events driving the HUD state machine.
 */
export type HudEvent =
  | { type: 'START_RECORDING'; targetApp?: string; handsFree?: boolean; commandMode?: boolean }
  | { type: 'AUDIO_FRAME'; rms: number; frequencyBands?: number[] }
  | { type: 'UPDATE_DURATION'; seconds: number }
  | { type: 'PARTIAL_TRANSCRIPTION'; text: string }
  | { type: 'START_PROCESSING' }
  | { type: 'START_PASTING'; text: string; targetApp?: string }
  | { type: 'FINISH_SUCCESS'; item?: TranscriptionHistoryItem }
  | { type: 'SET_MODE'; mode: DictationMode }
  | { type: 'ERROR'; message: string }
  | { type: 'RESET' }
  | { type: 'ADD_HISTORY'; item: TranscriptionHistoryItem }
  | { type: 'DELETE_HISTORY'; id: string }
  | { type: 'TOGGLE_STAR_HISTORY'; id: string }
  | { type: 'TOGGLE_REVERT_AI_HISTORY'; id: string }
  | { type: 'CLEAR_HISTORY' }
  | { type: 'SET_HISTORY'; history: TranscriptionHistoryItem[] }
  | { type: 'SET_DICTIONARY'; dictionary: DictionaryItem[] }
  | { type: 'SET_WIDGET_VISIBLE'; visible: boolean }
  | { type: 'UPDATE_SETTINGS'; settings: Partial<YapSettings> }
  | { type: 'SET_MODELS'; models: ModelInfo[]; activeModelId?: string }
  | { type: 'MODEL_DOWNLOAD_PROGRESS'; progress: ModelDownloadProgress }
  | { type: 'MODEL_DOWNLOAD_COMPLETE'; modelId: string }
  | { type: 'MODEL_DOWNLOAD_ERROR'; error: string }
  | { type: 'MODEL_DOWNLOAD_CANCEL' }
  | { type: 'SET_ACTIVE_MODEL'; modelId: string }
  | { type: 'DELETE_MODEL'; modelId: string };
