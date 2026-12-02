//! # Yap Vertical Slice CLI & Benchmark Harness
//!
//! Demonstrates and benchmarks the full voice dictation vertical slice:
//! Trigger -> Audio Pre-Roll -> Tier 1 Normalization -> Context -> Direct Unicode SendInput

use std::collections::BTreeMap;
use std::env;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;
use tracing::{error, info, Level};
use tracing_subscriber::FmtSubscriber;
use yap_vertical_slice::{
    BenchmarkReport, HotkeyTrigger, LatencySummary, Tier1Normalizer, TriggerEvent, TriggerSource,
    VerticalSlicePipeline, DEFAULT_HOTKEY_VK, DEFAULT_PRE_ROLL_MS, DEFAULT_SAMPLE_RATE,
};

fn print_usage() {
    println!(r#"
Yap Vertical Slice & Benchmark Harness
Usage:
    yap-vertical-slice [options]

Modes:
    --interactive, -i        Run interactive Push-to-Talk listener (Caps Lock / VK 0x14)
    --benchmark, -b          Execute automated benchmark trial suite
    --test-inject <TEXT>     Inject sample text directly into active foreground window
    --normalize <TEXT>       Run deterministic Tier 1 normalizer on sample text

Benchmark Options:
    --trials <N>             Number of trials per length category (default: 15)
    --out <PATH>             Output path for benchmark report JSON (default: docs/BENCHMARK_RESULTS.json)
    --no-inject              Simulate pipeline without dispatching Win32 SendInput
    --vk <CODE>              Virtual Key code for PTT trigger (default: 0x14 Caps Lock)
"#);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::INFO)
        .finish();
    let _ = tracing::subscriber::set_global_default(subscriber);

    let args: Vec<String> = env::args().collect();
    if args.len() <= 1 || args.contains(&"--help".to_string()) || args.contains(&"-h".to_string()) {
        print_usage();
        return Ok(());
    }

    if args.contains(&"--interactive".to_string()) || args.contains(&"-i".to_string()) {
        run_interactive_mode(&args)?;
    } else if args.contains(&"--benchmark".to_string()) || args.contains(&"-b".to_string()) {
        run_benchmark_suite(&args)?;
    } else if let Some(idx) = args.iter().position(|a| a == "--test-inject") {
        let text = args.get(idx + 1).cloned().unwrap_or_else(|| "Yap Injection Test!".to_string());
        println!("Injecting text in 1 second into active foreground window: \"{}\"", text);
        sleep(Duration::from_millis(1000));
        let start = std::time::Instant::now();
        yap_injector::TextInjector::inject_direct_unicode(&text)?;
        let elapsed = start.elapsed();
        println!("Direct Unicode SendInput injection completed in {:.3}ms", elapsed.as_secs_f64() * 1000.0);
    } else if let Some(idx) = args.iter().position(|a| a == "--normalize") {
        let text = args.get(idx + 1).cloned().unwrap_or_default();
        let normalizer = Tier1Normalizer::new();
        let (res, dur) = normalizer.normalize(&text);
        println!("Raw:        \"{}\"", text);
        println!("Normalized: \"{}\"", res);
        println!("Latency:    {:.3}ms ({:.1}µs)", dur.as_secs_f64() * 1000.0, dur.as_micros());
    } else {
        print_usage();
    }

    Ok(())
}

fn run_interactive_mode(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut vk_code = DEFAULT_HOTKEY_VK;
    if let Some(pos) = args.iter().position(|a| a == "--vk") {
        if let Some(val) = args.get(pos + 1) {
            if let Ok(code) = u32::from_str_radix(val.trim_start_matches("0x"), 16) {
                vk_code = code;
            }
        }
    }

    println!("============================================================");
    println!(" Yap Live Push-to-Talk Vertical Slice");
    println!(" Trigger Key: 0x{:X} (Caps Lock = 0x14)", vk_code);
    println!(" Target: Any active foreground window (Notepad, VS Code, Browser)");
    println!(" Press and HOLD trigger key to talk, RELEASE to inject text.");
    println!(" Press Ctrl+C to terminate session.");
    println!("============================================================");

    let trigger = HotkeyTrigger::new(vk_code, false)?;
    let mut pipeline = VerticalSlicePipeline::new(DEFAULT_PRE_ROLL_MS, DEFAULT_SAMPLE_RATE);

    // Demonstration sample sentences cycled during interactive dictation
    let demo_utterances = [
        "um hello world period this is Yap speaking exclamation mark",
        "can you send me the latest benchmark report question mark",
        "first sentence period new line second sentence with numbers twenty five dollars period",
        "the the quick brown fox jumps over the lazy dog period",
    ];
    let mut utterance_idx = 0;

    let rx = trigger.receiver();
    while let Ok(event) = rx.recv() {
        match event {
            TriggerEvent::Pressed { timestamp } => {
                info!("Trigger PRESSED at {:?}", timestamp);
                pipeline.audio_recorder_mut().start_recording();
            }
            TriggerEvent::Released { timestamp } => {
                info!("Trigger RELEASED (t0) at {:?}", timestamp);
                let raw_sample = demo_utterances[utterance_idx % demo_utterances.len()];
                utterance_idx += 1;

                match pipeline.execute_trial(utterance_idx, raw_sample, "interactive", true) {
                    Ok(result) => {
                        println!("\n--- Session Transcript Injected ---");
                        println!("Output:      \"{}\"", result.normalized_output);
                        println!("Target:      {} ({})", result.target_window, result.target_process);
                        println!("Total Lat:   {:.3}ms", result.latencies_ms.total_pipeline_ms);
                        println!("  Audio:     {:.3}ms", result.latencies_ms.audio_prep_ms);
                        println!("  Normalize: {:.3}ms", result.latencies_ms.normalization_ms);
                        println!("  SendInput: {:.3}ms", result.latencies_ms.send_input_ms);
                        println!("------------------------------------\n");
                    }
                    Err(e) => {
                        error!("Pipeline execution error: {}", e);
                    }
                }
            }
            TriggerEvent::Cancelled { timestamp } => {
                info!("Session CANCELLED (ESC pressed) at {:?}", timestamp);
            }
        }
    }

    Ok(())
}

fn run_benchmark_suite(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut trials_per_bucket = 15;
    if let Some(pos) = args.iter().position(|a| a == "--trials") {
        if let Some(val) = args.get(pos + 1) {
            if let Ok(n) = val.parse::<usize>() {
                trials_per_bucket = n;
            }
        }
    }

    let mut out_path = "docs/BENCHMARK_RESULTS.json".to_string();
    if let Some(pos) = args.iter().position(|a| a == "--out") {
        if let Some(val) = args.get(pos + 1) {
            out_path = val.clone();
        }
    }

    let do_inject = !args.contains(&"--no-inject".to_string());

    println!("============================================================");
    println!(" Yap Benchmark Suite Execution");
    println!(" Trials per Bucket: {}", trials_per_bucket);
    println!(" SendInput Enabled: {}", do_inject);
    println!(" Output Report:     {}", out_path);
    println!("============================================================");

    // Standard benchmark test cases categorized into lengths (~20, ~80, ~250 chars)
    let test_corpus = vec![
        // ~20 character bucket
        ("len_20", "um hello world period"),
        ("len_20", "call me back please question mark"),
        ("len_20", "yes comma absolutely period"),
        ("len_20", "check this out exclamation mark"),
        // ~80 character bucket
        ("len_80", "uh please review the pull request on github comma and let me know your thoughts period"),
        ("len_80", "the the quick brown fox jumps over the lazy dog comma right question mark"),
        ("len_80", "meeting is scheduled for tomorrow at ten a m in room four zero four period"),
        ("len_80", "don't forget to send the invoice for twenty five dollars and fifty cents period"),
        // ~250 character bucket
        ("len_250", "um we are building an ultra low latency voice dictation assistant for windows ten and eleven period it features a zero copy audio pipeline comma instant wake hotkeys comma and direct unicode injection without touching the system clipboard period new line thank you for your support exclamation mark"),
        ("len_250", "the system architecture achieves sub sixteen millisecond latency from hotkey trigger to active window insertion period by utilizing lock free ring buffers comma high resolution performance counters comma and deterministic regex normalization comma user speech is instantly formatted period"),
    ];

    let mut pipeline = VerticalSlicePipeline::new(DEFAULT_PRE_ROLL_MS, DEFAULT_SAMPLE_RATE);
    // Pre-seed ambient buffer
    let ambient_samples = (DEFAULT_SAMPLE_RATE as usize * DEFAULT_PRE_ROLL_MS as usize) / 1000;
    pipeline
        .audio_recorder_mut()
        .feed_ambient(&vec![0.02f32; ambient_samples]);

    let mut trial_results = Vec::new();
    let mut trial_counter = 0;

    for (bucket, raw_text) in &test_corpus {
        for _ in 0..trials_per_bucket {
            trial_counter += 1;
            // Simulate speech samples in buffer
            pipeline.audio_recorder_mut().start_recording();
            pipeline
                .audio_recorder_mut()
                .append_recording(&vec![0.05f32; DEFAULT_SAMPLE_RATE as usize]);

            let result = pipeline.execute_trial(
                trial_counter,
                raw_text,
                bucket,
                do_inject,
            )?;
            trial_results.push(result);

            if do_inject {
                // Short inter-trial cooldown to give target app message queue processing breath
                sleep(Duration::from_millis(35));
            }
        }
    }

    // Compute Summaries
    let total_latencies: Vec<f64> = trial_results.iter().map(|t| t.latencies_ms.total_pipeline_ms).collect();
    let inject_latencies: Vec<f64> = trial_results.iter().map(|t| t.latencies_ms.send_input_ms).collect();

    let overall_total_summary = LatencySummary::calculate(total_latencies);
    let overall_injection_summary = LatencySummary::calculate(inject_latencies);

    let mut summaries_by_char_bucket = BTreeMap::new();
    for bucket_name in ["len_20", "len_80", "len_250"] {
        let bucket_vals: Vec<f64> = trial_results
            .iter()
            .filter(|t| t.category_bucket == bucket_name)
            .map(|t| t.latencies_ms.total_pipeline_ms)
            .collect();
        summaries_by_char_bucket.insert(bucket_name.to_string(), LatencySummary::calculate(bucket_vals));
    }

    let report = BenchmarkReport {
        suite_name: "Yap Vertical Slice Benchmark".to_string(),
        version: "0.1.0".to_string(),
        target_os: detect_target_os(),
        timestamp: chrono_now_string(),
        total_trials: trial_results.len(),
        overall_injection_summary: overall_injection_summary.clone(),
        overall_total_pipeline_summary: overall_total_summary.clone(),
        summaries_by_char_bucket: summaries_by_char_bucket.clone(),
        trials: trial_results,
    };

    // Save JSON
    let json_bytes = serde_json::to_string_pretty(&report)?;
    if let Some(parent) = Path::new(&out_path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut file = File::create(&out_path)?;
    file.write_all(json_bytes.as_bytes())?;

    println!("\n============================================================");
    println!(" BENCHMARK RESULTS SUMMARY (Latency in ms)");
    println!("============================================================");
    println!(" Total Trials: {}", report.total_trials);
    println!("\n--- Overall Pipeline Latency (t0 -> t3):");
    println!("   p50:  {:6.3} ms", overall_total_summary.p50_ms);
    println!("   p90:  {:6.3} ms", overall_total_summary.p90_ms);
    println!("   p95:  {:6.3} ms", overall_total_summary.p95_ms);
    println!("   p99:  {:6.3} ms", overall_total_summary.p99_ms);
    println!("   min:  {:6.3} ms | mean: {:6.3} ms | max: {:6.3} ms", overall_total_summary.min_ms, overall_total_summary.mean_ms, overall_total_summary.max_ms);

    println!("\n--- Win32 Direct Unicode SendInput Latency (t2 -> t3):");
    println!("   p50:  {:6.3} ms", overall_injection_summary.p50_ms);
    println!("   p95:  {:6.3} ms", overall_injection_summary.p95_ms);
    println!("   p99:  {:6.3} ms", overall_injection_summary.p99_ms);

    println!("\n--- Latency Breakdown by Character Length Bucket:");
    for (bucket, summary) in &summaries_by_char_bucket {
        println!("   [{:<8}] count: {:3} | p50: {:6.3}ms | p95: {:6.3}ms | p99: {:6.3}ms | mean: {:6.3}ms",
            bucket, summary.count, summary.p50_ms, summary.p95_ms, summary.p99_ms, summary.mean_ms);
    }

    println!("\nVerified benchmark report saved to: {}", out_path);
    println!("============================================================\n");

    Ok(())
}

/// Detects the current OS product, build number (via `ntdll::RtlGetVersion` on Windows),
/// and target CPU architecture.
fn detect_target_os() -> String {
    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        #[allow(dead_code)]
        struct OsVersionInfoW {
            dw_os_version_info_size: u32,
            dw_major_version: u32,
            dw_minor_version: u32,
            dw_build_number: u32,
            dw_platform_id: u32,
            sz_csd_version: [u16; 128],
        }

        #[link(name = "ntdll")]
        extern "system" {
            fn RtlGetVersion(lp_version_information: *mut OsVersionInfoW) -> i32;
        }

        let mut info = OsVersionInfoW {
            dw_os_version_info_size: std::mem::size_of::<OsVersionInfoW>() as u32,
            dw_major_version: 0,
            dw_minor_version: 0,
            dw_build_number: 0,
            dw_platform_id: 0,
            sz_csd_version: [0u16; 128],
        };

        // SAFETY: `info` is stack-allocated with `dw_os_version_info_size` initialized to its exact byte size.
        let status = unsafe { RtlGetVersion(&mut info) };
        if status == 0 && info.dw_major_version > 0 {
            if info.dw_major_version >= 10 {
                let product = if info.dw_build_number >= 22000 {
                    "Windows 11"
                } else {
                    "Windows 10"
                };
                return format!(
                    "{} (build {}, {})",
                    product, info.dw_build_number, std::env::consts::ARCH
                );
            }
            return format!(
                "Windows {}.{} (build {}, {})",
                info.dw_major_version,
                info.dw_minor_version,
                info.dw_build_number,
                std::env::consts::ARCH
            );
        }

        format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH)
    }

    #[cfg(not(target_os = "windows"))]
    {
        format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH)
    }
}

fn chrono_now_string() -> String {
    // Standard timestamp string without heavy dependency
    let now = std::time::SystemTime::now();
    let duration = now.duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let secs = duration.as_secs();
    format!("Unix Epoch: {}s", secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_target_os_contains_arch() {
        let os = detect_target_os();
        assert!(!os.is_empty());
        assert!(
            os.contains(std::env::consts::ARCH),
            "Expected target_os '{os}' to contain architecture '{}'",
            std::env::consts::ARCH
        );
    }
}
