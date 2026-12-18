//! Site/page downloads backed by yt-dlp.
//!
//! yt-dlp is used only for supported video pages (YouTube, Vimeo, social
//! video, etc). Direct file URLs keep using FDMX's own multi-connection
//! engine, so ordinary downloads are not sent through an external process.

use crate::engine::http::RequestContext;
use crate::engine::manager::{Engine, TaskHandle};
use crate::engine::segmented;
use crate::engine::tools;
use crate::error::{Error, Result};
use crate::models::{Download, MediaProbe, MediaVariant, Settings};
use crate::util;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};

#[derive(Debug, Clone)]
pub struct YtDlp {
    pub path: PathBuf,
    pub version: String,
}

pub fn find(hint_dirs: &[PathBuf]) -> Option<YtDlp> {
    tools::find_tool("yt-dlp", hint_dirs, &["--version"])
        .map(|(path, version)| YtDlp { path, version })
}

const VIDEO_HOSTS: &[&str] = &[
    "youtube.com",
    "youtu.be",
    "youtube-nocookie.com",
    "vimeo.com",
    "facebook.com",
    "fb.watch",
    "instagram.com",
    "tiktok.com",
    "twitter.com",
    "x.com",
    "dailymotion.com",
    "dai.ly",
    "twitch.tv",
    "clips.twitch.tv",
    "soundcloud.com",
    "reddit.com",
    "bilibili.com",
    "rumble.com",
    "odysee.com",
    "streamable.com",
    "pinterest.com",
    "linkedin.com",
];

const PAGE_SKIP_EXT: &[&str] = &[
    "mp4", "m4v", "mov", "webm", "mkv", "avi", "flv", "wmv", "ts", "mpg", "mpeg", "3gp", "mp3",
    "m4a", "aac", "flac", "ogg", "opus", "wav", "m3u8", "mpd", "zip", "rar", "7z", "tar", "gz",
    "tgz", "bz2", "xz", "zst", "pdf", "exe", "msi", "dmg", "deb", "rpm", "apk", "iso", "jpg",
    "jpeg", "png", "gif", "webp", "svg", "txt", "json", "xml", "csv", "doc", "docx", "xls",
    "xlsx", "ppt", "pptx",
];

fn host_matches(host: &str, suffix: &str) -> bool {
    host == suffix || host.ends_with(&format!(".{suffix}"))
}

/// Returns true when `url` is a page that yt-dlp is likely to handle, rather
/// than a direct file download. Keep this intentionally narrow: invoking an
/// extractor for every URL would slow normal downloads and can choose the
/// wrong filename.
pub fn is_supported_page(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return false;
    };
    let host = host.strip_prefix("www.").unwrap_or(&host);
    if !VIDEO_HOSTS.iter().any(|suffix| host_matches(host, suffix)) {
        return false;
    }
    let path = parsed.path().to_ascii_lowercase();
    let ext = Path::new(path.trim_end_matches('/'))
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    if PAGE_SKIP_EXT.contains(&ext) {
        return false;
    }

    // Obvious site-shaped video URLs. Home pages and search pages are not
    // treated as downloadable videos.
    let site_shapes = [
        (
            "youtube.com",
            &["/watch", "/shorts/", "/live/", "/embed/"][..],
        ),
        ("youtube-nocookie.com", &["/embed/"][..]),
        ("youtu.be", &["/"][..]),
        ("vimeo.com", &["/"][..]),
        (
            "facebook.com",
            &[
                "/watch",
                "/reel/",
                "/videos/",
                "/share/",
                "/stories/",
                "/story.php",
            ][..],
        ),
        ("fb.watch", &["/"][..]),
        ("instagram.com", &["/reel/", "/p/", "/tv/", "/stories/"][..]),
        ("tiktok.com", &["/@", "/video/"][..]),
        ("twitter.com", &["/i/status/", "/status/"][..]),
        ("x.com", &["/i/status/", "/status/"][..]),
        ("dailymotion.com", &["/video/"][..]),
        ("dai.ly", &["/"][..]),
        ("twitch.tv", &["/videos/", "/clip/"][..]),
        ("clips.twitch.tv", &["/"][..]),
        ("soundcloud.com", &["/"][..]),
        ("reddit.com", &["/r/", "/comments/"][..]),
        ("bilibili.com", &["/video/"][..]),
        ("rumble.com", &["/v"][..]),
        ("odysee.com", &["/@"][..]),
        ("streamable.com", &["/"][..]),
        ("pinterest.com", &["/pin/"][..]),
        ("linkedin.com", &["/posts/", "/video/"][..]),
    ];
    for (site, prefixes) in site_shapes {
        if host_matches(&host, site)
            && prefixes
                .iter()
                .any(|prefix| path.starts_with(prefix) && prefix_is_video_path(&path, prefix))
        {
            return true;
        }
    }
    false
}

