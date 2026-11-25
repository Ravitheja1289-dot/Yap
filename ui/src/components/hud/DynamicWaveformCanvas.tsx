import React, { useEffect, useRef } from 'react';

interface DynamicWaveformCanvasProps {
  isRecording: boolean;
  frequencyBands?: number[]; // 8-16 normalized frequency bins [0.0 - 1.0]
  width?: number;
  height?: number;
}

/**
 * 60/120 FPS Canvas Audio Waveform Visualizer.
 * Renders crisp solid monochrome dynamic audio bars ONLY while recording (zero CPU/GPU overhead when idle).
 * Uses ref-based target tracking to decouple high-frequency audio frames from React re-renders.
 */
export const DynamicWaveformCanvas: React.FC<DynamicWaveformCanvasProps> = ({
  isRecording,
  frequencyBands = [0.1, 0.2, 0.4, 0.7, 0.9, 0.6, 0.3, 0.1],
  width = 160,
  height = 28,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const animFrameRef = useRef<number>(0);
  const smoothedBands = useRef<number[]>(new Array(16).fill(0.1));
  const latestTargetsRef = useRef<number[]>(frequencyBands);

  useEffect(() => {
    latestTargetsRef.current = frequencyBands;
  }, [frequencyBands]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    // Zero idle rendering: If not recording, clear canvas once and completely halt animation loop
    if (!isRecording) {
      ctx.clearRect(0, 0, width, height);
      return;
    }

    let phase = 0;

    const render = () => {
      ctx.clearRect(0, 0, width, height);

      // Smooth attack and decay exponential moving average against latest audio frame targets
      const targets = latestTargetsRef.current;
      for (let i = 0; i < smoothedBands.current.length; i++) {
        const targetIdx = i % (targets.length || 1);
        const target = targets[targetIdx] ?? 0.08;
        const speed = target > smoothedBands.current[i] ? 0.4 : 0.2;
        smoothedBands.current[i] += (target - smoothedBands.current[i]) * speed;
      }

      phase += 0.08;

      // Draw modern audio bars dynamically sized to width
      const barWidth = width > 240 ? 5 : 3;
      const desiredGap = width > 240 ? 4 : 2;
      const numBars = Math.max(8, Math.min(48, Math.floor(width / (barWidth + desiredGap))));
      const totalBarSpace = numBars * barWidth;
      const gap = numBars > 1 ? (width - totalBarSpace) / (numBars - 1) : desiredGap;
      const centerY = height / 2;

      for (let i = 0; i < numBars; i++) {
        const bandIdx = Math.floor((i / numBars) * smoothedBands.current.length);
        const energy = smoothedBands.current[bandIdx] ?? 0.12;
        const waveOffset = Math.sin(phase + i * 0.45) * 1.5;
        const barHeight = Math.max(4, Math.min(height - 4, (energy * 1.8) * (height - 6) + waveOffset));

        const x = i * (barWidth + gap);
        const y = centerY - barHeight / 2;

        // Pure solid monochrome styling (no gradients)
        ctx.fillStyle = '#f4f4f5';
        ctx.beginPath();
        ctx.roundRect(x, y, barWidth, barHeight, 2);
        ctx.fill();
      }

      animFrameRef.current = requestAnimationFrame(render);
    };

    animFrameRef.current = requestAnimationFrame(render);

    return () => {
      cancelAnimationFrame(animFrameRef.current);
    };
  }, [isRecording, width, height]);

  return (
    <canvas
      ref={canvasRef}
      width={width}
      height={height}
      className="rounded-md"
    />
  );
};
export default DynamicWaveformCanvas;
