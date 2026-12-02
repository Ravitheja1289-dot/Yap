//! Dual-feature real-time Voice Activity Detection (VAD) and silence trimming.
//!
//! Combines adaptive RMS noise-floor estimation, Goertzel speech-band spectral ratio
//! (300–3400 Hz vs full-band energy), and Zero-Crossing Rate (ZCR) gating with a
//! pre-speech/hangover state machine. Runs 100% locally with zero heap allocations
//! during steady-state 20 ms frame evaluation.

use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// Probe frequencies (Hz) spanning the core human vocal formant range (300–3400 Hz).
const SPEECH_PROBE_FREQS: [f32; 6] = [350.0, 650.0, 1000.0, 1500.0, 2200.0, 3000.0];

/// Precomputed Goertzel coefficients (`2 * cos(2π * f / 16000)`) for 16 kHz speech frames.
static SPEECH_GOERTZEL_COEFFS_16K: LazyLock<[f32; 6]> = LazyLock::new(|| {
    SPEECH_PROBE_FREQS.map(|freq| 2.0 * (2.0 * std::f32::consts::PI * freq / 16000.0).cos())
});

/// Configuration parameters for [`VoiceActivityDetector`].
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct VadConfig {
    /// Expected mono audio sample rate in Hz (default `16000`).
    pub sample_rate: u32,
    /// Minimum frame RMS amplitude required to qualify as voice energy (default `0.008`).
    pub energy_threshold: f32,
    /// Minimum normalized speech-band energy ratio `[0.0, 1.0]` (default `0.25`).
    pub speech_band_ratio_min: f32,
    /// Maximum allowed zero-crossing rate `[0.0, 1.0]` before rejecting broadband noise/clicks (default `0.48`).
    pub zcr_max: f32,
    /// Leading audio padding retained before speech onset in milliseconds (default `180`).
    pub pre_speech_pad_ms: u32,
    /// Trailing hangover duration kept after speech drops below threshold in milliseconds (default `600`).
    pub hangover_ms: u32,
    /// Minimum active speech duration required for valid utterance detection in milliseconds (default `200`).
    pub min_speech_ms: u32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            sample_rate: 16_000,
            energy_threshold: 0.008,
            speech_band_ratio_min: 0.25,
            zcr_max: 0.48,
            pre_speech_pad_ms: 180,
            hangover_ms: 600,
            min_speech_ms: 200,
        }
    }
}

/// Real-time decision emitted for each evaluated audio frame.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct VadFrameDecision {
    /// Whether the current frame alone satisfies dual-feature speech criteria.
    pub is_speech: bool,
    /// Whether the hangover state machine currently considers the user inside a speech segment.
    pub in_speech_segment: bool,
    /// Frame RMS amplitude `[0.0, 1.0]`.
    pub rms: f32,
    /// Speech-band spectral ratio `[0.0, 1.0]`.
    pub speech_band_ratio: f32,
    /// Frame zero-crossing rate `[0.0, 1.0]`.
    pub zcr: f32,
    /// Current adaptive background noise-floor RMS estimate.
    pub noise_floor_rms: f32,
    /// Consecutive silence duration (ms) accumulated after speech began (`0` while speaking).
    pub speech_ended_silence_ms: u32,
}

/// Real-time dual-feature Voice Activity Detector with adaptive noise floor and hangover.
#[derive(Debug, Clone)]
pub struct VoiceActivityDetector {
    config: VadConfig,
    noise_floor_rms: f32,
    has_detected_speech: bool,
    hangover_remaining_ms: u32,
    silence_after_speech_ms: u32,
    active_speech_ms: u32,
}

impl Default for VoiceActivityDetector {
    fn default() -> Self {
        Self::new(VadConfig::default())
    }
}

impl VoiceActivityDetector {
    /// Creates a new VAD instance initialized with `config`.
    pub fn new(config: VadConfig) -> Self {
        Self {
            config,
            noise_floor_rms: (config.energy_threshold * 0.5).max(0.001),
            has_detected_speech: false,
            hangover_remaining_ms: 0,
            silence_after_speech_ms: 0,
            active_speech_ms: 0,
        }
    }

    /// Returns a reference to the current VAD configuration.
    pub fn config(&self) -> &VadConfig {
        &self.config
    }

    /// Updates the energy threshold dynamically (e.g., from live settings changes).
    pub fn set_energy_threshold(&mut self, threshold: f32) {
        self.config.energy_threshold = threshold.clamp(0.001, 0.5);
    }

    /// Resets stateful speech/hangover counters for a fresh recording session.
    pub fn reset(&mut self) {
        self.noise_floor_rms = (self.config.energy_threshold * 0.5).max(0.001);
        self.has_detected_speech = false;
        self.hangover_remaining_ms = 0;
        self.silence_after_speech_ms = 0;
        self.active_speech_ms = 0;
    }

