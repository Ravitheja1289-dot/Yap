/**
 * @file spsc_ring_buffer.hpp
 * @brief High-performance, lock-free, wait-free Single Producer Single Consumer (SPSC)
 *        ring buffer specifically engineered for low-latency 16kHz Float32 mono PCM audio streaming.
 *
 * Designed for strict real-time audio threads (WASAPI, CoreAudio, ALSA, JACK, PipeWire).
 * - Zero dynamic allocations in write/read paths.
 * - Cache-line aligned (64 bytes) to eliminate false sharing.
 * - Power-of-two capacity for branchless bitmask index wrapping.
 * - Relaxed local cached index mirroring to minimize cache line bouncing across CPU cores.
 * - Zero-copy contiguous span queries for direct SIMD/DMA ingestion.
 */

#pragma once

#include <atomic>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <memory>
#include <new>
#include <span>
#include <utility>
#include <algorithm>

namespace whisperflow::audio {

// Cache line size typical for modern x86-64 and ARM64 architectures
#if defined(__cpp_lib_hardware_interference_size)
    using std::hardware_destructive_interference_size;
#else
    constexpr size_t hardware_destructive_interference_size = 64;
#endif

/**
 * @brief Lock-free, wait-free SPSC Ring Buffer for 32-bit floating point audio samples.
 */
class AudioSpscRingBuffer {
public:
    /**
     * @brief Construct an Audio SPSC Ring Buffer with a power-of-two capacity.
     * @param requested_capacity Minimum number of float32 samples. Automatically rounded up to next power of 2.
     *                           For 16kHz audio:
     *                           - 16,384 samples  ~ 1.024 seconds
     *                           - 65,536 samples  ~ 4.096 seconds (default recommended)
     *                           - 131,072 samples ~ 8.192 seconds
     */
    explicit AudioSpscRingBuffer(size_t requested_capacity = 65536) {
        capacity_ = round_up_power_of_2(requested_capacity < 1024 ? 1024 : requested_capacity);
        mask_ = capacity_ - 1;
        buffer_ = std::make_unique<float[]>(capacity_);
        
        write_idx_.store(0, std::memory_order_relaxed);
        cached_read_idx_ = 0;
        
        read_idx_.store(0, std::memory_order_relaxed);
        cached_write_idx_ = 0;
    }

    ~AudioSpscRingBuffer() = default;

    // Non-copyable, non-movable to ensure pointer and atomic consistency
    AudioSpscRingBuffer(const AudioSpscRingBuffer&) = delete;
    AudioSpscRingBuffer& operator=(const AudioSpscRingBuffer&) = delete;
    AudioSpscRingBuffer(AudioSpscRingBuffer&&) = delete;
    AudioSpscRingBuffer& operator=(AudioSpscRingBuffer&&) = delete;

    /**
     * @brief Total capacity in float32 samples.
     */
    [[nodiscard]] inline size_t capacity() const noexcept {
        return capacity_;
    }

    /* =========================================================================
     * PRODUCER INTERFACE (Audio Capture Callback / WASAPI / CoreAudio)
     * Thread Safety: Strictly called ONLY by Producer thread.
     * ========================================================================= */

    /**
     * @brief Calculate available slots for writing.
     * Utilizes cached consumer read index to avoid atomic reads whenever possible.
     */
    [[nodiscard]] size_t write_available() noexcept {
        const size_t current_write = write_idx_.load(std::memory_order_relaxed);
        const size_t occupied = current_write - cached_read_idx_;
        
        if (occupied < capacity_) {
            return capacity_ - occupied;
        }

        // Cache indicated buffer is full: refresh read index from consumer
        cached_read_idx_ = read_idx_.load(std::memory_order_acquire);
        const size_t refreshed_occupied = current_write - cached_read_idx_;
        return (refreshed_occupied < capacity_) ? (capacity_ - refreshed_occupied) : 0;
    }

    /**
     * @brief Write up to @p count samples from @p src into the ring buffer.
     * @param src Pointer to contiguous float32 PCM samples (16kHz mono).
     * @param count Number of samples requested to write.
     * @return Number of samples actually written (may be less than count if buffer full).
     */
    size_t write(const float* __restrict src, size_t count) noexcept {
        if (!src || count == 0) [[unlikely]] return 0;

        const size_t avail = write_available();
        const size_t to_write = std::min(count, avail);
        if (to_write == 0) return 0;

        const size_t current_write = write_idx_.load(std::memory_order_relaxed);
        const size_t write_offset = current_write & mask_;
        const size_t first_chunk = std::min(to_write, capacity_ - write_offset);
        const size_t second_chunk = to_write - first_chunk;

        std::memcpy(&buffer_[write_offset], src, first_chunk * sizeof(float));
        if (second_chunk > 0) {
            std::memcpy(&buffer_[0], src + first_chunk, second_chunk * sizeof(float));
        }

        write_idx_.store(current_write + to_write, std::memory_order_release);
        return to_write;
    }

    /**
     * @brief Zero-copy write prepare. Returns two contiguous spans pointing directly into buffer memory.
     * Caller writes directly to spans and then invokes commit_write().
     */
    [[nodiscard]] std::pair<std::span<float>, std::span<float>> prepare_write(size_t max_count) noexcept {
        const size_t avail = write_available();
        const size_t to_reserve = std::min(max_count, avail);
        if (to_reserve == 0) {
            return {std::span<float>{}, std::span<float>{}};
        }

        const size_t current_write = write_idx_.load(std::memory_order_relaxed);
        const size_t write_offset = current_write & mask_;
        const size_t first_len = std::min(to_reserve, capacity_ - write_offset);
        const size_t second_len = to_reserve - first_len;

        return {
            std::span<float>(&buffer_[write_offset], first_len),
            second_len > 0 ? std::span<float>(&buffer_[0], second_len) : std::span<float>{}
        };
    }

