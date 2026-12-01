//! # Low-Latency Audio Capture & Ring Buffer Subsystem
//!
//! Captures microphone or system loopback audio via Windows WASAPI (`cpal`), streams samples into
//! a zero-allocation lock-free SPSC circular ring buffer (`rtrb`), resamples to 16 kHz mono float,
//! and triggers sub-15ms auditory feedback chimes.
//!
//! ## Architectural Features:
//! - **Chunked SPSC Slice Transfer**: CPAL callback writes directly to `rtrb` via `producer.write_chunk()`,
//!   completely eliminating per-sample atomic fence loops (48,000/sec down to ~100/sec).
//! - **10ms Low-Latency Buffering**: Configured with `cpal::BufferSize::Fixed(480)`.
//! - **Multi-Format Ingestion**: Supports `SampleFormat::F32`, `SampleFormat::I16`, and `SampleFormat::I32`
//!   (including 24-bit PCM packed in 32-bit slots).
//! - **AVX2 SIMD Stereo Downmixing**: Downmixes interleaved stereo to mono using AVX2 horizontal addition
//!   and permutation instructions (`stereo_to_mono_avx2`), with scalar fallback.
//! - **Zero Frame-Loss Resampler FIFO**: Retains leftover sub-chunk audio frames across resampling iterations.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use rtrb::{Consumer, RingBuffer};
use rubato::{FftFixedInOut, Resampler};
use thiserror::Error;

pub const WHISPER_SAMPLE_RATE: u32 = 16000;

