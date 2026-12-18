use std::path::{Path, PathBuf};

const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

pub fn default_download_dir_string() -> String {
    default_download_dir().to_string_lossy().to_string()
}

pub fn default_download_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let downloads = Path::new(&home).join("Downloads");
        if downloads.is_dir() {
            return downloads.join("FDMX");
        }
        return Path::new(&home).join("FDMX Downloads");
    }
    std::env::temp_dir().join("FDMX Downloads")
}

pub fn sanitize_filename(input: &str) -> String {
    let mut name: String = input
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if (c as u32) < 0x20 => '_',
            c => c,
        })
        .collect();

    name = name.trim().trim_end_matches(['.', ' ']).to_string();

    if name.is_empty() {
        return "download".to_string();
    }

    let stem_upper = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_uppercase();
    if RESERVED.contains(&stem_upper.as_str()) {
        name = format!("_{name}");
    }

    if name.len() > 180 {
        let ext = Path::new(&name)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| format!(".{e}"))
            .unwrap_or_default();
        let keep = 180usize.saturating_sub(ext.len());
        let truncated: String = name.chars().take(keep).collect();
        name = format!("{}{}", truncated.trim_end_matches('.'), ext);
    }

    name
}

pub fn filename_from_url(raw: &str) -> String {
    let parsed = url::Url::parse(raw).ok();
    let last = parsed
        .as_ref()
        .and_then(|u| u.path_segments())
        .and_then(|s| s.filter(|p| !p.is_empty()).last())
        .map(|s| {
            percent_encoding::percent_decode_str(s)
                .decode_utf8_lossy()
                .to_string()
        });
    let dir_like = parsed
        .as_ref()
        .map(|u| u.path().is_empty() || u.path().ends_with('/'))
        .unwrap_or(false);
    let name = match last {
        Some(name) if !dir_like => name,
        other => {
            let host = parsed
                .as_ref()
                .and_then(|u| u.host_str())
                .unwrap_or("download");
            format!("{host}-{}", other.unwrap_or_else(|| "download".into()))
        }
    };
    let name = sanitize_filename(&name);
    if dir_like || Path::new(&name).extension().is_none() {
        format!("{name}.bin")
    } else {
        name
    }
}

pub fn parse_content_disposition(value: &str) -> Option<String> {
    for part in value.split(';') {
        let part = part.trim();
        if let Some(rest) = part.strip_prefix("filename*=") {
            let rest = rest.trim_matches('"');
            let decoded = if let Some(idx) = rest.find("''") {
                let encoded = &rest[idx + 2..];
                percent_encoding::percent_decode_str(encoded)
                    .decode_utf8_lossy()
                    .to_string()
            } else {
                rest.to_string()
            };
            if !decoded.is_empty() {
                return Some(decoded);
            }
        }
    }
    for part in value.split(';') {
        let part = part.trim();
        if let Some(rest) = part.strip_prefix("filename=") {
            let rest = rest.trim().trim_matches('"');
            if !rest.is_empty() {
                return Some(rest.to_string());
            }
        }
    }
    None
}

