//! FDMX desktop shell: Tauri commands, tray, engine events and the browser bridge pipe.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod relay;
mod update;

use fdmx_core::diagnostics;
use fdmx_core::engine::http::RequestContext;
use fdmx_core::engine::site;
use fdmx_core::engine::tools::ToolsStatus;
use fdmx_core::{
    util, AddDownloadRequest, Category, Db, DetectedMedia, Download, Engine, EngineConfig,
    EngineEvent, HistoryEvent, MediaProbe, SchedulerTask, Settings, SystemInfo, TorrentFileEntry,
    VERSION,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_notification::NotificationExt;

const EXTENSION_ID: &str = "lkedaokdnhegebgmpfedkocejfppiffm";
const FIREFOX_ID: &str = "fdmx@fahim.dev";
const HOST_NAME: &str = "com.fdmx.host";
const AUTOSTART_ARG: &str = "--autostart";
const INTEGRATION_AUTO_FLAG: &str = "integration_auto_registered";

#[cfg(windows)]
const PIPE_PATH: &str = r"\\.\pipe\fdmx-ipc";

struct AppState {
    engine: Arc<Engine>,
    exiting: Arc<AtomicBool>,
    relay: Arc<relay::UploadRelay>,
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn headers_vec(headers: Option<HashMap<String, String>>) -> Vec<(String, String)> {
    headers
        .unwrap_or_default()
        .into_iter()
        .filter(|(k, v)| !k.trim().is_empty() && !v.is_empty())
        .collect()
}

#[tauri::command]
fn get_system_info(state: State<AppState>) -> Result<SystemInfo, String> {
    state.engine.info().map_err(err)
}

#[tauri::command]
fn list_downloads(
    state: State<AppState>,
    status: Option<String>,
    category: Option<String>,
) -> Result<Vec<Download>, String> {
    state
        .engine
        .db
        .list_downloads(status.as_deref(), category.as_deref())
        .map_err(err)
}

#[tauri::command]
fn get_download(state: State<AppState>, id: String) -> Result<Option<Download>, String> {
    state.engine.db.get_download(&id).map_err(err)
}

#[tauri::command]
fn add_download(state: State<AppState>, req: AddDownloadRequest) -> Result<Download, String> {
    state.engine.add_download(req).map_err(err)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct TorrentFileChoice {
    name: String,
    size: usize,
    data: String,
}

#[tauri::command]
async fn choose_torrent_file(app: AppHandle) -> Result<Option<TorrentFileChoice>, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .add_filter("Torrent", &["torrent"])
        .pick_file(move |file| {
            let _ = tx.send(file);
        });
    let Some(file) = rx.await.map_err(err)? else {
        return Ok(None);
    };
    let path = file.into_path().map_err(err)?;
    let metadata = tokio::fs::metadata(&path).await.map_err(err)?;
    if metadata.len() > fdmx_core::engine::torrent::MAX_TORRENT_FILE_BYTES as u64 {
        return Err("the torrent file is too large (maximum 16 MB)".into());
    }
    let bytes = tokio::fs::read(&path).await.map_err(err)?;
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("download.torrent")
        .to_string();
    Ok(Some(TorrentFileChoice {
        name,
        size: bytes.len(),
        data: STANDARD.encode(bytes),
    }))
}

#[tauri::command]
fn get_torrent_files(state: State<AppState>, id: String) -> Result<Vec<TorrentFileEntry>, String> {
    state.engine.torrent_files(&id).map_err(err)
}

#[tauri::command]
async fn set_torrent_files(
    state: State<'_, AppState>,
    id: String,
    indices: Vec<usize>,
) -> Result<Download, String> {
    let engine = state.engine.clone();
    engine.set_torrent_files(&id, &indices).await.map_err(err)
}

#[tauri::command]
fn add_download_urls(
    state: State<AppState>,
    urls: Vec<String>,
    directory: Option<String>,
    start_now: Option<bool>,
) -> Result<serde_json::Value, String> {
    let mut added = 0usize;
    let mut errors: Vec<String> = Vec::new();
    for url in urls {
        let req = AddDownloadRequest {
            url,
            directory: directory.clone(),
            start_now,
            ..Default::default()
        };
        match state.engine.add_download(req) {
            Ok(_) => added += 1,
            Err(e) => errors.push(e.to_string()),
        }
    }
    Ok(serde_json::json!({ "added": added, "errors": errors }))
}

#[tauri::command]
fn pause_download(state: State<AppState>, id: String) -> Result<(), String> {
    state.engine.pause(&id).map_err(err)
}

#[tauri::command]
fn resume_download(state: State<AppState>, id: String) -> Result<(), String> {
    state.engine.resume(&id).map_err(err)
}

#[tauri::command]
fn cancel_download(state: State<AppState>, id: String) -> Result<(), String> {
    state.engine.cancel(&id).map_err(err)
}

#[tauri::command]
async fn remove_download(
    state: State<'_, AppState>,
    id: String,
    delete_file: bool,
) -> Result<(), String> {
    let engine = state.engine.clone();
    engine.remove(&id, delete_file).await.map_err(err)
}

#[tauri::command]
fn rename_download(state: State<AppState>, id: String, name: String) -> Result<Download, String> {
    state.engine.rename(&id, &name).map_err(err)
}

#[tauri::command]
fn retry_download(state: State<AppState>, id: String) -> Result<(), String> {
    state.engine.retry(&id).map_err(err)
}

#[tauri::command]
fn pause_all(state: State<AppState>) -> Result<(), String> {
    state.engine.pause_all().map_err(err)
}

#[tauri::command]
fn resume_all(state: State<AppState>) -> Result<(), String> {
    state.engine.resume_all().map_err(err)
}

#[tauri::command]
fn set_download_priority(state: State<AppState>, id: String, priority: i32) -> Result<(), String> {
    state.engine.set_priority(&id, priority).map_err(err)
}

#[tauri::command]
fn set_download_speed_limit(
    state: State<AppState>,
    id: String,
    limit: Option<u64>,
) -> Result<(), String> {
    state.engine.set_speed_limit(&id, limit).map_err(err)
}

#[tauri::command]
fn recheck_integrity(state: State<AppState>, id: String) -> Result<(String, Option<bool>), String> {
    state.engine.recheck(&id).map_err(err)
}

#[tauri::command]
fn get_history(state: State<AppState>, limit: Option<usize>) -> Result<Vec<HistoryEvent>, String> {
    state
        .engine
        .db
        .history(limit.unwrap_or(300).min(5000))
        .map_err(err)
}

#[tauri::command]
fn clear_history(state: State<AppState>) -> Result<(), String> {
    state.engine.db.clear_history().map_err(err)
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> Settings {
    state.engine.settings()
}

fn apply_autostart(app: &AppHandle, enabled: bool) {
    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    if let Err(e) = result {
        eprintln!("failed to update launch-on-startup setting: {e}");
    }
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<AppState>,
    settings: Settings,
) -> Result<Settings, String> {
    let previous = state.engine.settings();
    let saved = state.engine.apply_settings(settings).map_err(err)?;
    if previous.launch_on_startup != saved.launch_on_startup {
        apply_autostart(&app, saved.launch_on_startup);
    }
    let _ = app.get_webview_window("main");
    Ok(saved)
}

async fn pick_folder(app: &AppHandle) -> Result<String, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().pick_folder(move |folder| {
        let _ = tx.send(folder);
    });
    match rx.await {
        Ok(Some(folder)) => folder
            .into_path()
            .map(|p| p.to_string_lossy().to_string())
            .map_err(err),
        _ => Ok(String::new()),
    }
}

#[tauri::command]
async fn choose_directory(app: AppHandle) -> Result<String, String> {
    pick_folder(&app).await
}

#[tauri::command]
fn list_categories(state: State<AppState>) -> Result<Vec<Category>, String> {
    state.engine.db.list_categories().map_err(err)
}

#[tauri::command]
fn save_category(state: State<AppState>, category: Category) -> Result<(), String> {
    state.engine.db.upsert_category(&category).map_err(err)
}

#[tauri::command]
fn delete_category(state: State<AppState>, id: String) -> Result<(), String> {
    state.engine.db.delete_category(&id).map_err(err)
}

#[tauri::command]
fn list_scheduler(state: State<AppState>) -> Result<Vec<SchedulerTask>, String> {
    state.engine.db.list_scheduler().map_err(err)
}

#[tauri::command]
fn save_scheduler(state: State<AppState>, task: SchedulerTask) -> Result<(), String> {
    state.engine.db.upsert_scheduler(&task).map_err(err)
}

#[tauri::command]
fn delete_scheduler(state: State<AppState>, id: String) -> Result<(), String> {
    state.engine.db.delete_scheduler(&id).map_err(err)
}

#[tauri::command]
fn list_detected_media(state: State<AppState>) -> Vec<DetectedMedia> {
    state.engine.detected_media()
}

#[tauri::command]
fn remove_detected_media(state: State<AppState>, url: String) -> Result<(), String> {
    state.engine.remove_detected(&url);
    Ok(())
}

#[tauri::command]
fn clear_detected_media(state: State<AppState>) -> Result<(), String> {
    state.engine.clear_detected();
    Ok(())
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProbeRequest {
    url: String,
    title: Option<String>,
    page: Option<String>,
    headers: Option<HashMap<String, String>>,
    cookies: Option<String>,
    referer: Option<String>,
    user_agent: Option<String>,
    username: Option<String>,
    password: Option<String>,
}

#[tauri::command]
async fn probe_media(state: State<'_, AppState>, req: ProbeRequest) -> Result<MediaProbe, String> {
    let ctx = RequestContext {
        headers: headers_vec(req.headers),
        cookies: req.cookies,
        user_agent: req.user_agent,
        username: req.username,
        password: req.password,
        referer: req.referer,
        ..Default::default()
    };
    state
        .engine
        .probe_media(&req.url, req.title, req.page, ctx)
        .await
        .map_err(err)
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AddMediaRequest {
    url: String,
    variant_id: String,
    kind: String,
    title: Option<String>,
    page_url: Option<String>,
    referer: Option<String>,
    headers: Option<HashMap<String, String>>,
    cookies: Option<String>,
    directory: Option<String>,
    user_agent: Option<String>,
}

#[tauri::command]
fn add_media_download(state: State<AppState>, req: AddMediaRequest) -> Result<Download, String> {
    state
        .engine
        .add_media_download(
            req.url,
            req.variant_id,
            req.kind,
            req.title,
            req.page_url,
            req.directory,
            req.headers,
            req.cookies,
            req.referer,
            req.user_agent,
        )
        .map_err(err)
}

fn local_appdata() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("AppData").join("Local"))
        })
        .unwrap_or_else(|| PathBuf::from("."))
}