#[derive(Error, Debug)]
pub enum AudioError {
    #[error("No operational audio endpoint found: {0}")]
    DeviceNotFound(String),
    #[error("Failed to query device configurations: {0}")]
    ConfigError(#[from] cpal::DefaultStreamConfigError),
    #[error("Failed to build audio stream: {0}")]
    BuildStreamError(#[from] cpal::BuildStreamError),
    #[error("Failed to play audio stream: {0}")]
    PlayStreamError(#[from] cpal::PlayStreamError),
    #[error("Resampling error: {0}")]
    ResampleFailed(String),
}

/// Converts a 16-bit signed PCM integer sample into a normalized float in `[-1.0, 1.0]`.
#[inline]
pub fn i16_to_f32(sample: i16) -> f32 {
    (sample as f32) / 32768.0
}

/// Converts a 24-bit signed PCM sample packed in little-endian 3-byte slice into normalized float.
#[inline]
pub fn i24_bytes_to_f32(bytes: [u8; 3]) -> f32 {
    let sign_extended = i32::from_le_bytes([
        bytes[0],
        bytes[1],
        bytes[2],
        if bytes[2] & 0x80 != 0 { 0xFF } else { 0x00 },
    ]);
    (sign_extended as f32) / 8_388_608.0
}

/// Converts a 32-bit signed PCM integer sample (or 24-bit in 32-bit container) into normalized float.
#[inline]
pub fn i32_to_f32(sample: i32) -> f32 {
    (sample as f32) / 2_147_483_648.0
}

/// Downmixes interleaved stereo audio `[L0, R0, L1, R1, ...]` to mono `[M0, M1, ...]`
/// using AVX2 SIMD instructions.
///
/// # Safety
/// The caller must ensure the host CPU supports AVX2 (e.g. via `is_x86_feature_detected!("avx2")`).
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
pub unsafe fn stereo_to_mono_avx2(interleaved: &[f32], dst: &mut [f32]) {
    use std::arch::x86_64::*;

    let n_frames = dst.len().min(interleaved.len() / 2);
    let mut i = 0;

    let half = _mm256_set1_ps(0.5);
    // Permutation mask to reorder hadd output lanes:
    // hadd produces: Lane 0 = [0, 1, 4, 5], Lane 1 = [2, 3, 6, 7]
    // Reordered: [0, 1, 2, 3, 4, 5, 6, 7]
    let perm_mask = _mm256_setr_epi32(0, 1, 4, 5, 2, 3, 6, 7);

    // Process 8 frames (16 input floats -> 8 output floats) per iteration
    while i + 8 <= n_frames {
        let in_ptr = interleaved.as_ptr().add(i * 2);
        let v0 = _mm256_loadu_ps(in_ptr);
        let v1 = _mm256_loadu_ps(in_ptr.add(8));

        // Horizontal addition: [L0+R0, L1+R1, L4+R4, L5+R5] | [L2+R2, L3+R3, L6+R6, L7+R7]
        let hadd = _mm256_hadd_ps(v0, v1);

        // Permute to chronological order: [0, 1, 2, 3, 4, 5, 6, 7]
        let perm = _mm256_permutevar8x32_ps(hadd, perm_mask);

        // Average channels by multiplying by 0.5
        let mono = _mm256_mul_ps(perm, half);

        _mm256_storeu_ps(dst.as_mut_ptr().add(i), mono);
        i += 8;
    }

    // Scalar fallback for remaining 1..7 frames
    while i < n_frames {
        let left = *interleaved.get_unchecked(i * 2);
        let right = *interleaved.get_unchecked(i * 2 + 1);
        *dst.get_unchecked_mut(i) = (left + right) * 0.5;
        i += 1;
    }
}

/// Scalar fallback for stereo-to-mono downmixing.
pub fn stereo_to_mono_scalar(interleaved: &[f32], dst: &mut [f32]) {
    let n_frames = dst.len().min(interleaved.len() / 2);
    for (i, frame) in interleaved[..n_frames * 2].chunks_exact(2).enumerate() {
        dst[i] = (frame[0] + frame[1]) * 0.5;
    }
}

/// Hardware-accelerated stereo to mono downmixer.
/// Automatically detects AVX2 support at runtime, falling back to scalar loop if absent.
pub fn stereo_to_mono(interleaved: &[f32], dst: &mut [f32]) {
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx2") {
            unsafe {
                stereo_to_mono_avx2(interleaved, dst);
            }
            return;
        }
    }
    stereo_to_mono_scalar(interleaved, dst);
}

/// Convenience helper to downmix stereo audio and append directly to a destination `Vec<f32>`.
pub fn stereo_to_mono_append(interleaved: &[f32], output: &mut Vec<f32>) {
    let frames = interleaved.len() / 2;
    if frames == 0 {
        return;
    }
    output.reserve(frames);
    let start_len = output.len();
    output.resize(start_len + frames, 0.0);
    stereo_to_mono(interleaved, &mut output[start_len..]);
}

/// Real-time audio capture engine built on top of WASAPI.
pub struct AudioCaptureEngine {
    device: cpal::Device,
    config: StreamConfig,
    sample_format: SampleFormat,
    active_stream: Option<Stream>,
    overflow_count: Arc<AtomicU64>,
}

impl AudioCaptureEngine {
    /// Initializes the audio capture device (Microphone or WASAPI Loopback).
    /// Configures 10ms low-latency fixed buffer size (480 frames at 48kHz).
    pub fn new(loopback: bool) -> Result<Self, AudioError> {
        let host = cpal::default_host();

        let (device, default_config) = if loopback {
            let dev = host
                .default_output_device()
                .ok_or_else(|| AudioError::DeviceNotFound("No default output for loopback".into()))?;
            let cfg = dev.default_output_config()?;
            (dev, cfg)
        } else {
            let dev = host
                .default_input_device()
                .ok_or_else(|| AudioError::DeviceNotFound("No default input microphone".into()))?;
            let cfg = dev.default_input_config()?;
            (dev, cfg)
        };

        let sample_format = default_config.sample_format();
        let mut config: StreamConfig = default_config.into();
        // Configure 10ms low-latency fixed buffer size (480 frames at 48kHz)
        config.buffer_size = cpal::BufferSize::Fixed(480);

        Ok(Self {
            device,
            config,
            sample_format,
            active_stream: None,
            overflow_count: Arc::new(AtomicU64::new(0)),
        })
    }

