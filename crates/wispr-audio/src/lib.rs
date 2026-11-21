//! # Low-Latency Audio Capture & Ring Buffer Subsystem
//!
//! Captures microphone or system loopback audio via Windows WASAPI (`cpal`), streams samples into
//! a zero-allocation lock-free SPSC circular ring buffer (`rtrb`), resamples to 16 kHz mono float,
//! and triggers sub-15ms auditory feedback chimes.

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

/// Real-time audio capture engine built on top of WASAPI.
pub struct AudioCaptureEngine {
    device: cpal::Device,
    config: StreamConfig,
    active_stream: Option<Stream>,
    overflow_count: Arc<AtomicU64>,
}

impl AudioCaptureEngine {
    /// Initializes the audio capture device (Microphone or WASAPI Loopback).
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
        let config: StreamConfig = default_config.into();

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
    /// It performs ZERO heap allocation, ZERO lock acquisition, and ZERO blocking syscalls.
    pub fn start_stream(&mut self, capacity_seconds: f32) -> Result<Consumer<f32>, AudioError> {
        let channels = self.config.channels as usize;
        let sample_rate = self.config.sample_rate.0 as usize;
        let capacity = ((sample_rate * channels) as f32 * capacity_seconds) as usize;

        let (mut producer, consumer) = RingBuffer::<f32>::new(capacity);
        let overflow = self.overflow_count.clone();

        let err_fn = |err| {
            // High priority WASAPI callback error handler
            eprintln!("[ERROR] WASAPI Audio stream error: {err}");
        };

        let stream = match self.device.default_input_config()?.sample_format() {
            SampleFormat::F32 => self.device.build_input_stream(
                &self.config,
                move |data: &[f32], _| {
                    // --- REAL TIME THREAD CRITICAL SECTION ---
                    // Write directly into lock-free ring buffer
                    for &sample in data {
                        if producer.push(sample).is_err() {
                            overflow.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                },
                err_fn,
                None,
            )?,
            SampleFormat::I16 => self.device.build_input_stream(
                &self.config,
                move |data: &[i16], _| {
                    for &sample in data {
                        let f = (sample as f32) / 32768.0;
                        if producer.push(f).is_err() {
                            overflow.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                },
                err_fn,
                None,
            )?,
            _ => {
                return Err(AudioError::DeviceNotFound("Unsupported sample format".into()));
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
            WHISPER_SAMPLE_RATE as usize,
            chunk_size,
            1, // Mono channel processing
        )
        .map_err(|e| AudioError::ResampleFailed(format!("{:?}", e)))?;

        let input_buffers = vec![vec![0.0f32; chunk_size]];
        let output_buffers = vec![vec![0.0f32; resampler.output_frames_max()]];

        Ok(Self {
            channels,
            resampler,
            input_buffers,
            output_buffers,
            mono_scratch: Vec::with_capacity(chunk_size),
        })
    }

    /// Converts interleaved multi-channel samples into mono and resamples to 16,000 Hz.
    pub fn process_to_16k_mono(&mut self, interleaved: &[f32], output: &mut Vec<f32>) -> Result<(), AudioError> {
        let frames = interleaved.len() / self.channels;
        self.mono_scratch.clear();

        // 1. Channel reduction: Interleaved stereo/multi-channel -> Mono
        for i in 0..frames {
            let mut sum = 0.0f32;
            for c in 0..self.channels {
                sum += interleaved[i * self.channels + c];
            }
            self.mono_scratch.push(sum / self.channels as f32);
        }

        // 2. Polyphase FFT resampling
        let needed_frames = self.resampler.input_frames_next();
        if self.mono_scratch.len() >= needed_frames {
            self.input_buffers[0][..needed_frames].copy_from_slice(&self.mono_scratch[..needed_frames]);
            let res = self.resampler
                .process_into_buffer(&self.input_buffers, &mut self.output_buffers, None)
                .map_err(|e| AudioError::ResampleFailed(format!("{:?}", e)))?;

            output.extend_from_slice(&self.output_buffers[0][..res.1]);
        }

        Ok(())
    }
}

/// Instantaneous auditory feedback chime player (< 15ms latency).
pub struct ChimePlayer {
    _stream: Stream,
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
        let _sample_rate = stream_config.sample_rate.0 as f32;
        let channels = stream_config.channels as usize;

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
            // Cosine fade envelope at ends
            let envelope = (std::f32::consts::PI * progress).sin();
            let phase = 2.0 * std::f32::consts::PI * freq * t;
            buffer.push(phase.sin() * envelope * 0.25);
        }

        buffer.into()
    }
}