fn host_manifest_path() -> PathBuf {
    local_appdata()
        .join("FDMX")
        .join("native")
        .join(format!("{HOST_NAME}.json"))
}

#[cfg(windows)]
fn hidden(command: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    command.creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
fn hidden(_command: &mut std::process::Command) {}

fn registry_host_registered() -> bool {
    let roots = [
        r"HKCU\Software\Google\Chrome\NativeMessagingHosts",
        r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts",
        r"HKCU\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts",
        r"HKCU\Software\Vivaldi\NativeMessagingHosts",
        r"HKCU\Software\Opera Software\NativeMessagingHosts",
        r"HKCU\Software\Mozilla\NativeMessagingHosts",
        r"HKCU\Software\LibreWolf\NativeMessagingHosts",
    ];
    roots.iter().any(|root| {
        let key = format!(r"{root}\{HOST_NAME}");
        let mut cmd = std::process::Command::new("reg.exe");
        cmd.args(["query", &key]);
        hidden(&mut cmd);
        cmd.output().map(|o| o.status.success()).unwrap_or(false)
    })
}

fn nmh_path(app: &AppHandle) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(err)?;
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = exe.parent() {
        candidates.push(dir.join("fdmx-nmh.exe"));
        candidates.push(dir.join("fdmx-nmh"));
        candidates.push(dir.join("resources").join("fdmx-nmh.exe"));
    }
    if let Ok(resources) = app.path().resource_dir() {
        candidates.push(resources.join("fdmx-nmh.exe"));
        candidates.push(resources.join("fdmx-nmh"));
    }
    candidates
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| {
            "The browser bridge (fdmx-nmh.exe) was not found next to the application. Build it with `cargo build -p fdmx-nmh` or reinstall FDMX.".to_string()
        })
}

