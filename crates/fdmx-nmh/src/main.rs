//! FDMX Native Messaging host.
//!
//! Speaks Chrome/Firefox native messaging on stdio and forwards requests to the
//! running desktop application over a local named pipe. Also acts as the
//! browser-integration installer (`--register` / `--unregister`).

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::PathBuf;

const HOST_NAME: &str = "com.fdmx.host";
/// Stable extension ID derived from the public key pinned in the extension
/// manifest ("key"). Chromium-based browsers derive the same ID.
pub const EXTENSION_ID: &str = "lkedaokdnhegebgmpfedkocejfppiffm";
pub const FIREFOX_ADDON_ID: &str = "fdmx@fahim.dev";

#[cfg(windows)]
const PIPE_PATH: &str = r"\\.\pipe\fdmx-ipc";

const BROWSER_REGISTRY_ROOTS: &[(&str, &str)] = &[
    (
        "chrome",
        r"HKCU\Software\Google\Chrome\NativeMessagingHosts",
    ),
    ("edge", r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts"),
    (
        "brave",
        r"HKCU\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts",
    ),
    ("vivaldi", r"HKCU\Software\Vivaldi\NativeMessagingHosts"),
    (
        "opera",
        r"HKCU\Software\Opera Software\NativeMessagingHosts",
    ),
    ("firefox", r"HKCU\Software\Mozilla\NativeMessagingHosts"),
    ("librewolf", r"HKCU\Software\LibreWolf\NativeMessagingHosts"),
    (
        "chrome-beta",
        r"HKCU\Software\Google\Chrome Beta\NativeMessagingHosts",
    ),
    (
        "edge-beta",
        r"HKCU\Software\Microsoft\Edge Beta\NativeMessagingHosts",
    ),
];

fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("AppData").join("Local"))
        })
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("FDMX").join("native")
}

fn host_exe() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("fdmx-nmh.exe"))
}

fn chromium_manifest(exe: &PathBuf) -> Value {
    json!({
        "name": HOST_NAME,
        "description": "FAHIM Download Manager browser bridge",
        "path": exe.to_string_lossy(),
        "type": "stdio",
        "allowed_origins": [
            format!("chrome-extension://{EXTENSION_ID}/")
        ]
    })
}

fn firefox_manifest(exe: &PathBuf) -> Value {
    json!({
        "name": HOST_NAME,
        "description": "FAHIM Download Manager browser bridge",
        "path": exe.to_string_lossy(),
        "type": "stdio",
        "allowed_extensions": [FIREFOX_ADDON_ID]
    })
}

