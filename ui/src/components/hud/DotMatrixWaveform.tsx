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

const DEFAULT_FREQUENCY_BANDS: number[] = [0.1, 0.2, 0.4, 0.7, 0.9, 0.6, 0.3, 0.1];
const DOT_FILL_STYLE = '#ffffff';
const DOT_BASE_SIZE = 2.4;

/**
 * DotMatrixWaveform - High-Performance 60 FPS Canvas Audio Visualizer.
 *
 * Implements Yap's low-overhead hardware acoustic meter:
 * - HiDPI / `devicePixelRatio` sub-pixel scaling for crisp Retina/4K edges.
 * - Single-pass `ctx.beginPath()` / `ctx.fill()` path batching (one GPU draw call per frame).
 * - Zero object, array, or string allocations inside the `requestAnimationFrame` render loop.
 * - Visibility-aware scheduler that halts `requestAnimationFrame` while `document.hidden` is true.
 * - Framerate-independent delta-time exponential smoothing with Hann-windowed vocal envelope.
 * - Respects `prefers-reduced-motion` by suppressing synthetic oscillation jitter.
 */
export const DotMatrixWaveform: React.FC<DotMatrixWaveformProps> = ({
  isRecording,
  stateMachine,
  frequencyBands = DEFAULT_FREQUENCY_BANDS,
  width = 112,
  height = 16,
  dotCount = 24,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const animFrameRef = useRef<number>(0);
  const smoothedBands = useRef<Float32Array>(new Float32Array(Math.max(1, dotCount)).fill(0.08));
  const hannWeightsRef = useRef<Float32Array>(new Float32Array(Math.max(1, dotCount)));
  const dotXPositionsRef = useRef<Float32Array>(new Float32Array(Math.max(1, dotCount)));
  const binIndicesLowRef = useRef<Uint16Array>(new Uint16Array(Math.max(1, dotCount)));
  const binFractionsRef = useRef<Float32Array>(new Float32Array(Math.max(1, dotCount)));
  const cachedTargetLenRef = useRef<number>(0);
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
    if (!stateMachine && frequencyBands && frequencyBands.length > 0) {
      latestTargetsRef.current = frequencyBands;
    }
  }, [stateMachine, frequencyBands]);

  // 2. High-performance rendering pipeline with precomputed LUTs & document.hidden gating
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d', { alpha: true });
    if (!ctx) return;

    const numDots = Math.max(1, dotCount);
    if (smoothedBands.current.length !== numDots) {
      smoothedBands.current = new Float32Array(numDots).fill(0.08);
    }
    if (hannWeightsRef.current.length !== numDots) {
      hannWeightsRef.current = new Float32Array(numDots);
    }
    if (dotXPositionsRef.current.length !== numDots) {
      dotXPositionsRef.current = new Float32Array(numDots);
    }
    if (binIndicesLowRef.current.length !== numDots) {
      binIndicesLowRef.current = new Uint16Array(numDots);
    }
    if (binFractionsRef.current.length !== numDots) {
      binFractionsRef.current = new Float32Array(numDots);
    }
    cachedTargetLenRef.current = 0;

    // Precompute geometry & Hann envelope weights outside the animation loop
    const totalDotWidth = numDots * DOT_BASE_SIZE;
    const gap = numDots > 1 ? (width - totalDotWidth) / (numDots - 1) : 3;
    const hannWeights = hannWeightsRef.current;
    const dotXs = dotXPositionsRef.current;

    for (let i = 0; i < numDots; i++) {
      const normIdx = (i + 0.5) / numDots;
      hannWeights[i] = 0.35 + 0.65 * (0.5 * (1 - Math.cos(2 * Math.PI * normIdx)));
      dotXs[i] = i * (DOT_BASE_SIZE + gap);
    }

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

    const prefersReducedMotion =
      typeof window !== 'undefined' &&
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;

    let phase = 0;
    const centerY = height / 2;
    const radius = DOT_BASE_SIZE / 2;
    const expansionRange = Math.max(1, height - DOT_BASE_SIZE - 1.5);
    const maxDotHeight = Math.max(DOT_BASE_SIZE, height - 1.0);
    const supportsRoundRect = typeof ctx.roundRect === 'function';

    const syncTargetLut = (numTargets: number) => {
      if (cachedTargetLenRef.current === numTargets) return;
      cachedTargetLenRef.current = numTargets;
      const lowArr = binIndicesLowRef.current;
      const fracArr = binFractionsRef.current;
      const maxBin = Math.max(0, numTargets - 1);
      for (let i = 0; i < numDots; i++) {
        const distFromCenter = Math.abs((i + 0.5) / numDots - 0.5) * 2.0;
        const exactBin = distFromCenter * maxBin;
        const lowBin = Math.floor(exactBin);
        lowArr[i] = lowBin;
        fracArr[i] = exactBin - lowBin;
      }
    };

    const render = (now: number) => {
      if (typeof document !== 'undefined' && document.hidden) {
        animFrameRef.current = 0;
        return;
      }

      // Compute delta-time in seconds (clamped to 50ms to prevent huge jumps)
      const dt = Math.min((now - (lastTimeRef.current || now)) / 1000, 0.05);
      lastTimeRef.current = now;

      ctx.clearRect(0, 0, width, height);

      const targets = latestTargetsRef.current;
      const numTargets = targets.length || 1;
      syncTargetLut(numTargets);

      const bands = smoothedBands.current;
      const lowBins = binIndicesLowRef.current;
      const binFracs = binFractionsRef.current;
      const maxTargetIdx = numTargets - 1;

      // Delta-time exponential attack/decay smoothing
      const attackFactor = 1 - Math.exp(-dt * 36);
      const decayFactor = 1 - Math.exp(-dt * 14);

      for (let i = 0; i < numDots; i++) {
        const lowBin = lowBins[i];
        const highBin = lowBin < maxTargetIdx ? lowBin + 1 : maxTargetIdx;
        const frac = binFracs[i];
        const lowVal = targets[lowBin] ?? 0.04;
        const highVal = targets[highBin] ?? 0.04;
        const target = lowVal + (highVal - lowVal) * frac;

        const current = bands[i];
        const speed = target > current ? attackFactor : decayFactor;
        bands[i] = current + (target - current) * speed;
      }

      if (!prefersReducedMotion) {
        phase += dt * 7.5;
      }

      // Single-pass path batching: one GPU fill call for all dots
      ctx.fillStyle = DOT_FILL_STYLE;
      ctx.beginPath();

      for (let i = 0; i < numDots; i++) {
        const energy = bands[i];
        const activeSpeech = energy > 0.04 ? energy - 0.04 : 0;
        const sineWave =
          !prefersReducedMotion && activeSpeech > 0.02
            ? Math.sin(phase + i * 0.55) * (0.6 + activeSpeech * 1.8)
            : 0;

        const rawHeight =
          DOT_BASE_SIZE + (activeSpeech * expansionRange * 1.45 + sineWave) * hannWeights[i];
        const activeHeight =
          rawHeight < DOT_BASE_SIZE
            ? DOT_BASE_SIZE
            : rawHeight > maxDotHeight
            ? maxDotHeight
            : rawHeight;

        const x = dotXs[i];
        const y = centerY - activeHeight * 0.5;

        if (supportsRoundRect) {
          ctx.roundRect(x, y, DOT_BASE_SIZE, activeHeight, radius);
        } else {
          ctx.rect(x, y, DOT_BASE_SIZE, activeHeight);
        }
      }

      ctx.fill();
      animFrameRef.current = requestAnimationFrame(render);
    };

    const startLoop = () => {
      if (typeof document !== 'undefined' && document.hidden) return;
      if (animFrameRef.current !== 0) return;
      lastTimeRef.current = performance.now();
      animFrameRef.current = requestAnimationFrame(render);
    };

    const handleVisibilityChange = () => {
      if (typeof document === 'undefined') return;
      if (document.hidden) {
        if (animFrameRef.current !== 0) {
          cancelAnimationFrame(animFrameRef.current);
          animFrameRef.current = 0;
        }
      } else {
        startLoop();
      }
    };

    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', handleVisibilityChange);
    }

    startLoop();

    return () => {
      if (typeof document !== 'undefined') {
        document.removeEventListener('visibilitychange', handleVisibilityChange);
      }
      if (animFrameRef.current !== 0) {
        cancelAnimationFrame(animFrameRef.current);
        animFrameRef.current = 0;
      }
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
