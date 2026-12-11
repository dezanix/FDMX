use crate::engine::http::{self, RequestContext};
use crate::engine::progress::LiveProgress;
use crate::engine::segmented::cancel_error;
use crate::error::{Error, Result};
use crate::media::{MediaPart, MediaPlan};
use crate::speed::RateLimiter;
use futures_util::StreamExt;
use reqwest::header::{ACCEPT_ENCODING, CONTENT_LENGTH, RANGE};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub struct MediaDownloadContext {
    pub client: reqwest::Client,
    pub ctx: RequestContext,
    pub default_ua: String,
    pub temp_path: PathBuf,
    pub parts_dir: PathBuf,
    pub progress: Arc<LiveProgress>,
    pub cancel: CancellationToken,
    pub intent: Arc<AtomicU8>,
    pub local: Arc<RateLimiter>,
    pub global: Arc<RateLimiter>,
    pub max_retries: u32,
}

fn signature(plan: &MediaPlan) -> String {
    let mut hasher = Sha256::new();
    hasher.update(plan.container.as_bytes());
    if let Some(init) = &plan.init {
        hasher.update(init.url.as_bytes());
        if let Some((s, e)) = init.range {
            hasher.update(format!("{s}-{e}").as_bytes());
        }
    }
    for part in &plan.parts {
        hasher.update(part.url.as_bytes());
        if let Some((s, e)) = part.range {
            hasher.update(format!("{s}-{e}").as_bytes());
        }
    }
    format!("{:x}", hasher.finalize())
}

fn check_cancel(c: &MediaDownloadContext) -> Result<()> {
    if c.cancel.is_cancelled() {
        return Err(cancel_error(&c.intent));
    }
    Ok(())
}

async fn throttle(c: &MediaDownloadContext, bytes: u64) -> Result<()> {
    tokio::select! {
        _ = c.global.acquire(bytes) => {}
        _ = c.cancel.cancelled() => return Err(cancel_error(&c.intent)),
    }
    tokio::select! {
        _ = c.local.acquire(bytes) => {}
        _ = c.cancel.cancelled() => return Err(cancel_error(&c.intent)),
    }
    Ok(())
}

/// Downloads all media parts into a resumable parts directory, then
/// concatenates them into the temp output file. Completed parts survive
/// restarts, so interrupted HLS/DASH downloads resume where they stopped.
pub async fn download_media(c: &MediaDownloadContext, plan: &MediaPlan) -> Result<u64> {
    crate::util::ensure_dir(&c.parts_dir)?;
    let sig = signature(plan);
    let sig_path = c.parts_dir.join("signature");
    let existing_sig = std::fs::read_to_string(&sig_path).unwrap_or_default();
    if existing_sig != sig {
        if c.parts_dir.exists() {
            let _ = std::fs::remove_dir_all(&c.parts_dir);
        }
        crate::util::ensure_dir(&c.parts_dir)?;
        std::fs::write(&sig_path, &sig)?;
    }

    c.progress
        .segments_total
        .store(plan.parts.len() as u32, Ordering::Relaxed);

    let mut parts: Vec<(String, MediaPart)> = Vec::new();
    if let Some(init) = &plan.init {
        parts.push(("000000.init".to_string(), init.clone()));
    }
    for (i, part) in plan.parts.iter().enumerate() {
        parts.push((format!("{:06}.seg", i + 1), part.clone()));
    }

    for (name, part) in &parts {
        check_cancel(c)?;
        let final_path = c.parts_dir.join(name);
        if let Ok(meta) = std::fs::metadata(&final_path) {
            if meta.len() > 0 {
                c.progress.add(meta.len());
                c.progress.segments_done.fetch_add(1, Ordering::Relaxed);
                continue;
            }
        }
        download_part(c, part, &final_path).await?;
        c.progress.segments_done.fetch_add(1, Ordering::Relaxed);
    }

    check_cancel(c)?;
    let output = std::fs::File::create(&c.temp_path)?;
    let mut writer = std::io::BufWriter::with_capacity(1024 * 256, output);
    let mut total = 0u64;
    for (name, _) in &parts {
        let path = c.parts_dir.join(name);
        let mut reader = std::fs::File::open(&path)?;
        let copied = std::io::copy(&mut reader, &mut writer)?;
        total += copied;
    }
    use std::io::Write;
    writer.flush()?;
    drop(writer);
    c.progress.set_total(total.max(1));
    c.progress.downloaded.store(total, Ordering::Relaxed);
    let _ = std::fs::remove_dir_all(&c.parts_dir);
    Ok(total)
}

