/**
 * @file TauriIpcClient.ts
 * @brief Tauri v2 desktop IPC client adapter.
 *
 * Implements the ITauriIpc port. Encapsulates all interactions with Tauri native
 * commands (invoke), event listeners (listen/emit), and window management.
 * Keeps Tauri SQLite/command errors explicit inside desktop runtime and confines
 * localStorage / clipboard fallbacks strictly to standalone browser mode (`!isAvailable()`).
 */

import { invoke, isTauri } from '@tauri-apps/api/core';
import { getVersion } from '@tauri-apps/api/app';
import { listen as tauriListen, emit as tauriEmit } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { EngineStatus } from '../../core/entities/dictation';
import { ModelInfo } from '../../core/entities/models';
import {
  DictationMode,
  TranscriptionHistoryItem,
  YapSettings,
  DictionaryItem,
  NoteItem,
  DEFAULT_SETTINGS,
} from '../../core/entities/transcription';
import { AppUpdateInfo, CommandTransformResult, ITauriIpc, IpcUnlistenFn } from '../../core/ports/ITauriIpc';

export class TauriIpcClient implements ITauriIpc {
  private localListeners: Map<string, Set<(payload: unknown) => void>> = new Map();

  /**
   * Indicates whether the current execution runtime is inside a native Tauri WebView.
   */
  public isAvailable(): boolean {
    if (typeof window === 'undefined') return false;
    try {
      return isTauri();
    } catch {
      const win = window as unknown as {
        __TAURI_INTERNALS__?: unknown;
        __TAURI__?: unknown;
      };
      return Boolean(win.__TAURI_INTERNALS__ || win.__TAURI__);
    }
  }

  /**
   * Detects whether the active window is 'widget' or 'main'.
   */
  public getWindowLabel(): string {
    if (typeof window !== 'undefined') {
      const params = new URLSearchParams(window.location.search);
      const winParam = params.get('window');
      if (winParam) return winParam;
      if (window.location.hash === '#widget') return 'widget';
      if (window.location.hash === '#main') return 'main';
    }

    if (this.isAvailable()) {
      try {
        const win = getCurrentWindow();
        if (win && win.label) {
          return win.label;
        }
      } catch (e) {
        console.warn('[TauriIpcClient] Could not retrieve window label:', e);
      }
    }

    return 'main';
  }

  /**
   * Injects synthesized text directly into the foreground window via native keyboard events.
   * Returns `false` honestly if `invoke('inject_text')` fails in Tauri.
   * Outside Tauri, falls back to system clipboard copy.
   */
  public async injectText(text: string): Promise<boolean> {
    if (this.isAvailable()) {
      try {
        await invoke('inject_text', { text });
        return true;
      } catch (err) {
        console.warn('[TauriIpcClient] inject_text invoke failed:', err);
        return false;
      }
    }

    if (typeof navigator !== 'undefined' && navigator.clipboard) {
      try {
        await navigator.clipboard.writeText(text);
        return true;
      } catch {
        return false;
      }
    }

    return false;
  }

  /**
   * Commands the native pipeline to start microphone recording and VAD.
   */
  public async startDictation(): Promise<void> {
    if (!this.isAvailable()) return;
    try {
      await invoke('start_dictation');
    } catch (err) {
      console.warn('[TauriIpcClient] start_dictation invoke failed:', err);
      throw err;
    }
  }

  /**
   * Commands the native pipeline to cease audio capture and finalize transcription.
   */
  public async stopDictation(): Promise<void> {
    if (!this.isAvailable()) return;
    try {
      await invoke('stop_dictation');
    } catch (err) {
      console.warn('[TauriIpcClient] stop_dictation invoke failed:', err);
      throw err;
    }
  }

  /**
   * Commands the native pipeline to toggle dictation recording state.
   */
  public async toggleDictation(): Promise<void> {
    if (!this.isAvailable()) return;
    try {
      await invoke('toggle_dictation');
    } catch (err) {
      console.warn('[TauriIpcClient] toggle_dictation invoke failed:', err);
      throw err;
    }
  }

  /**
   * Updates the active dictation mode on the native backend.
   */
  public async setDictationMode(mode: DictationMode): Promise<void> {
    if (!this.isAvailable()) return;
    try {
      await invoke('set_dictation_mode', { mode });
    } catch (err) {
      console.warn('[TauriIpcClient] set_dictation_mode invoke failed:', err);
      throw err;
    }
  }