fn prefix_is_video_path(path: &str, prefix: &str) -> bool {
    if prefix == "/" {
        return path.trim_matches('/').contains('/') || path.trim_matches('/').len() >= 6;
    }
    true
}

/// Broader fallback check used only after a normal media probe finds an HTML
/// page. It never runs for direct file extensions and is always paired with a
/// failed-yt-dlp fallback by the caller.
pub fn is_page_url(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return false;
    }
    let path = parsed.path().to_ascii_lowercase();
    let ext = Path::new(path.trim_end_matches('/'))
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    if PAGE_SKIP_EXT.contains(&ext) {
        return false;
    }
    let trimmed = path.trim_matches('/');
    if trimmed.is_empty() && parsed.query().map_or(true, str::is_empty) {
        return false;
    }
    true
}

fn arg_pair(args: &mut Vec<String>, flag: &str, value: impl AsRef<str>) {
    let value = value.as_ref().replace(['\r', '\n'], " ");
    if !value.trim().is_empty() {
        args.push(flag.to_string());
        args.push(value);
    }
}

fn push_context_args(args: &mut Vec<String>, settings: &Settings, ctx: &RequestContext) {
    if let Some(ua) = ctx
        .user_agent
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or(Some(settings.user_agent.as_str()))
    {
        arg_pair(args, "--add-header", format!("User-Agent: {ua}"));
    }
    if let Some(referer) = ctx.referer.as_deref().filter(|s| !s.trim().is_empty()) {
        arg_pair(args, "--add-header", format!("Referer: {referer}"));
    }
    if let Some(cookies) = ctx.cookies.as_deref().filter(|s| !s.trim().is_empty()) {
        arg_pair(args, "--add-header", format!("Cookie: {cookies}"));
    }
    for (key, value) in &ctx.headers {
        let lower = key.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "host"
                | "content-length"
                | "connection"
                | "transfer-encoding"
                | "cookie"
                | "referer"
                | "user-agent"
        ) {
            continue;
        }
        arg_pair(args, "--add-header", format!("{key}: {value}"));
    }
    if !settings.proxy.trim().is_empty() {
        arg_pair(args, "--proxy", settings.proxy.trim());
    }
}

