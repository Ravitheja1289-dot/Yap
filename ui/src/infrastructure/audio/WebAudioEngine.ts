/**
 * @file WebAudioEngine.ts
 * @brief Web Audio API adapter implementing real-time microphone capture and FFT spectrum analysis.
 *
 * Implements IAudioEngine port using browser standard AudioContext and AnalyserNode.
 * Provides real-time RMS amplitude energy calculation and 8-band frequency decomposition
 * optimized for 60/120 FPS canvas waveform rendering, with optional device selection
 * and honest error propagation when microphone access is unavailable or denied.
 */

import { AudioEnergy } from '../../core/entities/dictation';
import { IAudioEngine, AudioFrameCallback } from '../../core/ports/IAudioEngine';

const IDLE_BANDS: readonly number[] = [0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08];

export class WebAudioEngine implements IAudioEngine {
  private activeMediaStream: MediaStream | null = null;
  private activeAudioContext: AudioContext | null = null;
  private activeAnalyser: AnalyserNode | null = null;
  private animFrameId: number = 0;
  private isRunning: boolean = false;
  private selectedDeviceLabel: string = 'Default Mic (System Default)';
  private listeners: Set<AudioFrameCallback> = new Set();

  private currentEnergy: AudioEnergy = {
    rms: 0.0,
    frequencyBands: [...IDLE_BANDS],
  };

  /**
   * Configures the target microphone device label for subsequent captures.
   * When set to a non-default device label, `startCapture` resolves the matching
   * `deviceId` via `navigator.mediaDevices.enumerateDevices()`.
   */
  public setDeviceLabel(label: string): void {
    this.selectedDeviceLabel = label ? label.trim() : 'Default Mic (System Default)';
  }

  /**
   * Initializes microphone capture and the real-time FFT frequency pipeline.
   * Rejects cleanly and resets capture state if microphone permissions or Web Audio APIs fail.
   */
  public async startCapture(onFrame?: AudioFrameCallback): Promise<void> {
    if (this.isRunning) {
      if (onFrame) this.listeners.add(onFrame);
      return;
    }

    if (onFrame) {
      this.listeners.add(onFrame);
    }

    if (
      typeof navigator === 'undefined' ||
      !navigator.mediaDevices ||
      typeof navigator.mediaDevices.getUserMedia !== 'function'
    ) {
      this.stopCapture();
      throw new Error('Microphone capture API (navigator.mediaDevices.getUserMedia) is unavailable.');
    }

    this.isRunning = true;

    try {
      const matchedDeviceId = await this.resolveDeviceId(this.selectedDeviceLabel);
      const audioConstraints: MediaTrackConstraints = {
        echoCancellation: true,
        noiseSuppression: true,
        autoGainControl: true,
        ...(matchedDeviceId ? { deviceId: { exact: matchedDeviceId } } : {}),
      };

      const stream = await navigator.mediaDevices.getUserMedia({
        audio: audioConstraints,
      });

      if (!this.isRunning) {
        stream.getTracks().forEach((track) => track.stop());
        return;
      }

      this.activeMediaStream = stream;

      const AudioCtxClass =
        typeof window !== 'undefined'
          ? window.AudioContext ||
            (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext
          : undefined;

      if (!AudioCtxClass) {
        throw new Error('Web Audio API (AudioContext) is unavailable in this environment.');
      }

      const audioCtx = new AudioCtxClass();
      this.activeAudioContext = audioCtx;
      if (audioCtx.state === 'suspended') {
        await audioCtx.resume().catch(() => {});
      }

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

        let sumSq = 0;
        for (let i = 0; i < timeData.length; i++) {
          const val = (timeData[i] - 128) / 128;
          sumSq += val * val;
        }
        const rms = Math.min(1.0, Math.sqrt(sumSq / timeData.length) * 2.8);

        const bands = [0, 0, 0, 0, 0, 0, 0, 0];
        const chunkSize = Math.max(1, Math.floor(freqData.length / 8));
        for (let i = 0; i < 8; i++) {
          let sum = 0;
          for (let j = 0; j < chunkSize; j++) {
            sum += freqData[i * chunkSize + j] || 0;
          }
          bands[i] = Math.min(1.0, Math.max(0.08, sum / chunkSize / 255.0));
        }

        this.currentEnergy = { rms, frequencyBands: bands };
        this.notifyListeners(this.currentEnergy);

        this.animFrameId = requestAnimationFrame(updateFrame);
      };

      this.animFrameId = requestAnimationFrame(updateFrame);
    } catch (err) {
      this.stopCapture();
      throw err instanceof Error ? err : new Error(String(err));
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
      frequencyBands: [...IDLE_BANDS],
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

  private async resolveDeviceId(label: string): Promise<string | undefined> {
    const normalizedTarget = label.trim().toLowerCase();
    const isDefaultSelection =
      !normalizedTarget ||
      normalizedTarget === 'default mic (system default)' ||
      normalizedTarget === 'default';

    if (isDefaultSelection || typeof navigator === 'undefined' || !navigator.mediaDevices?.enumerateDevices) {
      return undefined;
    }

    try {
      const devices = await navigator.mediaDevices.enumerateDevices();
      const audioInputs = devices.filter((d) => d.kind === 'audioinput' && Boolean(d.deviceId));
      const exactMatch = audioInputs.find(
        (d) => d.label && d.label.trim().toLowerCase() === normalizedTarget
      );
      const partialMatch =
        exactMatch ||
        audioInputs.find(
          (d) =>
            d.label &&
            (d.label.trim().toLowerCase().includes(normalizedTarget) ||
              normalizedTarget.includes(d.label.trim().toLowerCase()))
        );
      return partialMatch?.deviceId;
    } catch {
      return undefined;
    }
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
}

/**
 * Default singleton instance of WebAudioEngine.
 */
export const defaultAudioEngine = new WebAudioEngine();