    /// Starts audio capture, returning an SPSC consumer for background processing.
    ///
    /// # Real-Time Audio Guarantees
    /// The WASAPI stream callback runs on a high-priority OS multimedia thread.
    /// It writes via `producer.write_chunk()` with chunked slice copying, eliminating
    /// per-sample atomic fences and guaranteeing ZERO heap allocation and ZERO blocking locks.
    pub fn start_stream(&mut self, capacity_seconds: f32) -> Result<Consumer<f32>, AudioError> {
        let channels = self.config.channels as usize;
        let sample_rate = self.config.sample_rate.0 as usize;
        let capacity = ((sample_rate * channels) as f32 * capacity_seconds) as usize;

        let (mut producer, consumer) = RingBuffer::<f32>::new(capacity);
        let overflow = self.overflow_count.clone();

        let err_fn = |err| {
            eprintln!("[ERROR] WASAPI Audio stream error: {err}");
        };

        let stream = match self.sample_format {
            SampleFormat::F32 => self.device.build_input_stream(
                &self.config,
                move |data: &[f32], _| {
                    // --- REAL TIME THREAD CRITICAL SECTION ---
                    // Chunked slice copy eliminates 48,000/sec per-sample atomic fence loop
                    match producer.write_chunk(data.len()) {
                        Ok(mut chunk) => {
                            let (first, second) = chunk.as_mut_slices();
                            let first_len = first.len();
                            first.copy_from_slice(&data[..first_len]);
                            second.copy_from_slice(&data[first_len..]);
                            chunk.commit_all();
                        }
                        Err(_) => {
                            overflow.fetch_add(data.len() as u64, Ordering::Relaxed);
                        }
                    }
                },
                err_fn,
                None,
            )?,
            SampleFormat::I16 => self.device.build_input_stream(
                &self.config,
                move |data: &[i16], _| {
                    match producer.write_chunk(data.len()) {
                        Ok(mut chunk) => {
                            let (first, second) = chunk.as_mut_slices();
                            let first_len = first.len();
                            for (out, &sample) in first.iter_mut().zip(&data[..first_len]) {
                                *out = (sample as f32) / 32768.0;
                            }
                            for (out, &sample) in second.iter_mut().zip(&data[first_len..]) {
                                *out = (sample as f32) / 32768.0;
                            }
                            chunk.commit_all();
                        }
                        Err(_) => {
                            overflow.fetch_add(data.len() as u64, Ordering::Relaxed);
                        }
                    }
                },
                err_fn,
                None,
            )?,
            SampleFormat::I32 => self.device.build_input_stream(
                &self.config,
                move |data: &[i32], _| {
                    // Handles 32-bit PCM and 24-bit PCM packed in 32-bit containers
                    match producer.write_chunk(data.len()) {
                        Ok(mut chunk) => {
                            let (first, second) = chunk.as_mut_slices();
                            let first_len = first.len();
                            for (out, &sample) in first.iter_mut().zip(&data[..first_len]) {
                                *out = (sample as f32) / 2_147_483_648.0;
                            }
                            for (out, &sample) in second.iter_mut().zip(&data[first_len..]) {
                                *out = (sample as f32) / 2_147_483_648.0;
                            }
                            chunk.commit_all();
                        }
                        Err(_) => {
                            overflow.fetch_add(data.len() as u64, Ordering::Relaxed);
                        }
                    }
                },
                err_fn,
                None,
            )?,
            format => {
                return Err(AudioError::DeviceNotFound(format!(
                    "Unsupported sample format '{format}'. Supported formats: F32, I16, I32 (including 24-bit PCM)"
                )));
            }
        };

        stream.play()?;
        self.active_stream = Some(stream);

        Ok(consumer)
    }

    /// Returns the count of dropped audio sample chunks.
    pub fn dropped_chunks(&self) -> u64 {
        self.overflow_count.load(Ordering::Relaxed)
    }

    /// Stops the active capture stream.
    pub fn stop_stream(&mut self) {
        self.active_stream = None;
    }

    /// Returns the hardware sample rate and channel count.
    pub fn hardware_config(&self) -> (u32, u16) {
        (self.config.sample_rate.0, self.config.channels)
    }
}

/// Sinc-based polyphase resampler converting multi-channel audio to 16 kHz mono.
pub struct AudioResampler {
    channels: usize,
    resampler: FftFixedInOut<f32>,
    input_buffers: Vec<Vec<f32>>,
    output_buffers: Vec<Vec<f32>>,
    fifo_buffer: Vec<f32>,
}

impl AudioResampler {
    pub fn new(input_rate: u32, channels: usize, chunk_size: usize) -> Result<Self, AudioError> {
        if channels == 0 {
            return Err(AudioError::ResampleFailed(
                "Channel count must be at least 1".into(),
            ));
        }
        let resampler = FftFixedInOut::<f32>::new(
            input_rate as usize,
            WHISPER_SAMPLE_RATE as usize,
            chunk_size,
            1, // Mono channel processing
        )
        .map_err(|e| AudioError::ResampleFailed(format!("{:?}", e)))?;

        let max_input = resampler.input_frames_max();
        let max_output = resampler.output_frames_max();
        let input_buffers = vec![vec![0.0f32; max_input]];
        let output_buffers = vec![vec![0.0f32; max_output]];

        Ok(Self {
            channels,
            resampler,
            input_buffers,
            output_buffers,
            fifo_buffer: Vec::with_capacity(max_input * 4),
        })
    }