  /**
   * Toggles visibility of the floating HUD widget window.
   */
  public async toggleWidget(show?: boolean): Promise<boolean> {
    if (this.isAvailable()) {
      try {
        return await invoke<boolean>('toggle_widget');
      } catch (err) {
        console.warn('[TauriIpcClient] toggle_widget invoke failed:', err);
        throw err;
      }
    }

    const nextState = show !== undefined ? show : true;
    if (nextState) {
      await this.showHud();
    } else {
      await this.hideHud();
    }
    return nextState;
  }

  /**
   * Explicitly displays the floating HUD window.
   */
  public async showHud(): Promise<void> {
    if (this.isAvailable()) {
      await invoke('show_hud');
      return;
    }
    await this.emit('yap://toggle-widget', { visible: true });
  }

  /**
   * Explicitly hides the floating HUD window.
   */
  public async hideHud(): Promise<void> {
    if (this.isAvailable()) {
      await invoke('hide_hud');
      return;
    }
    await this.emit('yap://toggle-widget', { visible: false });
  }

  /**
   * Opens and reveals the main Yap Studio window.
   */
  public async openMainWindow(): Promise<void> {
    if (!this.isAvailable()) return;
    try {
      await invoke('open_main_window');
    } catch (err) {
      console.warn('[TauriIpcClient] Failed to open main window:', err);
      throw err;
    }
  }

  /**
   * Queries the native backend for Whisper model inventory and status.
   */
  public async getModelStatus(): Promise<{ models: ModelInfo[]; activeModelId?: string } | null> {
    if (!this.isAvailable()) return null;
    try {
      const res = await invoke<{
        models?: ModelInfo[];
        active_model?: string;
        activeModelId?: string;
      }>('get_model_status');

      if (res && Array.isArray(res.models)) {
        return {
          models: res.models,
          activeModelId: res.active_model || res.activeModelId,
        };
      }
    } catch (err) {
      console.warn('[TauriIpcClient] get_model_status invoke failed:', err);
    }
    return null;
  }

  /**
   * Requests downloading a designated Whisper model by ID.
   */
  public async startModelDownload(modelId: string): Promise<void> {
    if (!this.isAvailable()) {
      throw new Error('Model downloads require the native Yap desktop application.');
    }
    await invoke('start_model_download', { model_id: modelId, modelId });
  }

  /**
   * Cancels an active in-flight model download.
   */
  public async cancelModelDownload(): Promise<void> {
    if (!this.isAvailable()) return;
    await invoke('cancel_model_download');
  }

  /**
   * Deletes a local Whisper model file from disk.
   */
  public async deleteModel(modelId: string): Promise<void> {
    if (!this.isAvailable()) return;
    await invoke('delete_model', { model_id: modelId, modelId });
  }

  /**
   * Sets the active Whisper speech-to-text model on the native backend.
   */
  public async setActiveModel(modelId: string): Promise<void> {
    if (!this.isAvailable()) return;
    try {
      await invoke('set_active_model', { model_id: modelId, modelId });
    } catch (err) {
      console.warn('[TauriIpcClient] set_active_model failed:', err);
      throw err;
    }
  }

  /**
   * Queries the native backend for general engine, hook, audio device, memory, and widget status.
   */
  public async getEngineStatus(): Promise<EngineStatus | null> {
    if (!this.isAvailable()) return null;
    try {
      return await invoke<EngineStatus>('get_engine_status');
    } catch (err) {
      console.warn('[TauriIpcClient] get_engine_status invoke failed:', err);
      return null;
    }
  }

