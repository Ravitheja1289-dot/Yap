/**
 * @file audio_pipeline_types.hpp
 * @brief Common types, structures, and event definitions for WhisperFlow audio processing.
 */

#pragma once

#include <cstdint>
#include <cstddef>

#ifdef __cplusplus
extern "C" {
#endif

/// Standard audio configuration constants for Whisper & Silero VAD
#define WF_SAMPLE_RATE_HZ       16000
#define WF_CHANNELS_MONO        1
#define WF_VAD_FRAME_SIZE       512      // 32ms at 16kHz
#define WF_BYTES_PER_SAMPLE_F32 4

/**
 * @brief VAD Speech State Machine event status.
 */
typedef enum {
    WF_VAD_EVENT_SILENCE        = 0,
    WF_VAD_EVENT_SPEECH_START   = 1,
    WF_VAD_EVENT_SPEECH_ONGOING = 2,
    WF_VAD_EVENT_SPEECH_END     = 3
} WfVadEvent;

/**
 * @brief Configuration parameters for Silero VAD v5 session & state machine.
 */
typedef struct {
    float threshold;                 // Speech confidence threshold (0.0 to 1.0, e.g. 0.5)
    float neg_threshold;             // Silence threshold (e.g. 0.35)
    int32_t pre_speech_padding_ms;   // Pre-speech buffer duration (e.g. 300ms)
    int32_t post_speech_padding_ms;  // Hangover silence before cutting off (e.g. 400ms)
    int32_t min_speech_duration_ms;  // Minimum speech length to trigger STT (e.g. 250ms)
    int32_t max_speech_duration_s;   // Maximum utterance duration limit (e.g. 30s)
} WfVadConfig;

/**
 * @brief Decode strategy for Whisper engine.
 */
typedef enum {
    WF_WHISPER_DECODE_GREEDY      = 0,
    WF_WHISPER_DECODE_BEAM_SEARCH = 1
} WfWhisperDecodeStrategy;

/**
 * @brief Whisper inference configuration parameters.
 */
typedef struct {
    int32_t n_threads;                   // Number of CPU threads (0 = auto-detect)
    WfWhisperDecodeStrategy strategy;    // Greedy (lowest latency) vs Beam Search
    int32_t beam_size;                   // If beam search, beam size (e.g. 2 or 5)
    float temperature;                   // Decoding temperature (e.g. 0.0f for greedy)
    float temperature_inc;               // Temperature fallback step (0.0f to disable fallback)
    const char* initial_prompt;          // Conditioning prompt for vocabulary bias & custom terms
    const char* language;                // Language code, e.g. "en" (saves auto-detect latency)
    bool translate;                      // Translate to English if non-English
    bool suppress_blank;                 // Suppress blank output tokens
    bool single_segment;                 // Force single segment output if desired
} WfWhisperConfig;

/**
 * @brief Tier 2 SLM smart formatting / disfluency correction config.
 */
typedef struct {
    int32_t n_threads;           // CPU worker threads
    int32_t n_ctx;               // Context size (e.g. 2048)
    int32_t n_batch;             // Batch size for prompt evaluation (e.g. 512)
    float temperature;           // Low temperature (e.g. 0.1f)
    float top_p;                 // Top-p sampling (e.g. 0.95f)
    int32_t max_tokens;          // Maximum generation tokens (e.g. 256)
    const char* system_prompt;   // Static system prompt rules (persisted in KV cache)
} WfSlmConfig;

#ifdef __cplusplus
}
#endif
