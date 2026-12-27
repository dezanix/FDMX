//! Runtime detection for external tools used by FDMX.
//!
//! FDMX no longer ships FFmpeg or yt-dlp. Both are discovered from the
//! user's machine instead: first the search hints supplied by the app, then
//! PATH (with PATHEXT on Windows), common Windows package-manager locations,
//! and finally the user/machine PATH stored in the registry so a tool that
//! was just installed through winget can be picked up without restarting.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Stdio;

pub const FFMPEG_INSTALL_COMMAND: &str =
    "winget install --id Gyan.FFmpeg -e --accept-source-agreements --accept-package-agreements";
pub const YTDLP_INSTALL_COMMAND: &str =
    "winget install --id yt-dlp.yt-dlp -e --accept-source-agreements --accept-package-agreements";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolInfo {
    pub name: String,
    pub available: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub install_command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolsStatus {
    pub ffmpeg: ToolInfo,
    pub yt_dlp: ToolInfo,
    pub all_available: bool,
}

#[cfg(windows)]
pub(crate) fn hide_console(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub(crate) fn hide_console(_cmd: &mut std::process::Command) {}

fn path_from_env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Well-known locations used by winget, Scoop, Chocolatey and common manual
/// installs. These are checked even when the running process still has an
/// older PATH from before the tool was installed.
fn common_tool_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(windows)]
    {
        if let Some(local) = path_from_env("LOCALAPPDATA") {
            dirs.push(local.join("Microsoft").join("WinGet").join("Links"));
            dirs.push(local.join("Microsoft").join("WindowsApps"));
            dirs.push(local.join("Programs").join("yt-dlp"));
            dirs.push(local.join("Programs").join("FFmpeg").join("bin"));
            dirs.push(local.join("Programs").join("ffmpeg").join("bin"));
            dirs.push(local.join("ffmpeg").join("bin"));
        }
        if let Some(profile) = path_from_env("USERPROFILE") {
            dirs.push(profile.join("scoop").join("shims"));
            dirs.push(profile.join(".local").join("bin"));
            dirs.push(profile.join("yt-dlp"));
        }
        if let Some(program_data) = path_from_env("PROGRAMDATA") {
            dirs.push(program_data.join("chocolatey").join("bin"));
        }
        if let Some(program_files) = path_from_env("ProgramFiles") {
            dirs.push(program_files.join("ffmpeg").join("bin"));
            dirs.push(program_files.join("yt-dlp"));
        }
        if let Some(program_files_x86) = path_from_env("ProgramFiles(x86)") {
            dirs.push(program_files_x86.join("ffmpeg").join("bin"));
        }
    }
    #[cfg(not(windows))]
    {
        dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/usr/bin"));
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        if let Some(home) = path_from_env("HOME") {
            dirs.push(home.join(".local").join("bin"));
            dirs.push(home.join("bin"));
            dirs.push(home.join(".cargo").join("bin"));
        }
    }
    dirs
}

fn process_path_dirs() -> Vec<PathBuf> {
    let Some(paths) = std::env::var_os("PATH") else {
        return Vec::new();
    };
    std::env::split_paths(&paths)
        .map(|dir| {
            let raw = dir.to_string_lossy();
            let trimmed = raw.trim().trim_matches('"');
            PathBuf::from(trimmed)
        })
        .filter(|dir| !dir.as_os_str().is_empty())
        .collect()
}

fn expand_env_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let name = &after[..end];
            if let Ok(value) = std::env::var(name) {
                out.push_str(&value);
            } else {
                out.push('%');
                out.push_str(name);
                out.push('%');
            }
            rest = &after[end + 1..];
        } else {
            out.push_str(&rest[start..]);
            rest = "";
        }
    }
    out.push_str(rest);
    out
}

fn parse_reg_path_output(output: &str) -> Vec<String> {
    let mut entries = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        let Some((_, rest)) = line
            .split_once("REG_SZ")
            .or_else(|| line.split_once("REG_EXPAND_SZ"))
        else {
            continue;
        };
        let value = rest.trim();
        if !value.is_empty() {
            entries.push(value.to_string());
        }
    }
    entries
}

