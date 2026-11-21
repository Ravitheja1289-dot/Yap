/**
 * @file llama_dictation_engine.cpp
 * @brief Implementation of Tier 2 smart dictation engine using llama.cpp C-API.
 */

#include "whisperflow/llama_dictation_engine.hpp"
#include <llama.h>

#include <chrono>
#include <iostream>
#include <sstream>
#include <stdexcept>
#include <cstring>
#include <algorithm>

namespace whisperflow::slm {

static const char* DEFAULT_SYSTEM_PROMPT =
    "You are an expert real-time voice dictation post-processor.\n"
    "Tasks:\n"
    "1. Remove vocal disfluencies, filler words (um, uh, like, you know, I mean, sort of), and stuttered repetitions.\n"
    "2. Correct grammar, casing, and punctuation according to natural speech rhythm.\n"
    "3. Format numbers, dates, times, and currency into standard notation (e.g. \"$20\", \"3:00 PM\", \"November 21st\").\n"
    "4. Output STRICTLY the cleaned transcription text. Do NOT provide explanations, apologies, conversational remarks, or quotation marks.";

LlamaDictationEngine::LlamaDictationEngine(const std::string& model_path, const WfSlmConfig& config, bool use_gpu)
    : config_(config), use_gpu_(use_gpu)
{
    // 1. Initialize llama.cpp backend
    llama_backend_init();

    // 2. Load model
    llama_model_params mparams = llama_model_default_params();
    if (use_gpu_) {
        mparams.n_gpu_layers = 99; // Offload all layers to GPU if available
    }

    model_ = llama_load_model_from_file(model_path.c_str(), mparams);
    if (!model_) {
        llama_backend_free();
        throw std::runtime_error("Failed to load GGUF model from: " + model_path);
    }

    vocab_ = llama_model_get_vocab(model_);

    // 3. Create context
    llama_context_params cparams = llama_context_default_params();
    cparams.n_ctx = (config_.n_ctx > 0) ? config_.n_ctx : 2048;
    cparams.n_batch = (config_.n_batch > 0) ? config_.n_batch : 512;
    cparams.n_threads = (config_.n_threads > 0) ? config_.n_threads : 4;
    cparams.n_threads_batch = cparams.n_threads;
    cparams.flash_attn = true; // Use flash attention for faster decode

    ctx_ = llama_new_context_with_model(model_, cparams);
    if (!ctx_) {
        llama_free_model(model_);
        llama_backend_free();
        throw std::runtime_error("Failed to allocate llama.cpp context");
    }

    // 4. Initialize persistent KV-cache with default system prompt
    active_system_prompt_ = (config_.system_prompt && config_.system_prompt[0] != '\0')
        ? config_.system_prompt
        : DEFAULT_SYSTEM_PROMPT;

    init_kv_cache_system_prompt();
}

LlamaDictationEngine::~LlamaDictationEngine() {
    if (ctx_) {
        llama_kv_cache_clear(ctx_);
        llama_free(ctx_);
        ctx_ = nullptr;
    }
    if (model_) {
        llama_free_model(model_);
        model_ = nullptr;
    }
    llama_backend_free();
}

LlamaDictationEngine::LlamaDictationEngine(LlamaDictationEngine&& other) noexcept
    : config_(other.config_),
      use_gpu_(other.use_gpu_),
      model_(other.model_),
      ctx_(other.ctx_),
      vocab_(other.vocab_),
      active_system_prompt_(std::move(other.active_system_prompt_)),
      n_past_system_(other.n_past_system_)
{
    other.model_ = nullptr;
    other.ctx_ = nullptr;
    other.vocab_ = nullptr;
    other.n_past_system_ = 0;
}

LlamaDictationEngine& LlamaDictationEngine::operator=(LlamaDictationEngine&& other) noexcept {
    if (this != &other) {
        if (ctx_) {
            llama_kv_cache_clear(ctx_);
            llama_free(ctx_);
        }
        if (model_) {
            llama_free_model(model_);
        }
        config_ = other.config_;
        use_gpu_ = other.use_gpu_;
        model_ = other.model_;
        ctx_ = other.ctx_;
        vocab_ = other.vocab_;
        active_system_prompt_ = std::move(other.active_system_prompt_);
        n_past_system_ = other.n_past_system_;

        other.model_ = nullptr;
        other.ctx_ = nullptr;
        other.vocab_ = nullptr;
        other.n_past_system_ = 0;
    }
    return *this;
}

std::vector<int32_t> LlamaDictationEngine::tokenize_string(const std::string& text, bool add_special, bool parse_special) {
    int n_tokens = -llama_tokenize(vocab_, text.c_str(), static_cast<int32_t>(text.size()), nullptr, 0, add_special, parse_special);
    if (n_tokens <= 0) return {};

    std::vector<int32_t> tokens(n_tokens);
    int res = llama_tokenize(vocab_, text.c_str(), static_cast<int32_t>(text.size()), tokens.data(), n_tokens, add_special, parse_special);
    if (res < 0) return {};
    tokens.resize(res);
    return tokens;
}

std::string LlamaDictationEngine::token_to_piece(int32_t token) {
    char piece[256];
    int n = llama_token_to_piece(vocab_, token, piece, sizeof(piece), 0, false);
    if (n < 0) return "";
    return std::string(piece, n);
}

void LlamaDictationEngine::init_kv_cache_system_prompt() {
    std::lock_guard<std::mutex> lock(inference_mutex_);

    // Clear entire KV cache
    llama_kv_cache_clear(ctx_);

    // Format system prompt into chat template (e.g. ChatML format)
    std::string formatted_system =
        "<|im_start|>system\n" + active_system_prompt_ + "<|im_end|>\n";

    // Tokenize system prompt
    std::vector<int32_t> sys_tokens = tokenize_string(formatted_system, true, true);
    if (sys_tokens.empty()) {
        n_past_system_ = 0;
        return;
    }

    // Evaluate system prompt into KV cache at positions [0 ... sys_tokens.size()-1]
    llama_batch batch = llama_batch_init(static_cast<int32_t>(sys_tokens.size()), 0, 1);
    for (size_t i = 0; i < sys_tokens.size(); ++i) {
        batch.token[i] = sys_tokens[i];
        batch.pos[i] = static_cast<llama_pos>(i);
        batch.n_seq_id[i] = 1;
        batch.seq_id[i][0] = 0; // Sequence ID 0
        batch.logits[i] = false; // We don't need logits for prompt tokens
    }
    batch.n_tokens = static_cast<int32_t>(sys_tokens.size());

    int decode_res = llama_decode(ctx_, batch);
    llama_batch_free(batch);

    if (decode_res != 0) {
        throw std::runtime_error("Failed to decode system prompt into persistent KV-cache");
    }

    // System tokens are now locked into positions [0, sys_tokens.size() - 1]
    n_past_system_ = static_cast<int32_t>(sys_tokens.size());
}

void LlamaDictationEngine::set_system_prompt(const std::string& system_prompt) {
    active_system_prompt_ = system_prompt.empty() ? DEFAULT_SYSTEM_PROMPT : system_prompt;
    init_kv_cache_system_prompt();
}

std::string LlamaDictationEngine::build_user_prompt(
    const std::string& raw_text,
    DictationStyle style,
    const std::string& context_hint
) {
    std::ostringstream oss;
    oss << "<|im_start|>user\n";

    if (!context_hint.empty()) {
        oss << "[Context Application: " << context_hint << "]\n";
    }

    switch (style) {
        case DictationStyle::FormalCorporate:
            oss << "[Style: Formal Business / Polished Corporate. Expand contractions.]\n";
            break;
        case DictationStyle::SlackCasual:
            oss << "[Style: Conversational Slack / Natural punctuation]\n";
            break;
        case DictationStyle::BulletPoints:
            oss << "[Style: Convert into concise markdown bullet list items]\n";
            break;
        case DictationStyle::CodeMode:
            oss << "[Style: Convert spoken phrases into camelCase or snake_case code identifiers]\n";
            break;
        case DictationStyle::NaturalClean:
        default:
            oss << "[Style: Clean Dictation / Strip disfluencies and fillers]\n";
            break;
    }

    oss << "Raw: " << raw_text << "<|im_end|>\n<|im_start|>assistant\n";
    return oss.str();
}

CleanResult LlamaDictationEngine::clean_transcript(
    const std::string& raw_transcript,
    DictationStyle style,
    const std::string& context_hint
) {
    if (raw_transcript.empty()) {
        return CleanResult{"", 0, 0};
    }

    std::lock_guard<std::mutex> lock(inference_mutex_);
    const auto start_time = std::chrono::steady_clock::now();

    // 1. Build formatted user turn
    std::string user_turn = build_user_prompt(raw_transcript, style, context_hint);
    std::vector<int32_t> user_tokens = tokenize_string(user_turn, false, true);
    if (user_tokens.empty()) {
        return CleanResult{raw_transcript, 0, 0};
    }

    // 2. Decode user tokens into context starting at position n_past_system_
    llama_batch batch = llama_batch_init(static_cast<int32_t>(user_tokens.size()), 0, 1);
    for (size_t i = 0; i < user_tokens.size(); ++i) {
        batch.token[i] = user_tokens[i];
        batch.pos[i] = static_cast<llama_pos>(n_past_system_ + i);
        batch.n_seq_id[i] = 1;
        batch.seq_id[i][0] = 0;
        // Request logits only on the very last token to initiate sampling
        batch.logits[i] = (i == user_tokens.size() - 1);
    }
    batch.n_tokens = static_cast<int32_t>(user_tokens.size());

    int decode_res = llama_decode(ctx_, batch);
    llama_batch_free(batch);

    if (decode_res != 0) {
        // Rollback KV cache on failure
        llama_kv_cache_seq_rm(ctx_, 0, n_past_system_, -1);
        return CleanResult{raw_transcript, 0, 0};
    }

    // 3. Fast Sampling Setup (Greedy or Temp=0.1)
    // Low temperature ensures deterministic, non-hallucinatory grammar correction
    llama_sampler_chain_params sparams = llama_sampler_chain_default_params();
    llama_sampler* smpl = llama_sampler_chain_init(sparams);

    if (config_.temperature <= 0.05f) {
        llama_sampler_chain_add(smpl, llama_sampler_init_greedy());
    } else {
        llama_sampler_chain_add(smpl, llama_sampler_init_temp(config_.temperature));
        llama_sampler_chain_add(smpl, llama_sampler_init_top_p(config_.top_p > 0.0f ? config_.top_p : 0.95f, 1));
    }

    // 4. Generation Loop
    std::string cleaned_output;
    int32_t current_pos = n_past_system_ + static_cast<int32_t>(user_tokens.size());
    int32_t max_gen_tokens = (config_.max_tokens > 0) ? config_.max_tokens : 256;
    int32_t generated_count = 0;

    while (generated_count < max_gen_tokens) {
        // Sample token
        llama_token new_token = llama_sampler_sample(smpl, ctx_, -1);

        // Check for end of generation / end of turn
        if (llama_vocab_is_eog(vocab_, new_token)) {
            break;
        }

        std::string piece = token_to_piece(new_token);
        cleaned_output += piece;
        generated_count++;

        // Feed newly generated token back for next step
        llama_batch step_batch = llama_batch_get_one(&new_token, 1);
        step_batch.pos[0] = static_cast<llama_pos>(current_pos++);
        step_batch.seq_id[0][0] = 0;
        step_batch.n_seq_id[0] = 1;
        step_batch.logits[0] = true;

        if (llama_decode(ctx_, step_batch) != 0) {
            break;
        }
    }

    llama_sampler_free(smpl);

    // 5. KV-CACHE ROLLBACK: Purge all tokens beyond n_past_system_
    // This resets the sequence back to the pre-warmed system prompt in O(1)
    // with ZERO re-computation overhead for subsequent dictations!
    llama_kv_cache_seq_rm(ctx_, 0, n_past_system_, -1);

    // 6. Post-process output: clean whitespace & chat tokens
    // Strip trailing tags like <|im_end|> if any leaked
    const std::string im_end = "<|im_end|>";
    auto pos = cleaned_output.find(im_end);
    if (pos != std::string::npos) {
        cleaned_output.erase(pos);
    }

    // Trim leading/trailing whitespace
    while (!cleaned_output.empty() && (cleaned_output.front() == ' ' || cleaned_output.front() == '\n' || cleaned_output.front() == '\r')) {
        cleaned_output.erase(0, 1);
    }
    while (!cleaned_output.empty() && (cleaned_output.back() == ' ' || cleaned_output.back() == '\n' || cleaned_output.back() == '\r')) {
        cleaned_output.pop_back();
    }

    const auto end_time = std::chrono::steady_clock::now();
    int64_t latency = std::chrono::duration_cast<std::chrono::milliseconds>(end_time - start_time).count();

    return CleanResult{
        cleaned_output.empty() ? raw_transcript : cleaned_output,
        latency,
        generated_count
    };
}

} // namespace whisperflow::slm

