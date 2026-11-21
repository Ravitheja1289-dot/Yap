/**
 * @file whisper_engine.cpp
 * @brief Implementation of whisper.cpp C++ wrapper with zero-copy audio ingestion.
 */

#include "whisperflow/whisper_engine.hpp"
#include <whisper.h>

#include <chrono>
#include <thread>
#include <algorithm>
#include <cstring>
#include <stdexcept>
#include <iostream>

namespace whisperflow::stt {

WhisperEngine::WhisperEngine(const std::string& model_path, const WfWhisperConfig& default_config, bool use_gpu)
    : config_(default_config), use_gpu_(use_gpu)
{
    whisper_context_params cparams = whisper_context_default_params();
    cparams.use_gpu = use_gpu;
    cparams.flash_attn = true; // Enable flash attention if supported by backend

    ctx_ = whisper_init_from_file_with_params(model_path.c_str(), cparams);
    if (!ctx_) {
        throw std::runtime_error("Failed to initialize whisper.cpp context from: " + model_path);
    }
}

WhisperEngine::~WhisperEngine() {
    if (ctx_) {
        whisper_free(ctx_);
        ctx_ = nullptr;
    }
}

WhisperEngine::WhisperEngine(WhisperEngine&& other) noexcept
    : ctx_(other.ctx_), config_(other.config_), use_gpu_(other.use_gpu_)
{
    other.ctx_ = nullptr;
}

WhisperEngine& WhisperEngine::operator=(WhisperEngine&& other) noexcept {
    if (this != &other) {
        if (ctx_) {
            whisper_free(ctx_);
        }
        ctx_ = other.ctx_;
        config_ = other.config_;
        use_gpu_ = other.use_gpu_;
        other.ctx_ = nullptr;
    }
    return *this;
}

std::string WhisperEngine::system_info() {
    return whisper_print_system_info();
}

TranscriptionResult WhisperEngine::transcribe(
    const float* pcm_samples,
    size_t count,
    const char* custom_prompt,
    const std::function<void(const TranscriptionSegment& segment)>& segment_callback
) {
    if (!ctx_) {
        throw std::runtime_error("WhisperEngine called with uninitialized context");
    }

    if (!pcm_samples || count == 0) {
        return TranscriptionResult{"", {}, 0, 0};
    }

    const auto start_time = std::chrono::steady_clock::now();

    // 1. Configure Decoding Strategy (Greedy for lowest latency vs Beam Search)
    whisper_sampling_strategy strategy = (config_.strategy == WF_WHISPER_DECODE_GREEDY)
        ? WHISPER_SAMPLING_GREEDY
        : WHISPER_SAMPLING_BEAM_SEARCH;

    whisper_full_params params = whisper_full_default_params(strategy);

    // 2. Thread count optimization
    if (config_.n_threads > 0) {
        params.n_threads = config_.n_threads;
    } else {
        const unsigned int hw_threads = std::thread::hardware_concurrency();
        // Clamping to 4-6 threads gives optimal latency without saturating memory bus
        params.n_threads = std::clamp(static_cast<int>(hw_threads), 2, 6);
    }

    // 3. Ultra-Low-Latency Tuning Parameters
    // Dictation operates on independent single-utterance bursts; disable cross-utterance context
    params.no_context = true;
    params.single_segment = config_.single_segment;
    params.translate = config_.translate;
    params.suppress_blank = config_.suppress_blank;
    params.suppress_nst = true; // Suppress non-speech tokens

    // Disable console logging overhead
    params.print_progress = false;
    params.print_realtime = false;
    params.print_timestamps = false;
    params.print_special = false;

    // 4. Language conditioning
    // Providing explicit language ("en") bypasses the 30-frame language identification pass, saving ~80ms
    params.language = (config_.language && config_.language[0] != '\0') ? config_.language : "en";
    params.detect_language = false;

    // 5. Initial Prompt Conditioning Injection
    // Injects custom dictionary, acronyms, and formatting styles into Whisper's prompt tokens
    const char* active_prompt = (custom_prompt && custom_prompt[0] != '\0')
        ? custom_prompt
        : config_.initial_prompt;

    if (active_prompt && active_prompt[0] != '\0') {
        params.initial_prompt = active_prompt;
    }

    // 6. Temperature Fallback vs Greedy Execution
    // For real-time push-to-talk dictation:
    // Disabling temperature fallback (temperature_inc = 0.0f) ensures inference terminates in 1 pass.
    // Temperature fallback loops can cause 2x-4x latency spikes when confidence dips.
    params.temperature = config_.temperature;         // 0.0f default
    params.temperature_inc = config_.temperature_inc; // 0.0f default (fallback disabled)

    if (strategy == WHISPER_SAMPLING_BEAM_SEARCH) {
        params.beam_search.beam_size = config_.beam_size > 0 ? config_.beam_size : 2;
    }

    // 7. Optional Segment Streaming Callback
    struct CallbackData {
        const std::function<void(const TranscriptionSegment&)>* user_cb;
    } cb_data{&segment_callback};

    if (segment_callback) {
        params.new_segment_callback = [](struct whisper_context* ctx, struct whisper_state*, int n_new, void* user_data) {
            auto* data = static_cast<CallbackData*>(user_data);
            if (!data || !data->user_cb || !(*data->user_cb)) return;

            const int total_segments = whisper_full_n_segments(ctx);
            const int start_idx = total_segments - n_new;
            for (int i = start_idx; i < total_segments; ++i) {
                TranscriptionSegment seg;
                seg.t0_ms = whisper_full_get_segment_t0(ctx, i) * 10; // whisper timestamp unit is 10ms
                seg.t1_ms = whisper_full_get_segment_t1(ctx, i) * 10;
                seg.text = whisper_full_get_segment_text(ctx, i);
                seg.avg_prob = 0.0f; // Can query token probs if needed
                (*data->user_cb)(seg);
            }
        };
        params.new_segment_callback_user_data = &cb_data;
    }

    // 8. ZERO-COPY Audio Ingestion
    // Direct pointer to contiguous 16kHz float32 audio passed into whisper_full()
    int run_res = whisper_full(ctx_, params, pcm_samples, static_cast<int>(count));
    if (run_res != 0) {
        throw std::runtime_error("whisper_full failed with error code: " + std::to_string(run_res));
    }

    // 9. Collect Segments & Formulate Result
    TranscriptionResult result;
    result.sample_count = static_cast<int32_t>(count);

    const int n_segments = whisper_full_n_segments(ctx_);
    result.segments.reserve(n_segments);

    for (int i = 0; i < n_segments; ++i) {
        TranscriptionSegment seg;
        seg.t0_ms = whisper_full_get_segment_t0(ctx_, i) * 10;
        seg.t1_ms = whisper_full_get_segment_t1(ctx_, i) * 10;
        const char* seg_text = whisper_full_get_segment_text(ctx_, i);
        seg.text = seg_text ? seg_text : "";
        seg.avg_prob = 0.0f;

        result.full_text += seg.text;
        result.segments.push_back(std::move(seg));
    }

    // Strip leading space often emitted by Whisper tokenizer
    if (!result.full_text.empty() && result.full_text.front() == ' ') {
        result.full_text.erase(0, 1);
    }

    const auto end_time = std::chrono::steady_clock::now();
    result.inference_duration_ms = std::chrono::duration_cast<std::chrono::milliseconds>(
        end_time - start_time
    ).count();

    return result;
}

} // namespace whisperflow::stt