#[cfg(windows)]
fn registry_path_dirs() -> Vec<PathBuf> {
    let keys = [
        r"HKCU\Environment",
        r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
    ];
    let mut dirs = Vec::new();
    for key in keys {
        let mut cmd = std::process::Command::new("reg.exe");
        cmd.args(["query", key, "/v", "Path"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        hide_console(&mut cmd);
        let Ok(output) = cmd.output() else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        for value in parse_reg_path_output(&text) {
            let expanded = expand_env_vars(&value);
            for dir in std::env::split_paths(&expanded) {
                let raw = dir.to_string_lossy();
                let trimmed = raw.trim().trim_matches('"');
                if !trimmed.is_empty() {
                    dirs.push(PathBuf::from(trimmed));
                }
            }
        }
    }
    dirs
}

#[cfg(not(windows))]
fn registry_path_dirs() -> Vec<PathBuf> {
    Vec::new()
}

fn exe_names(base: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        let mut names = Vec::new();
        let mut push = |name: String| {
            let lower = name.to_ascii_lowercase();
            if !names
                .iter()
                .any(|existing: &String| existing.to_ascii_lowercase() == lower)
            {
                names.push(name);
            }
        };
        let base = base.trim_end_matches(".exe").trim_end_matches(".EXE");
        push(format!("{base}.exe"));
        let pathext =
            std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
        for ext in pathext.split(';') {
            let ext = ext.trim();
            if ext.is_empty() {
                continue;
            }
            let ext = if ext.starts_with('.') {
                ext.to_string()
            } else {
                format!(".{ext}")
            };
            push(format!("{base}{ext}"));
        }
        names
    }
    #[cfg(not(windows))]
    {
        vec![base.to_string()]
    }
}

fn absolute_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    std::env::current_dir()
        .map(|cwd| cwd.join(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

fn validate_tool(candidate: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = std::process::Command::new(candidate);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    hide_console(&mut cmd);
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let version = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("available")
        .to_string();
    Some(version)
}

fn probe_dirs(base: &str, dirs: &[PathBuf], args: &[&str]) -> Option<(PathBuf, String)> {
    let names = exe_names(base);
    let mut seen: HashSet<String> = HashSet::new();
    for dir in dirs {
        if dir.as_os_str().is_empty() || !dir.is_dir() {
            continue;
        }
        for name in &names {
            let candidate = dir.join(name);
            if !candidate.is_file() {
                continue;
            }
            let absolute = absolute_path(&candidate);
            let key = absolute.to_string_lossy().to_ascii_lowercase();
            if !seen.insert(key) {
                continue;
            }
            if let Some(version) = validate_tool(&absolute, args) {
                return Some((absolute, version));
            }
        }
    }
    None
}

/// Find an executable by base name (without extension) and validate it by
/// running `args`. Returns the absolute path and the first output line.
pub fn find_tool(base: &str, hint_dirs: &[PathBuf], args: &[&str]) -> Option<(PathBuf, String)> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    dirs.extend(hint_dirs.iter().cloned());
    dirs.extend(common_tool_dirs());
    dirs.extend(process_path_dirs());
    if let Some(found) = probe_dirs(base, &dirs, args) {
        return Some(found);
    }
    // A process that was started before `winget install` keeps its old PATH.
    // Read the current user/machine PATH from the registry as a last resort.
    let registry_dirs = registry_path_dirs();
    if !registry_dirs.is_empty() {
        if let Some(found) = probe_dirs(base, &registry_dirs, args) {
            return Some(found);
        }
    }
    None
}

fn tool_info(name: &str, install_command: &str, found: Option<(PathBuf, String)>) -> ToolInfo {
    match found {
        Some((path, version)) => ToolInfo {
            name: name.to_string(),
            available: true,
            path: Some(path.to_string_lossy().to_string()),
            version: Some(version),
            install_command: install_command.to_string(),
        },
        None => ToolInfo {
            name: name.to_string(),
            available: false,
            path: None,
            version: None,
            install_command: install_command.to_string(),
        },
    }
}

pub fn status(ffmpeg: Option<(PathBuf, String)>, yt_dlp: Option<(PathBuf, String)>) -> ToolsStatus {
    let ffmpeg = tool_info("FFmpeg", FFMPEG_INSTALL_COMMAND, ffmpeg);
    let yt_dlp = tool_info("yt-dlp", YTDLP_INSTALL_COMMAND, yt_dlp);
    ToolsStatus {
        all_available: ffmpeg.available && yt_dlp.available,
        ffmpeg,
        yt_dlp,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_registry_path_value() {
        let output = "HKEY_CURRENT_USER\\Environment\r\n    Path    REG_EXPAND_SZ    C:\\Users\\me\\bin;%LOCALAPPDATA%\\Microsoft\\WinGet\\Links\r\n\r\n";
        let values = parse_reg_path_output(output);
        assert_eq!(values.len(), 1);
        assert!(values[0].starts_with("C:\\Users\\me\\bin;"));
    }

    #[test]
    fn expands_known_environment_variables() {
        let expanded = expand_env_vars("%PATH%\\tail");
        assert!(!expanded.contains("%PATH%"));
        assert!(expanded.ends_with("\\tail"));
    }

    #[test]
    fn preserves_unknown_environment_variables() {
        let expanded = expand_env_vars("%FDMX_NONEXISTENT_VAR_12345%\\tail");
        assert_eq!(expanded, "%FDMX_NONEXISTENT_VAR_12345%\\tail");
    }

    #[test]
    fn status_reports_install_commands_and_availability() {
        let empty = status(None, None);
        assert!(!empty.all_available);
        assert!(!empty.ffmpeg.available);
        assert!(!empty.yt_dlp.available);
        assert!(empty.ffmpeg.install_command.contains("Gyan.FFmpeg"));
        assert!(empty.yt_dlp.install_command.contains("yt-dlp.yt-dlp"));

        let ready = status(
            Some((
                PathBuf::from("C:\\Tools\\ffmpeg.exe"),
                "ffmpeg version 7".into(),
            )),
            Some((PathBuf::from("C:\\Tools\\yt-dlp.exe"), "2026.12.12".into())),
        );
        assert!(ready.all_available);
        assert_eq!(ready.ffmpeg.version.as_deref(), Some("ffmpeg version 7"));
        assert_eq!(ready.yt_dlp.path.as_deref(), Some("C:\\Tools\\yt-dlp.exe"));
    }
}