/* =========================================================================
 * C FFI EXPORTS FOR LLAMA DICTATION ENGINE
 * ========================================================================= */
extern "C" {

struct WfLlamaOpaque {
    whisperflow::slm::LlamaDictationEngine engine;
    WfLlamaOpaque(const std::string& path, const WfSlmConfig& config, bool use_gpu)
        : engine(path, config, use_gpu) {}
};

WfLlamaOpaque* wf_llama_create(const char* model_path, const WfSlmConfig* config, bool use_gpu) {
    if (!model_path || !config) return nullptr;
    try {
        return new WfLlamaOpaque(model_path, *config, use_gpu);
    } catch (...) {
        return nullptr;
    }
}

void wf_llama_destroy(WfLlamaOpaque* handle) {
    delete handle;
}

char* wf_llama_clean_transcript(
    WfLlamaOpaque* handle,
    const char* raw_text,
    int32_t style_enum,
    const char* context_hint,
    int64_t* out_latency_ms
) {
    if (!handle || !raw_text) return nullptr;

    try {
        auto style = static_cast<whisperflow::slm::DictationStyle>(style_enum);
        auto res = handle->engine.clean_transcript(raw_text, style, context_hint ? context_hint : "");
        if (out_latency_ms) {
            *out_latency_ms = res.latency_ms;
        }

        char* cstr = static_cast<char*>(malloc(res.text.size() + 1));
        if (cstr) {
            std::memcpy(cstr, res.text.c_str(), res.text.size() + 1);
        }
        return cstr;
    } catch (...) {
        return nullptr;
    }
}

void wf_llama_free_string(char* str) {
    free(str);
}

void wf_llama_set_system_prompt(WfLlamaOpaque* handle, const char* system_prompt) {
    if (handle && system_prompt) {
        handle->engine.set_system_prompt(system_prompt);
    }
}

} // extern "C"