    /**
     * @brief Commit samples written via prepare_write().
     * @param written_count Number of samples written by caller.
     */
    void commit_write(size_t written_count) noexcept {
        const size_t current_write = write_idx_.load(std::memory_order_relaxed);
        write_idx_.store(current_write + written_count, std::memory_order_release);
    }

    /* =========================================================================
     * CONSUMER INTERFACE (VAD / STT Audio Worker Thread)
     * Thread Safety: Strictly called ONLY by Consumer thread.
     * ========================================================================= */

    /**
     * @brief Calculate available samples ready for reading.
     * Utilizes cached producer write index to avoid atomic reads when possible.
     */
    [[nodiscard]] size_t read_available() noexcept {
        const size_t current_read = read_idx_.load(std::memory_order_relaxed);
        const size_t available = cached_write_idx_ - current_read;

        if (available > 0) {
            return available;
        }

        // Cache indicated buffer is empty: refresh write index from producer
        cached_write_idx_ = write_idx_.load(std::memory_order_acquire);
        return cached_write_idx_ - current_read;
    }

    /**
     * @brief Read up to @p count samples from the ring buffer into @p dst.
     * @param dst Destination buffer to receive float32 PCM samples.
     * @param count Maximum number of samples to read.
     * @return Number of samples actually read (may be less than count if buffer empty).
     */
    size_t read(float* __restrict dst, size_t count) noexcept {
        if (!dst || count == 0) [[unlikely]] return 0;

        const size_t avail = read_available();
        const size_t to_read = std::min(count, avail);
        if (to_read == 0) return 0;

        const size_t current_read = read_idx_.load(std::memory_order_relaxed);
        const size_t read_offset = current_read & mask_;
        const size_t first_chunk = std::min(to_read, capacity_ - read_offset);
        const size_t second_chunk = to_read - first_chunk;

        std::memcpy(dst, &buffer_[read_offset], first_chunk * sizeof(float));
        if (second_chunk > 0) {
            std::memcpy(dst + first_chunk, &buffer_[0], second_chunk * sizeof(float));
        }

        read_idx_.store(current_read + to_read, std::memory_order_release);
        return to_read;
    }

    /**
     * @brief Zero-copy read prepare. Returns two contiguous const spans pointing into ring buffer memory.
     * After reading, caller must call commit_read().
     */
    [[nodiscard]] std::pair<std::span<const float>, std::span<const float>> prepare_read(size_t max_count) noexcept {
        const size_t avail = read_available();
        const size_t to_reserve = std::min(max_count, avail);
        if (to_reserve == 0) {
            return {std::span<const float>{}, std::span<const float>{}};
        }

        const size_t current_read = read_idx_.load(std::memory_order_relaxed);
        const size_t read_offset = current_read & mask_;
        const size_t first_len = std::min(to_reserve, capacity_ - read_offset);
        const size_t second_len = to_reserve - first_len;

        return {
            std::span<const float>(&buffer_[read_offset], first_len),
            second_len > 0 ? std::span<const float>(&buffer_[0], second_len) : std::span<const float>{}
        };
    }

    /**
     * @brief Commit samples consumed via prepare_read().
     * @param read_count Number of samples consumed.
     */
    void commit_read(size_t read_count) noexcept {
        const size_t current_read = read_idx_.load(std::memory_order_relaxed);
        read_idx_.store(current_read + read_count, std::memory_order_release);
    }

    /**
     * @brief Discard @p count samples from buffer without copying.
     */
    size_t discard(size_t count) noexcept {
        const size_t avail = read_available();
        const size_t to_discard = std::min(count, avail);
        if (to_discard > 0) {
            const size_t current_read = read_idx_.load(std::memory_order_relaxed);
            read_idx_.store(current_read + to_discard, std::memory_order_release);
        }
        return to_discard;
    }

    /**
     * @brief Reset the ring buffer indices. Not thread-safe with active readers/writers.
     */
    void reset() noexcept {
        write_idx_.store(0, std::memory_order_relaxed);
        cached_read_idx_ = 0;
        read_idx_.store(0, std::memory_order_relaxed);
        cached_write_idx_ = 0;
    }

private:
    static constexpr size_t round_up_power_of_2(size_t v) noexcept {
        v--;
        v |= v >> 1;
        v |= v >> 2;
        v |= v >> 4;
        v |= v >> 8;
        v |= v >> 16;
        v |= v >> 32;
        return v + 1;
    }

    size_t capacity_{0};
    size_t mask_{0};
    std::unique_ptr<float[]> buffer_{nullptr};

    // Separate Producer and Consumer state onto individual cache lines (64 bytes)
    // to strictly prevent false sharing (cache line ping-ponging).
    alignas(hardware_destructive_interference_size) std::atomic<size_t> write_idx_{0};
    size_t cached_read_idx_{0};

    alignas(hardware_destructive_interference_size) std::atomic<size_t> read_idx_{0};
    size_t cached_write_idx_{0};
};

} // namespace whisperflow::audio