pub fn unique_path(dir: &Path, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(filename);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(filename)
        .to_string();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    for i in 1..10_000 {
        let candidate = dir.join(format!("{stem} ({i}){ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}-{}{ext}", uuid::Uuid::new_v4().simple()))
}

pub fn ensure_dir(path: &Path) -> std::io::Result<()> {
    if !path.exists() {
        std::fs::create_dir_all(path)?;
    }
    Ok(())
}

pub fn extension_of(filename: &str) -> String {
    Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn extension_for_mime(mime: &str) -> Option<&'static str> {
    let kind = mime
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let ext = match kind.as_str() {
        "video/mp4" | "video/x-m4v" => "mp4",
        "video/webm" => "webm",
        "video/quicktime" => "mov",
        "video/x-matroska" => "mkv",
        "video/mp2t" => "ts",
        "video/x-flv" => "flv",
        "video/x-msvideo" => "avi",
        "audio/mpeg" => "mp3",
        "audio/mp4" | "audio/x-m4a" => "m4a",
        "audio/aac" => "aac",
        "audio/ogg" => "ogg",
        "audio/opus" => "opus",
        "audio/wav" | "audio/x-wav" => "wav",
        "audio/flac" | "audio/x-flac" => "flac",
        "application/ogg" => "ogg",
        "application/pdf" => "pdf",
        "application/zip" => "zip",
        "application/x-7z-compressed" => "7z",
        "application/x-rar-compressed" | "application/vnd.rar" => "rar",
        "application/x-tar" => "tar",
        "application/gzip" | "application/x-gzip" => "gz",
        "application/x-xz" => "xz",
        "application/x-bzip2" => "bz2",
        "application/zstd" => "zst",
        "application/vnd.apple.mpegurl" | "application/x-mpegurl" => "m3u8",
        "application/dash+xml" => "mpd",
        "application/epub+zip" => "epub",
        "application/rtf" => "rtf",
        "application/json" => "json",
        "application/xml" | "text/xml" => "xml",
        "text/html" | "application/xhtml+xml" => "html",
        "text/plain" => "txt",
        "text/csv" => "csv",
        "image/svg+xml" => "svg",
        "application/vnd.android.package-archive" => "apk",
        "application/x-msdownload" | "application/vnd.microsoft.portable-executable" => "exe",
        "application/x-apple-diskimage" => "dmg",
        "application/x-debian-package" => "deb",
        "application/x-rpm" => "rpm",
        "application/wasm" => "wasm",
        _ => return None,
    };
    Some(ext)
}

/// Returns true when `ext` (without leading dot, lower-case) is a plausible
/// file extension rather than an empty/placeholder one. Kept deliberately
/// broad so uncommon video, archive, document and software formats are not
/// renamed to `.bin`.
pub fn is_usable_extension(ext: &str) -> bool {
    !ext.is_empty()
        && ext != "bin"
        && ext.len() <= 32
        && ext
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '+'))
}

pub fn has_usable_extension(name: &str) -> bool {
    is_usable_extension(&extension_of(name))
}

pub fn apply_mime_extension(name: &str, mime: Option<&str>) -> String {
    let mut name = name.trim().to_string();
    let ext = extension_of(&name);
    if is_usable_extension(&ext) {
        return name;
    }
    if ext == "bin" && name.to_ascii_lowercase().ends_with(".bin") {
        name.truncate(name.len() - 4);
        name = name.trim_end_matches(['.', ' ']).to_string();
    }
    let Some(mime_ext) = mime.and_then(extension_for_mime) else {
        return if name.is_empty() {
            "download.bin".to_string()
        } else {
            format!("{name}.bin")
        };
    };
    if name.is_empty() {
        format!("download.{mime_ext}")
    } else {
        format!("{name}.{mime_ext}")
    }
}

pub fn categorize(extension: &str, custom: &[(String, Vec<String>)]) -> String {
    for (name, exts) in custom {
        if exts.iter().any(|e| e.eq_ignore_ascii_case(extension)) {
            return name.clone();
        }
    }
    let builtin: &[(&str, &[&str])] = &[
        (
            "Videos",
            &[
                "mp4", "mkv", "webm", "mov", "avi", "m4v", "flv", "ts", "mpg", "mpeg", "wmv",
                "m3u8",
            ],
        ),
        (
            "Music",
            &["mp3", "aac", "wav", "flac", "ogg", "m4a", "opus", "wma"],
        ),
        (
            "Images",
            &[
                "jpg", "jpeg", "png", "gif", "webp", "bmp", "svg", "avif", "ico", "tif", "tiff",
            ],
        ),
        (
            "Documents",
            &[
                "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "csv", "epub",
                "rtf", "odt",
            ],
        ),
        (
            "Software",
            &[
                "exe", "msi", "msix", "appx", "apk", "dmg", "deb", "rpm", "jar",
            ],
        ),
        (
            "Archives",
            &["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "zst", "iso"],
        ),
    ];
    for (name, exts) in builtin {
        if exts.iter().any(|e| e.eq_ignore_ascii_case(extension)) {
            return (*name).to_string();
        }
    }
    "Other".to_string()
}

#[cfg(windows)]
pub fn free_space(path: &Path) -> u64 {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    let mut free: u64 = 0;
    let mut total: u64 = 0;
    let mut available: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut available as *mut u64,
            &mut total as *mut u64,
            &mut free as *mut u64,
        )
    };
    if ok == 0 {
        0
    } else {
        available
    }
}