fn run_nmh(app: &AppHandle, flag: &str) -> Result<serde_json::Value, String> {
    let exe = nmh_path(app)?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg(flag);
    hidden(&mut cmd);
    let output = cmd.output().map_err(err)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "browser bridge failed to {flag}: {}",
            stderr.trim()
        ));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("unexpected browser bridge response: {e}"))
}

fn build_integration_status(state: &AppState) -> serde_json::Value {
    let mut browsers = state.engine.db.list_browsers().unwrap_or_default();
    let labels = [
        ("chrome", "Google Chrome"),
        ("edge", "Microsoft Edge"),
        ("brave", "Brave"),
        ("vivaldi", "Vivaldi"),
        ("opera", "Opera"),
        ("firefox", "Mozilla Firefox"),
        ("librewolf", "LibreWolf"),
    ];
    let registered = registry_host_registered() || host_manifest_path().is_file();
    for (id, label) in labels {
        let exists = browsers.iter().any(|b| b["id"] == id);
        if !exists {
            browsers.push(serde_json::json!({
                "id": id,
                "browser": label,
                "extensionId": if id == "firefox" || id == "librewolf" { FIREFOX_ID } else { EXTENSION_ID },
                "nativeHostRegistered": registered,
                "enabled": true,
                "lastSeen": serde_json::Value::Null,
            }));
        }
    }
    serde_json::json!({
        "browsers": browsers,
        "registered": registered,
        "hostPath": host_manifest_path().to_string_lossy(),
        "extensionId": EXTENSION_ID,
        "firefoxId": FIREFOX_ID,
    })
}

