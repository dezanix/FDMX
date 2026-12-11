use crate::engine::http::RequestContext;
use crate::engine::progress::LiveProgress;
use crate::error::{Error, Result};
use crate::models::Segment;
use crate::speed::RateLimiter;
use futures_util::StreamExt;
use parking_lot::Mutex;
use reqwest::header::{ACCEPT_ENCODING, CONTENT_LENGTH, CONTENT_RANGE, RANGE};
use std::fs::File;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub const MIN_SEGMENT_BYTES: u64 = 128 * 1024;
pub const CHUNK_BYTES: usize = 64 * 1024;
pub const INTENT_RUN: u8 = 0;
pub const INTENT_PAUSE: u8 = 1;
pub const INTENT_CANCEL: u8 = 2;

pub fn cancel_error(intent: &std::sync::atomic::AtomicU8) -> Error {
    match intent.load(Ordering::SeqCst) {
        INTENT_CANCEL => Error::Cancelled,
        _ => Error::Paused,
    }
}

/// Plans byte ranges for a segmented download. Never invents more segments than
/// the file can reasonably support.
pub fn plan_segments(total: u64, connections: u16) -> Vec<(u64, u64)> {
    if total == 0 {
        return vec![(0, 0)];
    }
    let max_by_size = (total / MIN_SEGMENT_BYTES).max(1) as u64;
    let count = (connections.max(1) as u64).min(max_by_size).max(1);
    let base = total / count;
    let remainder = total % count;
    let mut segments = Vec::with_capacity(count as usize);
    let mut start = 0u64;
    for i in 0..count {
        let len = base + if i < remainder { 1 } else { 0 };
        let end = start + len - 1;
        segments.push((start, end));
        start += len;
    }
    segments
}

#[cfg(windows)]
pub fn pwrite(file: &File, buf: &[u8], offset: u64) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    let mut written = 0;
    while written < buf.len() {
        let n = file.seek_write(&buf[written..], offset + written as u64)?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "failed to write segment data",
            ));
        }
        written += n;
    }
    Ok(())
}

#[cfg(unix)]
pub fn pwrite(file: &File, buf: &[u8], offset: u64) -> std::io::Result<()> {
    use std::os::unix::fs::FileExt;
    file.write_all_at(buf, offset)
}

struct SegmentState {
    progress: Arc<LiveProgress>,
    cancel: CancellationToken,
    intent: Arc<std::sync::atomic::AtomicU8>,
    local: Arc<RateLimiter>,
    global: Arc<RateLimiter>,
}

impl SegmentState {
    fn check(&self) -> Result<()> {
        if self.cancel.is_cancelled() {
            return Err(cancel_error(&self.intent));
        }
        Ok(())
    }

    async fn throttle(&self, bytes: u64) -> Result<()> {
        tokio::select! {
            _ = self.global.acquire(bytes) => {}
            _ = self.cancel.cancelled() => return Err(cancel_error(&self.intent)),
        }
        tokio::select! {
            _ = self.local.acquire(bytes) => {}
            _ = self.cancel.cancelled() => return Err(cancel_error(&self.intent)),
        }
        Ok(())
    }
}

fn seg_downloaded(segments: &Arc<Mutex<Vec<Segment>>>, idx: u32) -> u64 {
    let guard = segments.lock();
    guard
        .iter()
        .find(|s| s.idx == idx)
        .map(|s| s.downloaded)
        .unwrap_or(0)
}

fn advance_segment(segments: &Arc<Mutex<Vec<Segment>>>, idx: u32, delta: u64) -> (u64, bool) {
    let mut guard = segments.lock();
    if let Some(seg) = guard.iter_mut().find(|s| s.idx == idx) {
        seg.downloaded = (seg.downloaded + delta).min(seg.len());
        let done = seg.is_complete();
        if done {
            seg.status = "complete".into();
        } else {
            seg.status = "progress".into();
        }
        (seg.downloaded, done)
    } else {
        (0, false)
    }
}

pub struct TransferContext {
    pub client: reqwest::Client,
    pub url: String,
    pub ctx: RequestContext,
    pub default_ua: String,
    pub file: Arc<File>,
    pub segments: Arc<Mutex<Vec<Segment>>>,
    pub progress: Arc<LiveProgress>,
    pub cancel: CancellationToken,
    pub intent: Arc<std::sync::atomic::AtomicU8>,
    pub local: Arc<RateLimiter>,
    pub global: Arc<RateLimiter>,
    pub max_retries: u32,
}

/// Transfers all segments concurrently, retrying transient failures. Range
/// support is verified before this is called.
pub async fn download_segmented(tc: Arc<TransferContext>) -> Result<()> {
    let snapshot = tc.segments.lock().clone();
    let mut set = tokio::task::JoinSet::new();
    for seg in snapshot {
        if seg.is_complete() {
            continue;
        }
        let tc = tc.clone();
        set.spawn(async move { transfer_segment(tc, seg).await });
    }
    while let Some(res) = set.join_next().await {
        let res = res.map_err(Error::from)?;
        if let Err(e) = res {
            set.abort_all();
            return Err(e);
        }
    }
    tc.progress.segments_done.store(
        tc.segments
            .lock()
            .iter()
            .filter(|s| s.is_complete())
            .count() as u32,
        Ordering::Relaxed,
    );
    Ok(())
}