    /// Returns total accumulated raw speech duration in milliseconds for the current session.
    pub fn active_speech_ms(&self) -> u32 {
        self.active_speech_ms
    }

    /// Evaluates one audio frame (typically 20 ms / 320 samples @ 16 kHz) and updates hangover state.
    pub fn process_frame(&mut self, frame: &[f32]) -> VadFrameDecision {
        if frame.is_empty() {
            return VadFrameDecision {
                is_speech: false,
                in_speech_segment: self.hangover_remaining_ms > 0,
                rms: 0.0,
                speech_band_ratio: 0.0,
                zcr: 0.0,
                noise_floor_rms: self.noise_floor_rms,
                speech_ended_silence_ms: self.silence_after_speech_ms,
            };
        }

        let frame_ms = ((frame.len() as f32 / self.config.sample_rate.max(1) as f32) * 1000.0)
            .round()
            .max(1.0) as u32;

        let (rms, zcr, speech_band_ratio) = compute_frame_features(frame, self.config.sample_rate);
        let adaptive_gate = (self.noise_floor_rms * 2.2).max(self.config.energy_threshold);

        let is_speech = rms >= adaptive_gate
            && zcr <= self.config.zcr_max
            && (speech_band_ratio >= self.config.speech_band_ratio_min || rms >= adaptive_gate * 2.0);

        if is_speech {
            self.has_detected_speech = true;
            self.hangover_remaining_ms = self.config.hangover_ms;
            self.silence_after_speech_ms = 0;
            self.active_speech_ms = self.active_speech_ms.saturating_add(frame_ms);
        } else {
            // Track background noise floor conservatively during non-speech frames.
            self.noise_floor_rms = (self.noise_floor_rms * 0.95 + rms * 0.05).min(self.config.energy_threshold * 1.5);
            if self.hangover_remaining_ms > 0 {
                self.hangover_remaining_ms = self.hangover_remaining_ms.saturating_sub(frame_ms);
            }
            if self.has_detected_speech {
                self.silence_after_speech_ms = self.silence_after_speech_ms.saturating_add(frame_ms);
            }
        }

        let in_speech_segment = is_speech || self.hangover_remaining_ms > 0;

        VadFrameDecision {
            is_speech,
            in_speech_segment,
            rms,
            speech_band_ratio,
            zcr,
            noise_floor_rms: self.noise_floor_rms,
            speech_ended_silence_ms: self.silence_after_speech_ms,
        }
    }

    /// Evaluates an entire mono audio buffer and returns `true` if active speech meets `min_speech_ms`.
    pub fn has_speech(&self, samples: &[f32], sample_rate: u32) -> bool {
        if samples.is_empty() || sample_rate == 0 {
            return false;
        }
        let mut clone = Self::new(VadConfig {
            sample_rate,
            ..self.config
        });
        let frame_len = (sample_rate as usize / 50).max(1);
        for frame in samples.chunks(frame_len) {
            clone.process_frame(frame);
        }
        clone.active_speech_ms >= self.config.min_speech_ms
    }

    /// Trims leading and trailing dead silence from a 16 kHz mono buffer while preserving
    /// `pre_speech_pad_ms` before the first speech frame and `hangover_ms` after the last.
    ///
    /// Returns `(start_idx, end_idx)` bounds into `samples_16k`. If no speech is detected,
    /// returns `(0, 0)`.
    pub fn trim_silence(&self, samples_16k: &[f32]) -> (usize, usize) {
        if samples_16k.is_empty() {
            return (0, 0);
        }

        let sr = self.config.sample_rate.max(1);
        let frame_len = (sr as usize / 50).max(1); // 20 ms
        let mut clone = self.clone();
        clone.reset();

        let mut first_speech_sample: Option<usize> = None;
        let mut last_speech_end_sample: usize = 0;

        for (idx, frame) in samples_16k.chunks(frame_len).enumerate() {
            let decision = clone.process_frame(frame);
            if decision.is_speech {
                let frame_start = idx * frame_len;
                let frame_end = (frame_start + frame.len()).min(samples_16k.len());
                if first_speech_sample.is_none() {
                    first_speech_sample = Some(frame_start);
                }
                last_speech_end_sample = frame_end;
            }
        }

        let Some(first_start) = first_speech_sample else {
            return (0, 0);
        };

        if clone.active_speech_ms < self.config.min_speech_ms {
            return (0, 0);
        }

        let pre_pad_samples = (sr as usize * self.config.pre_speech_pad_ms as usize) / 1000;
        let post_pad_samples = (sr as usize * self.config.hangover_ms.min(350) as usize) / 1000;

        let trimmed_start = first_start.saturating_sub(pre_pad_samples);
        let trimmed_end = (last_speech_end_sample + post_pad_samples).min(samples_16k.len());
        (trimmed_start, trimmed_end)
    }
}