  /**
   * Retrieves transcription history from local SQLite disk persistence (or browser localStorage outside Tauri).
   */
  public async getHistory(): Promise<TranscriptionHistoryItem[]> {
    if (this.isAvailable()) {
      try {
        const items = await invoke<
          Array<{
            id: string;
            text: string;
            raw_text?: string;
            rawTranscript?: string;
            timestamp: number;
            duration_seconds?: number;
            word_count?: number;
            target_app?: string;
            targetApp?: string;
            mode?: string;
            is_starred?: boolean;
            starred?: boolean;
            has_reverted_ai?: boolean;
            hasRevertedAi?: boolean;
            verification_status?: string;
            verificationStatus?: string;
            latency?: {
              audioMs?: number;
              sttMs?: number;
              normalizationMs?: number;
              injectionMs?: number;
              totalMs?: number;
            };
          }>
        >('get_history');

        if (!Array.isArray(items)) return [];

        return items.map((item) => {
          const audioMs = item.latency?.audioMs ?? Math.round((item.duration_seconds || 0) * 1000);
          const sttMs = item.latency?.sttMs ?? 0;
          const normalizationMs = item.latency?.normalizationMs ?? 0;
          const injectionMs = item.latency?.injectionMs ?? 0;
          const totalMs = item.latency?.totalMs ?? (sttMs + normalizationMs + injectionMs);
          return {
            id: item.id,
            timestamp: item.timestamp,
            targetApp: item.target_app || item.targetApp || 'Active Window',
            rawTranscript: item.raw_text || item.rawTranscript || item.text || '',
            polishedText: item.text,
            mode: (item.mode as DictationMode) || 'AUTO_POLISH',
            durationSeconds: item.duration_seconds,
            latency: {
              audioMs: Math.round(audioMs),
              sttMs: Math.round(sttMs),
              normalizationMs: Math.round(normalizationMs),
              injectionMs: Math.round(injectionMs),
              totalMs: Math.round(totalMs),
            },
            starred: Boolean(item.is_starred ?? item.starred),
            hasRevertedAi: Boolean(item.has_reverted_ai ?? item.hasRevertedAi),
            verificationStatus: item.verification_status ?? item.verificationStatus,
          };
        });
      } catch (err) {
        console.warn('[TauriIpcClient] get_history invoke failed:', err);
        throw err;
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_history');
        if (saved) {
          const parsed = JSON.parse(saved);
          if (Array.isArray(parsed)) return parsed;
        }
      } catch {
        // Ignore malformed localStorage cache in browser preview
      }
    }
    return [];
  }

  /**
   * Persists a completed transcription item to local disk.
   */
  public async saveHistoryItem(item: TranscriptionHistoryItem): Promise<void> {
    if (this.isAvailable()) {
      try {
        const durationSeconds =
          typeof item.durationSeconds === 'number'
            ? item.durationSeconds
            : (item.latency?.audioMs || 0) / 1000;

        const payload = {
          id: item.id,
          text: item.polishedText,
          raw_text: item.rawTranscript || item.polishedText,
          timestamp: item.timestamp,
          duration_seconds: durationSeconds,
          word_count: item.polishedText ? item.polishedText.split(/\s+/).filter(Boolean).length : 0,
          target_app: item.targetApp || 'Active Window',
          mode: item.mode || 'AUTO_POLISH',
          is_starred: Boolean(item.starred),
          has_reverted_ai: Boolean(item.hasRevertedAi),
          verification_status: item.verificationStatus ?? null,
          latency: item.latency
            ? {
                audioMs: item.latency.audioMs ?? 0,
                sttMs: item.latency.sttMs ?? 0,
                normalizationMs: item.latency.normalizationMs ?? 0,
                injectionMs: item.latency.injectionMs ?? 0,
                totalMs: item.latency.totalMs ?? 0,
              }
            : null,
        };
        await invoke('save_history_item', { item: payload });
        return;
      } catch (err) {
        console.warn('[TauriIpcClient] save_history_item invoke failed:', err);
        throw err;
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_history');
        const list = saved ? JSON.parse(saved) : [];
        const baseList = Array.isArray(list) ? list : [];
        const updated = [item, ...baseList.filter((i: TranscriptionHistoryItem) => i.id !== item.id)];
        window.localStorage.setItem('yap_history', JSON.stringify(updated.slice(0, 100)));
      } catch {
        // Ignore storage quota errors in browser preview
      }
    }
  }

  /**
   * Removes a transcription history item by ID from local disk.
   */
  public async deleteHistoryItem(id: string): Promise<void> {
    if (this.isAvailable()) {
      try {
        await invoke('delete_history_item', { id });
        return;
      } catch (err) {
        console.warn('[TauriIpcClient] delete_history_item invoke failed:', err);
        throw err;
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_history');
        if (saved) {
          const list = JSON.parse(saved);
          if (Array.isArray(list)) {
            const filtered = list.filter((i: TranscriptionHistoryItem) => i.id !== id);
            window.localStorage.setItem('yap_history', JSON.stringify(filtered));
          }
        }
      } catch {
        // Ignore browser storage errors
      }
    }
  }

