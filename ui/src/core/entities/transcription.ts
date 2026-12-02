/**
 * @file transcription.ts
 * @brief Domain entities for transcription records, history, notes, latency metrics, and user preferences.
 *
 * Provides domain models for persisted transcription items, custom dictionary entries,
 * quick voice notes, latency profiling breakdowns, and application settings.
 */

/**
 * Dictation polishing modes determining post-processing behavior.
 */
export type DictationMode = 'AUTO_POLISH' | 'RAW' | 'CODE' | 'FORMAL';

/**
 * Millisecond latency profile across the end-to-end voice processing pipeline.
 */
export interface LatencyBreakdown {
  audioMs: number;
  sttMs: number;
  normalizationMs: number;
  injectionMs: number;
  totalMs: number;
}

/**
 * Historical record of a completed dictation and injection session.
 */
export interface TranscriptionHistoryItem {
  id: string;
  timestamp: number;
  targetApp: string;
  rawTranscript: string;
  polishedText: string;
  mode: DictationMode;
  durationSeconds?: number;
  latency: LatencyBreakdown;
  starred?: boolean;
  hasRevertedAi?: boolean;
  verificationStatus?: string;
}

/**
 * Domain alias for transcription items conforming to Clean Architecture entities.
 */
export type TranscriptionItem = TranscriptionHistoryItem;

/**
 * Persisted quick voice note entry for Voice Notes inside Studio.
 */
export interface NoteItem {
  id: string;
  title: string;
  content: string;
  created_at: number;
  updated_at: number;
  is_pinned: boolean;
}

/**
 * Custom vocabulary or snippet macro expansion entry persisted to local disk.
 */
export interface DictionaryItem {
  id: string;
  word: string;
  replacement: string;
  is_snippet?: boolean;
  source?: string;
  frequencyUsed?: number;
  lastUsed?: number;
}

/**
 * Global user preferences and hardware settings for Yap ambient dictation.
 */
export interface YapSettings {
  hotkey: string;
  dictationMode: DictationMode;
  audioDevice: string;
  aiModel: string;
  autoPaste: boolean;
  soundEffects: boolean;
  widgetAlwaysOnTop: boolean;
  silenceThreshold?: number;
  launchOnStartup?: boolean;
  zeroRetention?: boolean;
  retentionDays?: number;
  localLlmUrl?: string;
  autoPunctuation?: boolean;
  formatNumbers?: boolean;
}

/**
 * Factory defaults for Yap system settings aligned with Rust StorageManager defaults.
 */
export const DEFAULT_SETTINGS: YapSettings = {
  hotkey: 'Caps Lock (Hold to Dictate)',
  dictationMode: 'AUTO_POLISH',
  audioDevice: 'Default Mic (System Default)',
  aiModel: 'large-v3-turbo-q5_0',
  autoPaste: true,
  soundEffects: true,
  widgetAlwaysOnTop: true,
  silenceThreshold: 0.03,
  launchOnStartup: false,
  zeroRetention: false,
  retentionDays: 30,
  localLlmUrl: '',
  autoPunctuation: true,
  formatNumbers: true,
};
