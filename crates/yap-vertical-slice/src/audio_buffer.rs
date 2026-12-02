//! # Audio Capture with Pre-Roll Subsystem
//!
//! Continuous circular ring buffer maintaining the most recent audio samples (e.g. 350ms)
//! so that user utterances occurring immediately prior to or during hotkey press
//! are never clipped.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const DEFAULT_SAMPLE_RATE: u32 = 16000;
pub const DEFAULT_PRE_ROLL_MS: u32 = 350;

/// Zero-allocation pre-roll circular ring buffer storing 16kHz mono audio.
#[derive(Debug, Clone)]
pub struct AudioPreRollBuffer {
    capacity_samples: usize,
    buffer: VecDeque<f32>,
}

impl AudioPreRollBuffer {
    /// Creates a pre-roll buffer with a specified duration in milliseconds.
    pub fn new(pre_roll_ms: u32, sample_rate: u32) -> Self {
        let capacity_samples = ((sample_rate as f64 * (pre_roll_ms as f64 / 1000.0)).round()) as usize;
        Self {
            capacity_samples,
            buffer: VecDeque::with_capacity(capacity_samples),
        }
    }

    /// Pushes new incoming audio samples into the pre-roll ring buffer.
    pub fn push_samples(&mut self, samples: &[f32]) {
        for &sample in samples {
            if self.buffer.len() >= self.capacity_samples {
                self.buffer.pop_front();
            }
            self.buffer.push_back(sample);
        }
    }

    /// Extracts the full pre-roll buffer in chronological order.
    pub fn extract(&self) -> Vec<f32> {
        self.buffer.iter().copied().collect()
    }

    /// Current number of samples in the pre-roll buffer.
    pub fn len(&self) -> usize {
        self.buffer.len()
    }

    /// True if the pre-roll buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    /// Clears the pre-roll buffer.
    pub fn clear(&mut self) {
        self.buffer.clear();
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

/// Manages recording session lifecycle with pre-roll buffer.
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

        let pre_roll_samples = self.pre_roll.extract();
        let pre_roll_len = pre_roll_samples.len();
        let active_len = self.active_buffer.len();
        let total_samples = pre_roll_len + active_len;

        let mut samples = Vec::with_capacity(total_samples);
        samples.extend(pre_roll_samples);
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pre_roll_capacity_limit() {
        let mut pre_roll = AudioPreRollBuffer::new(500, 16000); // 8000 samples
        assert_eq!(pre_roll.capacity_samples, 8000);

        let dummy = vec![1.0f32; 10000];
        pre_roll.push_samples(&dummy);

        assert_eq!(pre_roll.len(), 8000);
        let extracted = pre_roll.extract();
        assert_eq!(extracted.len(), 8000);
    }

    #[test]
    fn test_session_recorder_workflow() {
        let mut recorder = AudioSessionRecorder::new(500, 16000);

        // Ambient samples
        let ambient = vec![0.1f32; 8000];
        recorder.feed_ambient(&ambient);

        // Start recording
        recorder.start_recording();
        assert!(recorder.is_recording());

        // Speech samples
        let speech = vec![0.5f32; 16000]; // 1 second of speech
        recorder.append_recording(&speech);

        // Stop and finalize
        let buffer = recorder.stop_and_finalize();
        assert_eq!(buffer.pre_roll_samples, 8000);
        assert_eq!(buffer.active_samples, 16000);
        assert_eq!(buffer.total_samples, 24000);
        assert!((buffer.duration.as_secs_f64() - 1.5).abs() < 1e-4);
    }

    #[test]
    fn test_default_pre_roll_capacity_and_session() {
        assert_eq!(DEFAULT_PRE_ROLL_MS, 350);
        assert_eq!(DEFAULT_SAMPLE_RATE, 16000);

        // 350ms at 16000 Hz = 5600 samples
        let mut pre_roll = AudioPreRollBuffer::new(DEFAULT_PRE_ROLL_MS, DEFAULT_SAMPLE_RATE);
        assert_eq!(pre_roll.capacity_samples, 5600);

        let dummy = vec![0.25f32; 8000];
        pre_roll.push_samples(&dummy);
        assert_eq!(pre_roll.len(), 5600);
        assert_eq!(pre_roll.extract().len(), 5600);

        let mut recorder = AudioSessionRecorder::new(DEFAULT_PRE_ROLL_MS, DEFAULT_SAMPLE_RATE);
        recorder.feed_ambient(&dummy);
        recorder.start_recording();
        recorder.append_recording(&vec![0.5f32; DEFAULT_SAMPLE_RATE as usize]);

        let buffer = recorder.stop_and_finalize();
        assert_eq!(buffer.pre_roll_samples, 5600);
        assert_eq!(buffer.active_samples, 16000);
        assert_eq!(buffer.total_samples, 21600);
        assert!((buffer.duration.as_secs_f64() - 1.35).abs() < 1e-4);
    }
}
