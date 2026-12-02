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

pub mod vad;
pub use vad::{VadConfig, VadFrameDecision, VoiceActivityDetector};

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use rtrb::{Consumer, RingBuffer};
use rubato::{FftFixedInOut, Resampler};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const WHISPER_SAMPLE_RATE: u32 = 16000;
pub const DEFAULT_SAMPLE_RATE: u32 = WHISPER_SAMPLE_RATE;
pub const DEFAULT_PRE_ROLL_MS: u32 = 350;

/// RAII guard elevating the current thread to Windows MMCSS `"Pro Audio"` real-time priority.
///
/// Reverts thread characteristics cleanly on drop via `AvRevertMmThreadCharacteristics`.
pub struct ProAudioThreadGuard {
    #[cfg(target_os = "windows")]
    mmcss_handle: isize,
}

impl ProAudioThreadGuard {
    /// Elevates the current thread to `"Pro Audio"` MMCSS priority plus `THREAD_PRIORITY_HIGHEST`.
    pub fn enable() -> Self {
        #[cfg(target_os = "windows")]
        unsafe {
            use windows::core::w;
            use windows::Win32::System::Threading::{
                GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
            };

            #[link(name = "avrt")]
            extern "system" {
                fn AvSetMmThreadCharacteristicsW(
                    task_name: *const u16,
                    task_index: *mut u32,
                ) -> isize;
            }

            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let mut task_index = 0u32;
            let mmcss_handle = AvSetMmThreadCharacteristicsW(w!("Pro Audio").as_ptr(), &mut task_index);
            Self { mmcss_handle }
        }
        #[cfg(not(target_os = "windows"))]
        {
            Self {}
        }
    }

    /// Returns `true` if Windows MMCSS `"Pro Audio"` registration succeeded.
    pub fn is_mmcss_active(&self) -> bool {
        #[cfg(target_os = "windows")]
        {
            self.mmcss_handle != 0
        }
        #[cfg(not(target_os = "windows"))]
        {
            false
        }
    }
}

impl Drop for ProAudioThreadGuard {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        if self.mmcss_handle != 0 {
            #[link(name = "avrt")]
            extern "system" {
                fn AvRevertMmThreadCharacteristics(avrt_handle: isize) -> i32;
            }
            unsafe {
                let _ = AvRevertMmThreadCharacteristics(self.mmcss_handle);
            }
        }
    }
}

/// Enumerates active OS audio input capture device names (default device listed first if available).
pub fn enumerate_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    let default_name = host
        .default_input_device()
        .and_then(|d| d.name().ok());

    let mut names = Vec::new();
    if let Some(ref def) = default_name {
        names.push(def.clone());
    }
    if let Ok(devices) = host.input_devices() {
        for dev in devices {
            if let Ok(name) = dev.name() {
                if !names.iter().any(|existing| existing == &name) {
                    names.push(name);
                }
            }
        }
    }
    names
}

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

static BAND_GOERTZEL_COEFFS: LazyLock<[[f32; 4]; 8]> = LazyLock::new(|| {
    BAND_FREQUENCIES.map(|band| {
        band.map(|freq| 2.0 * (2.0 * std::f32::consts::PI * freq / 16000.0).cos())
    })
});

/// Calculates RMS, peak, and true 8-band spectral energy distribution from 16 kHz mono PCM samples.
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
    if peak < 1e-5 {
        return AudioLevel {
            rms: 0.0,
            peak: 0.0,
            frequency_bands: vec![0.04; 8],
        };
    }

    let n = samples.len();
    let n_f32 = n as f32;
    let two_pi_over_n = 2.0 * std::f32::consts::PI / n_f32;
    let mut stack_buf = [0.0f32; 512];
    let mut heap_buf = Vec::new();
    let windowed: &mut [f32] = if n <= 512 {
        &mut stack_buf[..n]
    } else {
        heap_buf.resize(n, 0.0);
        &mut heap_buf
    };

    for (i, (&sample, out)) in samples.iter().zip(windowed.iter_mut()).enumerate() {
        let window = 0.5 * (1.0 - (two_pi_over_n * i as f32).cos());
        *out = sample * window;
    }

    let mag_norm = n_f32 * 0.5;
    let mut frequency_bands = vec![0.04f32; 8];
    for (band_idx, coeffs) in BAND_GOERTZEL_COEFFS.iter().enumerate() {
        let mut max_band_mag = 0.0f32;
        for &coeff in coeffs {
            let mut s_prev = 0.0f32;
            let mut s_prev2 = 0.0f32;
            for &sample_w in windowed.iter() {
                let s = sample_w + coeff * s_prev - s_prev2;
                s_prev2 = s_prev;
                s_prev = s;
            }
            let power = (s_prev * s_prev + s_prev2 * s_prev2 - coeff * s_prev * s_prev2).max(0.0);
            let mag = power.sqrt() / mag_norm;
            if mag > max_band_mag {
                max_band_mag = mag;
            }
        }
        let perceptual_weight = 1.0 + (band_idx as f32 * 0.12);
        let compressed = (max_band_mag * perceptual_weight * 8.5).powf(0.58);
        frequency_bands[band_idx] = compressed.clamp(0.04, 1.0);
    }

    AudioLevel {
        rms,
        peak,
        frequency_bands,
    }
}

/// Contiguous power-of-two circular pre-roll buffer storing mono audio samples with zero steady-state allocation.
#[derive(Debug, Clone)]
pub struct ZeroAllocPreRollBuffer {
    pub capacity_samples: usize,
    mask: usize,
    buffer: Box<[f32]>,
    write_pos: usize,
    len: usize,
}

/// Backwards-compatible alias for [`ZeroAllocPreRollBuffer`].
pub type AudioPreRollBuffer = ZeroAllocPreRollBuffer;

