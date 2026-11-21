/**
 * @file silero_vad_onnx.cpp
 * @brief Implementation of Silero VAD v5 ONNX session wrapper and speech state machine.
 */

#include "whisperflow/silero_vad_onnx.hpp"
#include <iostream>
#include <algorithm>
#include <cstring>
#include <stdexcept>

namespace whisperflow::vad {

SileroVadSession::SileroVadSession(const std::string& model_path, const WfVadConfig& config)
    : config_(config),
      env_(ORT_LOGGING_LEVEL_WARNING, "SileroVadV5"),
      memory_info_(Ort::MemoryInfo::CreateCpu(OrtArenaAllocator, OrtMemTypeDefault))
{
    // Optimize ONNX Runtime session for single-thread low latency
    session_options_.SetIntraOpNumThreads(1);
    session_options_.SetInterOpNumThreads(1);
    session_options_.SetGraphOptimizationLevel(GraphOptimizationLevel::ORT_ENABLE_ALL);
    session_options_.EnableCpuMemArena();

#if defined(_WIN32)
    // Convert UTF-8 path to wide string for Windows ONNX Runtime
    int wlen = MultiByteToWideChar(CP_UTF8, 0, model_path.c_str(), -1, nullptr, 0);
    std::wstring wpath(wlen, 0);
    MultiByteToWideChar(CP_UTF8, 0, model_path.c_str(), -1, &wpath[0], wlen);
    session_ = Ort::Session(env_, wpath.c_str(), session_options_);
#else
    session_ = Ort::Session(env_, model_path.c_str(), session_options_);
#endif

    // Initialize recurrent state tensor [2, 1, 128] with zeros
    state_tensor_data_.assign(STATE_TOTAL_ELEMS, 0.0f);

    // Reserve accumulator capacity
    accumulator_.reserve(FRAME_SIZE * 2);

    update_config(config);
}

void SileroVadSession::update_config(const WfVadConfig& config) {
    config_ = config;

    // Convert ms to frames (each frame is 32ms = 512 samples at 16kHz)
    constexpr float frame_duration_ms = 32.0f;

    pre_speech_frames_capacity_ = static_cast<size_t>(
        std::max(1.0f, std::ceil(static_cast<float>(config_.pre_speech_padding_ms) / frame_duration_ms))
    );
    post_speech_frames_limit_ = static_cast<size_t>(
        std::max(1.0f, std::ceil(static_cast<float>(config_.post_speech_padding_ms) / frame_duration_ms))
    );
    min_speech_frames_ = static_cast<size_t>(
        std::max(1.0f, std::ceil(static_cast<float>(config_.min_speech_duration_ms) / frame_duration_ms))
    );
}

void SileroVadSession::reset() {
    std::fill(state_tensor_data_.begin(), state_tensor_data_.end(), 0.0f);
    accumulator_.clear();
    pre_speech_ring_.clear();
    current_utterance_.clear();
    speech_active_ = false;
    hangover_counter_ = 0;
    active_speech_frame_count_ = 0;
}

float SileroVadSession::infer_frame_probability(const float* frame_512) {
    if (!frame_512) return 0.0f;

    // 1. Create Input Audio Tensor [1, 512]
    Ort::Value input_tensor = Ort::Value::CreateTensor<float>(
        memory_info_,
        const_cast<float*>(frame_512),
        FRAME_SIZE,
        input_node_dims_,
        2
    );

    // 2. Create Recurrent State Tensor [2, 1, 128]
    Ort::Value state_tensor = Ort::Value::CreateTensor<float>(
        memory_info_,
        state_tensor_data_.data(),
        STATE_TOTAL_ELEMS,
        state_node_dims_,
        3
    );

    // 3. Create Sample Rate Tensor [1]
    Ort::Value sr_tensor = Ort::Value::CreateTensor<int64_t>(
        memory_info_,
        &sample_rate_,
        1,
        sr_node_dims_,
        1
    );

    // Bind inputs
    const char* input_names[3] = {"input", "state", "sr"};
    Ort::Value input_values[3] = {
        std::move(input_tensor),
        std::move(state_tensor),
        std::move(sr_tensor)
    };

    // Bind outputs
    const char* output_names[2] = {"output", "stateN"};

    auto output_tensors = session_.Run(
        Ort::RunOptions{nullptr},
        input_names,
        input_values,
        3,
        output_names,
        2
    );

    // Extract probability from output[0]
    float* prob_ptr = output_tensors[0].GetTensorMutableData<float>();
    float speech_prob = prob_ptr[0];

    // Extract updated state from output[1] and copy into state_tensor_data_
    float* next_state_ptr = output_tensors[1].GetTensorMutableData<float>();
    std::memcpy(state_tensor_data_.data(), next_state_ptr, STATE_TOTAL_ELEMS * sizeof(float));

    return speech_prob;
}

void SileroVadSession::step_state_machine(
    const float* frame_samples,
    float prob,
    const std::function<void(const std::vector<float>& utterance)>& on_utterance_complete
) {
    std::vector<float> frame_vec(frame_samples, frame_samples + FRAME_SIZE);

    if (!speech_active_) {
        // We are currently in SILENCE state
        if (prob >= config_.threshold) {
            // SPEECH START triggered!
            speech_active_ = true;
            active_speech_frame_count_ = 1;
            hangover_counter_ = post_speech_frames_limit_;

            // Prepend all pre-speech padding frames from circular ring
            current_utterance_.clear();
            for (const auto& pre_frame : pre_speech_ring_) {
                current_utterance_.insert(current_utterance_.end(), pre_frame.begin(), pre_frame.end());
            }
            pre_speech_ring_.clear();

            // Append the triggering frame
            current_utterance_.insert(current_utterance_.end(), frame_vec.begin(), frame_vec.end());
        } else {
            // Still silence: maintain pre-speech rolling window
            pre_speech_ring_.push_back(std::move(frame_vec));
            if (pre_speech_ring_.size() > pre_speech_frames_capacity_) {
                pre_speech_ring_.pop_front();
            }
        }
    } else {
        // We are currently in ACTIVE SPEECH state
        current_utterance_.insert(current_utterance_.end(), frame_vec.begin(), frame_vec.end());
        active_speech_frame_count_++;

        if (prob >= config_.neg_threshold) {
            // Ongoing confident speech: refresh hangover counter
            hangover_counter_ = post_speech_frames_limit_;
        } else {
            // Silence frame during speech: decrement hangover
            if (hangover_counter_ > 0) {
                hangover_counter_--;
            }
        }

        // Check for max utterance cutoff (avoid runaway buffer in noisy environment)
        const size_t max_allowed_frames = static_cast<size_t>(
            (config_.max_speech_duration_s * 1000.0f) / 32.0f
        );

        bool reached_timeout = (active_speech_frame_count_ >= max_allowed_frames);
        bool hangover_expired = (hangover_counter_ == 0);

        if (hangover_expired || reached_timeout) {
            // SPEECH END detected
            if (active_speech_frame_count_ >= min_speech_frames_) {
                // Speech met minimum duration requirement: dispatch utterance
                if (on_utterance_complete) {
                    on_utterance_complete(current_utterance_);
                }
            }
            // Reset to silence state
            speech_active_ = false;
            current_utterance_.clear();
            active_speech_frame_count_ = 0;
            hangover_counter_ = 0;
            pre_speech_ring_.clear();
        }
    }
}

WfVadEvent SileroVadSession::process_samples(
    const float* pcm_samples,
    size_t count,
    const std::function<void(const std::vector<float>& utterance)>& on_utterance_complete
) {
    if (!pcm_samples || count == 0) {
        return speech_active_ ? WF_VAD_EVENT_SPEECH_ONGOING : WF_VAD_EVENT_SILENCE;
    }

    size_t offset = 0;
    while (offset < count) {
        // If accumulator has partial frame, fill it first
        if (!accumulator_.empty()) {
            size_t needed = FRAME_SIZE - accumulator_.size();
            size_t take = std::min(needed, count - offset);
            accumulator_.insert(accumulator_.end(), pcm_samples + offset, pcm_samples + offset + take);
            offset += take;

            if (accumulator_.size() == FRAME_SIZE) {
                float prob = infer_frame_probability(accumulator_.data());
                step_state_machine(accumulator_.data(), prob, on_utterance_complete);
                accumulator_.clear();
            }
        } else if (count - offset >= FRAME_SIZE) {
            // Process directly from input without copying to accumulator
            float prob = infer_frame_probability(pcm_samples + offset);
            step_state_machine(pcm_samples + offset, prob, on_utterance_complete);
            offset += FRAME_SIZE;
        } else {
            // Remainder samples less than FRAME_SIZE: put into accumulator
            accumulator_.insert(accumulator_.end(), pcm_samples + offset, pcm_samples + count);
            offset = count;
        }
    }

    return speech_active_ ? WF_VAD_EVENT_SPEECH_ONGOING : WF_VAD_EVENT_SILENCE;
}

void SileroVadSession::flush_and_reset(
    const std::function<void(const std::vector<float>& utterance)>& on_utterance_complete
) {
    // If accumulator has remaining samples and speech was active, append them
    if (speech_active_ && !accumulator_.empty()) {
        current_utterance_.insert(current_utterance_.end(), accumulator_.begin(), accumulator_.end());
    }

    if (speech_active_ && active_speech_frame_count_ >= min_speech_frames_) {
        if (on_utterance_complete && !current_utterance_.empty()) {
            on_utterance_complete(current_utterance_);
        }
    }

    reset();
}

} // namespace whisperflow::vad

