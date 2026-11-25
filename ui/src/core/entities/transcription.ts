/**
 * @file transcription.ts
 * @brief Domain entities for transcription records, history, latency metrics, and user preferences.
 *
 * Provides domain models for persisted transcription items, filter tags,
 * latency profiling breakdowns, and application settings.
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
  latency: LatencyBreakdown;
  starred?: boolean;
}

/**
 * Domain alias for transcription items conforming to Clean Architecture entities.
 */
export type TranscriptionItem = TranscriptionHistoryItem;

/**
 * Filter tags for querying transcription history feeds.
 */
export type FilterTag = 'ALL' | 'TODAY' | 'CODE' | 'FORMAL' | 'STARRED' | string;

/**
 * Custom vocabulary or snippet macro expansion entry persisted to local disk.
 */
export interface DictionaryItem {
  id: string;
  word: string;
  replacement: string;
  is_snippet?: boolean;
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
}

/**
 * Factory defaults for Yap system settings.
 */
export const DEFAULT_SETTINGS: YapSettings = {
  hotkey: 'Caps Lock (Hold to Dictate)',
  dictationMode: 'AUTO_POLISH',
  audioDevice: 'Default Mic (Realtek High Definition)',
  aiModel: 'Yap-Base.en (AVX2 / Vulkan)',
  autoPaste: true,
  soundEffects: true,
  widgetAlwaysOnTop: true,
  silenceThreshold: 0.03,
  launchOnStartup: false,
  zeroRetention: false,
  retentionDays: 0,
};