  /**
   * Toggles the starred status of a history item on local disk.
   */
  public async toggleStarHistoryItem(id: string): Promise<boolean> {
    if (this.isAvailable()) {
      try {
        return await invoke<boolean>('toggle_star_history_item', { id });
      } catch (err) {
        console.warn('[TauriIpcClient] toggle_star_history_item invoke failed:', err);
        throw err;
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_history');
        if (saved) {
          const list: TranscriptionHistoryItem[] = JSON.parse(saved);
          if (Array.isArray(list)) {
            let newStarred = false;
            const updated = list.map((item) => {
              if (item.id === id) {
                newStarred = !item.starred;
                return { ...item, starred: newStarred };
              }
              return item;
            });
            window.localStorage.setItem('yap_history', JSON.stringify(updated));
            return newStarred;
          }
        }
      } catch {
        // Ignore browser storage errors
      }
    }
    return false;
  }

  /**
   * Toggles the AI revert flag (`has_reverted_ai`) of a history item on SQLite disk.
   */
  public async toggleRevertAiHistoryItem(id: string): Promise<boolean> {
    if (this.isAvailable()) {
      try {
        return await invoke<boolean>('toggle_revert_ai_history_item', { id });
      } catch (err) {
        console.warn('[TauriIpcClient] toggle_revert_ai_history_item invoke failed:', err);
        throw err;
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_history');
        if (saved) {
          const list: TranscriptionHistoryItem[] = JSON.parse(saved);
          if (Array.isArray(list)) {
            let nextVal = false;
            const updated = list.map((item) => {
              if (item.id === id) {
                nextVal = !item.hasRevertedAi;
                return { ...item, hasRevertedAi: nextVal };
              }
              return item;
            });
            window.localStorage.setItem('yap_history', JSON.stringify(updated));
            return nextVal;
          }
        }
      } catch {
        // Ignore browser storage errors
      }
    }
    return false;
  }

  /**
   * Enumerates available audio input devices via Tauri WASAPI backend or Web MediaDevices.
   */
  public async getAudioDevices(): Promise<string[]> {
    if (this.isAvailable()) {
      try {
        const devices = await invoke<string[]>('get_audio_devices');
        if (Array.isArray(devices) && devices.length > 0) {
          return devices;
        }
        return ['Default Mic (System Default)'];
      } catch (err) {
        console.warn('[TauriIpcClient] get_audio_devices invoke failed:', err);
        throw err;
      }
    }

    if (typeof navigator !== 'undefined' && navigator.mediaDevices?.enumerateDevices) {
      try {
        const media = await navigator.mediaDevices.enumerateDevices();
        const inputs = media
          .filter((d) => d.kind === 'audioinput' && Boolean(d.label))
          .map((d) => d.label);
        if (inputs.length > 0) return inputs;
      } catch {
        // Ignore permission restrictions in browser preview
      }
    }
    return ['Default Mic (System Default)'];
  }

  /**
   * Clears all transcription history items from local disk.
   */
  public async clearHistory(): Promise<void> {
    if (this.isAvailable()) {
      try {
        await invoke('clear_history');
        return;
      } catch (err) {
        console.warn('[TauriIpcClient] clear_history invoke failed:', err);
        throw err;
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        window.localStorage.removeItem('yap_history');
      } catch {
        // Ignore browser storage errors
      }
    }
  }

  /**
   * Retrieves custom vocabulary and snippet macro dictionary from local disk.
   */
  public async getDictionary(): Promise<DictionaryItem[]> {
    if (this.isAvailable()) {
      try {
        const items = await invoke<
          Array<{
            id: string;
            word: string;
            replacement: string;
            is_snippet?: boolean;
            source?: string;
            frequency_used?: number;
            frequencyUsed?: number;
            last_used?: number;
            lastUsed?: number;
          }>
        >('get_dictionary');
        if (!Array.isArray(items)) return [];

        return items.map((d) => ({
          id: d.id,
          word: d.word,
          replacement: d.replacement,
          is_snippet: d.is_snippet,
          source: d.source,
          frequencyUsed: d.frequency_used ?? d.frequencyUsed,
          lastUsed: d.last_used ?? d.lastUsed,
        }));
      } catch (err) {
        console.warn('[TauriIpcClient] get_dictionary invoke failed:', err);
        throw err;
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_dictionary');
        if (saved) {
          const parsed = JSON.parse(saved);
          if (Array.isArray(parsed)) return parsed;
        }
      } catch {
        // Ignore browser storage errors
      }
    }
    return [];
  }

