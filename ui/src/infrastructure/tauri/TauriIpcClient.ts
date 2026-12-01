/**
 * @file TauriIpcClient.ts
 * @brief Tauri v2 desktop IPC client adapter.
 *
 * Implements the ITauriIpc port. Encapsulates all interactions with Tauri native
 * commands (invoke), event listeners (listen/emit), and window management.
 * Provides safe fallback handling and mock responses during standard browser dev server execution.
 */

import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen as tauriListen, emit as tauriEmit } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { ModelInfo } from '../../core/entities/models';
import {
  DictationMode,
  TranscriptionHistoryItem,
  YapSettings,
  DictionaryItem,
} from '../../core/entities/transcription';
import { ITauriIpc, IpcUnlistenFn } from '../../core/ports/ITauriIpc';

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
   */
  public async injectText(text: string): Promise<boolean> {
    let success = false;

    if (this.isAvailable()) {
      try {
        await invoke('inject_text', { text });
        success = true;
      } catch {
        try {
          await this.emit('yap://inject-text', { text });
          success = true;
        } catch {
          success = false;
        }
      }
    }

    if (typeof navigator !== 'undefined' && navigator.clipboard) {
      try {
        await navigator.clipboard.writeText(text);
        if (!this.isAvailable()) {
          success = true;
        }
      } catch {
        // Ignore clipboard write restrictions
      }
    }

    return success;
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
        console.warn('[TauriIpcClient] toggle_widget invoke failed, falling back:', err);
      }
    }

    // Fallback: emit toggle event to other windows
    const nextState = show !== undefined ? show : true;
    try {
      if (nextState) {
        await this.showHud();
      } else {
        await this.hideHud();
      }
    } catch {
      // Ignore
    }
    return nextState;
  }

  /**
   * Explicitly displays the floating HUD window.
   */
  public async showHud(): Promise<void> {
    if (this.isAvailable()) {
      try {
        await invoke('show_hud');
        return;
      } catch {
        // Fallback to event emit
      }
    }
    await this.emit('yap://toggle-widget', { visible: true });
  }

  /**
   * Explicitly hides the floating HUD window.
   */
  public async hideHud(): Promise<void> {
    if (this.isAvailable()) {
      try {
        await invoke('hide_hud');
        return;
      } catch {
        // Fallback to event emit
      }
    }
    await this.emit('yap://toggle-widget', { visible: false });
  }

  /**
   * Opens and reveals the main Yap Studio window.
   */
  public async openMainWindow(): Promise<void> {
    if (this.isAvailable()) {
      try {
        await invoke('open_main_window');
      } catch (err) {
        console.warn('[TauriIpcClient] Failed to open main window:', err);
      }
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
    if (!this.isAvailable()) return;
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
    }
  }

  /**
   * Queries the native backend for general engine and widget status.
   */
  public async getEngineStatus(): Promise<{ widget_visible?: boolean } | null> {
    if (!this.isAvailable()) return null;
    try {
      return await invoke<{ widget_visible?: boolean }>('get_engine_status');
    } catch {
      return null;
    }
  }

  /**
   * Retrieves transcription history from local disk persistence.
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
            latency?: {
              audioMs?: number;
              sttMs?: number;
              normalizationMs?: number;
              injectionMs?: number;
              totalMs?: number;
            };
          }>
        >('get_history');

        if (Array.isArray(items)) {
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
              latency: {
                audioMs: Math.round(audioMs),
                sttMs: Math.round(sttMs),
                normalizationMs: Math.round(normalizationMs),
                injectionMs: Math.round(injectionMs),
                totalMs: Math.round(totalMs),
              },
              starred: Boolean(item.is_starred ?? item.starred),
            };
          });
        }
      } catch (err) {
        console.warn('[TauriIpcClient] get_history invoke failed:', err);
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
        // Fallback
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
        const payload = {
          id: item.id,
          text: item.polishedText,
          raw_text: item.rawTranscript || item.polishedText,
          timestamp: item.timestamp,
          duration_seconds: (item.latency?.audioMs || 0) / 1000,
          word_count: item.polishedText ? item.polishedText.split(/\s+/).filter(Boolean).length : 0,
          target_app: item.targetApp || 'Active Window',
          mode: item.mode || 'AUTO_POLISH',
          is_starred: Boolean(item.starred),
        };
        await invoke('save_history_item', { item: payload });
        return;
      } catch (err) {
        console.warn('[TauriIpcClient] save_history_item invoke failed:', err);
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_history');
        const list = saved ? JSON.parse(saved) : [];
        const updated = [item, ...list.filter((i: TranscriptionHistoryItem) => i.id !== item.id)];
        window.localStorage.setItem('yap_history', JSON.stringify(updated.slice(0, 100)));
      } catch {
        // Fallback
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
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_history');
        if (saved) {
          const list = JSON.parse(saved);
          const filtered = list.filter((i: TranscriptionHistoryItem) => i.id !== id);
          window.localStorage.setItem('yap_history', JSON.stringify(filtered));
        }
      } catch {
        // Fallback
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
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_history');
        if (saved) {
          const list: TranscriptionHistoryItem[] = JSON.parse(saved);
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
      } catch {
        // Fallback
      }
    }
    return false;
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
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        window.localStorage.removeItem('yap_history');
      } catch {
        // Fallback
      }
    }
  }

  /**
   * Retrieves custom vocabulary and snippet macro dictionary from local disk.
   */
  public async getDictionary(): Promise<DictionaryItem[]> {
    if (this.isAvailable()) {
      try {
        const items = await invoke<DictionaryItem[]>('get_dictionary');
        if (Array.isArray(items)) {
          return items;
        }
      } catch (err) {
        console.warn('[TauriIpcClient] get_dictionary invoke failed:', err);
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_dictionary');
        if (saved) {
          return JSON.parse(saved);
        }
      } catch {
        // Fallback
      }
    }
    return [];
  }

  /**
   * Saves or updates a custom vocabulary word or snippet expansion on local disk.
   */
  public async saveDictionaryWord(word: string, replacement: string): Promise<void> {
    if (this.isAvailable()) {
      try {
        await invoke('save_dictionary_word', { word, replacement });
        return;
      } catch (err) {
        console.warn('[TauriIpcClient] save_dictionary_word invoke failed:', err);
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_dictionary');
        const list: DictionaryItem[] = saved ? JSON.parse(saved) : [];
        const trimmedWord = word.trim();
        const trimmedRep = replacement.trim();
        const existingIdx = list.findIndex((i) => i.word.toLowerCase() === trimmedWord.toLowerCase());
        if (existingIdx >= 0) {
          list[existingIdx].replacement = trimmedRep;
        } else {
          list.push({
            id: `dict-${Date.now()}`,
            word: trimmedWord,
            replacement: trimmedRep,
            is_snippet: trimmedRep.includes('\n') || trimmedRep.split(/\s+/).length > 3,
          });
        }
        window.localStorage.setItem('yap_dictionary', JSON.stringify(list));
      } catch {
        // Fallback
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
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_dictionary');
        if (saved) {
          const list: DictionaryItem[] = JSON.parse(saved);
          const trimmed = word.trim().toLowerCase();
          const filtered = list.filter((i) => i.word.toLowerCase() !== trimmed && i.id !== word);
          window.localStorage.setItem('yap_dictionary', JSON.stringify(filtered));
        }
      } catch {
        // Fallback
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
        }>('get_settings');

        if (res) {
          return {
            hotkey: res.hotkey || 'Caps Lock (Hold to Dictate)',
            dictationMode: (res.active_mode ||
              res.dictation_mode ||
              res.dictationMode ||
              'AUTO_POLISH') as DictationMode,
            audioDevice: res.audio_device || res.audioDevice || 'Default Mic (Realtek High Definition)',
            aiModel: res.ai_model || res.aiModel || 'Yap-Base.en (AVX2 / Vulkan)',
            autoPaste: res.auto_paste ?? res.autoPaste ?? true,
            soundEffects: res.sound_effects ?? res.soundEffects ?? true,
            widgetAlwaysOnTop: res.widget_always_on_top ?? res.widgetAlwaysOnTop ?? true,
            silenceThreshold: res.silence_threshold ?? res.silenceThreshold ?? 0.03,
            launchOnStartup: res.launch_on_startup ?? res.launchOnStartup ?? false,
            zeroRetention: res.zero_retention ?? res.zeroRetention ?? false,
            retentionDays: res.retention_days ?? res.retentionDays ?? 0,
          };
        }
      } catch (err) {
        console.warn('[TauriIpcClient] get_settings invoke failed:', err);
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        const saved = window.localStorage.getItem('yap_settings');
        if (saved) return JSON.parse(saved);
      } catch {
        // Fallback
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
          silence_threshold: settings.silenceThreshold ?? 0.03,
          launch_on_startup: Boolean(settings.launchOnStartup),
          audio_device: settings.audioDevice,
          ai_model: settings.aiModel,
          auto_paste: settings.autoPaste,
          sound_effects: settings.soundEffects,
          widget_always_on_top: settings.widgetAlwaysOnTop,
          zero_retention: Boolean(settings.zeroRetention),
          retention_days: settings.retentionDays ?? 0,
        };
        await invoke('save_settings', { settings: payload });
        return;
      } catch (err) {
        console.warn('[TauriIpcClient] save_settings invoke failed:', err);
      }
    }

    if (typeof window !== 'undefined' && window.localStorage) {
      try {
        window.localStorage.setItem('yap_settings', JSON.stringify(settings));
      } catch {
        // Fallback
      }
    }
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
      }
    }

    // Browser development simulation bus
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
      }
    }

    // Local simulation dispatch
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