#[tauri::command]
fn integration_status(state: State<AppState>) -> serde_json::Value {
    build_integration_status(&state)
}

fn register_native_host(app: &AppHandle, engine: &Engine) -> Result<(), String> {
    let value = run_nmh(app, "--register")?;
    if let Some(list) = value["browsers"].as_array() {
        for browser in list {
            if let Some(name) = browser.as_str() {
                let _ = engine.db.upsert_browser(name, Some(EXTENSION_ID), true);
            }
        }
    }
    Ok(())
}

fn auto_register_native_host(app: &AppHandle, engine: &Engine) {
    if engine
        .db
        .get_app_flag(INTEGRATION_AUTO_FLAG)
        .unwrap_or(false)
    {
        return;
    }
    match register_native_host(app, engine) {
        Ok(()) => {
            let _ = engine.db.set_app_flag(INTEGRATION_AUTO_FLAG, true);
        }
        Err(e) => {
            eprintln!("failed to auto-register native messaging host: {e}");
        }
    }
}

#[tauri::command]
fn register_browser_integration(
    app: AppHandle,
    state: State<AppState>,
) -> Result<serde_json::Value, String> {
    register_native_host(&app, &state.engine)?;
    Ok(build_integration_status(&state))
}

#[tauri::command]
fn unregister_browser_integration(
    app: AppHandle,
    state: State<AppState>,
) -> Result<serde_json::Value, String> {
    let _ = run_nmh(&app, "--unregister")?;
    if let Ok(mut browsers) = state.engine.db.list_browsers() {
        for browser in browsers.drain(..) {
            if let Some(id) = browser["id"].as_str() {
                let _ = state.engine.db.upsert_browser(id, None, false);
            }
        }
    }
    Ok(build_integration_status(&state))
}

#[tauri::command]
fn ffmpeg_status(state: State<AppState>) -> serde_json::Value {
    match state.engine.ffmpeg() {
        Some(ff) => serde_json::json!({
            "available": true,
            "path": ff.path.to_string_lossy(),
            "version": ff.version,
        }),
        None => serde_json::json!({ "available": false, "path": null, "version": null }),
    }
}

#[tauri::command]
fn tools_status(state: State<AppState>) -> ToolsStatus {
    state.engine.tools_status()
}

#[tauri::command]
fn refresh_tools(state: State<AppState>) -> ToolsStatus {
    state.engine.refresh_tools();
    state.engine.tools_status()
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConvertRequest {
    input: String,
    output: String,
    format: String,
    kind: String,
    bitrate: Option<u32>,
    quality: Option<u8>,
}

#[tauri::command]
async fn convert_media(state: State<'_, AppState>, req: ConvertRequest) -> Result<String, String> {
    state
        .engine
        .convert_file(
            &req.input,
            &req.output,
            &req.format,
            &req.kind,
            req.bitrate,
            req.quality,
        )
        .await
        .map_err(err)
}

#[tauri::command]
async fn merge_media(
    state: State<'_, AppState>,
    video: String,
    audio: String,
    output: String,
) -> Result<String, String> {
    state
        .engine
        .merge_media(&video, &audio, &output)
        .await
        .map_err(err)
}

fn shell_open(path: &Path, reveal: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        if reveal && path.is_file() {
            return tauri_plugin_opener::reveal_item_in_dir(path)
                .map_err(|e| format!("could not reveal {}: {e}", path.display()));
        }
        if path.is_dir() {
            let mut cmd = std::process::Command::new("explorer.exe");
            cmd.arg(path);
            hidden(&mut cmd);
            cmd.spawn().map_err(err)?;
            return Ok(());
        }
        // Opening through the shell uses the same default application that
        // Windows is configured to use for this file type.
        tauri_plugin_opener::open_path(path, None::<&str>).map_err(err)?;
    }
    #[cfg(not(windows))]
    {
        let _ = reveal;
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(err)?;
    }
    Ok(())
}

#[tauri::command]
fn open_path(path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if !path.exists() {
        return Err("path does not exist".into());
    }
    shell_open(&path, false)
}

#[tauri::command]
fn reveal_path(path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if !path.exists() {
        return Err("path does not exist".into());
    }
    shell_open(&path, true)
}

#[tauri::command]
fn delete_path(path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if !path.exists() {
        return Ok(());
    }
    if path.is_dir() {
        std::fs::remove_dir_all(path).map_err(err)
    } else {
        std::fs::remove_file(path).map_err(err)
    }
}

