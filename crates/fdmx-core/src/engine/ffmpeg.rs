use crate::error::{Error, Result};
use std::path::{Path, PathBuf};
use std::process::Stdio;

fn find_on_path(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

#[derive(Debug, Clone)]
pub struct Ffmpeg {
    pub path: PathBuf,
    pub version: String,
}

#[cfg(windows)]
fn hide_console(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(_cmd: &mut std::process::Command) {}

/// Detects a usable FFmpeg binary from PATH or a bundled sidecar directory.
pub fn find(hint_dirs: &[PathBuf]) -> Option<Ffmpeg> {
    let exe_name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    let mut candidates: Vec<PathBuf> = hint_dirs.iter().map(|d| d.join(exe_name)).collect();
    if let Some(on_path) = find_on_path(exe_name) {
        candidates.push(on_path);
    }

    for candidate in candidates {
        let mut cmd = std::process::Command::new(&candidate);
        cmd.arg("-version")
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        hide_console(&mut cmd);
        if let Ok(output) = cmd.output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout).to_string();
                let version = text.lines().next().unwrap_or("ffmpeg").trim().to_string();
                return Some(Ffmpeg {
                    path: candidate,
                    version,
                });
            }
        }
    }
    None
}

async fn run(ffmpeg: &Path, args: &[String]) -> Result<()> {
    let mut cmd = tokio::process::Command::new(ffmpeg);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd
        .output()
        .await
        .map_err(|e| Error::Message(format!("failed to run ffmpeg: {e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: String = stderr
            .lines()
            .filter(|l| !l.trim().is_empty())
            .rev()
            .take(4)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" | ");
        return Err(Error::Message(format!(
            "ffmpeg failed ({}): {}",
            output.status.code().unwrap_or(-1),
            if tail.is_empty() {
                "unknown error".into()
            } else {
                tail
            }
        )));
    }
    Ok(())
}

fn common_args(input: &Path, output: &Path, extra: &mut Vec<String>) -> Vec<String> {
    let mut args = vec![
        "-y".to_string(),
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-i".to_string(),
        input.to_string_lossy().to_string(),
    ];
    args.append(extra);
    args.push(output.to_string_lossy().to_string());
    args
}

pub async fn remux_mp4(ffmpeg: &Path, input: &Path, output: &Path) -> Result<()> {
    let mut extra = vec![
        "-c".into(),
        "copy".into(),
        "-movflags".into(),
        "+faststart".into(),
    ];
    let args = common_args(input, output, &mut extra);
    run(ffmpeg, &args).await
}

pub async fn extract_audio(
    ffmpeg: &Path,
    input: &Path,
    output: &Path,
    format: &str,
    bitrate_kbps: u32,
) -> Result<()> {
    let codec = match format.to_ascii_lowercase().as_str() {
        "mp3" => "libmp3lame",
        "m4a" | "aac" => "aac",
        "wav" => "pcm_s16le",
        "flac" => "flac",
        "ogg" => "libvorbis",
        "opus" => "libopus",
        other => {
            return Err(Error::Message(format!(
                "unsupported audio format '{other}'"
            )))
        }
    };
    let mut extra = vec!["-vn".into(), "-c:a".into(), codec.into()];
    if !matches!(format.to_ascii_lowercase().as_str(), "wav" | "flac") {
        extra.push("-b:a".into());
        extra.push(format!("{}k", bitrate_kbps.clamp(64, 512)));
    }
    let args = common_args(input, output, &mut extra);
    run(ffmpeg, &args).await
}

pub async fn convert_video(
    ffmpeg: &Path,
    input: &Path,
    output: &Path,
    format: &str,
    quality: u8,
) -> Result<()> {
    let crf = (51u8.saturating_sub(quality.min(100)) / 4)
        .clamp(18, 32)
        .to_string();
    let mut extra: Vec<String> = match format.to_ascii_lowercase().as_str() {
        "mp4" => vec![
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "medium".into(),
            "-crf".into(),
            crf,
            "-c:a".into(),
            "aac".into(),
            "-b:a".into(),
            "160k".into(),
        ],
        "mkv" => vec![
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "medium".into(),
            "-crf".into(),
            crf,
            "-c:a".into(),
            "aac".into(),
        ],
        "webm" => vec![
            "-c:v".into(),
            "libvpx-vp9".into(),
            "-crf".into(),
            crf,
            "-b:v".into(),
            "0".into(),
            "-c:a".into(),
            "libopus".into(),
            "-b:a".into(),
            "128k".into(),
        ],
        other => {
            return Err(Error::Message(format!(
                "unsupported output format '{other}'"
            )))
        }
    };
    let args = common_args(input, output, &mut extra);
    run(ffmpeg, &args).await
}

pub async fn merge(video: &Path, audio: &Path, output: &Path, ffmpeg: &Path) -> Result<()> {
    let mut args = vec![
        "-y".to_string(),
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-i".to_string(),
        video.to_string_lossy().to_string(),
        "-i".to_string(),
        audio.to_string_lossy().to_string(),
        "-map".to_string(),
        "0:v:0".to_string(),
        "-map".to_string(),
        "1:a:0".to_string(),
        "-c".to_string(),
        "copy".to_string(),
        output.to_string_lossy().to_string(),
    ];
    if args.len() < 2 {
        args.clear();
    }
    run(ffmpeg, &args).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_is_none_or_runs() {
        if let Some(ff) = find(&[]) {
            assert!(!ff.path.as_os_str().is_empty());
            assert!(ff.path.is_absolute(), "ffmpeg path must be absolute");
        }
    }
}
