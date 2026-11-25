//! # Audio Capture, Pre-Roll Ring Buffer & Audio Metering Subsystem
//!
//! Provides real-time microphone capture via Windows WASAPI (`cpal`), streaming into
//! a zero-allocation lock-free SPSC circular ring buffer (`rtrb`), resampling to 16 kHz
//! mono float (`rubato`), pre-roll circular buffering, true 8-band spectral energy metering,
//! and low-latency auditory feedback chimes.
//!
//! ## Optimizations & Fixes:
//! - **Contiguous Power-of-Two Pre-Roll Buffer**: `ZeroAllocPreRollBuffer` backed by `Box<[f32]>`
//!   with bitwise power-of-two mask indexing, eliminating `VecDeque` allocations.
//! - **Resampler Frame Loss Fix**: `mono_scratch` retains unconsumed leftover frames across calls
//!   in an internal FIFO buffer rather than clearing on every invocation.
//! - **Chunked SPSC Slice Transfer**: CPAL callback writes directly to `rtrb` via `producer.write_chunk()`,
//!   eliminating the 48,000/sec per-sample atomic fence loop.
//! - **10ms Low-Latency Fixed Buffering**: Configured with `cpal::BufferSize::Fixed(480)`.
//! - **Multi-Format Ingestion**: Supports `SampleFormat::F32`, `SampleFormat::I16`, and `SampleFormat::I32`
//!   (including 24-bit PCM).
//! - **AVX2 SIMD Stereo-to-Mono Downmixing**: Downmixes interleaved stereo to mono using AVX2
//!   horizontal add and permutation intrinsics, with scalar fallback.
//! - **True 8-Band Spectral Energy Metering**: Goertzel filter bank with Hann windowing over the
//!   human speech frequency spectrum (60 Hz to 8000 Hz) replacing time-domain slicing.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use rtrb::{Consumer, RingBuffer};
use rubato::{FftFixedInOut, Resampler};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const DEFAULT_SAMPLE_RATE: u32 = 16000;
pub const DEFAULT_PRE_ROLL_MS: u32 = 500;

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

/// Real-time audio metering metrics calculated from audio samples.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioLevel {
    /// Normalized RMS amplitude (0.0 to 1.0).
    pub rms: f32,
    /// Peak amplitude (0.0 to 1.0).
    pub peak: f32,
    /// 8-band spectral frequency energy distribution (normalized 0.0 to 1.0).
    pub frequency_bands: Vec<f32>,
}

