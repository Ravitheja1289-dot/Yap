/**
 * @file ISpeechRecognizer.ts
 * @brief Port interface for live speech recognition, token streaming, and voice activity detection (VAD).
 *
 * Decouples speech-to-text recognition from concrete implementations such as
 * the Web Speech API (webkitSpeechRecognition) or backend local Whisper STT pipelines.
 */

import { TranscriptChunk, DictationMode } from '../entities/dictation';

/**
 * Event callbacks for speech recognition streaming events.
 */
export interface SpeechRecognizerCallbacks {
  /**
   * Invoked when an interim or partial transcript chunk arrives.
   */
  onPartialTranscript?: (chunk: TranscriptChunk) => void;

  /**
   * Invoked when a finalized transcript segment is confirmed.
   */
  onFinalTranscript?: (fullText: string) => void;

  /**
   * Invoked when user speech onset is first detected.
   */
  onSpeechStart?: () => void;

  /**
   * Invoked when speech input ceases (speech end event from recognizer).
   */
  onSpeechEnd?: () => void;

  /**
   * Invoked when silence VAD threshold is exceeded after active speech.
   */
  onSilenceDetected?: () => void;

  /**
   * Invoked when a recognition or hardware error occurs.
   */
  onError?: (error: Error | string) => void;
}

/**
 * Interface representing a live speech-to-text recognition engine.
 */
export interface ISpeechRecognizer {
  /**
   * Starts speech recognition with the specified event callbacks and dictation mode.
   *
   * @param callbacks Event handlers for streaming chunks, silence triggers, and errors.
   * @param mode Optional dictation mode (e.g. AUTO_POLISH, CODE, RAW).
   */
  start(callbacks: SpeechRecognizerCallbacks, mode?: DictationMode): Promise<void>;

  /**
   * Stops listening and resolves with the complete accumulated transcript.
   *
   * @returns Promise resolving to the final recognized transcript string.
   */
  stop(): Promise<string>;

  /**
   * Immediately cancels active recognition without producing or finalizing text.
   */
  cancel(): void;

  /**
   * Returns true if speech recognition is currently listening for voice input.
   */
  isListening(): boolean;

  /**
   * Retrieves the current captured spoken text accumulated during the active session.
   */
  getTranscript(): string;

  /**
   * Optional hook to process real-time audio frame energy from WebAudio FFT AnalyserNode.
   * Enables acoustic Voice Activity Detection (VAD).
   */
  processAudioEnergy?(energy: { rms: number; frequencyBands?: number[] }): void;

  /**
   * Optional configuration for the RMS speech detection threshold.
   */
  setSpeechThreshold?(threshold: number): void;
}
