//! # Benchmark Metrics & High-Resolution Telemetry
//!
//! Tracks exact nanosecond/microsecond timestamps across the vertical slice
//! pipeline: t0 (trigger release), t1 (audio buffer ready), t2 (text normalized),
//! and t3 (SendInput completed). Calculates statistical distributions (p50, p95, p99).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Instant;

/// Raw high-resolution timestamps marking critical pipeline stages.
#[derive(Debug, Clone, Copy)]
pub struct PipelineTimestamps {
    /// t0: Trigger released / KeyUp
    pub t0_key_release: Instant,
    /// t1: Pre-roll + speech audio buffer extracted and ready
    pub t1_audio_ready: Instant,
    /// t2: Deterministic Tier 1 normalization complete
    pub t2_text_normalized: Instant,
    /// t3: Win32 SendInput dispatch completed
    pub t3_send_input_completed: Instant,
}

impl PipelineTimestamps {
    pub fn audio_duration(&self) -> std::time::Duration {
        self.t1_audio_ready.saturating_duration_since(self.t0_key_release)
    }

    pub fn normalization_duration(&self) -> std::time::Duration {
        self.t2_text_normalized.saturating_duration_since(self.t1_audio_ready)
    }

    pub fn injection_duration(&self) -> std::time::Duration {
        self.t3_send_input_completed.saturating_duration_since(self.t2_text_normalized)
    }

    pub fn total_duration(&self) -> std::time::Duration {
        self.t3_send_input_completed.saturating_duration_since(self.t0_key_release)
    }
}

/// JSON-serializable breakdown of pipeline timestamps (relative in milliseconds).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineBreakdownMs {
    pub audio_prep_ms: f64,
    pub normalization_ms: f64,
    pub send_input_ms: f64,
    pub total_pipeline_ms: f64,
}

/// A single benchmark trial recording.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrialResult {
    pub trial_id: usize,
    pub char_length: usize,
    pub category_bucket: String,
    pub raw_input: String,
    pub normalized_output: String,
    pub target_window: String,
    pub target_process: String,
    pub latencies_ms: PipelineBreakdownMs,
}

/// Statistical percentile summary for a set of latency measurements.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LatencySummary {
    pub count: usize,
    pub min_ms: f64,
    pub mean_ms: f64,
    pub p50_ms: f64,
    pub p90_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
}

impl LatencySummary {
    pub fn calculate(mut values: Vec<f64>) -> Self {
        if values.is_empty() {
            return Self {
                count: 0,
                min_ms: 0.0,
                mean_ms: 0.0,
                p50_ms: 0.0,
                p90_ms: 0.0,
                p95_ms: 0.0,
                p99_ms: 0.0,
                max_ms: 0.0,
            };
        }

        values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let count = values.len();
        let min_ms = values[0];
        let max_ms = values[count - 1];
        let sum: f64 = values.iter().sum();
        let mean_ms = sum / count as f64;

        let percentile = |p: f64| -> f64 {
            let idx = ((count as f64 * p).ceil() as usize).saturating_sub(1);
            values[idx.min(count - 1)]
        };

        Self {
            count,
            min_ms: (min_ms * 1000.0).round() / 1000.0,
            mean_ms: (mean_ms * 1000.0).round() / 1000.0,
            p50_ms: (percentile(0.50) * 1000.0).round() / 1000.0,
            p90_ms: (percentile(0.90) * 1000.0).round() / 1000.0,
            p95_ms: (percentile(0.95) * 1000.0).round() / 1000.0,
            p99_ms: (percentile(0.99) * 1000.0).round() / 1000.0,
            max_ms: (max_ms * 1000.0).round() / 1000.0,
        }
    }
}

/// Comprehensive benchmark report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkReport {
    pub suite_name: String,
    pub version: String,
    pub target_os: String,
    pub timestamp: String,
    pub total_trials: usize,
    pub overall_injection_summary: LatencySummary,
    pub overall_total_pipeline_summary: LatencySummary,
    pub summaries_by_char_bucket: BTreeMap<String, LatencySummary>,
    pub trials: Vec<TrialResult>,
}
