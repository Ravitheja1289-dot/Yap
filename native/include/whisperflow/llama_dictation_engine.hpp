/**
 * @file llama_dictation_engine.hpp
 * @brief Ultra-fast Tier 2 Smart Dictation & Disfluency Cleaner using llama.cpp C-API.
 *
 * Implements:
 * - Persistent KV-cache setup for system prompt (zero prompt re-eval latency).
 * - Fast deterministic sampling (greedy / temp=0.1) for disfluency cleanup and grammar normalization.
 * - KV-cache sequence rollback via llama_kv_cache_seq_rm() for instant turnaround.
 * - Format conversion presets (Corporate, Casual, Bullet Points, Code).
 */

#pragma once

#include <string>
#include <vector>
#include <memory>
#include <mutex>
#include <span>

#include "whisperflow/audio_pipeline_types.hpp"

// Forward declarations for llama.cpp C-API types
struct llama_model;
struct llama_context;
struct llama_vocab;
struct llama_sampler;

namespace whisperflow::slm {

/**
 * @brief Dictation style formatting preset.
 */
enum class DictationStyle {
    NaturalClean = 0,   // Strips fillers, fixes punctuation, natural phrasing
    FormalCorporate,    // Corporate tone, expands contractions, structured paragraphs
    SlackCasual,        // Keeps friendly casual tone, conversational punctuation
    BulletPoints,       // Converts thoughts into markdown bullet list
    CodeMode            // camelCase / snake_case programming identifiers
};

/**
 * @brief Result packet from Tier 2 LLM post-processing pass.
 */
struct CleanResult {
    std::string text;
    int64_t latency_ms;
    int32_t tokens_generated;
};

/**
 * @brief Llama.cpp C-API engine for post-processing dictation transcripts.
 */
class LlamaDictationEngine {
public:
    /**
     * @brief Construct the Llama dictation engine from a GGUF model file.
     * @param model_path Path to small GGUF model (e.g. Llama-3.2-1B-Instruct, Qwen2.5-0.5B-Instruct).
     * @param config Model runtime parameters.
     * @param use_gpu Enable GPU offloading (layers offloaded to DirectML / Vulkan / CUDA / Metal).
     */
    LlamaDictationEngine(const std::string& model_path, const WfSlmConfig& config, bool use_gpu = true);
    ~LlamaDictationEngine();

    // Disallow copy, allow move
    LlamaDictationEngine(const LlamaDictationEngine&) = delete;
    LlamaDictationEngine& operator=(const LlamaDictationEngine&) = delete;
    LlamaDictationEngine(LlamaDictationEngine&&) noexcept;
    LlamaDictationEngine& operator=(LlamaDictationEngine&&) noexcept;

    /**
     * @brief Clean disfluencies and normalize raw transcript using persistent KV-cache.
     * 
     * @param raw_transcript Raw output from Whisper (e.g. "um hey can you send that uh deck by 3pm").
     * @param style Formatting style preset.
     * @param context_hint Optional context hint (e.g. active app name: "Visual Studio Code" or "Slack").
     * @return Cleaned transcription result with latency metrics.
     */
    CleanResult clean_transcript(
        const std::string& raw_transcript,
        DictationStyle style = DictationStyle::NaturalClean,
        const std::string& context_hint = ""
    );

    /**
     * @brief Re-initializes the persistent system prompt in the KV-cache.
     * Called on startup or when user updates custom dictation rules.
     * @param system_prompt Custom system instructions.
     */
    void set_system_prompt(const std::string& system_prompt);

    /**
     * @brief Check whether engine is properly loaded and initialized.
     */
    [[nodiscard]] bool is_valid() const noexcept { return ctx_ != nullptr; }

    /**
     * @brief Get active configuration.
     */
    [[nodiscard]] const WfSlmConfig& config() const noexcept { return config_; }

private:
    void init_kv_cache_system_prompt();
    std::string build_user_prompt(const std::string& raw_text, DictationStyle style, const std::string& context_hint);

    std::vector<int32_t> tokenize_string(const std::string& text, bool add_special, bool parse_special);
    std::string token_to_piece(int32_t token);

    WfSlmConfig config_;
    bool use_gpu_{true};

    llama_model* model_{nullptr};
    llama_context* ctx_{nullptr};
    const llama_vocab* vocab_{nullptr};

    std::string active_system_prompt_;
    int32_t n_past_system_{0}; // Tokens occupied by system prompt in KV-cache

    std::mutex inference_mutex_; // Thread safety for shared context & KV-cache
};

} // namespace whisperflow::slm