/// Calculates RMS, peak, and true 8-band spectral energy distribution from PCM audio frames
/// using a Goertzel filter bank with Hann windowing across the human speech spectrum.
pub fn calculate_audio_level(samples: &[f32]) -> AudioLevel {
    if samples.is_empty() {
        return AudioLevel {
            rms: 0.0,
            peak: 0.0,
            frequency_bands: vec![0.04; 8],
        };
    }

    let mut sum_sq = 0.0f32;
    let mut peak = 0.0f32;

    for &s in samples {
        let abs_val = s.abs();
        if abs_val > peak {
            peak = abs_val;
        }
        sum_sq += s * s;
    }

    let rms = (sum_sq / samples.len() as f32).sqrt().min(1.0);
    let peak = peak.min(1.0);

    // If completely silent or near-zero, return baseline floor
    if peak < 1e-5 {
        return AudioLevel {
            rms: 0.0,
            peak: 0.0,
            frequency_bands: vec![0.04; 8],
        };
    }

    // 8 frequency bands across human speech range (assuming standard 16 kHz sample rate, Nyquist 8 kHz):
    // 0: Sub-bass / low rumble (60 - 250 Hz)
    // 1: Bass / vocal fundamentals (250 - 500 Hz)
    // 2: Low-mid / voice warmth (500 - 1000 Hz)
    // 3: Midrange / vowel formants (1000 - 2000 Hz)
    // 4: Upper-mid / articulation (2000 - 3200 Hz)
    // 5: Presence / consonants (3200 - 4500 Hz)
    // 6: Brilliance (4500 - 6000 Hz)
    // 7: High air / top end (6000 - 8000 Hz)
    const BAND_FREQUENCIES: [[f32; 4]; 8] = [
        [80.0, 130.0, 190.0, 250.0],
        [250.0, 320.0, 400.0, 500.0],
        [500.0, 650.0, 800.0, 1000.0],
        [1000.0, 1300.0, 1600.0, 2000.0],
        [2000.0, 2400.0, 2800.0, 3200.0],
        [3200.0, 3600.0, 4000.0, 4500.0],
        [4500.0, 5000.0, 5500.0, 6000.0],
        [6000.0, 6600.0, 7300.0, 8000.0],
    ];

    let n = samples.len();
    let n_f32 = n as f32;
    let sample_rate = 16000.0f32;

    let mut frequency_bands = vec![0.04f32; 8];

    for (band_idx, freqs) in BAND_FREQUENCIES.iter().enumerate() {
        let mut max_band_mag = 0.0f32;

        for &freq in freqs {
            let omega = 2.0 * std::f32::consts::PI * freq / sample_rate;
            let coeff = 2.0 * omega.cos();

            let mut s_prev = 0.0f32;
            let mut s_prev2 = 0.0f32;

            for (i, &sample) in samples.iter().enumerate() {
                // Hann window weighting
                let window = 0.5 * (1.0 - (2.0 * std::f32::consts::PI * i as f32 / n_f32).cos());
                let windowed = sample * window;
                let s = windowed + coeff * s_prev - s_prev2;
                s_prev2 = s_prev;
                s_prev = s;
            }

            let power = (s_prev * s_prev + s_prev2 * s_prev2 - coeff * s_prev * s_prev2).max(0.0);
            let mag = power.sqrt() / (n_f32 * 0.5);
            if mag > max_band_mag {
                max_band_mag = mag;
            }
        }

        // Apply perceptual frequency weighting + power-law compression without flat RMS
        // smearing so spectral selectivity is preserved while normal voice drives 0.04..1.0.
        let perceptual_weight = 1.0 + (band_idx as f32 * 0.12);
        let compressed = (max_band_mag * perceptual_weight * 8.5).powf(0.58);
        let band_val = compressed.clamp(0.04, 1.0);
        frequency_bands[band_idx] = band_val;
    }

    AudioLevel {
        rms,
        peak,
        frequency_bands,
    }
}

/// Contiguous power-of-two circular pre-roll buffer storing mono audio samples.
///
/// Backed by a single contiguous heap allocation (`Box<[f32]>`) sized to the
/// next power-of-two of the requested capacity. Uses bitwise mask wrapping
/// instead of modulo division, and performs block slice copies (`copy_from_slice`)
/// with zero heap allocations during steady-state audio streaming.
#[derive(Debug, Clone)]
pub struct ZeroAllocPreRollBuffer {
    /// Maximum number of logical audio samples retained in pre-roll.
    pub capacity_samples: usize,
    /// Bitwise mask for power-of-two index wrapping (`raw_capacity - 1`).
    mask: usize,
    /// Contiguous backing storage of length `mask + 1`.
    buffer: Box<[f32]>,
    /// Monotonic write pointer index into `buffer`.
    write_pos: usize,
    /// Current number of valid samples stored in the buffer (`<= capacity_samples`).
    len: usize,
}

/// Convenience alias maintaining full backwards compatibility with `AudioPreRollBuffer`.
pub type AudioPreRollBuffer = ZeroAllocPreRollBuffer;

impl ZeroAllocPreRollBuffer {
    /// Creates a pre-roll buffer with a specified duration in milliseconds and sample rate.
    pub fn new(pre_roll_ms: u32, sample_rate: u32) -> Self {
        let capacity_samples = ((sample_rate as f64 * (pre_roll_ms as f64 / 1000.0)).round()) as usize;
        Self::with_capacity_samples(capacity_samples)
    }

    /// Creates a pre-roll buffer with exact logical capacity in samples.
    pub fn with_capacity_samples(capacity_samples: usize) -> Self {
        let target_cap = capacity_samples.max(1);
        let raw_cap = target_cap.next_power_of_two();
        let mask = raw_cap - 1;
        let buffer = vec![0.0f32; raw_cap].into_boxed_slice();
        Self {
            capacity_samples,
            mask,
            buffer,
            write_pos: 0,
            len: 0,
        }
    }

