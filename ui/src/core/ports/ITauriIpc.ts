/**
 * @file ITauriIpc.ts
 * @brief Port interface for native desktop inter-process communication (IPC) via Tauri v2.
 *
 * Decouples the frontend presentation layer from `@tauri-apps/api/core`,
 * `@tauri-apps/api/event`, and `@tauri-apps/api/window`, enabling pure mock
 * execution in standard browser environments and deterministic unit testing.
 */

import { EngineStatus } from '../entities/dictation';
import { ModelInfo } from '../entities/models';
import {
  DictationMode,
  TranscriptionHistoryItem,
  YapSettings,
  DictionaryItem,
  NoteItem,
} from '../entities/transcription';

/**
 * Cleanup function returned when subscribing to IPC events.
 */
export type IpcUnlistenFn = () => void;

/**
 * Result returned by local Command Mode AI transformation (`run_command_transform`).
 */
export interface CommandTransformResult {
  output: string;
  usedLocalSlm: boolean;
  kind: string;
}

/**
 * Metadata about an available OTA application update from GitHub Releases.
 */
export interface AppUpdateInfo {
  version: string;
  body?: string | null;
}

/**
 * Interface representing system-level IPC operations for Yap ambient dictation.
 */
export interface ITauriIpc {
  /**
   * Indicates whether the current execution runtime is inside a native Tauri WebView.
   */
  isAvailable(): boolean;

  /**
   * Detects and returns the label of the active Tauri window (e.g. 'widget' or 'main').
   */
  getWindowLabel(): string;

  /**
   * Injects synthesized text directly into the foreground window via the native backend.
   *
   * @param text Normalized or formatted text to insert at caret.
   * @returns Promise resolving to boolean indicating injection success.
   */
  injectText(text: string): Promise<boolean>;

  /**
   * Signals the native pipeline to initiate microphone recording and VAD.
   */
  startDictation(): Promise<void>;

  /**
   * Signals the native pipeline to cease audio capture and finalize transcription.
   */
  stopDictation(): Promise<void>;

  /**
   * Signals the native pipeline to toggle dictation recording state.
   */
  toggleDictation(): Promise<void>;

  /**
   * Updates the active dictation mode on the native backend.
   */
  setDictationMode(mode: DictationMode): Promise<void>;

  /**
   * Toggles visibility of the floating HUD pill window.
   *
   * @param show Optional explicit visibility boolean.
   * @returns Promise resolving to the resulting visibility state.
   */
  toggleWidget(show?: boolean): Promise<boolean>;

  /**
   * Explicitly shows the floating HUD window.
   */
  showHud(): Promise<void>;

  /**
   * Explicitly hides the floating HUD window.
   */
  hideHud(): Promise<void>;

  /**
   * Opens and reveals the main Yap Studio window.
   */
  openMainWindow(): Promise<void>;

  /**
   * Queries the native backend for downloaded and available Whisper speech models.
   */
  getModelStatus(): Promise<{ models: ModelInfo[]; activeModelId?: string } | null>;

  /**
   * Initiates downloading a designated Whisper model by ID.
   *
   * @param modelId Model identifier (e.g. 'base.en', 'tiny.en').
   */
  startModelDownload(modelId: string): Promise<void>;

  /**
   * Cancels an active in-flight model download.
   */
  cancelModelDownload(): Promise<void>;

  /**
   * Deletes a local Whisper model file from disk.
   *
   * @param modelId Model identifier to remove.
   */
  deleteModel(modelId: string): Promise<void>;

  /**
   * Selects the active Whisper speech-to-text model on the native backend.
   *
   * @param modelId Model identifier to set as active.
   */
  setActiveModel(modelId: string): Promise<void>;

  /**
   * Queries the native backend for overall engine status (e.g. model connection, pause state, hotkey hook, memory usage).
   */
  getEngineStatus(): Promise<EngineStatus | null>;

  /**
   * Retrieves transcription history from local disk persistence.
   */
  getHistory(): Promise<TranscriptionHistoryItem[]>;

  /**
   * Persists a transcription history item to local disk.
   */
  saveHistoryItem(item: TranscriptionHistoryItem): Promise<void>;

  /**
   * Removes a transcription history item by ID from local disk.
   */
  deleteHistoryItem(id: string): Promise<void>;

  /**
   * Toggles the starred status of a history item on local disk.
   */
  toggleStarHistoryItem(id: string): Promise<boolean>;

  /**
   * Toggles AI vs raw transcript display flag (`has_reverted_ai`) on a history item.
   */
  toggleRevertAiHistoryItem(id: string): Promise<boolean>;

  /**
   * Enumerates available audio input capture devices on the local host.
   */
  getAudioDevices(): Promise<string[]>;

  /**
   * Clears all transcription history items from local disk.
   */
  clearHistory(): Promise<void>;

  /**
   * Retrieves custom vocabulary and snippet macro dictionary from local disk.
   */
  getDictionary(): Promise<DictionaryItem[]>;

  /**
   * Saves or updates a custom vocabulary word or snippet expansion on local disk.
   */
  saveDictionaryWord(word: string, replacement: string, isSnippet?: boolean): Promise<void>;

  /**
   * Deletes a vocabulary word or snippet expansion from local disk.
   */
  deleteDictionaryWord(word: string): Promise<void>;

  /**
   * Retrieves user configuration and preference settings from local disk.
   */
  getSettings(): Promise<YapSettings | null>;

  /**
   * Persists user configuration and preference settings to local disk.
   */
  saveSettings(settings: YapSettings): Promise<void>;

  /**
   * Retrieves all persisted local Voice Notes.
   */
  getNotes(): Promise<NoteItem[]>;

  /**
   * Creates or updates a local Voice Note.
   */
  saveNote(note: NoteItem): Promise<NoteItem>;

  /**
   * Deletes a local Voice Note by ID.
   */
  deleteNote(id: string): Promise<void>;

  /**
   * Applies local Command Mode AI transform to selected text or instruction.
   */
  runCommandTransform(text: string, instruction: string): Promise<CommandTransformResult>;

  /**
   * Returns the running application SemVer string (e.g. "0.1.0").
   */
  getAppVersion(): Promise<string>;

  /**
   * Queries GitHub Releases (`latest.json`) for a newer application version.
   */
  checkForUpdate(): Promise<AppUpdateInfo | null>;

  /**
   * Downloads, installs, and restarts into the latest available release.
   */
  installUpdate(): Promise<void>;

  /**
   * Subscribes to an IPC event channel.
   *
   * @param channel Event topic identifier.
   * @param handler Event consumer callback.
   * @returns Promise resolving to an unlisten teardown function.
   */
  listen<T>(channel: string, handler: (payload: T) => void): Promise<IpcUnlistenFn>;

  /**
   * Emits an IPC event to the backend or across window boundaries.
   *
   * @param channel Event topic identifier.
   * @param payload Optional event payload.
   */
  emit<T>(channel: string, payload?: T): Promise<void>;
}