  /**
   * Saves or updates a custom vocabulary word or snippet expansion on local disk.
   */
  public async saveDictionaryWord(
    word: string,
    replacement: string,
    isSnippet?: boolean
  ): Promise<void> {
    if (this.isAvailable()) {
      try {
        const payload: {
          word: string;
          replacement: string;
          is_snippet?: boolean;
          isSnippet?: boolean;
        } = { word, replacement };

        if (typeof isSnippet === 'boolean') {
          payload.is_snippet = isSnippet;
          payload.isSnippet = isSnippet;
        }

        await invoke('save_dictionary_word', payload);
        return;
      } catch (err) {
        console.warn('[TauriIpcClient] save_dictionary_word invoke failed:', err);
        throw err;
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_dictionary');
        const parsed = saved ? JSON.parse(saved) : [];
        const list: DictionaryItem[] = Array.isArray(parsed) ? parsed : [];
        const trimmedWord = word.trim();
        const trimmedRep = replacement.trim();
        const computedSnippet =
          typeof isSnippet === 'boolean'
            ? isSnippet
            : trimmedRep.includes('\n') || trimmedRep.split(/\s+/).filter(Boolean).length > 3;

        const existingIdx = list.findIndex((i) => i.word.toLowerCase() === trimmedWord.toLowerCase());
        if (existingIdx >= 0) {
          list[existingIdx].replacement = trimmedRep;
          list[existingIdx].is_snippet = computedSnippet;
        } else {
          list.push({
            id: `dict-${Date.now()}`,
            word: trimmedWord,
            replacement: trimmedRep,
            is_snippet: computedSnippet,
          });
        }
        window.localStorage.setItem('yap_dictionary', JSON.stringify(list));
      } catch {
        // Ignore browser storage errors
      }
    }
  }

  /**
   * Deletes a vocabulary word or snippet expansion from local disk.
   */
  public async deleteDictionaryWord(word: string): Promise<void> {
    if (this.isAvailable()) {
      try {
        await invoke('delete_dictionary_word', { word });
        return;
      } catch (err) {
        console.warn('[TauriIpcClient] delete_dictionary_word invoke failed:', err);
        throw err;
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_dictionary');
        if (saved) {
          const list: DictionaryItem[] = JSON.parse(saved);
          if (Array.isArray(list)) {
            const trimmed = word.trim().toLowerCase();
            const filtered = list.filter((i) => i.word.toLowerCase() !== trimmed && i.id !== word);
            window.localStorage.setItem('yap_dictionary', JSON.stringify(filtered));
          }
        }
      } catch {
        // Ignore browser storage errors
      }
    }
  }