#[tauri::command]
fn disk_free_space(path: String) -> u64 {
    util::free_space(Path::new(&path))
}

#[tauri::command]
fn app_version() -> String {
    VERSION.to_string()
}

#[tauri::command]
fn is_site_page(url: String) -> bool {
    site::is_page_url(&url)
}

#[tauri::command]
async fn check_update() -> Result<update::UpdateInfo, String> {
    update::check().await
}

#[tauri::command]
async fn download_update(info: update::DownloadRequest) -> Result<String, String> {
    update::download(&info).await
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};

    let open = MenuItem::with_id(app, "open", "Open FDMX", true, None::<&str>)?;
    let new_download = MenuItem::with_id(app, "new", "New download…", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause_all", "Pause all", true, None::<&str>)?;
    let resume = MenuItem::with_id(app, "resume_all", "Resume all", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit FDMX", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[&open, &new_download, &sep, &pause, &resume, &sep, &quit],
    )?;

    let mut builder = TrayIconBuilder::with_id("main")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("FAHIM Download Manager")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "new" => {
                show_main(app);
                let _ = app.emit("fdmx://open-add", serde_json::json!({ "url": null }));
            }
            "pause_all" => {
                if let Some(state) = app.try_state::<AppState>() {
                    let _ = state.engine.pause_all();
                }
            }
            "resume_all" => {
                if let Some(state) = app.try_state::<AppState>() {
                    let _ = state.engine.resume_all();
                }
            }
            "quit" => {
                if let Some(state) = app.try_state::<AppState>() {
                    state.exiting.store(true, Ordering::SeqCst);
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

fn start_event_forwarder(app: AppHandle, engine: Arc<Engine>) {
    let mut rx = engine.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(EngineEvent::Progress { batch }) => {
                    let _ = app.emit("fdmx://progress", &batch);
                    if let Some(tray) = app.tray_by_id("main") {
                        let text = if batch.total_speed > 0.0 {
                            format!(
                                "FDMX · {} /s",
                                util::human_bytes(batch.total_speed.max(0.0) as u64)
                            )
                        } else {
                            "FAHIM Download Manager".to_string()
                        };
                        let _ = tray.set_tooltip(Some(text));
                    }
                }
                Ok(EngineEvent::Changed { download }) => {
                    let _ = app.emit("fdmx://changed", &download);
                }
                Ok(EngineEvent::Removed { id }) => {
                    let _ = app.emit("fdmx://removed", serde_json::json!({ "id": id }));
                }
                Ok(EngineEvent::Media { media }) => {
                    let _ = app.emit("fdmx://media", &media);
                }
                Ok(EngineEvent::MediaRemoved { url }) => {
                    let _ = app.emit("fdmx://media-removed", serde_json::json!({ "url": url }));
                }
                Ok(EngineEvent::Notification { kind, title, body }) => {
                    let enabled = engine.settings().notifications.enabled;
                    if enabled {
                        let _ = app
                            .notification()
                            .builder()
                            .title(title.clone())
                            .body(body.clone())
                            .show();
                    }
                    let _ = app.emit(
                        "fdmx://notification",
                        serde_json::json!({ "kind": kind, "title": title, "body": body }),
                    );
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
    });
}

#[cfg(windows)]
fn start_ipc_server(app: AppHandle, engine: Arc<Engine>) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::windows::named_pipe::ServerOptions;

    tauri::async_runtime::spawn(async move {
        loop {
            let server = match ServerOptions::new().create(PIPE_PATH) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("fdmx ipc: cannot create pipe: {e}");
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    continue;
                }
            };
            if let Err(e) = server.connect().await {
                eprintln!("fdmx ipc: connect failed: {e}");
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                continue;
            }
            let engine = engine.clone();
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let mut reader = BufReader::new(server);
                let mut line = String::new();
                if reader.read_line(&mut line).await.is_err() || line.trim().is_empty() {
                    return;
                }
                let message: serde_json::Value =
                    serde_json::from_str(line.trim()).unwrap_or_else(|_| serde_json::json!({}));
                let response = ipc_dispatch(&app, &engine, message).await;
                let mut bytes =
                    serde_json::to_vec(&response).unwrap_or_else(|_| b"{\"ok\":false}".to_vec());
                bytes.push(b'\n');
                let stream = reader.get_mut();
                let _ = stream.write_all(&bytes).await;
                let _ = stream.flush().await;
            });
        }
    });
}

