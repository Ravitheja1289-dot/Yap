/**
 * @file WebSpeechRecognitionAdapter.ts
 * @brief Speech Recognition adapter utilizing the Web Speech API (SpeechRecognition / webkitSpeechRecognition).
 *
 * Implements the ISpeechRecognizer port. Accumulates multi-segment finalized transcripts
 * alongside live interim tokens, detects speech onset and cessation, and provides genuine
 * acoustic Voice Activity Detection (1.4s silence detection after active speech).
 * Never fabricates canned fallback phrases when Web Speech API is absent.
 */

import { DictationMode } from '../../core/entities/dictation';
import { ISpeechRecognizer, SpeechRecognizerCallbacks } from '../../core/ports/ISpeechRecognizer';

interface SpeechRecognitionAlternativeLike {
  transcript?: string;
}

interface SpeechRecognitionResultLike {
  isFinal?: boolean;
  0?: SpeechRecognitionAlternativeLike;
}

interface SpeechRecognitionEventLike {
  resultIndex?: number;
  results?: ArrayLike<SpeechRecognitionResultLike>;
}

interface SpeechRecognitionLike {
  continuous: boolean;
  interimResults: boolean;
  lang: string;
  onresult: ((event: SpeechRecognitionEventLike) => void) | null;
  onspeechstart: (() => void) | null;
  onspeechend: (() => void) | null;
  onerror: ((event: { error?: string } | unknown) => void) | null;
  start(): void;
  stop(): void;
  abort?(): void;
}

type SpeechRecognitionConstructor = new () => SpeechRecognitionLike;

export class WebSpeechRecognitionAdapter implements ISpeechRecognizer {
  private activeRecognition: SpeechRecognitionLike | null = null;
  private listening: boolean = false;
  private finalizedTranscript: string = '';
  private capturedText: string = '';
  private lastFinalizedIndex: number = -1;
  private callbacks: SpeechRecognizerCallbacks = {};
  private hasSpoken: boolean = false;
  private silenceFired: boolean = false;
  private lastVocalTime: number = 0;
  private vadIntervalId: ReturnType<typeof setInterval> | null = null;
  private sessionStartTime: number = 0;
  private speechThreshold: number = 0.035;

  /**
   * Configures the RMS speech detection threshold used for silence VAD.
   */
  public setSpeechThreshold(threshold: number): void {
    if (Number.isFinite(threshold) && threshold >= 0 && threshold <= 1) {
      this.speechThreshold = threshold;
    }
  }