  /**
   * Retrieves user configuration and preference settings from local disk.
   */
  public async getSettings(): Promise<YapSettings | null> {
    if (this.isAvailable()) {
      try {
        const res = await invoke<{
          active_mode?: string;
          dictation_mode?: string;
          dictationMode?: string;
          hotkey?: string;
          silence_threshold?: number;
          silenceThreshold?: number;
          launch_on_startup?: boolean;
          launchOnStartup?: boolean;
          audio_device?: string;
          audioDevice?: string;
          ai_model?: string;
          aiModel?: string;
          auto_paste?: boolean;
          autoPaste?: boolean;
          sound_effects?: boolean;
          soundEffects?: boolean;
          widget_always_on_top?: boolean;
          widgetAlwaysOnTop?: boolean;
          zero_retention?: boolean;
          zeroRetention?: boolean;
          retention_days?: number;
          retentionDays?: number;
          local_llm_url?: string | null;
          localLlmUrl?: string | null;
          auto_punctuation?: boolean;
          autoPunctuation?: boolean;
          format_numbers?: boolean;
          formatNumbers?: boolean;
        }>('get_settings');

        if (res) {
          return {
            hotkey: res.hotkey || DEFAULT_SETTINGS.hotkey,
            dictationMode: (res.active_mode ||
              res.dictation_mode ||
              res.dictationMode ||
              DEFAULT_SETTINGS.dictationMode) as DictationMode,
            audioDevice: res.audio_device || res.audioDevice || DEFAULT_SETTINGS.audioDevice,
            aiModel: res.ai_model || res.aiModel || DEFAULT_SETTINGS.aiModel,
            autoPaste: res.auto_paste ?? res.autoPaste ?? DEFAULT_SETTINGS.autoPaste,
            soundEffects: res.sound_effects ?? res.soundEffects ?? DEFAULT_SETTINGS.soundEffects,
            widgetAlwaysOnTop:
              res.widget_always_on_top ??
              res.widgetAlwaysOnTop ??
              DEFAULT_SETTINGS.widgetAlwaysOnTop,
            silenceThreshold:
              res.silence_threshold ?? res.silenceThreshold ?? DEFAULT_SETTINGS.silenceThreshold,
            launchOnStartup:
              res.launch_on_startup ?? res.launchOnStartup ?? DEFAULT_SETTINGS.launchOnStartup,
            zeroRetention: res.zero_retention ?? res.zeroRetention ?? DEFAULT_SETTINGS.zeroRetention,
            retentionDays: res.retention_days ?? res.retentionDays ?? DEFAULT_SETTINGS.retentionDays,
            localLlmUrl:
              (res.local_llm_url ?? res.localLlmUrl) || DEFAULT_SETTINGS.localLlmUrl,
            autoPunctuation:
              res.auto_punctuation ?? res.autoPunctuation ?? DEFAULT_SETTINGS.autoPunctuation,
            formatNumbers:
              res.format_numbers ?? res.formatNumbers ?? DEFAULT_SETTINGS.formatNumbers,
          };
        }
        return null;
      } catch (err) {
        console.warn('[TauriIpcClient] get_settings invoke failed:', err);
        throw err;
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_settings');
        if (saved) {
          return { ...DEFAULT_SETTINGS, ...JSON.parse(saved) };
        }
      } catch {
        // Ignore browser storage errors
      }
    }
    return null;
  }

  /**
   * Persists user configuration and preference settings to local disk.
   */
  public async saveSettings(settings: YapSettings): Promise<void> {
    if (this.isAvailable()) {
      try {
        const payload = {
          active_mode: settings.dictationMode,
          hotkey: settings.hotkey,
          silence_threshold: settings.silenceThreshold ?? DEFAULT_SETTINGS.silenceThreshold,
          launch_on_startup: Boolean(settings.launchOnStartup),
          audio_device: settings.audioDevice,
          ai_model: settings.aiModel,
          auto_paste: settings.autoPaste,
          sound_effects: settings.soundEffects,
          widget_always_on_top: settings.widgetAlwaysOnTop,
          zero_retention: Boolean(settings.zeroRetention),
          retention_days: settings.retentionDays ?? DEFAULT_SETTINGS.retentionDays,
          local_llm_url: settings.localLlmUrl?.trim() ? settings.localLlmUrl.trim() : null,
          auto_punctuation: settings.autoPunctuation ?? DEFAULT_SETTINGS.autoPunctuation,
          format_numbers: settings.formatNumbers ?? DEFAULT_SETTINGS.formatNumbers,
        };
        await invoke('save_settings', { settings: payload });
        return;
      } catch (err) {
        console.warn('[TauriIpcClient] save_settings invoke failed:', err);
        throw err;
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        window.localStorage.setItem('yap_settings', JSON.stringify(settings));
      } catch {
        // Ignore browser storage errors
      }
    }
  }

  /**
   * Retrieves all persisted local Voice Notes.
   */
  public async getNotes(): Promise<NoteItem[]> {
    if (this.isAvailable()) {
      try {
        const notes = await invoke<NoteItem[]>('get_notes');
        return Array.isArray(notes) ? notes : [];
      } catch (err) {
        console.warn('[TauriIpcClient] get_notes invoke failed:', err);
        throw err;
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_notes');
        if (saved) {
          const parsed = JSON.parse(saved);
          if (Array.isArray(parsed)) return parsed;
        }
      } catch {
        // Ignore non-JSON or malformed legacy browser data
      }
    }
    return [];
  }

