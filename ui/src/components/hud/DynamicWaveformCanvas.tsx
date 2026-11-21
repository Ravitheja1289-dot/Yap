import React, { useEffect, useRef } from 'react';

interface DynamicWaveformCanvasProps {
  isRecording: boolean;
  frequencyBands?: number[]; // 8-16 normalized frequency bins [0.0 - 1.0]
  width?: number;
  height?: number;
}

/**
 * 60 FPS Canvas Audio Waveform Visualizer.
 * Renders smooth dynamic bars ONLY while recording (zero CPU/GPU overhead when idle).
 */
export const DynamicWaveformCanvas: React.FC<DynamicWaveformCanvasProps> = ({
  isRecording,
  frequencyBands = [0.1, 0.2, 0.4, 0.7, 0.9, 0.6, 0.3, 0.1],
  width = 160,
  height = 28,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const animFrameRef = useRef<number>(0);
  const smoothedBands = useRef<number[]>(new Array(8).fill(0.1));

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

      // Smooth attack and decay exponential moving average
      const targets = frequencyBands;
      for (let i = 0; i < smoothedBands.current.length; i++) {
        const target = targets[i] || 0.05;
        const speed = target > smoothedBands.current[i] ? 0.35 : 0.15;
        smoothedBands.current[i] += (target - smoothedBands.current[i]) * speed;
      }

      phase += 0.08;

      // Draw modern audio bars at 60 FPS
      const numBars = 12;
      const barWidth = 3;
      const gap = (width - numBars * barWidth) / (numBars - 1);
      const centerY = height / 2;

      for (let i = 0; i < numBars; i++) {
        const bandIdx = Math.floor((i / numBars) * smoothedBands.current.length);
        const energy = smoothedBands.current[bandIdx] || 0.1;
        const waveOffset = Math.sin(phase + i * 0.45) * 2;
        const barHeight = Math.max(4, energy * (height - 6) + waveOffset);

        const x = i * (barWidth + gap);
        const y = centerY - barHeight / 2;

        // Gradient from cyan to purple
        const gradient = ctx.createLinearGradient(0, y, 0, y + barHeight);
        gradient.addColorStop(0, '#38BDF8'); // Cyan
        gradient.addColorStop(1, '#A855F7'); // Purple

        ctx.fillStyle = gradient;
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
  }, [isRecording, frequencyBands, width, height]);

  return (
    <canvas
      ref={canvasRef}
      width={width}
      height={height}
      className="rounded-md"
    />
  );
};