/* =========================================================================
 * C FFI EXPORTS FOR WHISPER ENGINE
 * ========================================================================= */
extern "C" {

struct WfWhisperOpaque {
    whisperflow::stt::WhisperEngine engine;
    WfWhisperOpaque(const std::string& path, const WfWhisperConfig& config, bool use_gpu)
        : engine(path, config, use_gpu) {}
};

WfWhisperOpaque* wf_whisper_create(const char* model_path, const WfWhisperConfig* config, bool use_gpu) {
    if (!model_path || !config) return nullptr;
    try {
        return new WfWhisperOpaque(model_path, *config, use_gpu);
    } catch (...) {
        return nullptr;
    }
}

void wf_whisper_destroy(WfWhisperOpaque* handle) {
    delete handle;
}

char* wf_whisper_transcribe(
    WfWhisperOpaque* handle,
    const float* pcm_samples,
    size_t count,
    const char* custom_prompt,
    int64_t* out_duration_ms
) {
    if (!handle || !pcm_samples || count == 0) return nullptr;

    try {
        auto result = handle->engine.transcribe(pcm_samples, count, custom_prompt);
        if (out_duration_ms) {
            *out_duration_ms = result.inference_duration_ms;
        }

        char* cstr = static_cast<char*>(malloc(result.full_text.size() + 1));
        if (cstr) {
            std::memcpy(cstr, result.full_text.c_str(), result.full_text.size() + 1);
        }
        return cstr;
    } catch (...) {
        return nullptr;
    }
}

void wf_whisper_free_string(char* str) {
    free(str);
}

const char* wf_whisper_system_info(void) {
    static std::string sys_info = whisperflow::stt::WhisperEngine::system_info();
    return sys_info.c_str();
}

} // extern "C"
