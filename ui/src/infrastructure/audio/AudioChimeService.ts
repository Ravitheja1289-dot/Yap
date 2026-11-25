/**
 * @file AudioChimeService.ts
 * @brief Zero-latency acoustic chimes for dictation lifecycle feedback using Web Audio API oscillators.
 *
 * Provides crisp, zero-latency acoustic audio chimes synthesized directly via Web Audio oscillators:
 * - Start Blip: Rising frequency sweep (880Hz -> 1174Hz, A5 -> D6) signaling recording engagement.
 * - Stop Blip: Falling frequency sweep (587Hz -> 440Hz, D5 -> A4) signaling dictation completion / processing.
 * - Paste Chord: Harmonic dyad (523Hz + 659Hz, C5 + E5) signaling successful synthetic injection.
 *
 * Implements exponential gain envelopes to eliminate audio clicks/pops and complies with
 * browser autoplay policies via lazy context initialization and suspension resumption.
 */

export class AudioChimeService {
  private audioCtx: AudioContext | null = null;
  private enabled: boolean = true;
  private volume: number = 0.15; // Pleasant, non-intrusive feedback volume

  constructor(enabled: boolean = true) {
    this.enabled = enabled;
  }

  /**
   * Lazily initializes or resumes the Web Audio context.
   */
  private getAudioContext(): AudioContext | null {
    if (typeof window === 'undefined') {
      return null;
    }

    if (!this.audioCtx) {
      const AudioCtxClass =
        window.AudioContext ||
        (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      if (AudioCtxClass) {
        this.audioCtx = new AudioCtxClass();
      }
    }

    if (this.audioCtx && this.audioCtx.state === 'suspended') {
      this.audioCtx.resume().catch(() => {});
    }

    return this.audioCtx;
  }

  /**
   * Plays the start recording blip: Rising frequency sweep from 880Hz (A5) to 1174Hz (D6).
   */
  public playStartChime(): void {
    if (!this.enabled) return;
    const ctx = this.getAudioContext();
    if (!ctx) return;

    try {
      const now = ctx.currentTime;
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();

      osc.type = 'sine';
      osc.frequency.setValueAtTime(880, now);
      osc.frequency.exponentialRampToValueAtTime(1174, now + 0.08);

      // Smooth attack & exponential decay
      gain.gain.setValueAtTime(0.001, now);
      gain.gain.linearRampToValueAtTime(this.volume, now + 0.015);
      gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.09);

      osc.connect(gain);
      gain.connect(ctx.destination);

      osc.start(now);
      osc.stop(now + 0.095);

      osc.onended = () => {
        osc.disconnect();
        gain.disconnect();
      };
    } catch {
      // Graceful fallback if Web Audio is restricted
    }
  }

  /**
   * Plays the stop recording blip: Falling frequency sweep from 587Hz (D5) to 440Hz (A4).
   */
  public playStopChime(): void {
    if (!this.enabled) return;
    const ctx = this.getAudioContext();
    if (!ctx) return;

    try {
      const now = ctx.currentTime;
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();

      osc.type = 'sine';
      osc.frequency.setValueAtTime(587, now);
      osc.frequency.exponentialRampToValueAtTime(440, now + 0.09);

      gain.gain.setValueAtTime(0.001, now);
      gain.gain.linearRampToValueAtTime(this.volume * 0.9, now + 0.015);
      gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.1);

      osc.connect(gain);
      gain.connect(ctx.destination);

      osc.start(now);
      osc.stop(now + 0.105);

      osc.onended = () => {
        osc.disconnect();
        gain.disconnect();
      };
    } catch {
      // Graceful fallback
    }
  }

  /**
   * Plays the paste chord: Harmonic major third chord combining 523Hz (C5) and 659Hz (E5).
   */
  public playPasteChord(): void {
    if (!this.enabled) return;
    const ctx = this.getAudioContext();
    if (!ctx) return;

    try {
      const now = ctx.currentTime;
      const duration = 0.14;

      const osc1 = ctx.createOscillator();
      const osc2 = ctx.createOscillator();
      const gain = ctx.createGain();

      osc1.type = 'sine';
      osc1.frequency.setValueAtTime(523.25, now); // C5

      osc2.type = 'sine';
      osc2.frequency.setValueAtTime(659.25, now); // E5

      gain.gain.setValueAtTime(0.001, now);
      gain.gain.linearRampToValueAtTime(this.volume * 0.8, now + 0.02);
      gain.gain.exponentialRampToValueAtTime(0.0001, now + duration);

      osc1.connect(gain);
      osc2.connect(gain);
      gain.connect(ctx.destination);

      osc1.start(now);
      osc2.start(now);
      osc1.stop(now + duration + 0.01);
      osc2.stop(now + duration + 0.01);

      osc1.onended = () => {
        osc1.disconnect();
        osc2.disconnect();
        gain.disconnect();
      };
    } catch {
      // Graceful fallback
    }
  }

  /**
   * Sets whether acoustic sound effects are enabled.
   */
  public setEnabled(enabled: boolean): void {
    this.enabled = enabled;
  }

  /**
   * Checks whether acoustic sound effects are enabled.
   */
  public isEnabled(): boolean {
    return this.enabled;
  }

  /**
   * Adjusts chime master volume (0.0 to 1.0).
   */
  public setVolume(vol: number): void {
    this.volume = Math.max(0.0, Math.min(1.0, vol));
  }
}

export const defaultAudioChimeService = new AudioChimeService(true);