    /// Pushes new incoming audio samples into the circular ring buffer without allocating.
    pub fn push_samples(&mut self, mut samples: &[f32]) {
        if samples.is_empty() {
            return;
        }

        // If incoming batch exceeds buffer capacity, keep only the most recent samples
        if samples.len() > self.capacity_samples {
            samples = &samples[samples.len() - self.capacity_samples..];
        }

        let raw_cap = self.buffer.len();
        let start_pos = self.write_pos & self.mask;
        let samples_len = samples.len();

        let end_pos = start_pos + samples_len;
        if end_pos <= raw_cap {
            self.buffer[start_pos..end_pos].copy_from_slice(samples);
        } else {
            let first_part = raw_cap - start_pos;
            self.buffer[start_pos..raw_cap].copy_from_slice(&samples[..first_part]);
            self.buffer[..samples_len - first_part].copy_from_slice(&samples[first_part..]);
        }

        self.write_pos = (start_pos + samples_len) & self.mask;
        self.len = (self.len + samples_len).min(self.capacity_samples);
    }

    /// Appends the stored pre-roll samples in chronological order into a destination vector
    /// without reallocating if the target vector already has sufficient spare capacity.
    pub fn extract_into(&self, target: &mut Vec<f32>) {
        if self.len == 0 {
            return;
        }

        let raw_cap = self.buffer.len();
        let start_idx = (self.write_pos + raw_cap - (self.len & self.mask)) & self.mask;
        let end_idx = start_idx + self.len;

        if end_idx <= raw_cap {
            target.extend_from_slice(&self.buffer[start_idx..end_idx]);
        } else {
            let first_len = raw_cap - start_idx;
            target.extend_from_slice(&self.buffer[start_idx..raw_cap]);
            target.extend_from_slice(&self.buffer[..self.len - first_len]);
        }
    }

    /// Extracts the full pre-roll buffer in chronological order as a newly allocated vector.
    pub fn extract(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.len);
        self.extract_into(&mut out);
        out
    }

    /// Current number of valid samples stored in the pre-roll buffer.
    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns true if the pre-roll buffer contains zero samples.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Clears the pre-roll buffer.
    pub fn clear(&mut self) {
        self.write_pos = 0;
        self.len = 0;
    }
}

/// A finalized audio packet containing pre-roll + active dictation samples.
#[derive(Debug, Clone)]
pub struct FinalizedAudioBuffer {
    pub pre_roll_samples: usize,
    pub active_samples: usize,
    pub total_samples: usize,
    pub duration: Duration,
    pub sample_rate: u32,
    pub samples: Vec<f32>,
    pub finalized_at: Instant,
}

/// Manages recording session lifecycle with continuous pre-roll buffer.
pub struct AudioSessionRecorder {
    sample_rate: u32,
    pre_roll: AudioPreRollBuffer,
    active_buffer: Vec<f32>,
    is_recording: bool,
    recording_started_at: Option<Instant>,
}

impl AudioSessionRecorder {
    pub fn new(pre_roll_ms: u32, sample_rate: u32) -> Self {
        Self {
            sample_rate,
            pre_roll: AudioPreRollBuffer::new(pre_roll_ms, sample_rate),
            active_buffer: Vec::with_capacity(sample_rate as usize * 10), // preallocate 10s
            is_recording: false,
            recording_started_at: None,
        }
    }

    /// Feed ambient audio stream during idle (populates pre-roll buffer).
    pub fn feed_ambient(&mut self, samples: &[f32]) {
        if !self.is_recording {
            self.pre_roll.push_samples(samples);
        } else {
            self.active_buffer.extend_from_slice(samples);
        }
    }

    /// Begins recording when the trigger is pressed.
    pub fn start_recording(&mut self) {
        self.is_recording = true;
        self.active_buffer.clear();
        self.recording_started_at = Some(Instant::now());
    }