    /// Converts interleaved multi-channel samples into mono and resamples to 16,000 Hz.
    /// Retains unconsumed samples in an internal FIFO buffer to prevent audio dropouts.
    pub fn process_to_16k_mono(&mut self, interleaved: &[f32], output: &mut Vec<f32>) -> Result<(), AudioError> {
        let frames = interleaved.len() / self.channels;
        if frames == 0 {
            return Ok(());
        }

        // 1. Channel reduction: Interleaved stereo/multi-channel -> Mono, append to FIFO
        if self.channels == 1 {
            self.fifo_buffer.extend_from_slice(interleaved);
        } else if self.channels == 2 {
            stereo_to_mono_append(interleaved, &mut self.fifo_buffer);
        } else {
            self.fifo_buffer.reserve(frames);
            for i in 0..frames {
                let mut sum = 0.0f32;
                for c in 0..self.channels {
                    sum += interleaved[i * self.channels + c];
                }
                self.fifo_buffer.push(sum / self.channels as f32);
            }
        }

        // 2. Polyphase FFT resampling: process all complete chunks available in FIFO
        while self.fifo_buffer.len() >= self.resampler.input_frames_next() {
            let needed = self.resampler.input_frames_next();
            self.input_buffers[0][..needed].copy_from_slice(&self.fifo_buffer[..needed]);
            let res = self.resampler
                .process_into_buffer(&self.input_buffers, &mut self.output_buffers, None)
                .map_err(|e| AudioError::ResampleFailed(format!("{:?}", e)))?;

            output.extend_from_slice(&self.output_buffers[0][..res.1]);
            self.fifo_buffer.drain(..needed);
        }

        Ok(())
    }

    /// Returns the number of unconsumed leftover frames currently stored in the FIFO buffer.
    pub fn unconsumed_frames(&self) -> usize {
        self.fifo_buffer.len()
    }

    /// Returns the number of input frames needed for the next resample chunk.
    pub fn input_frames_next(&self) -> usize {
        self.resampler.input_frames_next()
    }
}

/// Instantaneous auditory feedback chime player (< 15ms latency).
pub struct ChimePlayer {
    _stream: Stream,
    play_sender: crossbeam::channel::Sender<Arc<[f32]>>,
    start_pcm: Arc<[f32]>,
    stop_pcm: Arc<[f32]>,
}

impl ChimePlayer {
    /// Initializes dedicated WASAPI shared playback stream with pre-loaded waveforms
    /// synthesized at the hardware output device sample rate.
    pub fn new() -> Result<Self, AudioError> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| AudioError::DeviceNotFound("No default output device for chimes".into()))?;

        let config = device.default_output_config()?;
        let stream_config: StreamConfig = config.into();
        let sample_rate = stream_config.sample_rate.0 as f32;
        let channels = stream_config.channels as usize;

        // Pre-synthesize tone buffers at the exact hardware sample rate
        let start_pcm = Self::synthesize_tone(440.0, 880.0, 0.045, sample_rate);
        let stop_pcm = Self::synthesize_tone(880.0, 440.0, 0.045, sample_rate);

        let (tx, rx) = crossbeam::channel::unbounded::<Arc<[f32]>>();
        let mut active_buffer: Option<Arc<[f32]>> = None;
        let mut buffer_idx = 0;

        let stream = device.build_output_stream(
            &stream_config,
            move |data: &mut [f32], _| {
                // Check if a new chime was triggered
                while let Ok(new_chime) = rx.try_recv() {
                    active_buffer = Some(new_chime);
                    buffer_idx = 0;
                }

                if let Some(ref buffer) = active_buffer {
                    for frame in data.chunks_mut(channels) {
                        let sample = if buffer_idx < buffer.len() {
                            let s = buffer[buffer_idx];
                            buffer_idx += 1;
                            s
                        } else {
                            0.0
                        };
                        for out in frame.iter_mut() {
                            *out = sample;
                        }
                    }
                    if buffer_idx >= buffer.len() {
                        active_buffer = None;
                    }
                } else {
                    for sample in data.iter_mut() {
                        *sample = 0.0;
                    }
                }
            },
            |err| eprintln!("[ERROR] Chime playback error: {err}"),
            None,
        )?;

        stream.play()?;

