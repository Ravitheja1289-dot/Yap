/**
 * @file spsc_ring_buffer.cpp
 * @brief C FFI exports for AudioSpscRingBuffer.
 */

#include "whisperflow/spsc_ring_buffer.hpp"
#include "whisperflow/audio_pipeline_types.hpp"

using namespace whisperflow::audio;

extern "C" {

struct WfRingBufferOpaque {
    AudioSpscRingBuffer ring;
    explicit WfRingBufferOpaque(size_t capacity) : ring(capacity) {}
};

/**
 * @brief Allocate a new SPSC Ring Buffer.
 */
WfRingBufferOpaque* wf_ring_buffer_create(size_t capacity_samples) {
    try {
        return new WfRingBufferOpaque(capacity_samples);
    } catch (...) {
        return nullptr;
    }
}

/**
 * @brief Destroy and free the SPSC Ring Buffer.
 */
void wf_ring_buffer_destroy(WfRingBufferOpaque* handle) {
    delete handle;
}

/**
 * @brief Capacity in float32 samples.
 */
size_t wf_ring_buffer_capacity(const WfRingBufferOpaque* handle) {
    if (!handle) return 0;
    return handle->ring.capacity();
}

/**
 * @brief Available slots for writing (samples).
 */
size_t wf_ring_buffer_write_available(WfRingBufferOpaque* handle) {
    if (!handle) return 0;
    return handle->ring.write_available();
}

/**
 * @brief Write audio samples (Producer only).
 */
size_t wf_ring_buffer_write(WfRingBufferOpaque* handle, const float* src, size_t count) {
    if (!handle) return 0;
    return handle->ring.write(src, count);
}

/**
 * @brief Available samples for reading (samples).
 */
size_t wf_ring_buffer_read_available(WfRingBufferOpaque* handle) {
    if (!handle) return 0;
    return handle->ring.read_available();
}

/**
 * @brief Read audio samples (Consumer only).
 */
size_t wf_ring_buffer_read(WfRingBufferOpaque* handle, float* dst, size_t count) {
    if (!handle) return 0;
    return handle->ring.read(dst, count);
}

/**
 * @brief Discard samples without reading.
 */
size_t wf_ring_buffer_discard(WfRingBufferOpaque* handle, size_t count) {
    if (!handle) return 0;
    return handle->ring.discard(count);
}

/**
 * @brief Reset buffer.
 */
void wf_ring_buffer_reset(WfRingBufferOpaque* handle) {
    if (handle) {
        handle->ring.reset();
    }
}

} // extern "C"
