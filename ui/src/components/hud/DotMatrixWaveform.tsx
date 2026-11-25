import React, { useEffect, useRef } from 'react';
import { HudStateMachine } from '../../state/hudStateMachine';

export interface DotMatrixWaveformProps {
  isRecording: boolean;
  stateMachine?: HudStateMachine;
  frequencyBands?: number[]; // [0.0 - 1.0] normalized frequency bins fallback
  width?: number;
  height?: number;
  dotCount?: number;
}

/**
 * DotMatrixWaveform - High-Performance Canvas Audio Visualizer.
 *
 * Implements the signature Yap ambient audio visualizer:
 * - HiDPI 2x / devicePixelRatio crisp sub-pixel scaling (zero blurriness).
 * - Single-pass `ctx.beginPath()` / `ctx.fill()` path batching (zero GC string allocations per frame).
 * - Framerate-independent delta-time exponential smoothing (consistent at 60Hz, 120Hz, 240Hz).
 * - Hann-like acoustic speech envelope for organic, aesthetically curved dot dynamics.
 * - Direct unmanaged callback subscription to HudStateMachine bypassing React state renders.
 */
export const DotMatrixWaveform: React.FC<DotMatrixWaveformProps> = ({
  isRecording,
  stateMachine,
  frequencyBands = [0.1, 0.2, 0.4, 0.7, 0.9, 0.6, 0.3, 0.1],
  width = 115,
  height = 16,
  dotCount = 24,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const animFrameRef = useRef<number>(0);
  const smoothedBands = useRef<Float32Array>(new Float32Array(dotCount).fill(0.08));
  const latestTargetsRef = useRef<number[]>(frequencyBands);
  const lastTimeRef = useRef<number>(0);

  // 1. Direct unmanaged high-frequency audio frame listener (bypasses React reconciliation)
  useEffect(() => {
    if (!stateMachine) return;
    const unsubscribe = stateMachine.subscribeAudioFrame((frame) => {
      if (frame.frequencyBands && frame.frequencyBands.length > 0) {
        latestTargetsRef.current = frame.frequencyBands;
      }
    });
    return unsubscribe;
  }, [stateMachine]);

  // Fallback to prop-driven updates if stateMachine prop is not supplied
  useEffect(() => {
    if (!stateMachine && frequencyBands) {
      latestTargetsRef.current = frequencyBands;
    }
  }, [stateMachine, frequencyBands]);

  // 2. High-performance rendering pipeline with DPR scaling and path batching
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d', { alpha: true });
    if (!ctx) return;

    // Apply devicePixelRatio scaling for razor-sharp Retina/4K rendering
    const dpr = Math.max(2, typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 2);
    canvas.width = Math.round(width * dpr);
    canvas.height = Math.round(height * dpr);
    canvas.style.width = `${width}px`;
    canvas.style.height = `${height}px`;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    if (!isRecording) {
      ctx.clearRect(0, 0, width, height);
      return;
    }

    let phase = 0;
    lastTimeRef.current = performance.now();

    // Constant style to eliminate all GC string allocations in the animation loop
    const DOT_FILL_STYLE = '#ffffff';

    const render = (now: number) => {
      // Compute delta-time in seconds (clamped to 50ms to prevent huge jumps on tab switch)
      const dt = Math.min((now - (lastTimeRef.current || now)) / 1000, 0.05);
      lastTimeRef.current = now;

      ctx.clearRect(0, 0, width, height);

      const targets = latestTargetsRef.current;
      const bands = smoothedBands.current;
      const numTargets = targets.length || 1;

      // Delta-time exponential attack/decay smoothing
      // Attack rate = 36s^-1 (snappy response to voice onset)
      // Decay rate = 14s^-1 (smooth acoustic falloff)
      const attackFactor = 1 - Math.exp(-dt * 36);
      const decayFactor = 1 - Math.exp(-dt * 14);

      const numDots = dotCount;
      for (let i = 0; i < numDots; i++) {
        // Symmetric center-outward spectral mapping with linear interpolation
        // (vocal fundamentals in center, presence/consonants on outer bars)
        const distFromCenter = Math.abs((i + 0.5) / numDots - 0.5) * 2.0; // 0.0 (center) .. 1.0 (edge)
        const exactBin = distFromCenter * Math.max(0, numTargets - 1);
        const lowBin = Math.floor(exactBin);
        const highBin = Math.min(numTargets - 1, lowBin + 1);
        const frac = exactBin - lowBin;
        const target = (targets[lowBin] ?? 0.04) * (1 - frac) + (targets[highBin] ?? 0.04) * frac;

        const speed = target > bands[i] ? attackFactor : decayFactor;
        bands[i] += (target - bands[i]) * speed;
      }

      phase += dt * 7.5;

      const dotSize = 2.4; // Base dot size in CSS pixels
      const totalDotWidth = numDots * dotSize;
      const gap = numDots > 1 ? (width - totalDotWidth) / (numDots - 1) : 3;
      const centerY = height / 2;
      const radius = dotSize / 2;

      // Single-pass path batching: Open path once for all 24 dots, then execute 1 GPU draw call
      ctx.fillStyle = DOT_FILL_STYLE;
      ctx.beginPath();

      for (let i = 0; i < numDots; i++) {
        const energy = bands[i] ?? 0.04;
        const activeSpeech = Math.max(0, energy - 0.04);
        const sineWave = activeSpeech > 0.02 ? Math.sin(phase + i * 0.55) * (0.6 + activeSpeech * 1.8) : 0;

        // Hann-like speech envelope: peaks naturally around vocal formant center
        const normIdx = (i + 0.5) / numDots;
        const hannWeight = 0.35 + 0.65 * (0.5 * (1 - Math.cos(2 * Math.PI * normIdx)));

        // Dynamic vertical expansion based on acoustic energy & Hann envelope
        const expansionRange = height - dotSize - 1.5;
        const activeHeight = Math.max(
          dotSize,
          Math.min(height - 1.0, dotSize + (activeSpeech * expansionRange * 1.45 + sineWave) * hannWeight)
        );

        const x = i * (dotSize + gap);
        const y = centerY - activeHeight / 2;

        ctx.roundRect(x, y, dotSize, activeHeight, radius);
      }

      // Single batched draw call for the entire waveform
      ctx.fill();

      animFrameRef.current = requestAnimationFrame(render);
    };

    animFrameRef.current = requestAnimationFrame(render);

    return () => {
      cancelAnimationFrame(animFrameRef.current);
    };
  }, [isRecording, width, height, dotCount]);

  return (
    <canvas
      ref={canvasRef}
      className="block select-none pointer-events-none"
      aria-hidden="true"
    />
  );
};

export default DotMatrixWaveform;