impl ZeroAllocPreRollBuffer {
    /// Creates a pre-roll buffer sized for `pre_roll_ms` milliseconds at `sample_rate` Hz.
    pub fn new(pre_roll_ms: u32, sample_rate: u32) -> Self {
        let capacity_samples = ((sample_rate as f64 * (pre_roll_ms as f64 / 1000.0)).round()) as usize;
        Self::with_capacity_samples(capacity_samples)
    }

    /// Creates a pre-roll buffer with exact logical capacity in samples.
    pub fn with_capacity_samples(capacity_samples: usize) -> Self {
        let target_cap = capacity_samples.max(1);
        let raw_cap = target_cap.next_power_of_two();
        Self {
            capacity_samples,
            mask: raw_cap - 1,
            buffer: vec![0.0f32; raw_cap].into_boxed_slice(),
            write_pos: 0,
            len: 0,
        }
    }

    /// Pushes incoming samples into the circular buffer without allocating.
    pub fn push_samples(&mut self, mut samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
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

    /// Appends stored pre-roll samples chronologically into `target`.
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

    /// Extracts stored pre-roll samples chronologically as a `Vec<f32>`.
    pub fn extract(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.len);
        self.extract_into(&mut out);
        out
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn clear(&mut self) {
        self.write_pos = 0;
        self.len = 0;
    }
}

/// Finalized audio capture buffer combining pre-roll and active recording samples.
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

/// Manages recording session lifecycle with a continuous pre-roll buffer.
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
            active_buffer: Vec::with_capacity(sample_rate as usize * 10),
            is_recording: false,
            recording_started_at: None,
        }
    }

    pub fn feed_ambient(&mut self, samples: &[f32]) {
        if !self.is_recording {
            self.pre_roll.push_samples(samples);
        } else {
            self.active_buffer.extend_from_slice(samples);
        }
    }

    pub fn start_recording(&mut self) {
        self.is_recording = true;
        self.active_buffer.clear();
        self.recording_started_at = Some(Instant::now());
    }

    pub fn append_recording(&mut self, samples: &[f32]) {
        if self.is_recording {
            self.active_buffer.extend_from_slice(samples);
        }
    }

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
        FinalizedAudioBuffer {
            pre_roll_samples: pre_roll_len,
            active_samples: active_len,
            total_samples,
            duration: Duration::from_secs_f64(duration_secs),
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
    device_name: String,
    config: StreamConfig,
    sample_format: SampleFormat,
    active_stream: Option<Stream>,
    overflow_count: Arc<AtomicU64>,
}

impl AudioCaptureEngine {
    /// Initializes the default audio capture device (Microphone or WASAPI Loopback).
    /// Configures 10ms low-latency fixed buffer size (480 frames at 48kHz).
    pub fn new(loopback: bool) -> Result<Self, AudioError> {
        Self::new_with_device(loopback, None)
    }

    /// Initializes an audio capture engine targeting a named input device (case-insensitive substring),
    /// gracefully falling back to the OS default microphone if omitted or unavailable.
    pub fn new_with_device(loopback: bool, device_name: Option<&str>) -> Result<Self, AudioError> {
        let host = cpal::default_host();

        let (device, default_config) = if loopback {
            let dev = host
                .default_output_device()
                .ok_or_else(|| AudioError::DeviceNotFound("No default output for loopback".into()))?;
            let cfg = dev.default_output_config()?;
            (dev, cfg)
        } else {
            let requested = device_name
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.starts_with("Default Mic"));
            let matched = requested.and_then(|wanted| {
                let wanted_lower = wanted.to_lowercase();
                host.input_devices().ok().and_then(|mut list| {
                    list.find(|d| {
                        d.name().ok().is_some_and(|n| {
                            n.eq_ignore_ascii_case(wanted)
                                || n.to_lowercase().contains(&wanted_lower)
                        })
                    })
                })
            });

            let dev = match matched {
                Some(d) => d,
                None => host
                    .default_input_device()
                    .ok_or_else(|| AudioError::DeviceNotFound("No default input microphone".into()))?,
            };
            let cfg = dev.default_input_config()?;
            (dev, cfg)
        };

        let resolved_name = device.name().unwrap_or_else(|_| "Default Microphone".to_string());
        let sample_format = default_config.sample_format();
        let mut config: StreamConfig = default_config.into();
        // Configure 10ms low-latency fixed buffer size (480 frames at 48kHz)
        config.buffer_size = cpal::BufferSize::Fixed(480);

        Ok(Self {
            device,
            device_name: resolved_name,
            config,
            sample_format,
            active_stream: None,
            overflow_count: Arc::new(AtomicU64::new(0)),
        })
    }

    /// Returns the resolved OS audio device name.
    pub fn device_name(&self) -> &str {
        &self.device_name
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

    #[test]
    fn test_zero_alloc_pre_roll_and_session_recorder() {
        let mut recorder = AudioSessionRecorder::new(350, DEFAULT_SAMPLE_RATE);
        recorder.feed_ambient(&vec![0.1f32; 5600]);
        recorder.start_recording();
        recorder.append_recording(&vec![0.25f32; 16000]);
        let finalized = recorder.stop_and_finalize();
        assert_eq!(finalized.pre_roll_samples, 5600);
        assert_eq!(finalized.active_samples, 16000);
        assert_eq!(finalized.total_samples, 21600);
    }

    #[test]
    fn test_pro_audio_guard_and_device_enumeration() {
        let guard = ProAudioThreadGuard::enable();
        let _active = guard.is_mmcss_active();
        drop(guard);

        let devices = enumerate_input_devices();
        // On headless CI there may be 0 devices, on desktop >= 0 without panicking
        let _ = devices.len();
    }
}
