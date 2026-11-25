/**
 * @file WebAudioEngine.ts
 * @brief Web Audio API adapter implementing real-time microphone capture and FFT spectrum analysis.
 *
 * Implements IAudioEngine port using browser standard AudioContext and AnalyserNode.
 * Provides real-time RMS amplitude energy calculation and 8-band frequency decomposition
 * optimized for 60/120 FPS canvas waveform rendering. Includes automatic fallback simulation
 * if microphone access is denied or unavailable.
 */

import { AudioEnergy } from '../../core/entities/dictation';
import { IAudioEngine, AudioFrameCallback } from '../../core/ports/IAudioEngine';

export class WebAudioEngine implements IAudioEngine {
  private activeMediaStream: MediaStream | null = null;
  private activeAudioContext: AudioContext | null = null;
  private activeAnalyser: AnalyserNode | null = null;
  private animFrameId: number = 0;
  private isRunning: boolean = false;
  private listeners: Set<AudioFrameCallback> = new Set();

  private currentEnergy: AudioEnergy = {
    rms: 0.0,
    frequencyBands: [0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08],
  };

  /**
   * Initializes microphone capture and the real-time FFT frequency pipeline.
   */
  public async startCapture(onFrame?: AudioFrameCallback): Promise<void> {
    if (this.isRunning) {
      if (onFrame) this.listeners.add(onFrame);
      return;
    }

    if (onFrame) {
      this.listeners.add(onFrame);
    }

    this.isRunning = true;

    try {
      if (
        typeof navigator !== 'undefined' &&
        navigator.mediaDevices &&
        navigator.mediaDevices.getUserMedia
      ) {
        const stream = await navigator.mediaDevices.getUserMedia({
          audio: {
            echoCancellation: true,
            noiseSuppression: true,
            autoGainControl: true,
          },
        });

        this.activeMediaStream = stream;

        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const AudioCtxClass = window.AudioContext || (window as any).webkitAudioContext;
        if (AudioCtxClass) {
          const audioCtx = new AudioCtxClass();
          this.activeAudioContext = audioCtx;

          const source = audioCtx.createMediaStreamSource(stream);
          const analyser = audioCtx.createAnalyser();
          analyser.fftSize = 64;
          analyser.smoothingTimeConstant = 0.7;
          source.connect(analyser);
          this.activeAnalyser = analyser;

          const freqData = new Uint8Array(analyser.frequencyBinCount);
          const timeData = new Uint8Array(analyser.fftSize);

          const updateFrame = () => {
            if (!this.isRunning) return;

            analyser.getByteFrequencyData(freqData);
            analyser.getByteTimeDomainData(timeData);

            // Compute true RMS energy
            let sumSq = 0;
            for (let i = 0; i < timeData.length; i++) {
              const val = (timeData[i] - 128) / 128;
              sumSq += val * val;
            }
            const rms = Math.min(1.0, Math.sqrt(sumSq / timeData.length) * 2.8);

            // Decompose into 8 frequency bands
            const bands = [0, 0, 0, 0, 0, 0, 0, 0];
            const chunkSize = Math.max(1, Math.floor(freqData.length / 8));
            for (let i = 0; i < 8; i++) {
              let sum = 0;
              for (let j = 0; j < chunkSize; j++) {
                sum += freqData[i * chunkSize + j] || 0;
              }
              bands[i] = Math.min(1.0, Math.max(0.08, (sum / chunkSize) / 255.0));
            }

            this.currentEnergy = { rms, frequencyBands: bands };
            this.notifyListeners(this.currentEnergy);

            this.animFrameId = requestAnimationFrame(updateFrame);
          };

          this.animFrameId = requestAnimationFrame(updateFrame);
          return;
        }
      }

      this.startFallbackSimulation();
    } catch (err) {
      console.warn(
        '[WebAudioEngine] getUserMedia setup failed, activating waveform simulation:',
        err
      );
      this.startFallbackSimulation();
    }
  }

  /**
   * Immediately stops microphone capture and releases hardware resources.
   */
  public stopCapture(): void {
    this.isRunning = false;

    if (this.animFrameId) {
      cancelAnimationFrame(this.animFrameId);
      this.animFrameId = 0;
    }

    if (this.activeAnalyser) {
      try {
        this.activeAnalyser.disconnect();
      } catch {
        // Ignore
      }
      this.activeAnalyser = null;
    }

    if (this.activeMediaStream) {
      try {
        this.activeMediaStream.getTracks().forEach((track) => track.stop());
      } catch {
        // Ignore
      }
      this.activeMediaStream = null;
    }

    if (this.activeAudioContext) {
      try {
        this.activeAudioContext.close();
      } catch {
        // Ignore
      }
      this.activeAudioContext = null;
    }

    this.currentEnergy = {
      rms: 0.0,
      frequencyBands: [0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08],
    };
    this.notifyListeners(this.currentEnergy);
  }

  /**
   * Returns true if audio capture is currently running.
   */
  public isCapturing(): boolean {
    return this.isRunning;
  }

  /**
   * Retrieves the current audio energy reading.
   */
  public getEnergy(): AudioEnergy {
    return {
      rms: this.currentEnergy.rms,
      frequencyBands: [...this.currentEnergy.frequencyBands],
    };
  }

  /**
   * Subscribes an observer callback for per-frame audio energy updates.
   */
  public onFrame(callback: AudioFrameCallback): () => void {
    this.listeners.add(callback);
    return () => {
      this.listeners.delete(callback);
    };
  }

  private notifyListeners(energy: AudioEnergy): void {
    for (const listener of this.listeners) {
      try {
        listener(energy);
      } catch (err) {
        console.error('[WebAudioEngine] Error in frame listener:', err);
      }
    }
  }

  /**
   * Generates organic waveform fluctuations when microphone hardware is unavailable.
   */
  private startFallbackSimulation(): void {
    const update = () => {
      if (!this.isRunning) return;
      const bands = Array.from({ length: 8 }, () =>
        Math.min(1.0, Math.max(0.1, 0.2 + Math.random() * 0.7))
      );
      this.currentEnergy = { rms: 0.45, frequencyBands: bands };
      this.notifyListeners(this.currentEnergy);
      this.animFrameId = requestAnimationFrame(update);
    };
    this.animFrameId = requestAnimationFrame(update);
  }
}

/**
 * Default singleton instance of WebAudioEngine.
 */
export const defaultAudioEngine = new WebAudioEngine();