  /**
   * Creates or updates a local Voice Note.
   */
  public async saveNote(note: NoteItem): Promise<NoteItem> {
    if (this.isAvailable()) {
      try {
        return await invoke<NoteItem>('save_note', { note });
      } catch (err) {
        console.warn('[TauriIpcClient] save_note invoke failed:', err);
        throw err;
      }
    }

    const now = Date.now();
    const persistedNote: NoteItem = {
      ...note,
      created_at: note.created_at || now,
      updated_at: note.updated_at || now,
    };

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const existing = await this.getNotes();
        const updated = [
          persistedNote,
          ...existing.filter((n) => n.id !== persistedNote.id),
        ];
        window.localStorage.setItem('yap_notes', JSON.stringify(updated));
      } catch {
        // Ignore browser storage errors
      }
    }

    return persistedNote;
  }

  /**
   * Deletes a local Voice Note by ID.
   */
  public async deleteNote(id: string): Promise<void> {
    if (this.isAvailable()) {
      try {
        await invoke('delete_note', { id });
        return;
      } catch (err) {
        console.warn('[TauriIpcClient] delete_note invoke failed:', err);
        throw err;
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const existing = await this.getNotes();
        const filtered = existing.filter((n) => n.id !== id);
        window.localStorage.setItem('yap_notes', JSON.stringify(filtered));
      } catch {
        // Ignore browser storage errors
      }
    }
  }

  /**
   * Executes a local Command Mode AI transformation (`run_command_transform`) in Tauri.
   */
  public async runCommandTransform(
    text: string,
    instruction: string
  ): Promise<CommandTransformResult> {
    if (!this.isAvailable()) {
      throw new Error('Command Mode transform requires the native Yap desktop application.');
    }

    try {
      return await invoke<CommandTransformResult>('run_command_transform', { text, instruction });
    } catch (err) {
      console.warn('[TauriIpcClient] run_command_transform invoke failed:', err);
      throw err;
    }
  }

  /**
   * Returns the running application version from Tauri, or '0.1.0' in browser preview.
   */
  public async getAppVersion(): Promise<string> {
    if (this.isAvailable()) {
      try {
        return await getVersion();
      } catch (err) {
        console.warn('[TauriIpcClient] getVersion failed:', err);
      }
    }
    return '0.1.0';
  }

  /**
   * Checks GitHub Releases via `tauri-plugin-updater` for a newer release.
   */
  public async checkForUpdate(): Promise<AppUpdateInfo | null> {
    if (!this.isAvailable()) {
      throw new Error('Updates can only be checked inside the Yap desktop app.');
    }
    return await invoke<AppUpdateInfo | null>('check_for_update');
  }

  /**
   * Downloads, installs, and restarts into the latest available release.
   */
  public async installUpdate(): Promise<void> {
    if (!this.isAvailable()) {
      throw new Error('Updates can only be installed inside the Yap desktop app.');
    }
    await invoke('install_update');
  }

  /**
   * Subscribes to an IPC event channel.
   */
  public async listen<T>(channel: string, handler: (payload: T) => void): Promise<IpcUnlistenFn> {
    if (this.isAvailable()) {
      try {
        const unlisten = await tauriListen<T>(channel, (event) => {
          handler(event.payload);
        });
        return unlisten;
      } catch (err) {
        console.warn(`[TauriIpcClient] Failed to bind Tauri listener for ${channel}:`, err);
        throw err;
      }
    }

    if (!this.localListeners.has(channel)) {
      this.localListeners.set(channel, new Set());
    }
    const handlers = this.localListeners.get(channel)!;
    handlers.add(handler as (payload: unknown) => void);

    return () => {
      handlers.delete(handler as (payload: unknown) => void);
    };
  }

  /**
   * Emits an IPC event to the backend or across window boundaries.
   */
  public async emit<T>(channel: string, payload?: T): Promise<void> {
    if (this.isAvailable()) {
      try {
        await tauriEmit(channel, payload);
        return;
      } catch (err) {
        console.warn(`[TauriIpcClient] Tauri emit failed for ${channel}:`, err);
        throw err;
      }
    }

    const handlers = this.localListeners.get(channel);
    if (handlers) {
      for (const handler of handlers) {
        try {
          handler(payload);
        } catch (e) {
          console.error(`[TauriIpcClient] Error in local simulation listener for ${channel}:`, e);
        }
      }
    }
  }
}

/**
 * Default singleton instance of TauriIpcClient.
 */
export const defaultTauriIpc = new TauriIpcClient();