  /**
   * Starts speech recognition with the specified event callbacks and dictation mode.
   */
  public async start(callbacks: SpeechRecognizerCallbacks, _mode: DictationMode = 'AUTO_POLISH'): Promise<void> {
    this.cancel();

    this.callbacks = callbacks;
    this.finalizedTranscript = '';
    this.capturedText = '';
    this.lastFinalizedIndex = -1;
    this.hasSpoken = false;
    this.silenceFired = false;
    this.lastVocalTime = Date.now();
    this.sessionStartTime = Date.now();
    this.listening = true;

    // Genuine silence VAD check interval (checks every 100ms after active speech onset)
    this.vadIntervalId = setInterval(() => {
      if (!this.listening) return;

      const elapsedSession = (Date.now() - this.sessionStartTime) / 1000;
      const silenceDuration = Date.now() - this.lastVocalTime;

      if (this.hasSpoken && !this.silenceFired && elapsedSession >= 0.8 && silenceDuration > 1400) {
        this.silenceFired = true;
        if (this.callbacks.onSilenceDetected) {
          try {
            this.callbacks.onSilenceDetected();
          } catch (e) {
            console.error('[WebSpeechRecognitionAdapter] Error in onSilenceDetected:', e);
          }
        }
      }
    }, 100);

    try {
      if (typeof window !== 'undefined') {
        const win = window as unknown as {
          SpeechRecognition?: SpeechRecognitionConstructor;
          webkitSpeechRecognition?: SpeechRecognitionConstructor;
        };
        const SpeechRecognitionClass = win.SpeechRecognition || win.webkitSpeechRecognition;

        if (SpeechRecognitionClass) {
          const recognition = new SpeechRecognitionClass();
          this.activeRecognition = recognition;
          recognition.continuous = true;
          recognition.interimResults = true;
          recognition.lang = 'en-US';

          recognition.onresult = (event: SpeechRecognitionEventLike) => {
            const results = event?.results;
            if (!results) return;

            let interim = '';
            let newlyFinalized = '';
            const startIndex = typeof event.resultIndex === 'number' ? event.resultIndex : 0;

            for (let i = startIndex; i < results.length; i++) {
              const result = results[i];
              const transcript = result?.[0]?.transcript || '';
              if (result?.isFinal) {
                if (i > this.lastFinalizedIndex) {
                  newlyFinalized += transcript;
                  this.lastFinalizedIndex = i;
                }
              } else {
                interim += transcript;
              }
            }

            if (newlyFinalized.trim()) {
              this.finalizedTranscript = `${this.finalizedTranscript} ${newlyFinalized}`.trim();
            }

            const current = `${this.finalizedTranscript} ${interim}`.trim();
            if (current) {
              this.capturedText = current;
              this.hasSpoken = true;
              this.silenceFired = false;
              this.lastVocalTime = Date.now();

              this.callbacks.onPartialTranscript?.({
                text: current,
                isFinal: Boolean(newlyFinalized.trim()) && !interim.trim(),
                timestamp: Date.now(),
              });
            }
          };

          recognition.onspeechstart = () => {
            this.hasSpoken = true;
            this.silenceFired = false;
            this.lastVocalTime = Date.now();
            this.callbacks.onSpeechStart?.();
          };

          recognition.onspeechend = () => {
            this.callbacks.onSpeechEnd?.();
          };

          recognition.onerror = (e: unknown) => {
            const errMsg =
              e && typeof e === 'object' && 'error' in e
                ? String((e as { error?: unknown }).error)
                : String(e);
            console.warn('[WebSpeechRecognitionAdapter] Event error:', errMsg);
            this.callbacks.onError?.(errMsg);
          };

          recognition.start();
          return;
        }
      }

      this.callbacks.onError?.('Web Speech API is unavailable outside desktop Whisper runtime');
    } catch (err) {
      console.warn('[WebSpeechRecognitionAdapter] Failed to start native speech recognition:', err);
      this.callbacks.onError?.(err instanceof Error ? err : String(err));
    }
  }

  /**
   * Processes real-time audio frame energy from WebAudio FFT AnalyserNode
   * for acoustic Voice Activity Detection (VAD) silence timing.
   */
  public processAudioEnergy(energy: { rms: number; frequencyBands?: number[] }): void {
    if (!this.listening) return;

    if (energy.rms > this.speechThreshold) {
      const wasSpeaking = this.hasSpoken;
      this.hasSpoken = true;
      this.silenceFired = false;
      this.lastVocalTime = Date.now();

      if (!wasSpeaking) {
        this.callbacks.onSpeechStart?.();
      }
    }
  }

  /**
   * Stops active speech recognition and returns the accumulated recognized text,
   * or `''` if no real speech was recognized.
   */
  public async stop(): Promise<string> {
    this.listening = false;

    if (this.vadIntervalId) {
      clearInterval(this.vadIntervalId);
      this.vadIntervalId = null;
    }

    if (this.activeRecognition) {
      try {
        this.activeRecognition.stop();
      } catch {
        // Ignore
      }
      this.activeRecognition = null;
    }

    const finalResult = (this.capturedText || this.finalizedTranscript).trim();

    if (finalResult && this.callbacks.onFinalTranscript) {
      this.callbacks.onFinalTranscript(finalResult);
    }

    return finalResult;
  }

  /**
   * Cancels active recognition without triggering finalization callbacks.
   */
  public cancel(): void {
    this.listening = false;

    if (this.vadIntervalId) {
      clearInterval(this.vadIntervalId);
      this.vadIntervalId = null;
    }

    if (this.activeRecognition) {
      try {
        this.activeRecognition.abort?.();
        this.activeRecognition.stop?.();
      } catch {
        // Ignore
      }
      this.activeRecognition = null;
    }

    this.finalizedTranscript = '';
    this.capturedText = '';
    this.lastFinalizedIndex = -1;
    this.hasSpoken = false;
    this.silenceFired = false;
  }

  /**
   * Returns whether recognition is active.
   */
  public isListening(): boolean {
    return this.listening;
  }

  /**
   * Returns the current captured transcript.
   */
  public getTranscript(): string {
    return this.capturedText || this.finalizedTranscript;
  }
}

/**
 * Default singleton instance of WebSpeechRecognitionAdapter.
 */
export const defaultSpeechRecognizer = new WebSpeechRecognitionAdapter();