    /// Appends active speech samples while recording is in progress.
    pub fn append_recording(&mut self, samples: &[f32]) {
        if self.is_recording {
            self.active_buffer.extend_from_slice(samples);
        }
    }

    /// Stops recording when trigger is released and finalizes the audio buffer.
    pub fn stop_and_finalize(&mut self) -> FinalizedAudioBuffer {
        let finalized_at = Instant::now();
        self.is_recording = false;

        let pre_roll_len = self.pre_roll.len();
        let active_len = self.active_buffer.len();
        let total_samples = pre_roll_len + active_len;

        let mut samples = Vec::with_capacity(total_samples);
        self.pre_roll.extract_into(&mut samples);
        samples.extend_from_slice(&self.active_buffer);

        let duration_secs = total_samples as f64 / self.sample_rate as f64;
        let duration = Duration::from_secs_f64(duration_secs);

        FinalizedAudioBuffer {
            pre_roll_samples: pre_roll_len,
            active_samples: active_len,
            total_samples,
            duration,
            sample_rate: self.sample_rate,
            samples,
            finalized_at,
        }
    }

    pub fn is_recording(&self) -> bool {
        self.is_recording
    }

    pub fn active_duration(&self) -> Duration {
        self.recording_started_at
            .map(|t| t.elapsed())
            .unwrap_or(Duration::ZERO)
    }
}

/// Real-time audio capture engine built on top of WASAPI.
pub struct AudioCaptureEngine {
    device: cpal::Device,
    config: StreamConfig,
    active_stream: Option<Stream>,
    overflow_count: Arc<AtomicU64>,
}