/// Computes `(rms, zero_crossing_rate, speech_band_ratio)` for a mono frame.
fn compute_frame_features(frame: &[f32], sample_rate: u32) -> (f32, f32, f32) {
    let n = frame.len();
    let mut sum_sq = 0.0f32;
    let mut zero_crossings = 0usize;

    for i in 0..n {
        let s = frame[i];
        sum_sq += s * s;
        if i > 0 && ((frame[i - 1] >= 0.0) != (s >= 0.0)) {
            zero_crossings += 1;
        }
    }

    let rms = (sum_sq / n as f32).sqrt().min(1.0);
    let zcr = if n > 1 {
        zero_crossings as f32 / (n - 1) as f32
    } else {
        0.0
    };

    if rms < 1e-5 {
        return (rms, zcr, 0.0);
    }

    let n_f32 = n as f32;
    let total_energy = sum_sq.max(1e-9);
    let mut max_speech_power = 0.0f32;

    if sample_rate == 16_000 {
        for &coeff in SPEECH_GOERTZEL_COEFFS_16K.iter() {
            let power = goertzel_power(frame, coeff);
            if power > max_speech_power {
                max_speech_power = power;
            }
        }
    } else {
        let sr = sample_rate.max(1) as f32;
        for &freq in SPEECH_PROBE_FREQS.iter() {
            if freq < sr * 0.48 {
                let coeff = 2.0 * (2.0 * std::f32::consts::PI * freq / sr).cos();
                let power = goertzel_power(frame, coeff);
                if power > max_speech_power {
                    max_speech_power = power;
                }
            }
        }
    }

    // Parseval normalization approximation for a single tone against frame energy
    let normalized_speech = ((max_speech_power * 2.0) / (n_f32 * total_energy)).sqrt();
    (rms, zcr, normalized_speech.clamp(0.0, 1.0))
}

#[inline]
fn goertzel_power(frame: &[f32], coeff: f32) -> f32 {
    let mut s_prev = 0.0f32;
    let mut s_prev2 = 0.0f32;
    for &sample in frame {
        let s = sample + coeff * s_prev - s_prev2;
        s_prev2 = s_prev;
        s_prev = s;
    }
    (s_prev * s_prev + s_prev2 * s_prev2 - coeff * s_prev * s_prev2).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth_tone(freq_hz: f32, amp: f32, duration_ms: u32, sr: u32) -> Vec<f32> {
        let count = (sr as usize * duration_ms as usize) / 1000;
        (0..count)
            .map(|i| {
                let t = i as f32 / sr as f32;
                (2.0 * std::f32::consts::PI * freq_hz * t).sin() * amp
            })
            .collect()
    }

    #[test]
    fn test_vad_detects_vocal_formant_and_rejects_silence() {
        let vad = VoiceActivityDetector::default();
        let silence = vec![0.0005f32; 16_000];
        assert!(!vad.has_speech(&silence, 16_000));

        let voice = synth_tone(650.0, 0.25, 500, 16_000);
        assert!(vad.has_speech(&voice, 16_000));
    }

    #[test]
    fn test_vad_rejects_high_zcr_broadband_click_noise() {
        let mut vad = VoiceActivityDetector::default();
        // Alternating +/- square noise has ZCR ~ 1.0 > zcr_max (0.48)
        let harsh_noise: Vec<f32> = (0..320)
            .map(|i| if i % 2 == 0 { 0.05 } else { -0.05 })
            .collect();
        let decision = vad.process_frame(&harsh_noise);
        assert!(!decision.is_speech);
        assert!(decision.zcr > 0.9);
    }

    #[test]
    fn test_vad_trim_silence_preserves_padding_and_strips_dead_air() {
        let vad = VoiceActivityDetector::default();
        let mut audio = vec![0.0f32; 16_000]; // 1s leading silence
        audio.extend(synth_tone(650.0, 0.25, 600, 16_000)); // 600ms speech
        audio.extend(vec![0.0f32; 16_000]); // 1s trailing silence

        let (start, end) = vad.trim_silence(&audio);
        assert!(start > 10_000 && start < 16_000, "start={start}");
        assert!(end > 25_600 && end < 34_000, "end={end}");
        assert!(end - start >= 9_600);
    }

    #[test]
    fn test_vad_hangover_and_silence_duration_tracking() {
        let mut vad = VoiceActivityDetector::new(VadConfig {
            hangover_ms: 100,
            ..VadConfig::default()
        });
        let voice = synth_tone(650.0, 0.3, 40, 16_000);
        for chunk in voice.chunks(320) {
            let d = vad.process_frame(chunk);
            assert!(d.is_speech);
            assert!(d.in_speech_segment);
            assert_eq!(d.speech_ended_silence_ms, 0);
        }

        let silence = vec![0.0f32; 320];
        let d1 = vad.process_frame(&silence);
        assert!(!d1.is_speech);
        assert!(d1.in_speech_segment); // Still in hangover
        assert_eq!(d1.speech_ended_silence_ms, 20);
    }
}