/* =========================================================================
 * C FFI INTERFACE FOR SILERO VAD
 * ========================================================================= */
extern "C" {

struct WfVadOpaque {
    whisperflow::vad::SileroVadSession vad;
    WfVadOpaque(const std::string& path, const WfVadConfig& config)
        : vad(path, config) {}
};

WfVadOpaque* wf_vad_create(const char* model_path, const WfVadConfig* config) {
    if (!model_path || !config) return nullptr;
    try {
        return new WfVadOpaque(model_path, *config);
    } catch (...) {
        return nullptr;
    }
}

void wf_vad_destroy(WfVadOpaque* handle) {
    delete handle;
}

float wf_vad_infer_frame(WfVadOpaque* handle, const float* frame_512) {
    if (!handle || !frame_512) return 0.0f;
    return handle->vad.infer_frame_probability(frame_512);
}

int32_t wf_vad_process_chunk(
    WfVadOpaque* handle,
    const float* samples,
    size_t count,
    void (*utterance_cb)(const float* audio_data, size_t sample_count, void* user_data),
    void* user_data
) {
    if (!handle || !samples) return 0;

    auto callback_wrapper = [utterance_cb, user_data](const std::vector<float>& utt) {
        if (utterance_cb && !utt.empty()) {
            utterance_cb(utt.data(), utt.size(), user_data);
        }
    };

    return static_cast<int32_t>(handle->vad.process_samples(samples, count, callback_wrapper));
}

void wf_vad_flush(
    WfVadOpaque* handle,
    void (*utterance_cb)(const float* audio_data, size_t sample_count, void* user_data),
    void* user_data
) {
    if (!handle) return;
    auto callback_wrapper = [utterance_cb, user_data](const std::vector<float>& utt) {
        if (utterance_cb && !utt.empty()) {
            utterance_cb(utt.data(), utt.size(), user_data);
        }
    };
    handle->vad.flush_and_reset(callback_wrapper);
}

void wf_vad_reset(WfVadOpaque* handle) {
    if (handle) {
        handle->vad.reset();
    }
}

} // extern "C"