fn args_for(
    dl: &Download,
    settings: &Settings,
    ctx: &RequestContext,
    tool: &YtDlp,
    ffmpeg: Option<&Path>,
    temp_dir: &Path,
    stem: &str,
) -> Vec<String> {
    let output = temp_dir.join(format!("{stem}.%(ext)s"));
    let mut args = vec![
        "--no-playlist".into(),
        "--no-warnings".into(),
        "--continue".into(),
        "--newline".into(),
        "--progress".into(),
        "--no-simulate".into(),
        "--progress-delta".into(),
        "0.5".into(),
        "--retries".into(),
        settings.max_retries.max(1).to_string(),
        "--fragment-retries".into(),
        settings.max_retries.max(1).to_string(),
        "--socket-timeout".into(),
        settings.connection_timeout_secs.max(10).to_string(),
        "--progress-template".into(),
        "download:FDMX_PROGRESS %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s"
            .into(),
        "--print".into(),
        "before_dl:FDMX_TITLE:%(title)s".into(),
        "--print".into(),
        "after_move:FDMX_FILE:%(filepath)s".into(),
        "-o".into(),
        output.to_string_lossy().to_string(),
    ];

    if let Some(ffmpeg) = ffmpeg {
        args.push("--ffmpeg-location".into());
        args.push(ffmpeg.to_string_lossy().to_string());
    }

    let chosen = dl
        .meta
        .as_ref()
        .and_then(|m| m.get("siteFormat"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty());
    if let Some(format) = chosen {
        args.push("--format".into());
        args.push(format.to_string());
        if ffmpeg.is_some() && format.contains('+') {
            args.push("--merge-output-format".into());
            args.push("mp4".into());
        }
    } else if ffmpeg.is_some() {
        args.push("--format".into());
        args.push("bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/bv*+ba/b".into());
        args.push("--merge-output-format".into());
        args.push("mp4".into());
    } else {
        // A single progressive MP4 avoids requiring FFmpeg. Quality may be
        // capped by the site, but the result always has a real media suffix.
        args.push("--format".into());
        args.push("b[ext=mp4]/b[ext=mov]/b".into());
    }

    push_context_args(&mut args, settings, ctx);
    args.push("--".into());
    args.push(dl.url.clone());
    let _ = tool;
    args
}

fn json_num(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(|v| {
        v.as_f64()
            .or_else(|| v.as_u64().map(|n| n as f64))
            .or_else(|| v.as_i64().map(|n| n as f64))
    })
}

fn json_u32(value: &Value, key: &str) -> Option<u32> {
    json_num(value, key).filter(|n| *n > 0.0).map(|n| n as u32)
}

fn codec_is_set(value: &Value, key: &str) -> bool {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .map(|v| !v.is_empty() && !v.eq_ignore_ascii_case("none"))
        .unwrap_or(false)
}

fn format_label(width: Option<u32>, height: u32) -> String {
    let size = match width.filter(|w| *w > 0) {
        Some(w) => w.max(height),
        None => match height {
            2160.. => 3840,
            1440.. => 2560,
            1080.. => 1920,
            720.. => 1280,
            480.. => 854,
            _ => height,
        },
    };
    match size {
        3840.. => format!("4K - {height}p"),
        2560..=3839 => format!("2K - {height}p"),
        1920..=2559 => format!("Full HD - {height}p"),
        1280..=1919 => format!("HD - {height}p"),
        854..=1279 => format!("SD - {height}p"),
        _ => format!("{height}p"),
    }
}

/// Inspect a supported media page with yt-dlp and expose friendly quality
/// choices. The returned variant ids are yt-dlp format selectors.
pub async fn probe(
    tool: &YtDlp,
    url: &str,
    settings: &Settings,
    ctx: &RequestContext,
    ffmpeg: bool,
) -> Result<MediaProbe> {
    let mut args = vec![
        "--dump-single-json".to_string(),
        "--no-playlist".to_string(),
        "--no-warnings".to_string(),
        "--skip-download".to_string(),
        "--no-progress".to_string(),
        "--retries".to_string(),
        settings.max_retries.max(1).to_string(),
        "--socket-timeout".to_string(),
        settings.connection_timeout_secs.max(10).to_string(),
    ];
    push_context_args(&mut args, settings, ctx);
    args.push("--".into());
    args.push(url.to_string());

    let mut cmd = tokio::process::Command::new(&tool.path);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }

    let output = tokio::time::timeout(Duration::from_secs(60), cmd.output())
        .await
        .map_err(|_| Error::Message("Timed out while analyzing this video page".into()))??;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: Vec<&str> = stderr
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .rev()
            .take(3)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let reason = if tail.is_empty() {
            "yt-dlp could not analyze this page".to_string()
        } else {
            tail.join(" | ")
        };
        return Err(Error::Message(format!("yt-dlp failed: {reason}")));
    }

    let info: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| Error::Message(format!("invalid yt-dlp metadata: {e}")))?;
    let title = info
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string);
    let duration_secs = json_num(&info, "duration");
    let formats = info
        .get("formats")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut drm = info
        .get("has_drm")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let mut video_by_height: BTreeMap<u32, Value> = BTreeMap::new();
    let mut best_audio: Option<(f64, Value)> = None;
    for format in &formats {
        if format
            .get("has_drm")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            drm = true;
        }
        let ext = format.get("ext").and_then(|v| v.as_str()).unwrap_or("");
        let note = format
            .get("format_note")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if ext.eq_ignore_ascii_case("mhtml") || note.to_ascii_lowercase().contains("storyboard") {
            continue;
        }
        let has_video = codec_is_set(format, "vcodec");
        let has_audio = codec_is_set(format, "acodec");
        if has_video {
            if let Some(height) = json_u32(format, "height") {
                if ffmpeg || has_audio {
                    let bitrate = json_num(format, "tbr")
                        .or_else(|| json_num(format, "vbr"))
                        .unwrap_or(0.0);
                    let replace = video_by_height
                        .get(&height)
                        .map(|current| {
                            json_num(current, "tbr")
                                .or_else(|| json_num(current, "vbr"))
                                .unwrap_or(0.0)
                                < bitrate
                        })
                        .unwrap_or(true);
                    if replace {
                        video_by_height.insert(height, format.clone());
                    }
                }
            }
        } else if has_audio {
            let bitrate = json_num(format, "abr")
                .or_else(|| json_num(format, "tbr"))
                .unwrap_or(0.0);
            if best_audio
                .as_ref()
                .map(|(best, _)| bitrate > *best)
                .unwrap_or(true)
            {
                best_audio = Some((bitrate, format.clone()));
            }
        }
    }

    let mut variants: Vec<MediaVariant> = Vec::new();
    for (height, format) in video_by_height.iter().rev() {
        let selector = if ffmpeg {
            format!("bv*[height={height}]+ba/b[height={height}]")
        } else {
            let Some(id) = format.get("format_id").and_then(|v| v.as_str()) else {
                continue;
            };
            id.to_string()
        };
        let bandwidth = json_num(&format, "tbr")
            .or_else(|| json_num(&format, "vbr"))
            .map(|v| (v * 1000.0) as u64);
        variants.push(MediaVariant {
            id: selector,
            label: format_label(json_u32(&format, "width"), *height),
            url: url.to_string(),
            height: Some(*height),
            width: json_u32(&format, "width"),
            bandwidth,
            codecs: format
                .get("vcodec")
                .and_then(|v| v.as_str())
                .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("none"))
                .map(str::to_string),
            audio_only: false,
            container: format
                .get("ext")
                .and_then(|v| v.as_str())
                .map(str::to_string),
        });
    }

    if let Some((bitrate, format)) = best_audio {
        variants.push(MediaVariant {
            id: "ba[ext=m4a]/ba".into(),
            label: "Audio only".into(),
            url: url.to_string(),
            height: None,
            width: None,
            bandwidth: (bitrate > 0.0).then_some((bitrate * 1000.0) as u64),
            codecs: format
                .get("acodec")
                .and_then(|v| v.as_str())
                .map(str::to_string),
            audio_only: true,
            container: format
                .get("ext")
                .and_then(|v| v.as_str())
                .map(str::to_string),
        });
    }

    let note = if ffmpeg {
        format!("yt-dlp {} - FFmpeg merge ready", tool.version)
    } else if video_by_height.is_empty() && !variants.is_empty() {
        format!(
            "yt-dlp {} - audio only; install FFmpeg for video",
            tool.version
        )
    } else {
        format!(
            "yt-dlp {} - install FFmpeg for more resolutions",
            tool.version
        )
    };
    Ok(MediaProbe {
        title,
        kind: "site".into(),
        url: url.to_string(),
        variants,
        drm,
        note: Some(note),
        duration_secs,
        source_page: Some(url.to_string()),
    })
}

