//! # Lock-Free Wait-Free SPSC Ring Buffer for 16kHz Float32 Audio Streaming
//!
//! Designed for real-time audio callback safety (WASAPI / CoreAudio / cpal):
//! - No dynamic allocations on push/pop.
//! - Cache-line padded read and write indices to prevent false sharing.
//! - Relaxed local cached index checking to minimize cache coherence bus traffic.
//! - Power-of-two capacity for fast bitwise masking.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use crossbeam_utils::CachePadded;

pub struct AudioSpscRingBuffer {
    buffer: Box<[f32]>,
    capacity: usize,
    mask: usize,
    write_idx: CachePadded<AtomicUsize>,
    cached_read_idx: Cell<usize>,
    read_idx: CachePadded<AtomicUsize>,
    cached_write_idx: Cell<usize>,
}

// Internal thread-local cache cell (safe for single producer and single consumer)
use std::cell::Cell;

// Safety: Producer operations are only called on producer thread;
// Consumer operations are only called on consumer thread.
unsafe impl Send for AudioSpscRingBuffer {}
unsafe impl Sync for AudioSpscRingBuffer {}

impl AudioSpscRingBuffer {
    /// Create a new SPSC ring buffer with capacity rounded up to the nearest power of 2.
    pub fn new(requested_capacity: usize) -> Self {
        let capacity = requested_capacity.max(1024).next_power_of_two();
        let mask = capacity - 1;
        let buffer = vec![0.0f32; capacity].into_boxed_slice();

        Self {
            buffer,
            capacity,
            mask,
            write_idx: CachePadded::new(AtomicUsize::new(0)),
            cached_read_idx: Cell::new(0),
            read_idx: CachePadded::new(AtomicUsize::new(0)),
            cached_write_idx: Cell::new(0),
        }
    }

    #[inline(always)]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /* ---------------- Producer Methods (Audio Callback) ---------------- */

    /// Number of samples that can be written before buffer is full.
    #[inline]
    pub fn write_available(&self) -> usize {
        let current_write = self.write_idx.load(Ordering::Relaxed);
        let mut cached_read = self.cached_read_idx.get();
        let occupied = current_write.wrapping_sub(cached_read);

        if occupied < self.capacity {
            return self.capacity - occupied;
        }

        // Buffer appears full; refresh atomic read index
        cached_read = self.read_idx.load(Ordering::Acquire);
        self.cached_read_idx.set(cached_read);
        let refreshed_occupied = current_write.wrapping_sub(cached_read);

        if refreshed_occupied < self.capacity {
            self.capacity - refreshed_occupied
        } else {
            0
        }
    }

    /// Write contiguous samples into the ring buffer.
    pub fn write(&self, data: &[f32]) -> usize {
        let count = data.len();
        if count == 0 {
            return 0;
        }

        let avail = self.write_available();
        let to_write = count.min(avail);
        if to_write == 0 {
            return 0;
        }

        let current_write = self.write_idx.load(Ordering::Relaxed);
        let write_offset = current_write & self.mask;
        let first_chunk = to_write.min(self.capacity - write_offset);
        let second_chunk = to_write - first_chunk;

        // Unsafe buffer mutation safe because of SPSC invariants
        let buf_ptr = self.buffer.as_ptr() as *mut f32;
        unsafe {
            std::ptr::copy_nonoverlapping(data.as_ptr(), buf_ptr.add(write_offset), first_chunk);
            if second_chunk > 0 {
                std::ptr::copy_nonoverlapping(data.as_ptr().add(first_chunk), buf_ptr, second_chunk);
            }
        }

        self.write_idx.store(current_write.wrapping_add(to_write), Ordering::Release);
        to_write
    }

    /* ---------------- Consumer Methods (Worker Thread) ---------------- */

    /// Number of samples currently available for reading.
    #[inline]
    pub fn read_available(&self) -> usize {
        let current_read = self.read_idx.load(Ordering::Relaxed);
        let mut cached_write = self.cached_write_idx.get();
        let available = cached_write.wrapping_sub(current_read);

        if available > 0 {
            return available;
        }

        // Buffer appears empty; refresh atomic write index
        cached_write = self.write_idx.load(Ordering::Acquire);
        self.cached_write_idx.set(cached_write);
        cached_write.wrapping_sub(current_read)
    }

    /// Read available samples from the ring buffer into destination.
    pub fn read(&self, dst: &mut [f32]) -> usize {
        let count = dst.len();
        if count == 0 {
            return 0;
        }

        let avail = self.read_available();
        let to_read = count.min(avail);
        if to_read == 0 {
            return 0;
        }

        let current_read = self.read_idx.load(Ordering::Relaxed);
        let read_offset = current_read & self.mask;
        let first_chunk = to_read.min(self.capacity - read_offset);
        let second_chunk = to_read - first_chunk;

        let buf_ptr = self.buffer.as_ptr();
        unsafe {
            std::ptr::copy_nonoverlapping(buf_ptr.add(read_offset), dst.as_mut_ptr(), first_chunk);
            if second_chunk > 0 {
                std::ptr::copy_nonoverlapping(buf_ptr, dst.as_mut_ptr().add(first_chunk), second_chunk);
            }
        }

        self.read_idx.store(current_read.wrapping_add(to_read), Ordering::Release);
        to_read
    }

    /// Discard samples from buffer without copying.
    pub fn discard(&self, count: usize) -> usize {
        let avail = self.read_available();
        let to_discard = count.min(avail);
        if to_discard > 0 {
            let current_read = self.read_idx.load(Ordering::Relaxed);
            self.read_idx.store(current_read.wrapping_add(to_discard), Ordering::Release);
        }
        to_discard
    }
}