async fn transfer_segment(tc: Arc<TransferContext>, mut seg: Segment) -> Result<()> {
    let state = SegmentState {
        progress: tc.progress.clone(),
        cancel: tc.cancel.clone(),
        intent: tc.intent.clone(),
        local: tc.local.clone(),
        global: tc.global.clone(),
    };
    state
        .progress
        .active_connections
        .fetch_add(1, Ordering::Relaxed);
    let result = transfer_segment_inner(&tc, &state, &mut seg).await;
    state
        .progress
        .active_connections
        .fetch_sub(1, Ordering::Relaxed);
    match &result {
        Ok(()) => {
            state.progress.segments_done.fetch_add(1, Ordering::Relaxed);
            let mut guard = tc.segments.lock();
            if let Some(s) = guard.iter_mut().find(|s| s.idx == seg.idx) {
                s.status = "complete".into();
                s.downloaded = s.len();
            }
        }
        Err(e) => {
            let mut guard = tc.segments.lock();
            if let Some(s) = guard.iter_mut().find(|s| s.idx == seg.idx) {
                s.downloaded = seg.downloaded;
                if !e.is_cancel() {
                    s.status = "error".into();
                }
            }
        }
    }
    result
}

async fn transfer_segment_inner(
    tc: &TransferContext,
    state: &SegmentState,
    seg: &mut Segment,
) -> Result<()> {
    let mut attempt: u32 = 0;
    loop {
        state.check()?;
        if seg.is_complete() {
            return Ok(());
        }
        let start = seg.start + seg.downloaded;
        match fetch_range(tc, state, seg.idx, start, seg.end).await {
            Ok(()) => {
                let final_downloaded = seg_downloaded(&tc.segments, seg.idx);
                if final_downloaded >= seg.len() {
                    seg.downloaded = final_downloaded;
                    return Ok(());
                }
                seg.downloaded = final_downloaded;
                attempt += 1;
                if attempt > tc.max_retries {
                    return Err(Error::Truncated {
                        got: final_downloaded,
                        expected: seg.len(),
                    });
                }
                backoff(attempt, &state.cancel).await?;
            }
            Err(e) if e.is_cancel() => return Err(e),
            Err(e) if matches!(e, Error::NotResumable) => return Err(e),
            Err(e) => {
                if !e.is_transient() && !matches!(e, Error::Io(_) | Error::Truncated { .. }) {
                    return Err(e);
                }
                seg.downloaded = seg_downloaded(&tc.segments, seg.idx);
                attempt += 1;
                tracing::warn!(seg = seg.idx, attempt, error = %e, "segment transfer failed");
                if attempt > tc.max_retries {
                    return Err(Error::Retries {
                        attempts: attempt,
                        last: e.to_string(),
                    });
                }
                backoff(attempt, &state.cancel).await?;
            }
        }
    }
}

async fn fetch_range(
    tc: &TransferContext,
    state: &SegmentState,
    idx: u32,
    start: u64,
    end: u64,
) -> Result<()> {
    let range = format!("bytes={start}-{end}");
    let resp = crate::engine::http::request(&tc.client, &tc.url, &tc.ctx, &tc.default_ua)
        .header(RANGE, range)
        .header(ACCEPT_ENCODING, "identity")
        .send()
        .await?;

    let status = resp.status();
    if status.as_u16() == 416 {
        // The segment is already fully present on the server side.
        let mut guard = tc.segments.lock();
        if let Some(s) = guard.iter_mut().find(|s| s.idx == idx) {
            s.downloaded = s.len();
            s.status = "complete".into();
        }
        tc.progress.downloaded.fetch_add(0, Ordering::Relaxed);
        return Ok(());
    }
    if status.as_u16() == 200 {
        return Err(Error::NotResumable);
    }
    if !status.is_success() {
        return Err(Error::Status {
            status: status.as_u16(),
            url: tc.url.clone(),
        });
    }
    if let Some(cr) = resp
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
    {
        let actual_start = cr
            .trim_start_matches("bytes ")
            .split('-')
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(start);
        if actual_start != start {
            return Err(Error::Message(format!(
                "server returned unexpected range start {actual_start}, expected {start}"
            )));
        }
    }

    let mut offset = start;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        state.check()?;
        let chunk = chunk?;
        if chunk.is_empty() {
            continue;
        }
        state.throttle(chunk.len() as u64).await?;
        state.check()?;
        let file = tc.file.clone();
        let bytes = chunk.clone();
        let at = offset;
        tokio::task::spawn_blocking(move || pwrite(&file, &bytes, at))
            .await
            .map_err(Error::from)??;
        offset += chunk.len() as u64;
        let delta = chunk.len() as u64;
        advance_segment(&tc.segments, idx, delta);
        let total = tc.progress.add(delta);
        let _ = total;
    }

    Ok(())
}