async fn download_part(
    c: &MediaDownloadContext,
    part: &MediaPart,
    final_path: &Path,
) -> Result<()> {
    let tmp_path = final_path.with_extension("part");
    let mut attempt: u32 = 0;
    loop {
        check_cancel(c)?;
        match fetch_part_once(c, part, &tmp_path).await {
            Ok(bytes) => {
                if bytes == 0 {
                    let _ = std::fs::remove_file(&tmp_path);
                    attempt += 1;
                    if attempt > c.max_retries {
                        return Err(Error::Message(
                            "media segment was empty after retries".into(),
                        ));
                    }
                    backoff(attempt, &c.cancel).await?;
                    continue;
                }
                std::fs::rename(&tmp_path, final_path)?;
                return Ok(());
            }
            Err(e) if e.is_cancel() => {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(e);
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp_path);
                attempt += 1;
                tracing::warn!(url = %part.url, attempt, error = %e, "media part failed");
                if attempt > c.max_retries || !e.is_transient() {
                    return Err(Error::Retries {
                        attempts: attempt,
                        last: e.to_string(),
                    });
                }
                backoff(attempt, &c.cancel).await?;
            }
        }
    }
}

async fn fetch_part_once(
    c: &MediaDownloadContext,
    part: &MediaPart,
    tmp_path: &Path,
) -> Result<u64> {
    let mut req = http::request(&c.client, &part.url, &c.ctx, &c.default_ua)
        .header(ACCEPT_ENCODING, "identity");
    if let Some((start, end)) = part.range {
        req = req.header(RANGE, format!("bytes={start}-{end}"));
    }
    let resp = req.send().await?;
    let status = resp.status().as_u16();
    if part.range.is_some() && status == 200 {
        return Err(Error::Message(
            "server ignored the byte range request for an HLS segment".into(),
        ));
    }
    if !resp.status().is_success() {
        return Err(Error::Status {
            status,
            url: part.url.clone(),
        });
    }
    let expected = resp
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let file = std::fs::File::create(tmp_path)?;
    let mut writer = std::io::BufWriter::with_capacity(128 * 1024, file);
    let mut written = 0u64;
    let mut stream = resp.bytes_stream();
    let mut idle = 0u32;
    loop {
        check_cancel(c)?;
        let next = tokio::time::timeout(Duration::from_secs(45), stream.next()).await;
        let chunk = match next {
            Err(_) => {
                idle += 1;
                if idle > 2 {
                    return Err(Error::Message("media segment stalled".into()));
                }
                continue;
            }
            Ok(None) => break,
            Ok(Some(Ok(chunk))) => chunk,
            Ok(Some(Err(e))) => return Err(Error::Http(e)),
        };
        if chunk.is_empty() {
            continue;
        }
        idle = 0;
        throttle(c, chunk.len() as u64).await?;
        use std::io::Write;
        writer.write_all(&chunk)?;
        written += chunk.len() as u64;
        c.progress.add(chunk.len() as u64);
    }
    use std::io::Write;
    writer.flush()?;
    drop(writer);
    if expected > 0 && written != expected {
        return Err(Error::Truncated {
            got: written,
            expected,
        });
    }
    Ok(written)
}

async fn backoff(attempt: u32, cancel: &CancellationToken) -> Result<()> {
    let secs = (0.4f64 * 2f64.powi(attempt.min(5) as i32)).min(10.0);
    tokio::select! {
        _ = tokio::time::sleep(Duration::from_secs_f64(secs)) => Ok(()),
        _ = cancel.cancelled() => Err(Error::Cancelled),
    }
}
