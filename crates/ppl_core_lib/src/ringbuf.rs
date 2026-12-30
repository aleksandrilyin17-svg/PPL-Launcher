/// Lock-free Single-Producer Single-Consumer (SPSC) Ring Buffer using Release/Acquire atomics.
/// Zero mutexes / zero OS locks on the hot path.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct LockFreeRingBuffer<const N: usize> {
    head: AtomicUsize,
    tail: AtomicUsize,
    buf: [UnsafeCell<u64>; N],
}

// Safety: SPSC ring buffer synchronizes slot ownership via head/tail Release/Acquire atomics.
unsafe impl<const N: usize> Sync for LockFreeRingBuffer<N> {}

impl<const N: usize> LockFreeRingBuffer<N> {
    pub const fn new() -> Self {
        Self {
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
            buf: [const { UnsafeCell::new(0) }; N],
        }
    }

    #[inline]
    pub fn try_push(&self, val: u64) -> bool {
        let head = self.head.load(Ordering::Relaxed);
        let next = (head + 1) % N;
        if next == self.tail.load(Ordering::Acquire) {
            return false; // full
        }
        unsafe {
            *self.buf[head].get() = val;
        }
        self.head.store(next, Ordering::Release);
        true
    }

    #[inline]
    pub fn try_pop(&self) -> Option<u64> {
        let tail = self.tail.load(Ordering::Relaxed);
        if tail == self.head.load(Ordering::Acquire) {
            return None; // empty
        }
        let val = unsafe { *self.buf[tail].get() };
        self.tail.store((tail + 1) % N, Ordering::Release);
        Some(val)
    }

    #[inline]
    pub fn len(&self) -> usize {
        let h = self.head.load(Ordering::Acquire);
        let t = self.tail.load(Ordering::Acquire);
        if h >= t { h - t } else { N - t + h }
    }
}

/// Global telemetry ring buffer verified in self-test and used for lock-free frame/worker counters.
pub static TELEMETRY_RING: LockFreeRingBuffer<256> = LockFreeRingBuffer::new();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_fifo_lockfree() {
        let rb = LockFreeRingBuffer::<8>::new();
        for i in 1..=7u64 {
            assert!(rb.try_push(i * 10));
        }
        assert!(!rb.try_push(80)); // capacity N-1
        assert_eq!(rb.len(), 7);
        for i in 1..=7u64 {
            assert_eq!(rb.try_pop(), Some(i * 10));
        }
        assert_eq!(rb.try_pop(), None);
        assert_eq!(rb.len(), 0);
    }
}