fn parse_number(value: &str) -> Option<u64> {
    let value = value.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("na") || value.eq_ignore_ascii_case("none") {
        return None;
    }
    value
        .parse::<f64>()
        .ok()
        .filter(|v| *v >= 0.0)
        .map(|v| v as u64)
}

fn parse_progress(line: &str, handle: &TaskHandle) {
    let Some(rest) = line.strip_prefix("FDMX_PROGRESS ") else {
        return;
    };
    let mut parts = rest.split_whitespace();
    let downloaded = parts.next().and_then(parse_number);
    let total = parts.next().and_then(parse_number);
    let estimate = parts.next().and_then(parse_number);
    if let Some(downloaded) = downloaded {
        handle
            .progress
            .downloaded
            .store(downloaded, Ordering::Relaxed);
    }
    if let Some(total) = total.or(estimate).filter(|t| *t > 0) {
        handle.progress.set_total(total);
    }
}

fn media_extension(path: &Path) -> String {
    util::extension_of(&path.to_string_lossy())
}

fn find_largest_media(temp_dir: &Path) -> Option<PathBuf> {
    let mut best: Option<(u64, PathBuf)> = None;
    let entries = std::fs::read_dir(temp_dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = media_extension(&path);
        if matches!(
            ext.as_str(),
            "" | "part"
                | "ytdl"
                | "json"
                | "jpg"
                | "jpeg"
                | "png"
                | "webp"
                | "vtt"
                | "srt"
                | "ass"
                | "description"
                | "xml"
                | "temp"
        ) {
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        if best
            .as_ref()
            .map(|(best_size, _)| size > *best_size)
            .unwrap_or(true)
        {
            best = Some((size, path));
        }
    }
    best.map(|(_, path)| path)
}

fn choose_final_name(dl: &Download, title: Option<&str>, source: &Path) -> String {
    let ext = media_extension(source);
    let ext = if ext.is_empty() || ext == "bin" {
        "mp4".to_string()
    } else {
        ext
    };
    let custom = dl
        .meta
        .as_ref()
        .and_then(|m| m.get("customFilename"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let source_stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video");
    let stem = if custom {
        Path::new(&dl.filename)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(source_stem)
    } else {
        title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .or_else(|| Path::new(&dl.filename).file_stem().and_then(|s| s.to_str()))
            .unwrap_or(source_stem)
    };
    util::sanitize_filename(&format!("{stem}.{ext}"))
}

#[cfg(windows)]
async fn kill_tree(child: &mut tokio::process::Child) {
    if let Some(pid) = child.id() {
        let mut cmd = tokio::process::Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            cmd.creation_flags(0x0800_0000);
        }
        let _ = cmd.status().await;
    }
    let _ = child.kill().await;
}

#[cfg(not(windows))]
async fn kill_tree(child: &mut tokio::process::Child) {
    let _ = child.kill().await;
}

pub async fn run(
    engine: &Arc<Engine>,
    dl: &mut Download,
    handle: &TaskHandle,
    settings: &Settings,
    ctx: &RequestContext,
    tool: &YtDlp,
) -> Result<()> {
    let dir = PathBuf::from(&dl.directory);
    util::ensure_dir(&dir)?;

    let base_path = dl
        .file_path
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.join(&dl.filename));
    let temp_dir = PathBuf::from(format!("{}.fdmxsite", base_path.display()));
    util::ensure_dir(&temp_dir)?;

    let stem = Path::new(&dl.filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .map(util::sanitize_filename)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "video".into());
    dl.temp_path = Some(temp_dir.to_string_lossy().to_string());

    let ffmpeg = engine.ffmpeg();
    let args = args_for(
        dl,
        settings,
        ctx,
        tool,
        ffmpeg.as_ref().map(|f| f.path.as_path()),
        &temp_dir,
        &stem,
    );

    let mut cmd = tokio::process::Command::new(&tool.path);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| Error::Message(format!("failed to start yt-dlp: {e}")))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| Error::Message("yt-dlp stdout unavailable".into()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| Error::Message("yt-dlp stderr unavailable".into()))?;

    let err_task = tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        let mut tail: Vec<String> = Vec::new();
        while let Ok(Some(line)) = lines.next_line().await {
            let trimmed = line.trim().to_string();
            if trimmed.is_empty() {
                continue;
            }
            tail.push(trimmed);
            if tail.len() > 12 {
                tail.remove(0);
            }
        }
        tail
    });

    let mut lines = BufReader::new(stdout).lines();
    let mut final_path: Option<PathBuf> = None;
    let mut title: Option<String> = None;
    let mut cancelled = false;

    loop {
        tokio::select! {
            _ = handle.cancel.cancelled() => {
                cancelled = true;
                kill_tree(&mut child).await;
                break;
            }
            line = lines.next_line() => {
                match line? {
                    Some(line) => {
                        if let Some(rest) = line.strip_prefix("FDMX_TITLE:") {
                            let found = rest.trim();
                            if !found.is_empty() && !found.eq_ignore_ascii_case("na") {
                                title = Some(found.to_string());
                            }
                        } else if let Some(rest) = line.strip_prefix("FDMX_FILE:") {
                            let found = rest.trim();
                            if !found.is_empty() && !found.eq_ignore_ascii_case("na") {
                                final_path = Some(PathBuf::from(found));
                            }
                        } else {
                            parse_progress(&line, handle);
                        }
                    }
                    None => break,
                }
            }
        }
    }

    let status = child.wait().await?;
    let err_lines = err_task.await.unwrap_or_default();
    if cancelled {
        return Err(segmented::cancel_error(&handle.intent));
    }
    if !status.success() {
        let reason = if err_lines.is_empty() {
            "yt-dlp reported an error".to_string()
        } else {
            err_lines.join(" | ")
        };
        return Err(Error::Message(format!(
            "yt-dlp failed ({}): {}",
            status.code().unwrap_or(-1),
            reason
        )));
    }

    let source = final_path
        .filter(|path| path.is_file())
        .or_else(|| find_largest_media(&temp_dir))
        .ok_or_else(|| Error::Message("yt-dlp did not produce a downloadable file".into()))?;

    let total = std::fs::metadata(&source).map(|m| m.len()).unwrap_or(0);
    let filename = choose_final_name(dl, title.as_deref(), &source);
    let target = util::unique_path(&dir, &filename);
    std::fs::rename(&source, &target)?;
    let _ = std::fs::remove_dir_all(&temp_dir);

    dl.filename = target
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or(&filename)
        .to_string();
    let audio_only = dl
        .meta
        .as_ref()
        .and_then(|m| m.get("siteAudioOnly"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    dl.category = if settings.auto_categorize {
        if audio_only {
            "Music".to_string()
        } else {
            util::categorize(
                &media_extension(&target),
                &engine.custom_category_extensions(),
            )
        }
    } else {
        dl.category.clone()
    };
    dl.file_path = Some(target.to_string_lossy().to_string());
    dl.temp_path = None;
    dl.total_bytes = total;
    dl.downloaded_bytes = total;
    handle.progress.set_total(total);
    handle.progress.downloaded.store(total, Ordering::Relaxed);
    handle.progress.segments_total.store(1, Ordering::Relaxed);
    handle.progress.segments_done.store(1, Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_video_pages_but_not_files_or_homepages() {
        assert!(is_supported_page("https://www.youtube.com/watch?v=abc123"));
        assert!(is_supported_page("https://youtu.be/abc123"));
        assert!(is_supported_page("https://www.youtube.com/shorts/abc123"));
        assert!(is_supported_page("https://vimeo.com/123456789"));
        assert!(is_supported_page(
            "https://www.facebook.com/watch/?v=123456789"
        ));
        assert!(is_supported_page(
            "https://www.instagram.com/stories/fahim/3123456789012345678/"
        ));
        assert!(is_supported_page(
            "https://www.facebook.com/stories/1234567890/UzpfSVNDOjEyMzQ1Njc4OTA=/"
        ));
        assert!(is_supported_page(
            "https://www.facebook.com/story.php?story_fbid=123456789&id=987654321"
        ));
        assert!(!is_supported_page("https://www.instagram.com/"));
        assert!(!is_supported_page("https://www.facebook.com/"));
        assert!(!is_supported_page(
            "https://www.youtube.com/results?search_query=x"
        ));
        assert!(!is_supported_page("https://youtu.be/video.mp4"));
        assert!(!is_supported_page("https://example.com/file.zip"));
    }

    #[test]
    fn fallback_page_url_accepts_pages_but_not_files_or_homepages() {
        assert!(is_page_url("https://example.com/watch/123"));
        assert!(is_page_url("https://example.com/video?id=123"));
        assert!(!is_page_url("https://example.com/"));
        assert!(!is_page_url("https://example.com/video.mp4"));
        assert!(!is_page_url("https://example.com/video.m3u8"));
        assert!(!is_page_url("https://example.com/archive.zip"));
        assert!(!is_page_url("ftp://example.com/watch"));
    }

    #[test]
    fn quality_labels_use_the_larger_dimension() {
        assert_eq!(format_label(Some(3840), 2026), "4K - 2026p");
        assert_eq!(format_label(Some(2560), 1440), "2K - 1440p");
        assert_eq!(format_label(Some(1920), 1080), "Full HD - 1080p");
        assert_eq!(format_label(Some(1280), 720), "HD - 720p");
        assert_eq!(format_label(Some(854), 480), "SD - 480p");
        assert_eq!(format_label(Some(640), 360), "360p");
        assert_eq!(format_label(None, 1080), "Full HD - 1080p");
    }

    #[test]
    fn final_name_has_real_media_extension() {
        let mut dl = Download {
            id: "id".into(),
            url: "https://www.youtube.com/watch?v=abc123".into(),
            final_url: None,
            filename: "watch.bin".into(),
            directory: "C:\\Downloads".into(),
            file_path: None,
            temp_path: None,
            category: "Other".into(),
            kind: crate::models::DownloadKind::Site,
            status: crate::models::DownloadStatus::Queued,
            total_bytes: 0,
            downloaded_bytes: 0,
            resumable: false,
            connections: 1,
            active_connections: 0,
            priority: 0,
            speed_limit: None,
            max_connections: None,
            mime_type: None,
            etag: None,
            last_modified: None,
            checksum_algorithm: None,
            checksum_expected: None,
            checksum_actual: None,
            error: None,
            retry_count: 0,
            created_at: String::new(),
            started_at: None,
            completed_at: None,
            updated_at: String::new(),
            peak_speed: 0,
            meta: None,
        };
        let name = choose_final_name(&dl, Some("A demo: video?"), Path::new("x.webm"));
        assert_eq!(name, "A demo_ video_.webm");
        dl.meta = Some(serde_json::json!({ "customFilename": true }));
        dl.filename = "My Clip.mp4".into();
        let name = choose_final_name(&dl, Some("Ignored"), Path::new("x.mov"));
        assert_eq!(name, "My Clip.mov");
    }
}
