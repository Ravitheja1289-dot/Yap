/**
 * @file silero_vad_onnx.hpp
 * @brief High-performance ONNX Runtime wrapper and state machine for Silero VAD v5.
 *
 * Implements:
 * - 512-sample (32ms at 16kHz) frame chunking.
 * - Stateful recurrent state [2, 1, 128] Float32 management.
 * - Hysteresis speech detection with pre-speech padding (300ms circular history)
 *   and hangover padding (400ms trailing silence tolerance).
 * - Full audio utterance accumulation with zero syllable clipping.
 */

#pragma once

#include <vector>
#include <deque>
#include <memory>
#include <string>
#include <functional>
#include <cmath>
#include <cstdint>
#include <span>

#include <onnxruntime_cxx_api.h>
#include "whisperflow/audio_pipeline_types.hpp"

namespace whisperflow::vad {

/**
 * @brief Result packet from a single VAD step evaluation.
 */
struct VadFrameResult {
    WfVadEvent event;
    float probability;
    size_t sample_offset;
};

/**
 * @brief Silero VAD v5 inference engine and speech state machine.
 */
class SileroVadSession {
public:
    /**
     * @brief Construct Silero VAD v5 engine.
     * @param model_path Path to silero_vad.onnx model file.
     * @param config VAD thresholds and padding configuration.
     */
    SileroVadSession(const std::string& model_path, const WfVadConfig& config);
    ~SileroVadSession() = default;

    // Disallow copy, allow move
    SileroVadSession(const SileroVadSession&) = delete;
    SileroVadSession& operator=(const SileroVadSession&) = delete;
    SileroVadSession(SileroVadSession&&) noexcept = default;
    SileroVadSession& operator=(SileroVadSession&&) noexcept = default;

    /**
     * @brief Process an arbitrary slice of 16kHz float32 audio samples.
     * Accumulates samples into 512-sample frames, runs ONNX inference, and updates state machine.
     * 
     * @param pcm_samples Pointer to float32 normalized [-1.0, 1.0] samples.
     * @param count Number of samples in this audio slice.
     * @param on_utterance_complete Callback fired when speech ends, providing complete audio utterance
     *                              including pre-speech and hangover padding.
     * @return Event of the latest evaluated frame (or WF_VAD_EVENT_SILENCE / ONGOING).
     */
    WfVadEvent process_samples(
        const float* pcm_samples,
        size_t count,
        const std::function<void(const std::vector<float>& utterance)>& on_utterance_complete = nullptr
    );

    /**
     * @brief Direct evaluation of a single 512-sample chunk.
     * Updates recurrent hidden state tensor [2, 1, 128].
     * @param frame_512 Exact pointer to 512 float32 samples.
     * @return Speech probability between 0.0f and 1.0f.
     */
    float infer_frame_probability(const float* frame_512);

    /**
     * @brief Force flush and reset state machine (e.g. on user releasing Push-to-Talk hotkey).
     * @param on_utterance_complete Callback to receive whatever audio was collected if speech was active.
     */
    void flush_and_reset(const std::function<void(const std::vector<float>& utterance)>& on_utterance_complete = nullptr);

    /**
     * @brief Reset recurrent hidden state and state machine.
     */
    void reset();

    /**
     * @brief Get active config.
     */
    [[nodiscard]] const WfVadConfig& config() const noexcept { return config_; }

    /**
     * @brief Update runtime threshold and padding parameters.
     */
    void update_config(const WfVadConfig& config);

    /**
     * @brief Returns true if currently in active speech state.
     */
    [[nodiscard]] bool is_speech_active() const noexcept { return speech_active_; }

private:
    void step_state_machine(
        const float* frame_samples,
        float prob,
        const std::function<void(const std::vector<float>& utterance)>& on_utterance_complete
    );

    WfVadConfig config_;

    // ONNX Runtime session components
    Ort::Env env_;
    Ort::SessionOptions session_options_;
    Ort::Session session_{nullptr};
    Ort::MemoryInfo memory_info_{nullptr};

    // Model tensor descriptors
    static constexpr int64_t BATCH_SIZE = 1;
    static constexpr int64_t FRAME_SIZE = WF_VAD_FRAME_SIZE; // 512
    static constexpr int64_t STATE_LAYERS = 2;
    static constexpr int64_t STATE_HIDDEN = 128;
    static constexpr size_t STATE_TOTAL_ELEMS = STATE_LAYERS * BATCH_SIZE * STATE_HIDDEN; // 256

    int64_t input_node_dims_[2] = {BATCH_SIZE, FRAME_SIZE};
    int64_t state_node_dims_[3] = {STATE_LAYERS, BATCH_SIZE, STATE_HIDDEN};
    int64_t sr_node_dims_[1] = {1};

    int64_t sample_rate_{WF_SAMPLE_RATE_HZ}; // 16000
    std::vector<float> state_tensor_data_;   // Size 256

    // Sample accumulator for handling arbitrary input slice sizes
    std::vector<float> accumulator_;

    // Pre-speech buffer: circular deque storing 512-sample frames
    size_t pre_speech_frames_capacity_{10}; // 300ms / 32ms ~ 9.375 -> 10 frames = 320ms
    std::deque<std::vector<float>> pre_speech_ring_;

    // Post-speech hangover frames tracking
    size_t post_speech_frames_limit_{13};  // 400ms / 32ms ~ 12.5 -> 13 frames = 416ms
    size_t hangover_counter_{0};

    // Minimum speech duration in frames
    size_t min_speech_frames_{8}; // ~256ms

    // Utterance accumulation
    bool speech_active_{false};
    std::vector<float> current_utterance_;
    size_t active_speech_frame_count_{0};

    // I/O name storage
    const char* input_names_[3] = {"input", "state", "sr"};
    const char* output_names_[2] = {"output", "stateN"};
};

} // namespace whisperflow::vad