#[cfg(not(windows))]
pub fn free_space(path: &Path) -> u64 {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let Ok(cpath) = CString::new(path.as_os_str().as_bytes()) else {
        return 0;
    };
    unsafe {
        let mut stat: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(cpath.as_ptr(), &mut stat) == 0 {
            stat.f_bavail as u64 * stat.f_frsize as u64
        } else {
            0
        }
    }
}

pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    if bytes == 0 {
        return "0 B".into();
    }
    let mut value = bytes as f64;
    let mut i = 0;
    while value >= 1024.0 && i < UNITS.len() - 1 {
        value /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{}{}", bytes, UNITS[0])
    } else {
        format!("{value:.2} {}", UNITS[i])
    }
}

pub fn now_rfc3339() -> String {
    chrono::Local::now().to_rfc3339()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_illegal_characters() {
        assert_eq!(sanitize_filename("a:b*c?.zip"), "a_b_c_.zip");
        assert_eq!(sanitize_filename("  hello.  "), "hello");
        assert_eq!(sanitize_filename(""), "download");
    }

    #[test]
    fn escapes_reserved_names() {
        assert!(sanitize_filename("CON.txt").starts_with('_'));
        assert!(sanitize_filename("lpt1").starts_with('_'));
    }

    #[test]
    fn truncates_long_names() {
        let long = format!("{}.mp4", "a".repeat(400));
        let out = sanitize_filename(&long);
        assert!(out.len() <= 180);
        assert!(out.ends_with(".mp4"));
    }

    #[test]
    fn parses_content_disposition() {
        assert_eq!(
            parse_content_disposition("attachment; filename=\"report.pdf\""),
            Some("report.pdf".into())
        );
        assert_eq!(
            parse_content_disposition("attachment; filename*=UTF-8''my%20file%20%E2%9C%93.zip"),
            Some("my file \u{2713}.zip".into())
        );
        assert_eq!(parse_content_disposition("inline"), None);
    }

    #[test]
    fn picks_extension_from_url() {
        assert_eq!(
            filename_from_url("https://example.com/files/movie.1080p.mkv?token=1"),
            "movie.1080p.mkv"
        );
        assert_eq!(
            filename_from_url("https://example.com/download/"),
            "example.com-download.bin"
        );
    }

    #[test]
    fn derives_extension_from_mime() {
        assert_eq!(extension_for_mime("video/mp4"), Some("mp4"));
        assert_eq!(extension_for_mime("video/mp4; codecs=avc1"), Some("mp4"));
        assert_eq!(extension_for_mime("AUDIO/MPEG"), Some("mp3"));
        assert_eq!(extension_for_mime("text/plain"), Some("txt"));
        assert_eq!(extension_for_mime("text/html; charset=utf-8"), Some("html"));
    }

    #[test]
    fn replaces_bin_extension_with_mime_extension() {
        assert_eq!(
            apply_mime_extension("videoplayback.bin", Some("video/mp4")),
            "videoplayback.mp4"
        );
        assert_eq!(
            apply_mime_extension("example.com-download", Some("video/webm")),
            "example.com-download.webm"
        );
        assert_eq!(
            apply_mime_extension("movie.mkv", Some("video/mp4")),
            "movie.mkv"
        );
        assert_eq!(apply_mime_extension("weird.bin", None), "weird.bin");
    }

    #[test]
    fn accepts_long_and_uncommon_extensions() {
        assert!(has_usable_extension("archive.tar.zst"));
        assert!(has_usable_extension("video.av1"));
        assert!(has_usable_extension("file.gnumeric"));
        assert!(!has_usable_extension("download.bin"));
        assert!(!has_usable_extension("download"));
        assert_eq!(apply_mime_extension("download", Some("text/html")), "download.html");
    }

    #[test]
    fn categorizes_extensions() {
        assert_eq!(categorize("mp4", &[]), "Videos");
        assert_eq!(categorize("PDF", &[]), "Documents");
        assert_eq!(categorize("weird", &[]), "Other");
        assert_eq!(
            categorize("mp4", &[("My Videos".into(), vec!["mp4".into()])]),
            "My Videos"
        );
    }
}