async fn ipc_dispatch(
    app: &AppHandle,
    engine: &Arc<Engine>,
    message: serde_json::Value,
) -> serde_json::Value {
    let kind = message["type"]
        .as_str()
        .or_else(|| message["action"].as_str())
        .unwrap_or("")
        .to_string();
    let result = match kind.as_str() {
        "ping" => Ok(serde_json::json!({
            "ok": true,
            "appRunning": true,
            "version": engine.version(),
            "app": "FDMX",
        })),
        "add_download" | "download" | "add_site" | "add_page" => {
            let mut req: AddDownloadRequest =
                serde_json::from_value(message.clone()).unwrap_or_default();
            if req.url.trim().is_empty() {
                req.url = message["url"].as_str().unwrap_or_default().to_string();
            }
            if matches!(kind.as_str(), "add_site" | "add_page") && req.kind.is_none() {
                req.kind = Some("site".into());
            }
            if req.source_page.is_none() {
                req.source_page = message["pageUrl"].as_str().map(str::to_string);
            }
            req.start_now = Some(true);
            if req.allow_duplicate.is_none() {
                req.allow_duplicate = Some(true);
            }
            let site_page = matches!(kind.as_str(), "add_site" | "add_page")
                || site::is_supported_page(&req.url)
                || req
                    .kind
                    .as_deref()
                    .map(|k| k.eq_ignore_ascii_case("site"))
                    .unwrap_or(false);
            if site_page
                && engine.settings().ask_video_quality
                && req
                    .format
                    .as_deref()
                    .map(str::trim)
                    .unwrap_or("")
                    .is_empty()
            {
                show_main(app);
                let title = req
                    .title
                    .clone()
                    .filter(|t| !t.trim().is_empty())
                    .unwrap_or_else(|| req.url.clone());
                let page_url = req.source_page.clone().or(req.referer.clone());
                let payload = serde_json::json!({
                    "url": req.url.clone(),
                    "title": title.clone(),
                    "pageUrl": page_url,
                    "referer": req.referer.clone(),
                    "cookies": req.cookies.clone(),
                    "userAgent": req.user_agent.clone(),
                    "headers": req.headers.clone(),
                    "directory": req.directory.clone(),
                    "filename": req.filename.clone(),
                    "category": req.category.clone(),
                    "priority": req.priority,
                    "startNow": req.start_now,
                });
                let _ = app.emit("fdmx://choose-quality", payload);
                return serde_json::json!({
                    "ok": true,
                    "appRunning": true,
                    "chooseQuality": true,
                    "pending": true,
                    "title": title,
                });
            }
            req.directory = None;
            let source = req
                .filename_source
                .as_deref()
                .unwrap_or("user")
                .trim()
                .to_ascii_lowercase();
            let supplied = req.filename.clone().filter(|name| !name.trim().is_empty());
            let fallback = supplied
                .clone()
                .or_else(|| {
                    req.title
                        .clone()
                        .filter(|title| !title.trim().is_empty())
                        .map(|title| util::sanitize_filename(&title))
                })
                .unwrap_or_else(|| util::filename_from_url(&req.url));
            let is_post = req
                .method
                .as_deref()
                .is_some_and(|m| m.eq_ignore_ascii_case("POST"));
            let suggested = if source == "browser" && req.verify && !is_post {
                match engine.verify_browser_download(&req).await {
                    Ok(verified) => {
                        engine.log_diagnostic(
                            "browser_add",
                            serde_json::json!({
                                "url": diagnostics::sanitize_url(&req.url),
                                "finalUrl": diagnostics::sanitize_url(&verified.final_url),
                                "filename": verified.filename,
                                "mime": verified.mime_type,
                                "totalBytes": verified.total_bytes,
                                "resumable": verified.resumable,
                                "ok": true,
                            }),
                        );
                        verified.filename
                    }
                    Err(error) => {
                        let message = error.to_string();
                        engine.log_diagnostic(
                            "browser_add",
                            serde_json::json!({
                                "url": diagnostics::sanitize_url(&req.url),
                                "method": "GET",
                                "ok": false,
                                "reason": message,
                            }),
                        );
                        return serde_json::json!({
                            "ok": false,
                            "appRunning": true,
                            "error": message,
                            "keepInBrowser": true,
                        });
                    }
                }
            } else if is_post || (source == "user" && supplied.is_some()) {
                fallback
            } else {
                engine.suggest_filename(&req).await.unwrap_or(fallback)
            };
            req.directory = None;
            req.filename = Some(suggested);
            req.filename_source = Some(if source == "browser" {
                "browser".into()
            } else {
                source
            });
            match engine.add_download(req) {
                Ok(download) => Ok(serde_json::json!({
                    "ok": true,
                    "appRunning": true,
                    "rename": false,
                    "pending": false,
                    "id": download.id,
                    "filename": download.filename,
                })),
                Err(error) => Err(error.to_string()),
            }
        }
        "add_urls" => {
            let urls: Vec<String> = message["urls"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let mut added = 0;
            let mut errors = Vec::new();
            for url in urls {
                let req = AddDownloadRequest {
                    url,
                    start_now: Some(true),
                    allow_duplicate: Some(true),
                    ..Default::default()
                };
                match engine.add_download(req) {
                    Ok(_) => added += 1,
                    Err(e) => errors.push(e.to_string()),
                }
            }
            Ok(serde_json::json!({ "ok": true, "added": added, "errors": errors }))
        }
        "get_status" | "status" => {
            if let Some(id) = message["id"].as_str() {
                match engine.db.get_download(id) {
                    Ok(Some(dl)) => Ok(serde_json::json!({ "ok": true, "download": dl })),
                    Ok(None) => {
                        Ok(serde_json::json!({ "ok": false, "error": "download not found" }))
                    }
                    Err(e) => Err(e.to_string()),
                }
            } else {
                match engine.db.list_downloads(None, None) {
                    Ok(list) => Ok(serde_json::json!({
                        "ok": true,
                        "appRunning": true,
                        "downloads": list,
                        "counts": engine.db.counts().unwrap_or((0, 0, 0, 0, 0)),
                    })),
                    Err(e) => Err(e.to_string()),
                }
            }
        }
        "probe_media" | "probe" => {
            let url = message["url"].as_str().unwrap_or_default().to_string();
            let ctx = RequestContext {
                headers: message["headers"]
                    .as_object()
                    .map(|o| {
                        o.iter()
                            .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
                            .collect()
                    })
                    .unwrap_or_default(),
                cookies: message["cookies"].as_str().map(str::to_string),
                user_agent: message["userAgent"].as_str().map(str::to_string),
                referer: message["referer"].as_str().map(str::to_string),
                ..Default::default()
            };
            engine
                .probe_media(
                    &url,
                    message["title"].as_str().map(str::to_string),
                    message["page"].as_str().map(str::to_string),
                    ctx,
                )
                .await
                .map(|probe| serde_json::json!({ "ok": true, "probe": probe }))
                .map_err(err)
        }
        "add_media" | "add_media_download" => {
            let headers = message["headers"].as_object().map(|o| {
                o.iter()
                    .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
                    .collect::<HashMap<_, _>>()
            });
            let directory = None;
            engine
                .add_media_download(
                    message["url"].as_str().unwrap_or_default().to_string(),
                    message["variantId"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                    message["kind"].as_str().unwrap_or("hls").to_string(),
                    message["title"].as_str().map(str::to_string),
                    message["pageUrl"].as_str().map(str::to_string),
                    directory,
                    headers,
                    message["cookies"].as_str().map(str::to_string),
                    message["referer"].as_str().map(str::to_string),
                    message["userAgent"].as_str().map(str::to_string),
                )
                .map(|dl| serde_json::json!({ "ok": true, "id": dl.id, "filename": dl.filename }))
                .map_err(err)
        }
        "open_app" | "open" => {
            show_main(app);
            Ok(serde_json::json!({ "ok": true }))
        }
        "pause_all" => engine
            .pause_all()
            .map(|_| serde_json::json!({ "ok": true }))
            .map_err(err),
        "resume_all" => engine
            .resume_all()
            .map(|_| serde_json::json!({ "ok": true }))
            .map_err(err),
        "pause" => message["id"]
            .as_str()
            .ok_or_else(|| "missing id".to_string())
            .and_then(|id| engine.pause(id).map_err(err))
            .map(|_| serde_json::json!({ "ok": true })),
        "resume" => message["id"]
            .as_str()
            .ok_or_else(|| "missing id".to_string())
            .and_then(|id| engine.resume(id).map_err(err))
            .map(|_| serde_json::json!({ "ok": true })),
        "cancel" => message["id"]
            .as_str()
            .ok_or_else(|| "missing id".to_string())
            .and_then(|id| engine.cancel(id).map_err(err))
            .map(|_| serde_json::json!({ "ok": true })),
        "begin_upload" => {
            let state = app.state::<AppState>();
            let mut req: fdmx_core::UploadRequest = match serde_json::from_value(message.clone()) {
                Ok(req) => req,
                Err(e) => {
                    return serde_json::json!({
                        "ok": false,
                        "appRunning": true,
                        "error": format!("invalid upload payload: {e}")
                    })
                }
            };
            if req.url.trim().is_empty() {
                req.url = message["url"].as_str().unwrap_or_default().to_string();
            }
            state.relay.begin(req).map_err(err)
        }
        "cancel_upload" => {
            if let Some(id) = message["id"].as_str() {
                app.state::<AppState>().relay.cancel(id);
            }
            Ok(serde_json::json!({ "ok": true }))
        }
        "detected_media" | "media_detected" => {
            let mut media: DetectedMedia = match serde_json::from_value(message.clone()) {
                Ok(m) => m,
                Err(e) => {
                    return serde_json::json!({ "ok": false, "error": format!("invalid media payload: {e}") })
                }
            };
            if media.detected_at.is_empty() {
                media.detected_at = util::now_rfc3339();
            }
            media.browser = media
                .browser
                .or_else(|| message["browser"].as_str().map(str::to_string));
            if let Some(browser) = media.browser.as_deref() {
                let _ = engine.db.upsert_browser(browser, Some(EXTENSION_ID), true);
            }
            engine.add_detected(media);
            Ok(serde_json::json!({ "ok": true }))
        }
        "remove_detected" => {
            if let Some(url) = message["url"].as_str() {
                engine.remove_detected(url);
            }
            Ok(serde_json::json!({ "ok": true }))
        }
        "" => Ok(serde_json::json!({ "ok": false, "error": "missing request type" })),
        other => Ok(serde_json::json!({
            "ok": false,
            "error": format!("unsupported request type: {other}"),
        })),
    };

    match result {
        Ok(value) => value,
        Err(e) => serde_json::json!({ "ok": false, "appRunning": true, "error": e }),
    }
}

#[cfg(not(windows))]
fn start_ipc_server(_app: AppHandle, _engine: Arc<Engine>) {}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            show_main(app);
            if let Some(url) = argv
                .into_iter()
                .skip(1)
                .find(|a| a.starts_with("http://") || a.starts_with("https://"))
            {
                let _ = app.emit("fdmx://open-add", serde_json::json!({ "url": url }));
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![AUTOSTART_ARG]),
        ))
        .setup(|app| {
            let handle = app.handle().clone();
            let launched_on_startup = std::env::args().any(|arg| arg == AUTOSTART_ARG);
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let db = Arc::new(Db::open(&data_dir.join("fdmx.db"))?);
            let engine = Engine::new(
                db,
                EngineConfig {
                    version: VERSION.to_string(),
                    exe_dir: std::env::current_exe()
                        .ok()
                        .and_then(|p| p.parent().map(Path::to_path_buf)),
                },
            )?;
            let exiting = Arc::new(AtomicBool::new(false));
            let relay = relay::UploadRelay::start(engine.clone())?;

            let window = app
                .get_webview_window("main")
                .ok_or_else(|| "main window was not created".to_string())?;
            {
                let event_window = window.clone();
                let exiting = exiting.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        let minimize = event_window
                            .app_handle()
                            .try_state::<AppState>()
                            .map(|s| s.engine.settings().minimize_to_tray)
                            .unwrap_or(false);
                        if minimize && !exiting.load(Ordering::SeqCst) {
                            api.prevent_close();
                            let _ = event_window.hide();
                        }
                    }
                });
            }

            app.manage(AppState {
                engine: engine.clone(),
                exiting,
                relay,
            });

            start_event_forwarder(handle.clone(), engine.clone());
            let engine_for_start = engine.clone();
            tauri::async_runtime::spawn(async move {
                engine_for_start.start();
            });
            start_ipc_server(handle.clone(), engine.clone());
            auto_register_native_host(&handle, &engine);
            build_tray(&handle)?;

            let settings = engine.settings();
            apply_autostart(&handle, settings.launch_on_startup);
            if launched_on_startup || settings.startup_behavior == "tray" {
                let _ = window.hide();
            } else {
                let _ = window.show();
                let _ = window.set_focus();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_system_info,
            list_downloads,
            get_download,
            add_download,
            add_download_urls,
            choose_torrent_file,
            get_torrent_files,
            set_torrent_files,
            pause_download,
            resume_download,
            cancel_download,
            remove_download,
            rename_download,
            retry_download,
            pause_all,
            resume_all,
            set_download_priority,
            set_download_speed_limit,
            recheck_integrity,
            get_history,
            clear_history,
            get_settings,
            save_settings,
            choose_directory,
            list_categories,
            save_category,
            delete_category,
            list_scheduler,
            save_scheduler,
            delete_scheduler,
            list_detected_media,
            remove_detected_media,
            clear_detected_media,
            probe_media,
            add_media_download,
            integration_status,
            register_browser_integration,
            unregister_browser_integration,
            ffmpeg_status,
            tools_status,
            refresh_tools,
            convert_media,
            merge_media,
            open_path,
            reveal_path,
            delete_path,
            disk_free_space,
            app_version,
            is_site_page,
            check_update,
            download_update,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start FDMX");
}
