/**
 * @file models.ts
 * @brief Domain entities and metadata for Whisper automatic speech recognition models.
 *
 * Defines core types for local GGML/GGUF Whisper models, model system status,
 * and download progress indicators.
 */

/**
 * Model info descriptor matching local whisper GGML binaries.
 */
export interface ModelInfo {
  id: string;
  name: string;
  filename: string;
  size_mb: number;
  installed: boolean;
  path?: string;
}

/**
 * Extended model metadata including hardware requirements and checksum verification.
 */
export interface ModelMetadata {
  id: string;
  name: string;
  filename: string;
  size_mb: number;
  installed: boolean;
  path?: string;
  sha256?: string;
  description?: string;
  ramRequiredMb?: number;
  vramRequiredMb?: number;
}

/**
 * Live download progress metrics for active Whisper model asset downloads.
 */
export interface ModelDownloadProgress {
  model_name: string;
  downloaded_bytes: number;
  total_bytes: number;
  percent: number;
  speed_mbps: number;
}

/**
 * Aggregate status of all speech models and active engine selection.
 */
export interface ModelSystemStatus {
  models: ModelInfo[];
  activeModelId: string;
  isDownloading: boolean;
  activeDownloadProgress: ModelDownloadProgress | null;
  error?: string;
}

/**
 * Default embedded Whisper model catalog for initial boot and fallback states.
 */
export const DEFAULT_MODELS: ModelInfo[] = [
  {
    id: 'large-v3-turbo-q5_0',
    name: 'Whisper Large v3 Turbo (Q5) • Recommended',
    filename: 'ggml-large-v3-turbo-q5_0.bin',
    size_mb: 547,
    installed: false,
  },
  {
    id: 'base.en',
    name: 'Whisper Base (English) • Balanced',
    filename: 'ggml-base.en.bin',
    size_mb: 148,
    installed: false,
  },
  {
    id: 'tiny.en',
    name: 'Whisper Tiny (English) • Ultra-Fast',
    filename: 'ggml-tiny.en.bin',
    size_mb: 75,
    installed: false,
  },
  {
    id: 'small.en',
    name: 'Whisper Small (English) • High Accuracy',
    filename: 'ggml-small.en.bin',
    size_mb: 488,
    installed: false,
  },
  {
    id: 'medium.en',
    name: 'Whisper Medium (English) • Studio Grade',
    filename: 'ggml-medium.en.bin',
    size_mb: 1463,
    installed: false,
  },
];