impl AudioCaptureEngine {
    /// Initializes the audio capture device (Microphone or WASAPI Loopback).
    /// Configures 10ms low-latency fixed buffer size (480 frames at 48kHz).
    pub fn new(loopback: bool) -> Result<Self, AudioError> {
        let host = cpal::default_host();

        let device = if loopback {
            host.default_output_device()
                .ok_or_else(|| AudioError::DeviceNotFound("No default output for loopback".into()))?
        } else {
            host.default_input_device()
                .ok_or_else(|| AudioError::DeviceNotFound("No default input microphone".into()))?
        };

        let default_config = device.default_input_config()?;
        let mut config: StreamConfig = default_config.into();
        // Configure 10ms low-latency fixed buffer size (480 frames at 48kHz)
        config.buffer_size = cpal::BufferSize::Fixed(480);

        Ok(Self {
            device,
            config,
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

        let stream = match self.device.default_input_config()?.sample_format() {
            SampleFormat::F32 => self.device.build_input_stream(
                &self.config,
                move |data: &[f32], _| {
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
    mono_scratch: Vec<f32>,
}

impl AudioResampler {
    pub fn new(input_rate: u32, channels: usize, chunk_size: usize) -> Result<Self, AudioError> {
        let resampler = FftFixedInOut::<f32>::new(
            input_rate as usize,
            DEFAULT_SAMPLE_RATE as usize,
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
            mono_scratch: Vec::with_capacity(max_input * 4),
        })
    }

    /// Converts interleaved multi-channel samples into mono and resamples to 16,000 Hz.
    /// Retains unconsumed leftover frames across calls in `mono_scratch` to eliminate audio dropouts.
    pub fn process_to_16k_mono(&mut self, interleaved: &[f32], output: &mut Vec<f32>) -> Result<(), AudioError> {
        let frames = interleaved.len() / self.channels;
        if frames == 0 {
            return Ok(());
        }

        // 1. Channel reduction: Interleaved stereo/multi-channel -> Mono, append to FIFO scratch buffer
        if self.channels == 1 {
            self.mono_scratch.extend_from_slice(interleaved);
        } else if self.channels == 2 {
            stereo_to_mono_append(interleaved, &mut self.mono_scratch);
        } else {
            self.mono_scratch.reserve(frames);
            for i in 0..frames {
                let mut sum = 0.0f32;
                for c in 0..self.channels {
                    sum += interleaved[i * self.channels + c];
                }
                self.mono_scratch.push(sum / self.channels as f32);
            }
        }

        // 2. Polyphase FFT resampling: process all complete chunks available in FIFO
        while self.mono_scratch.len() >= self.resampler.input_frames_next() {
            let needed = self.resampler.input_frames_next();
            self.input_buffers[0][..needed].copy_from_slice(&self.mono_scratch[..needed]);
            let res = self.resampler
                .process_into_buffer(&self.input_buffers, &mut self.output_buffers, None)
                .map_err(|e| AudioError::ResampleFailed(format!("{:?}", e)))?;

            output.extend_from_slice(&self.output_buffers[0][..res.1]);
            self.mono_scratch.drain(..needed);
        }

        Ok(())
    }

    /// Returns the number of unconsumed leftover frames currently stored in the internal FIFO buffer.
    pub fn unconsumed_frames(&self) -> usize {
        self.mono_scratch.len()
    }

    /// Returns the number of input frames needed for the next resample chunk.
    pub fn input_frames_next(&self) -> usize {
        self.resampler.input_frames_next()
    }
}

/// Instantaneous auditory feedback chime player (< 15ms latency).
pub struct ChimePlayer {
    _stream: Option<Stream>,
    play_sender: crossbeam::channel::Sender<Arc<[f32]>>,
}

impl ChimePlayer {
    /// Initializes dedicated WASAPI shared playback stream with pre-loaded waveforms.
    pub fn new() -> Result<Self, AudioError> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| AudioError::DeviceNotFound("No default output device for chimes".into()))?;

        let config = device.default_output_config()?;
        let stream_config: StreamConfig = config.into();
        let channels = stream_config.channels as usize;

        let (tx, rx) = crossbeam::channel::unbounded::<Arc<[f32]>>();
        let mut active_buffer: Option<Arc<[f32]>> = None;
        let mut buffer_idx = 0;

        let stream = device.build_output_stream(
            &stream_config,
            move |data: &mut [f32], _| {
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
            _stream: Some(stream),
            play_sender: tx,
        })
    }

    /// Plays start chime (rising 440 Hz -> 880 Hz tone, 45ms).
    pub fn play_start(&self) {
        let pcm = Self::synthesize_tone(440.0, 880.0, 0.045, 48000.0);
        let _ = self.play_sender.send(pcm);
    }

    /// Plays stop chime (descending 880 Hz -> 440 Hz tone, 45ms).
    pub fn play_stop(&self) {
        let pcm = Self::synthesize_tone(880.0, 440.0, 0.045, 48000.0);
        let _ = self.play_sender.send(pcm);
    }

    /// Synthesizes smooth cosine-enveloped chirp waveform in memory.
    fn synthesize_tone(f_start: f32, f_end: f32, duration_sec: f32, sample_rate: f32) -> Arc<[f32]> {
        let total_samples = (duration_sec * sample_rate) as usize;
        let mut buffer = Vec::with_capacity(total_samples);

        for i in 0..total_samples {
            let t = i as f32 / sample_rate;
            let progress = t / duration_sec;
            let freq = f_start + (f_end - f_start) * progress;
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
    fn test_pre_roll_capacity_limit() {
        let mut pre_roll = AudioPreRollBuffer::new(500, 16000); // 8000 samples
        assert_eq!(pre_roll.capacity_samples, 8000);

        let dummy = vec![0.5f32; 10000];
        pre_roll.push_samples(&dummy);

        assert_eq!(pre_roll.len(), 8000);
        let extracted = pre_roll.extract();
        assert_eq!(extracted.len(), 8000);
    }

    #[test]
    fn test_zero_alloc_pre_roll_circular_wrapping() {
        let mut pre_roll = ZeroAllocPreRollBuffer::with_capacity_samples(4);
        assert_eq!(pre_roll.capacity_samples, 4);

        pre_roll.push_samples(&[1.0, 2.0]);
        assert_eq!(pre_roll.extract(), vec![1.0, 2.0]);

        pre_roll.push_samples(&[3.0, 4.0]);
        assert_eq!(pre_roll.extract(), vec![1.0, 2.0, 3.0, 4.0]);

        // Push 2 more, should evict 1.0 and 2.0
        pre_roll.push_samples(&[5.0, 6.0]);
        assert_eq!(pre_roll.extract(), vec![3.0, 4.0, 5.0, 6.0]);

        // Push large burst > capacity
        pre_roll.push_samples(&[10.0, 11.0, 12.0, 13.0, 14.0, 15.0]);
        assert_eq!(pre_roll.extract(), vec![12.0, 13.0, 14.0, 15.0]);

        // Test extract_into
        let mut out = Vec::new();
        pre_roll.extract_into(&mut out);
        assert_eq!(out, vec![12.0, 13.0, 14.0, 15.0]);
    }

    #[test]
    fn test_session_recorder_workflow() {
        let mut recorder = AudioSessionRecorder::new(500, 16000);

        // Feed ambient audio (populates pre-roll buffer)
        let ambient = vec![0.02f32; 8000];
        recorder.feed_ambient(&ambient);

        // Start active recording
        recorder.start_recording();
        assert!(recorder.is_recording());

        // Append speech audio
        let speech = vec![0.4f32; 16000]; // 1 second of speech
        recorder.append_recording(&speech);

        // Stop and finalize
        let buffer = recorder.stop_and_finalize();
        assert_eq!(buffer.pre_roll_samples, 8000);
        assert_eq!(buffer.active_samples, 16000);
        assert_eq!(buffer.total_samples, 24000);
        assert!((buffer.duration.as_secs_f64() - 1.5).abs() < 1e-4);
    }

    #[test]
    fn test_calculate_audio_level() {
        let silent = vec![0.0f32; 512];
        let silent_level = calculate_audio_level(&silent);
        assert_eq!(silent_level.rms, 0.0);
        assert_eq!(silent_level.peak, 0.0);

        let active = vec![0.5f32; 512];
        let active_level = calculate_audio_level(&active);
        assert!(active_level.rms > 0.45);
        assert_eq!(active_level.peak, 0.5);
        assert_eq!(active_level.frequency_bands.len(), 8);
    }

    #[test]
    fn test_spectral_energy_frequency_selectivity() {
        // Synthesize 1000 Hz sine wave at 16,000 Hz sample rate
        let sample_rate = 16000.0f32;
        let freq = 1000.0f32;
        let mut tone_1k = Vec::with_capacity(512);
        for i in 0..512 {
            let t = i as f32 / sample_rate;
            tone_1k.push((2.0 * std::f32::consts::PI * freq * t).sin() * 0.8);
        }

        let level_1k = calculate_audio_level(&tone_1k);
        assert_eq!(level_1k.frequency_bands.len(), 8);

        // Band 2 (500-1000Hz) or Band 3 (1000-2000Hz) should be dominant
        let mid_energy = level_1k.frequency_bands[2].max(level_1k.frequency_bands[3]);
        let low_energy = level_1k.frequency_bands[0]; // 60-250 Hz
        let high_energy = level_1k.frequency_bands[7]; // 6000-8000 Hz

        assert!(
            mid_energy > low_energy * 2.0,
            "Expected mid energy ({mid_energy}) to exceed sub-bass ({low_energy})"
        );
        assert!(
            mid_energy > high_energy * 2.0,
            "Expected mid energy ({mid_energy}) to exceed high air ({high_energy})"
        );
    }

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
    fn test_pcm_conversions() {
        assert_eq!(i16_to_f32(0), 0.0);
        assert!((i16_to_f32(32767) - 1.0).abs() < 1e-4);
        assert_eq!(i16_to_f32(-32768), -1.0);

        assert_eq!(i32_to_f32(0), 0.0);
        assert!((i32_to_f32(i32::MAX) - 1.0).abs() < 1e-6);
        assert_eq!(i32_to_f32(i32::MIN), -1.0);

        assert_eq!(i24_bytes_to_f32([0, 0, 0]), 0.0);
        assert!((i24_bytes_to_f32([0xFF, 0xFF, 0x7F]) - 1.0).abs() < 1e-6);
        assert_eq!(i24_bytes_to_f32([0x00, 0x00, 0x80]), -1.0);
    }
}
