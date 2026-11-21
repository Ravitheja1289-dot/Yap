/**
 * @file hudStateMachine.ts
 * @brief HUD State Machine & Event Controller for Wispr Flow Clone.
 * 
 * Manages the transitions between:
 * - IDLE: Minimized pill or hidden
 * - LISTENING: Active mic recording, live waveform rendering
 * - PROCESSING: Audio captured, VAD/Whisper/LLM running
 * - PASTING: Synthetic Ctrl+V injection into foreground window
 * - SUCCESS: Brief checkmark flash
 * - ERROR: Shake animation and tooltip
 */

export type HudState = 'IDLE' | 'LISTENING' | 'PROCESSING' | 'PASTING' | 'SUCCESS' | 'ERROR';

export type DictationMode = 'AUTO_POLISH' | 'RAW' | 'CODE' | 'FORMAL';

export interface HudContext {
  state: HudState;
  mode: DictationMode;
  audioDurationSeconds: number;
  transcriptionStream: string;
  finalText: string;
  targetApp: string;
  errorMessage?: string;
}

export type HudEvent =
  | { type: 'START_RECORDING'; targetApp?: string }
  | { type: 'AUDIO_FRAME'; rms: number; frequencyBands: number[] }
  | { type: 'UPDATE_DURATION'; seconds: number }
  | { type: 'PARTIAL_TRANSCRIPTION'; text: string }
  | { type: 'START_PROCESSING' }
  | { type: 'START_PASTING'; text: string }
  | { type: 'FINISH_SUCCESS' }
  | { type: 'SET_MODE'; mode: DictationMode }
  | { type: 'ERROR'; message: string }
  | { type: 'RESET' };

export class HudStateMachine {
  private currentContext: HudContext;
  private listeners: Array<(context: HudContext) => void> = [];

  constructor(initialMode: DictationMode = 'AUTO_POLISH') {
    this.currentContext = {
      state: 'IDLE',
      mode: initialMode,
      audioDurationSeconds: 0,
      transcriptionStream: '',
      finalText: '',
      targetApp: 'Active Window',
    };
  }

  public getContext(): HudContext {
    return { ...this.currentContext };
  }

  public subscribe(listener: (context: HudContext) => void): () => void {
    this.listeners.push(listener);
    listener(this.getContext());
    return () => {
      this.listeners = this.listeners.filter(l => l !== listener);
    };
  }

  public transition(event: HudEvent): void {
    const prev = this.currentContext;

    switch (event.type) {
      case 'START_RECORDING':
        this.currentContext = {
          ...prev,
          state: 'LISTENING',
          audioDurationSeconds: 0,
          transcriptionStream: '',
          finalText: '',
          targetApp: event.targetApp || prev.targetApp,
          errorMessage: undefined,
        };
        break;

      case 'UPDATE_DURATION':
        if (prev.state === 'LISTENING') {
          this.currentContext = { ...prev, audioDurationSeconds: event.seconds };
        }
        break;

      case 'PARTIAL_TRANSCRIPTION':
        if (prev.state === 'LISTENING' || prev.state === 'PROCESSING') {
          this.currentContext = { ...prev, transcriptionStream: event.text };
        }
        break;

      case 'START_PROCESSING':
        if (prev.state === 'LISTENING') {
          this.currentContext = { ...prev, state: 'PROCESSING' };
        }
        break;

      case 'START_PASTING':
        this.currentContext = {
          ...prev,
          state: 'PASTING',
          finalText: event.text,
        };
        break;

      case 'FINISH_SUCCESS':
        this.currentContext = { ...prev, state: 'SUCCESS' };
        setTimeout(() => this.transition({ type: 'RESET' }), 800);
        break;

      case 'ERROR':
        this.currentContext = {
          ...prev,
          state: 'ERROR',
          errorMessage: event.message,
        };
        setTimeout(() => this.transition({ type: 'RESET' }), 2500);
        break;

      case 'SET_MODE':
        this.currentContext = { ...prev, mode: event.mode };
        break;

      case 'RESET':
        this.currentContext = {
          ...prev,
          state: 'IDLE',
          audioDurationSeconds: 0,
          transcriptionStream: '',
          finalText: '',
          errorMessage: undefined,
        };
        break;
    }

    this.notify();
  }

  private notify(): void {
    const ctx = this.getContext();
    this.listeners.forEach(l => l(ctx));
  }
}
