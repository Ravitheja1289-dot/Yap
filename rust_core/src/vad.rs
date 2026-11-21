//! # Silero VAD v5 ONNX Session Wrapper & Hysteresis State Machine
//!
//! Features:
//! - 512-sample frame chunking (32ms at 16kHz).
//! - Stateful recurrent tensor management ([2, 1, 128] Float32).
//! - Pre-speech rolling window (300ms) to preserve initial consonants.
//! - Post-speech hangover counter (400ms) to avoid sentence mid-pause clipping.

use std::collections::VecDeque;
use ort::{session::Session, value::Value};

pub const VAD_FRAME_SIZE: usize = 512;
pub const SAMPLE_RATE: usize = 16000;
pub const STATE_ELEMS: usize = 2 * 1 * 128; // 256 floats

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VadEvent {
    Silence,
    SpeechStart,
    SpeechOngoing,
    SpeechEnd,
}

#[derive(Debug, Clone)]
pub struct VadConfig {
    pub threshold: f32,
    pub neg_threshold: f32,
    pub pre_speech_padding_ms: usize,
    pub post_speech_padding_ms: usize,
    pub min_speech_duration_ms: usize,
    pub max_speech_duration_s: usize,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            threshold: 0.5,
            neg_threshold: 0.35,
            pre_speech_padding_ms: 300,
            post_speech_padding_ms: 400,
            min_speech_duration_ms: 250,
            max_speech_duration_s: 30,
        }
    }
}

pub struct SileroVadSession {
    session: Session,
    config: VadConfig,
    state: Vec<f32>,
    accumulator: Vec<f32>,
    pre_speech_ring: VecDeque<Vec<f32>>,
    pre_speech_frames_cap: usize,
    post_speech_frames_limit: usize,
    min_speech_frames: usize,
    hangover_counter: usize,
    active_speech_frame_count: usize,
    speech_active: bool,
    current_utterance: Vec<f32>,
}

impl SileroVadSession {
    pub fn new(session: Session, config: VadConfig) -> Self {
        let frame_ms = 32.0;
        let pre_speech_frames_cap = ((config.pre_speech_padding_ms as f32 / frame_ms).ceil() as usize).max(1);
        let post_speech_frames_limit = ((config.post_speech_padding_ms as f32 / frame_ms).ceil() as usize).max(1);
        let min_speech_frames = ((config.min_speech_duration_ms as f32 / frame_ms).ceil() as usize).max(1);

        Self {
            session,
            config,
            state: vec![0.0f32; STATE_ELEMS],
            accumulator: Vec::with_capacity(VAD_FRAME_SIZE * 2),
            pre_speech_ring: VecDeque::with_capacity(pre_speech_frames_cap + 1),
            pre_speech_frames_cap,
            post_speech_frames_limit,
            min_speech_frames,
            hangover_counter: 0,
            active_speech_frame_count: 0,
            speech_active: false,
            current_utterance: Vec::new(),
        }
    }

    /// Evaluates probability on a single 512-sample frame and updates recurrent state.
    pub fn infer_frame(&mut self, frame: &[f32]) -> Result<f32, ort::Error> {
        assert_eq!(frame.len(), VAD_FRAME_SIZE);

        let input_tensor = Value::from_array(([1, VAD_FRAME_SIZE], frame))?;
        let state_tensor = Value::from_array(([2, 1, 128], self.state.as_slice()))?;
        let sr_tensor = Value::from_array(([1], &[SAMPLE_RATE as i64]))?;

        let outputs = self.session.run(ort::inputs![
            "input" => input_tensor,
            "state" => state_tensor,
            "sr" => sr_tensor,
        ]?)?;

        let prob: f32 = outputs["output"].extract_tensor()?.as_slice()[0];
        let next_state = outputs["stateN"].extract_tensor()?;
        self.state.copy_from_slice(next_state.as_slice());

        Ok(prob)
    }

    /// Feeds continuous audio slices and invokes callback when a complete utterance is segmented.
    pub fn process_samples<F>(&mut self, samples: &[f32], mut on_utterance: F) -> Result<VadEvent, ort::Error>
    where
        F: FnMut(&[f32]),
    {
        let mut offset = 0;
        let total = samples.len();

        while offset < total {
            if !self.accumulator.is_empty() {
                let needed = VAD_FRAME_SIZE - self.accumulator.len();
                let take = needed.min(total - offset);
                self.accumulator.extend_from_slice(&samples[offset..offset + take]);
                offset += take;

                if self.accumulator.len() == VAD_FRAME_SIZE {
                    let prob = self.infer_frame(&self.accumulator.clone())?;
                    self.step_state_machine(&self.accumulator.clone(), prob, &mut on_utterance);
                    self.accumulator.clear();
                }
            } else if total - offset >= VAD_FRAME_SIZE {
                let frame = &samples[offset..offset + VAD_FRAME_SIZE];
                let prob = self.infer_frame(frame)?;
                self.step_state_machine(frame, prob, &mut on_utterance);
                offset += VAD_FRAME_SIZE;
            } else {
                self.accumulator.extend_from_slice(&samples[offset..total]);
                offset = total;
            }
        }

        Ok(if self.speech_active { VadEvent::SpeechOngoing } else { VadEvent::Silence })
    }

    fn step_state_machine<F>(&mut self, frame: &[f32], prob: f32, on_utterance: &mut F)
    where
        F: FnMut(&[f32]),
    {
        if !self.speech_active {
            if prob >= self.config.threshold {
                self.speech_active = true;
                self.active_speech_frame_count = 1;
                self.hangover_counter = self.post_speech_frames_limit;

                self.current_utterance.clear();
                for pre in &self.pre_speech_ring {
                    self.current_utterance.extend_from_slice(pre);
                }
                self.pre_speech_ring.clear();
                self.current_utterance.extend_from_slice(frame);
            } else {
                self.pre_speech_ring.push_back(frame.to_vec());
                if self.pre_speech_ring.len() > self.pre_speech_frames_cap {
                    self.pre_speech_ring.pop_front();
                }
            }
        } else {
            self.current_utterance.extend_from_slice(frame);
            self.active_speech_frame_count += 1;

            if prob >= self.config.neg_threshold {
                self.hangover_counter = self.post_speech_frames_limit;
            } else if self.hangover_counter > 0 {
                self.hangover_counter -= 1;
            }

            let max_frames = (self.config.max_speech_duration_s * 1000) / 32;
            let reached_limit = self.active_speech_frame_count >= max_frames;
            let hangover_done = self.hangover_counter == 0;

            if hangover_done || reached_limit {
                if self.active_speech_frame_count >= self.min_speech_frames {
                    on_utterance(&self.current_utterance);
                }
                self.speech_active = false;
                self.current_utterance.clear();
                self.active_speech_frame_count = 0;
                self.hangover_counter = 0;
                self.pre_speech_ring.clear();
            }
        }
    }

    pub fn reset(&mut self) {
        self.state.fill(0.0f32);
        self.accumulator.clear();
        self.pre_speech_ring.clear();
        self.current_utterance.clear();
        self.speech_active = false;
        self.hangover_counter = 0;
        self.active_speech_frame_count = 0;
    }
}
