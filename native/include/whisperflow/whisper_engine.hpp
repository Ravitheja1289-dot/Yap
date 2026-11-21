/**
 * @file whisper_engine.hpp
 * @brief Ultra-low-latency whisper.cpp C++ wrapper for local STT inference.
 *
 * Implements:
 * - Zero-copy Float32 16kHz mono audio ingestion directly into whisper_full().
 * - Initial prompt conditioning injection (biasing Whisper towards custom acronyms, jargon, names).
 * - Greedy vs Beam Search decoding strategies tuned for lowest perceived latency.
 * - Temperature fallback suppression for deterministic sub-250ms inference.
 * - Thread-safe RAII lifecycle management and segment extraction.
 */

#pragma once

#include <string>
#include <vector>
#include <memory>
#include <functional>
#include <span>

#include "whisperflow/audio_pipeline_types.hpp"

// Forward declaration of whisper.cpp C-API structs
struct whisper_context;
struct whisper_full_params;

namespace whisperflow::stt {

/**
 * @brief Transcription segment with timestamps and confidence.
 */
struct TranscriptionSegment {
    int64_t t0_ms;
    int64_t t1_ms;
    std::string text;
    float avg_prob;
};

/**
 * @brief Complete transcription result.
 */
struct TranscriptionResult {
    std::string full_text;
    std::vector<TranscriptionSegment> segments;
    int64_t inference_duration_ms;
    int32_t sample_count;
};

/**
 * @brief Whisper.cpp engine wrapper.
 */
class WhisperEngine {
public:
    /**
     * @brief Construct Whisper engine from quantized GGML model file.
     * @param model_path Path to ggml-*.bin model file.
     * @param default_config Default inference parameters.
     * @param use_gpu Enable GPU acceleration (DirectML / CUDA / Metal).
     */
    WhisperEngine(const std::string& model_path, const WfWhisperConfig& default_config, bool use_gpu = true);
    ~WhisperEngine();

    // Disallow copy, allow move
    WhisperEngine(const WhisperEngine&) = delete;
    WhisperEngine& operator=(const WhisperEngine&) = delete;
    WhisperEngine(WhisperEngine&& other) noexcept;
    WhisperEngine& operator=(WhisperEngine&& other) noexcept;

    /**
     * @brief Run zero-copy inference on 16kHz mono float32 audio.
     * 
     * @param pcm_samples Contiguous float32 samples [-1.0f, 1.0f]. No copy occurs.
     * @param count Number of audio samples.
     * @param custom_prompt Optional per-request vocabulary prompt (overrides config prompt if provided).
     * @param segment_callback Optional streaming callback triggered as each segment is decoded.
     * @return Full transcription result.
     */
    TranscriptionResult transcribe(
        const float* pcm_samples,
        size_t count,
        const char* custom_prompt = nullptr,
        const std::function<void(const TranscriptionSegment& segment)>& segment_callback = nullptr
    );

    /**
     * @brief Convenience overload for std::vector<float>.
     */
    TranscriptionResult transcribe(
        const std::vector<float>& pcm_samples,
        const char* custom_prompt = nullptr,
        const std::function<void(const TranscriptionSegment& segment)>& segment_callback = nullptr
    ) {
        return transcribe(pcm_samples.data(), pcm_samples.size(), custom_prompt, segment_callback);
    }

    /**
     * @brief Update default configuration.
     */
    void set_config(const WfWhisperConfig& config) { config_ = config; }

    /**
     * @brief Access active configuration.
     */
    [[nodiscard]] const WfWhisperConfig& config() const noexcept { return config_; }

    /**
     * @brief Returns whether model is successfully initialized.
     */
    [[nodiscard]] bool is_valid() const noexcept { return ctx_ != nullptr; }

    /**
     * @brief Model system information string (e.g. CPU SIMD / GPU support).
     */
    static std::string system_info();

private:
    whisper_context* ctx_{nullptr};
    WfWhisperConfig config_;
    bool use_gpu_{true};
};

} // namespace whisperflow::stt