        Ok(Self {
            _stream: stream,
            play_sender: tx,
            start_pcm,
            stop_pcm,
        })
    }

    /// Plays start chime (rising 440 Hz -> 880 Hz tone, 45ms).
    pub fn play_start(&self) {
        let _ = self.play_sender.send(self.start_pcm.clone());
    }

    /// Plays stop chime (descending 880 Hz -> 440 Hz tone, 45ms).
    pub fn play_stop(&self) {
        let _ = self.play_sender.send(self.stop_pcm.clone());
    }

    /// Synthesizes smooth cosine-enveloped chirp waveform in memory.
    fn synthesize_tone(f_start: f32, f_end: f32, duration_sec: f32, sample_rate: f32) -> Arc<[f32]> {
        let total_samples = (duration_sec * sample_rate) as usize;
        let mut buffer = Vec::with_capacity(total_samples);

        for i in 0..total_samples {
            let t = i as f32 / sample_rate;
            let progress = t / duration_sec;
            let freq = f_start + (f_end - f_start) * progress;
            // Cosine fade envelope at ends
            let envelope = (std::f32::consts::PI * progress).sin();
            let phase = 2.0 * std::f32::consts::PI * freq * t;
            buffer.push(phase.sin() * envelope * 0.25);
        }

        buffer.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_audio_resampler_fifo_retention() {
        let chunk_size = 1024;
        let mut resampler = AudioResampler::new(48000, 2, chunk_size).expect("Resampler init");
        let needed_first = resampler.input_frames_next();

        let mut output = Vec::new();

        // Feed fewer frames than needed: should be held in FIFO without panic or dropping
        let partial_stereo_frames = vec![0.1f32; (needed_first / 2) * 2];
        resampler.process_to_16k_mono(&partial_stereo_frames, &mut output).expect("Process");
        assert_eq!(output.len(), 0);
        assert_eq!(resampler.unconsumed_frames(), needed_first / 2);

        // Feed remaining frames: should complete at least one chunk and output 16kHz mono samples
        let more_stereo_frames = vec![0.1f32; (needed_first / 2 + 100) * 2];
        resampler.process_to_16k_mono(&more_stereo_frames, &mut output).expect("Process");
        assert!(output.len() > 0);
        assert_eq!(resampler.unconsumed_frames(), 100);
    }

    #[test]
    fn test_stereo_to_mono_simd_vs_scalar() {
        let mut input = Vec::new();
        for i in 0..128 {
            input.push(i as f32 * 0.1); // Left
            input.push(-(i as f32 * 0.1)); // Right
        }

        let mut scalar_out = vec![0.0f32; 128];
        stereo_to_mono_scalar(&input, &mut scalar_out);

        let mut simd_out = vec![0.0f32; 128];
        stereo_to_mono(&input, &mut simd_out);

        for (i, (&s, &d)) in scalar_out.iter().zip(&simd_out).enumerate() {
            assert!(
                (s - d).abs() < 1e-6,
                "Mismatch at index {i}: scalar={s}, simd={d}"
            );
        }
    }

    #[test]
    fn test_stereo_to_mono_unaligned_lengths() {
        // Test varying lengths (1, 3, 7, 8, 9, 15, 17, 33 frames)
        for frames in [0, 1, 3, 7, 8, 9, 15, 16, 17, 33, 79] {
            let mut input = Vec::with_capacity(frames * 2);
            for i in 0..frames {
                input.push(i as f32);
                input.push((i * 2) as f32);
            }

            let mut out = vec![0.0f32; frames];
            stereo_to_mono(&input, &mut out);

            for (i, &val) in out.iter().enumerate() {
                let expected = (i as f32 + (i * 2) as f32) * 0.5;
                assert!((val - expected).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn test_pcm_conversions() {
        // I16 conversions
        assert_eq!(i16_to_f32(0), 0.0);
        assert!((i16_to_f32(32767) - 1.0).abs() < 1e-4);
        assert_eq!(i16_to_f32(-32768), -1.0);

        // I32 conversions
        assert_eq!(i32_to_f32(0), 0.0);
        assert!((i32_to_f32(i32::MAX) - 1.0).abs() < 1e-6);
        assert_eq!(i32_to_f32(i32::MIN), -1.0);

        // I24 conversions
        assert_eq!(i24_bytes_to_f32([0, 0, 0]), 0.0);
        assert!((i24_bytes_to_f32([0xFF, 0xFF, 0x7F]) - 1.0).abs() < 1e-6); // 0x7FFFFF = 8388607
        assert_eq!(i24_bytes_to_f32([0x00, 0x00, 0x80]), -1.0); // 0x800000 = -8388608
    }
}
