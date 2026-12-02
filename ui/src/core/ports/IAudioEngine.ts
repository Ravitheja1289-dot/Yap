/**
 * @file IAudioEngine.ts
 * @brief Port interface for real-time microphone capture and audio analysis.
 *
 * Decouples the application state machine and UI components from browser/native
 * audio APIs (Web Audio API, AnalyserNode, AudioContext, or native CPAL bindings).
 */

import { AudioEnergy } from '../entities/dictation';

/**
 * Consumer callback invoked on each calculated audio frame.
 */
export type AudioFrameCallback = (energy: AudioEnergy) => void;

/**
 * Interface representing the audio capture and real-time FFT analysis engine.
 */
export interface IAudioEngine {
  /**
   * Initializes microphone capture and the real-time FFT frequency pipeline.
   *
   * @param onFrame Optional callback invoked on every animation frame with updated RMS and frequency bands.
   * @returns Promise resolving once media stream and analyser are activated.
   */
  startCapture(onFrame?: AudioFrameCallback): Promise<void>;

  /**
   * Immediately stops microphone capture, cancels animation loops,
   * releases media stream tracks, and closes the AudioContext.
   */
  stopCapture(): void;

  /**
   * Returns true if audio recording and analysis are currently active.
   */
  isCapturing(): boolean;

  /**
   * Retrieves the latest computed audio energy snapshot (RMS amplitude and 8 frequency bands).
   */
  getEnergy(): AudioEnergy;

  /**
   * Registers a subscriber callback for audio frame energy updates.
   *
   * @param callback Callback receiving real-time AudioEnergy snapshots.
   * @returns Unsubscribe function to remove the listener.
   */
  onFrame(callback: AudioFrameCallback): () => void;

  /**
   * Optional configuration for selecting a specific input device by label.
   */
  setDeviceLabel?(label: string): void;
}
