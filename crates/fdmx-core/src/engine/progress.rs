use std::sync::atomic::{AtomicU16, AtomicU32, AtomicU64};

/// Shared live counters for an in-flight download. These are the single source
/// of truth for progress; persisted DB values are flushed periodically.
pub struct LiveProgress {
    pub downloaded: AtomicU64,
    pub total: AtomicU64,
    pub active_connections: AtomicU16,
    pub segments_done: AtomicU32,
    pub segments_total: AtomicU32,
}

impl LiveProgress {
    pub fn new(total: u64) -> Self {
        Self {
            downloaded: AtomicU64::new(0),
            total: AtomicU64::new(total),
            active_connections: AtomicU16::new(0),
            segments_done: AtomicU32::new(0),
            segments_total: AtomicU32::new(0),
        }
    }

    pub fn add(&self, bytes: u64) -> u64 {
        self.downloaded
            .fetch_add(bytes, std::sync::atomic::Ordering::Relaxed)
            + bytes
    }

    pub fn set_total(&self, total: u64) {
        self.total
            .store(total, std::sync::atomic::Ordering::Relaxed);
    }
}

impl Default for LiveProgress {
    fn default() -> Self {
        Self::new(0)
    }
}