/// Downloads a response with unknown or non-ranged length as a single stream.
/// Used when the server does not support Range requests.
pub async fn download_single_stream(tc: Arc<TransferContext>) -> Result<()> {
    let state = SegmentState {
        progress: tc.progress.clone(),
        cancel: tc.cancel.clone(),
        intent: tc.intent.clone(),
        local: tc.local.clone(),
        global: tc.global.clone(),
    };
    let mut attempt: u32 = 0;
    loop {
        state.check()?;
        let resp = crate::engine::http::request(&tc.client, &tc.url, &tc.ctx, &tc.default_ua)
            .header(ACCEPT_ENCODING, "identity")
            .send()
            .await;
        let resp = match resp {
            Ok(r) => r,
            Err(e) => {
                let err = Error::from(e);
                attempt += 1;
                if attempt > tc.max_retries || !err.is_transient() {
                    return Err(err);
                }
                backoff(attempt, &tc.cancel).await?;
                continue;
            }
        };
        let status = resp.status();
        if !status.is_success() {
            return Err(Error::Status {
                status: status.as_u16(),
                url: tc.url.clone(),
            });
        }
        if tc.progress.total.load(Ordering::Relaxed) == 0 {
            if let Some(len) = resp
                .headers()
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
            {
                tc.progress.set_total(len);
                let mut guard = tc.segments.lock();
                if let Some(s) = guard.first_mut() {
                    s.end = len.saturating_sub(1);
                }
            }
        }
        state
            .progress
            .active_connections
            .store(1, Ordering::Relaxed);
        let mut offset = tc.progress.downloaded.load(Ordering::Relaxed);
        let mut stream = resp.bytes_stream();
        let mut failed: Option<Error> = None;
        while let Some(chunk) = stream.next().await {
            if tc.cancel.is_cancelled() {
                state
                    .progress
                    .active_connections
                    .store(0, Ordering::Relaxed);
                return Err(cancel_error(&tc.intent));
            }
            let chunk = match chunk {
                Ok(c) => c,
                Err(e) => {
                    failed = Some(Error::Http(e));
                    break;
                }
            };
            if chunk.is_empty() {
                continue;
            }
            state.throttle(chunk.len() as u64).await?;
            state.check()?;
            let file = tc.file.clone();
            let bytes = chunk.clone();
            let at = offset;
            tokio::task::spawn_blocking(move || pwrite(&file, &bytes, at))
                .await
                .map_err(Error::from)??;
            offset += chunk.len() as u64;
            let delta = chunk.len() as u64;
            advance_segment(&tc.segments, 0, delta);
            tc.progress.add(delta);
        }
        state
            .progress
            .active_connections
            .store(0, Ordering::Relaxed);

        if let Some(e) = failed {
            attempt += 1;
            if attempt > tc.max_retries {
                return Err(e);
            }
            tc.progress.downloaded.store(0, Ordering::Relaxed);
            {
                let mut guard = tc.segments.lock();
                for seg in guard.iter_mut() {
                    seg.downloaded = 0;
                    seg.status = "pending".into();
                }
            }
            let _ = tc.file.set_len(0);
            backoff(attempt, &tc.cancel).await?;
            continue;
        }
        return Ok(());
    }
}

async fn backoff(attempt: u32, cancel: &CancellationToken) -> Result<()> {
    let secs = (0.4f64 * 2f64.powi(attempt.min(5) as i32)).min(10.0);
    tokio::select! {
        _ = tokio::time::sleep(Duration::from_secs_f64(secs)) => Ok(()),
        _ = cancel.cancelled() => Err(Error::Cancelled),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_even_segments() {
        let segs = plan_segments(1_000_000, 4);
        assert_eq!(segs.len(), 4);
        assert_eq!(segs[0], (0, 249_999));
        assert_eq!(segs[3], (750_000, 999_999));
        assert_eq!(segs.iter().map(|(s, e)| e - s + 1).sum::<u64>(), 1_000_000);
    }

    #[test]
    fn plan_respects_minimum_segment_size() {
        let segs = plan_segments(100 * 1024, 8);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0], (0, 100 * 1024 - 1));
    }

    #[test]
    fn plan_handles_odd_sizes() {
        let segs = plan_segments(1_000_001, 8);
        let total: u64 = segs.iter().map(|(s, e)| e - s + 1).sum();
        assert_eq!(total, 1_000_001);
        assert!(segs.len() <= 8);
        for (s, e) in &segs {
            assert!(e >= s);
        }
        assert_eq!(segs.last().unwrap().1, 1_000_000);
    }

    #[test]
    fn plans_zero_bytes() {
        assert_eq!(plan_segments(0, 4), vec![(0, 0)]);
    }

    #[test]
    fn pwrite_writes_at_offsets() {
        let dir = std::env::temp_dir().join(format!("fdmx-pwrite-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("f.bin");
        let file = std::fs::File::create(&path).unwrap();
        let f = Arc::new(file);
        pwrite(&f, b"hello", 0).unwrap();
        pwrite(&f, b"world", 5).unwrap();
        drop(f);
        assert_eq!(std::fs::read(&path).unwrap(), b"helloworld");
        std::fs::remove_dir_all(dir).ok();
    }
}