#[cfg(windows)]
fn run_reg(args: &[&str]) -> bool {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new("reg.exe");
    cmd.args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(0x0800_0000);
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

fn register() -> Result<Value, String> {
    let dir = app_data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let exe = host_exe();
    let chrome_path = dir.join("com.fdmx.host.json");
    let firefox_path = dir.join("com.fdmx.host.firefox.json");
    let chrome_json =
        serde_json::to_string_pretty(&chromium_manifest(&exe)).map_err(|e| e.to_string())?;
    let firefox_json =
        serde_json::to_string_pretty(&firefox_manifest(&exe)).map_err(|e| e.to_string())?;
    std::fs::write(&chrome_path, &chrome_json).map_err(|e| e.to_string())?;
    std::fs::write(&firefox_path, &firefox_json).map_err(|e| e.to_string())?;

    // Firefox also discovers manifests in the per-user profile directory.
    if let Some(appdata) = std::env::var_os("APPDATA") {
        for folder in ["Mozilla", "librewolf"] {
            let target = PathBuf::from(&appdata)
                .join(folder)
                .join("NativeMessagingHosts");
            if std::fs::create_dir_all(&target).is_ok() {
                let _ = std::fs::write(target.join("com.fdmx.host.json"), &firefox_json);
            }
        }
    }

    let mut registered: Vec<String> = Vec::new();
    #[cfg(windows)]
    {
        for (browser, root) in BROWSER_REGISTRY_ROOTS {
            let key = format!(r"{root}\{HOST_NAME}");
            let manifest = if *browser == "firefox" || *browser == "librewolf" {
                &firefox_path
            } else {
                &chrome_path
            };
            let ok = run_reg(&[
                "add",
                &key,
                "/ve",
                "/t",
                "REG_SZ",
                "/d",
                &manifest.to_string_lossy(),
                "/f",
            ]);
            if ok {
                registered.push((*browser).to_string());
            }
        }
    }
    #[cfg(not(windows))]
    {
        registered.push("unsupported-platform".into());
    }

    Ok(json!({
        "ok": true,
        "host": HOST_NAME,
        "exe": exe.to_string_lossy(),
        "extensionId": EXTENSION_ID,
        "firefoxId": FIREFOX_ADDON_ID,
        "manifests": [chrome_path.to_string_lossy(), firefox_path.to_string_lossy()],
        "browsers": registered
    }))
}

fn unregister() -> Result<Value, String> {
    let dir = app_data_dir();
    #[cfg(windows)]
    {
        for (_, root) in BROWSER_REGISTRY_ROOTS {
            let key = format!(r"{root}\{HOST_NAME}");
            let _ = run_reg(&["delete", &key, "/f"]);
        }
    }
    let _ = std::fs::remove_file(dir.join("com.fdmx.host.json"));
    let _ = std::fs::remove_file(dir.join("com.fdmx.host.firefox.json"));
    if let Some(appdata) = std::env::var_os("APPDATA") {
        for folder in ["Mozilla", "librewolf"] {
            let path = PathBuf::from(&appdata)
                .join(folder)
                .join("NativeMessagingHosts")
                .join("com.fdmx.host.json");
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(json!({ "ok": true }))
}

#[cfg(windows)]
fn should_autolaunch(kind: &str) -> bool {
    matches!(
        kind,
        "open_app"
            | "open"
            | "add_download"
            | "download"
            | "add_site"
            | "add_page"
            | "probe_media"
            | "probe"
            | "add_media"
            | "add_media_download"
            | "begin_upload"
            | "add_urls"
    )
}

#[cfg(windows)]
fn launch_desktop(kind: &str) {
    use std::os::windows::process::CommandExt;
    use std::time::{Duration, SystemTime};
    let Ok(current) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = current.parent() else {
        return;
    };
    let exe = dir.join("fdmx-desktop.exe");
    if !exe.is_file() {
        return;
    }
    let lock_dir = app_data_dir();
    let _ = std::fs::create_dir_all(&lock_dir);
    let lock_path = lock_dir.join("desktop-launch.lock");
    if let Ok(meta) = std::fs::metadata(&lock_path) {
        let age = meta
            .modified()
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .unwrap_or(Duration::from_secs(3600));
        if age < Duration::from_secs(10) {
            return;
        }
        let _ = std::fs::remove_file(&lock_path);
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_path)
    {
        Ok(_) => {}
        Err(_) => return,
    }
    let mut cmd = std::process::Command::new(&exe);
    if kind != "open_app" {
        cmd.arg("--autostart");
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd.creation_flags(0x0800_0000 | 0x0100_0000 | 0x0000_0200);
    let mut spawned = cmd.spawn();
    if spawned.is_err() {
        let mut fallback = std::process::Command::new(&exe);
        if kind != "open_app" {
            fallback.arg("--autostart");
        }
        fallback
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        fallback.creation_flags(0x0800_0000 | 0x0000_0200);
        spawned = fallback.spawn();
    }
    if spawned.is_err() {
        let _ = std::fs::remove_file(&lock_path);
    }
}

#[cfg(windows)]
fn try_pipe(message: &Value) -> Option<Value> {
    for attempt in 0..5 {
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(PIPE_PATH)
        {
            Ok(mut file) => {
                let line = format!("{}\n", message);
                if file.write_all(line.as_bytes()).is_err() {
                    return Some(
                        json!({ "ok": false, "appRunning": false, "error": "could not write to FDMX" }),
                    );
                }
                let mut reader = std::io::BufReader::new(file);
                let mut response = String::new();
                return Some(
                    match std::io::BufRead::read_line(&mut reader, &mut response) {
                        Ok(0) => {
                            json!({ "ok": false, "appRunning": false, "error": "FDMX closed the connection" })
                        }
                        Ok(_) => serde_json::from_str(&response).unwrap_or_else(
                            |_| json!({ "ok": false, "error": "invalid response from FDMX" }),
                        ),
                        Err(e) => {
                            json!({ "ok": false, "appRunning": false, "error": format!("pipe error: {e}") })
                        }
                    },
                );
            }
            Err(_) => {
                if attempt < 4 {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            }
        }
    }
    None
}

#[cfg(windows)]
fn forward_to_app(message: &Value) -> Value {
    if message["type"].as_str() == Some("diagnostic") {
        return handle_diagnostic(message);
    }
    if let Some(response) = try_pipe(message) {
        return response;
    }
    let kind = message["type"].as_str().unwrap_or("");
    if !should_autolaunch(kind) {
        return json!({
            "ok": false,
            "appRunning": false,
            "error": "FAHIM Download Manager is not running"
        });
    }
    launch_desktop(kind);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    loop {
        if let Some(response) = try_pipe(message) {
            return response;
        }
        if std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
    json!({
        "ok": false,
        "appRunning": false,
        "error": "FAHIM Download Manager could not be started"
    })
}

#[cfg(not(windows))]
fn forward_to_app(_message: &Value) -> Value {
    json!({
        "ok": false,
        "appRunning": false,
        "error": "the FDMX browser bridge currently supports Windows only"
    })
}

fn sanitize_url(raw: &str) -> String {
    let trimmed = raw.trim();
    let end = trimmed.find(['?', '#']).unwrap_or(trimmed.len());
    trimmed[..end].to_string()
}

fn sanitize_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    loop {
        let next = ["http://", "https://"]
            .iter()
            .filter_map(|prefix| rest.find(prefix))
            .min();
        let Some(pos) = next else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let end = tail
            .find(|c: char| {
                c.is_whitespace()
                    || matches!(c, '"' | '\'' | ')' | '(' | '<' | '>' | '\\' | '[' | ']')
            })
            .unwrap_or(tail.len());
        out.push_str(&sanitize_url(&tail[..end]));
        rest = &tail[end..];
    }
    out
}

fn sanitize_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (key, item) in map {
                let lower = key.to_ascii_lowercase();
                if matches!(
                    lower.as_str(),
                    "cookie"
                        | "cookies"
                        | "headers"
                        | "authorization"
                        | "body"
                        | "postbody"
                        | "password"
                        | "token"
                ) {
                    continue;
                }
                out.insert(key.clone(), sanitize_value(item));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(sanitize_value).collect()),
        Value::String(text) => {
            let sanitized = sanitize_text(text);
            if sanitized.chars().count() > 500 {
                Value::String(sanitized.chars().take(500).collect())
            } else {
                Value::String(sanitized)
            }
        }
        other => other.clone(),
    }
}

fn write_diagnostic(component: &str, event: &str, at: Option<&str>, data: Value) -> Value {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let path = if std::env::var_os("LOCALAPPDATA").is_some() {
        base.join("FDMX").join("diagnostics.log")
    } else {
        base.join("fdmx-diagnostics.log")
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let line = json!({
        "at": at.map(str::to_string).unwrap_or_else(|| format!("{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0))),
        "component": component,
        "event": event,
        "data": sanitize_value(&data),
    });
    let ok = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut file| writeln!(file, "{}", line))
        .is_ok();
    json!({ "ok": ok })
}

#[cfg(windows)]
fn handle_diagnostic(message: &Value) -> Value {
    write_diagnostic(
        "native-host",
        message["event"].as_str().unwrap_or("event"),
        message["at"].as_str(),
        message["data"].clone(),
    )
}

#[cfg(not(windows))]
fn handle_diagnostic(message: &Value) -> Value {
    write_diagnostic(
        "native-host",
        message["event"].as_str().unwrap_or("event"),
        message["at"].as_str(),
        message["data"].clone(),
    )
}

fn request_diagnostic(message: &Value) -> Value {
    let sanitize_opt = |key: &str| {
        message[key]
            .as_str()
            .map(sanitize_url)
            .map(Value::String)
            .unwrap_or(Value::Null)
    };
    json!({
        "type": message["type"].as_str().unwrap_or(""),
        "url": sanitize_opt("url"),
        "finalUrl": sanitize_opt("finalUrl"),
        "pageUrl": sanitize_opt("pageUrl"),
        "referer": sanitize_opt("referer"),
        "method": message["method"].as_str().unwrap_or("GET"),
        "filenameSource": message["filenameSource"].as_str().unwrap_or(""),
        "verify": message["verify"].as_bool().unwrap_or(false),
        "hasCookies": message["cookies"].as_str().is_some_and(|v| !v.is_empty()),
        "hasBody": message["body"].as_str().is_some_and(|v| !v.is_empty()),
        "hasHeaders": message["headers"].as_object().is_some_and(|m| !m.is_empty()),
    })
}

fn response_diagnostic(response: &Value) -> Value {
    json!({
        "ok": response["ok"].as_bool().unwrap_or(false),
        "appRunning": response["appRunning"].as_bool(),
        "pending": response["pending"].as_bool(),
        "browserFallback": response["browserFallback"].as_bool(),
        "error": response["error"].as_str(),
    })
}

fn read_exact_or_eof<R: Read>(reader: &mut R, buf: &mut [u8]) -> std::io::Result<bool> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => return Ok(false),
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

fn run_stdio() -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let mut reader = std::io::BufReader::new(stdin.lock());
    let mut stdout = std::io::stdout().lock();
    loop {
        let mut len_buf = [0u8; 4];
        if !read_exact_or_eof(&mut reader, &mut len_buf)? {
            break;
        }
        let len = u32::from_le_bytes(len_buf) as usize;
        if len == 0 || len > 16 * 1024 * 1024 {
            break;
        }
        let mut payload = vec![0u8; len];
        if !read_exact_or_eof(&mut reader, &mut payload)? {
            break;
        }
        let message: Value = match serde_json::from_slice(&payload) {
            Ok(v) => v,
            Err(_) => json!({ "type": "unknown" }),
        };
        let diagnostics = message["diagnostics"].as_bool().unwrap_or(false);
        if diagnostics {
            write_diagnostic("native-host", "request", None, request_diagnostic(&message));
        }
        let response = forward_to_app(&message);
        if diagnostics {
            write_diagnostic(
                "native-host",
                "response",
                None,
                response_diagnostic(&response),
            );
        }
        let bytes = serde_json::to_vec(&response).unwrap_or_else(|_| b"{}".to_vec());
        stdout.write_all(&(bytes.len() as u32).to_le_bytes())?;
        stdout.write_all(&bytes)?;
        stdout.flush()?;
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("--register") | Some("--install") => match register() {
            Ok(value) => println!("{}", value),
            Err(e) => {
                eprintln!("registration failed: {e}");
                std::process::exit(1);
            }
        },
        Some("--unregister") => match unregister() {
            Ok(value) => println!("{}", value),
            Err(e) => {
                eprintln!("unregistration failed: {e}");
                std::process::exit(1);
            }
        },
        Some("--print-manifest") => {
            println!(
                "{}",
                serde_json::to_string_pretty(&chromium_manifest(&host_exe())).unwrap_or_default()
            );
        }
        _ => {
            if let Err(e) = run_stdio() {
                eprintln!("native messaging host error: {e}");
                std::process::exit(1);
            }
        }
    }
}
