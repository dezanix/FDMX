use fdmx_core::engine::manager::UploadReservation;
use fdmx_core::{Engine, UploadRequest};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

struct UploadSession {
    reservation: Mutex<Option<UploadReservation>>,
    cancelled: AtomicBool,
    started: AtomicBool,
}

pub struct UploadRelay {
    engine: Arc<Engine>,
    token: String,
    port: u16,
    sessions: Mutex<HashMap<String, Arc<UploadSession>>>,
}

impl UploadRelay {
    pub fn start(engine: Arc<Engine>) -> std::io::Result<Arc<Self>> {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let relay = Arc::new(Self {
            engine,
            token: uuid::Uuid::new_v4().to_string(),
            port,
            sessions: Mutex::new(HashMap::new()),
        });
        let runner = relay.clone();
        tauri::async_runtime::spawn(async move {
            if let Ok(listener) = TcpListener::from_std(listener) {
                runner.accept_loop(listener).await;
            }
        });
        Ok(relay)
    }

    pub fn begin(&self, req: UploadRequest) -> fdmx_core::Result<Value> {
        let reservation = self.engine.reserve_upload(req)?;
        let id = reservation.download.id.clone();
        let filename = reservation.download.filename.clone();
        let total = reservation.download.total_bytes;
        let session = Arc::new(UploadSession {
            reservation: Mutex::new(Some(reservation)),
            cancelled: AtomicBool::new(false),
            started: AtomicBool::new(false),
        });
        self.sessions
            .lock()
            .map_err(|_| fdmx_core::Error::Message("upload relay lock failed".into()))?
            .insert(id.clone(), session);
        let upload_url = format!(
            "http://127.0.0.1:{}/upload/{}?token={}",
            self.port, id, self.token
        );
        Ok(json!({
            "ok": true,
            "appRunning": true,
            "uploadId": id,
            "uploadUrl": upload_url,
            "filename": filename,
            "totalBytes": total,
        }))
    }

    pub fn cancel(&self, id: &str) {
        let session = self.sessions.lock().ok().and_then(|mut map| map.remove(id));
        if let Some(session) = session {
            session.cancelled.store(true, Ordering::SeqCst);
            let reservation = session.reservation.lock().ok().and_then(|mut g| g.take());
            if let Some(reservation) = reservation {
                let _ = std::fs::remove_file(&reservation.temp_path);
            }
        }
    }

    async fn accept_loop(self: Arc<Self>, listener: TcpListener) {
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    let relay = self.clone();
                    tokio::spawn(async move {
                        relay.handle_connection(stream).await;
                    });
                }
                Err(e) => {
                    eprintln!("fdmx upload relay accept failed: {e}");
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            }
        }
    }

    async fn handle_connection(self: Arc<Self>, stream: TcpStream) {
        let _ = stream.set_nodelay(true);
        let (read_half, mut write_half) = stream.into_split();
        let mut reader = BufReader::new(read_half);
        let mut request_line = String::new();
        let read_result =
            tokio::time::timeout(Duration::from_secs(30), reader.read_line(&mut request_line))
                .await;
        let request_line = match read_result {
            Ok(Ok(_)) => request_line,
            _ => return,
        };
        let mut parts = request_line.split_whitespace();
        let method = parts.next().unwrap_or("").to_string();
        let target = parts.next().unwrap_or("").to_string();
        let mut headers: HashMap<String, String> = HashMap::new();
        loop {
            let mut line = String::new();
            let read =
                tokio::time::timeout(Duration::from_secs(20), reader.read_line(&mut line)).await;
            match read {
                Ok(Ok(0)) => break,
                Ok(Ok(_)) => {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        break;
                    }
                    if let Some((name, value)) = trimmed.split_once(':') {
                        headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
                    }
                    if headers.len() > 128 {
                        return;
                    }
                }
                _ => return,
            }
        }
        let origin = headers
            .get("origin")
            .cloned()
            .unwrap_or_else(|| "*".to_string());
        let private = headers
            .get("access-control-request-private-network")
            .map(|v| v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        if method == "OPTIONS" {
            let mut extra_headers = Vec::new();
            if let Some(requested) = headers.get("access-control-request-headers") {
                extra_headers.push((
                    "Access-Control-Allow-Headers".to_string(),
                    requested.clone(),
                ));
            } else {
                extra_headers.push((
                    "Access-Control-Allow-Headers".to_string(),
                    "Content-Type, X-FDMX-Token".to_string(),
                ));
            }
            write_response(
                &mut write_half,
                204,
                "No Content",
                &origin,
                private,
                Some(extra_headers),
                None,
            )
            .await;
            return;
        }

        if method != "PUT" {
            write_error(
                &mut write_half,
                405,
                "Method Not Allowed",
                &origin,
                private,
                "PUT required",
            )
            .await;
            return;
        }

        let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
        let id = match path.strip_prefix("/upload/") {
            Some(id) if !id.is_empty() && !id.contains('/') => id,
            _ => {
                write_error(
                    &mut write_half,
                    404,
                    "Not Found",
                    &origin,
                    private,
                    "unknown upload path",
                )
                .await;
                return;
            }
        };
        let query_token = query
            .split('&')
            .find_map(|part| part.strip_prefix("token="))
            .unwrap_or("");
        let token = headers
            .get("x-fdmx-token")
            .map(|s| s.as_str())
            .unwrap_or(query_token);
        if token != self.token {
            write_error(
                &mut write_half,
                403,
                "Forbidden",
                &origin,
                private,
                "invalid upload token",
            )
            .await;
            return;
        }
        let content_length = match headers
            .get("content-length")
            .and_then(|v| v.trim().parse::<u64>().ok())
        {
            Some(len) => len,
            None => {
                write_error(
                    &mut write_half,
                    411,
                    "Length Required",
                    &origin,
                    private,
                    "Content-Length is required",
                )
                .await;
                return;
            }
        };
        let session = match self
            .sessions
            .lock()
            .ok()
            .and_then(|map| map.get(id).cloned())
        {
            Some(session) => session,
            None => {
                write_error(
                    &mut write_half,
                    404,
                    "Not Found",
                    &origin,
                    private,
                    "upload session not found",
                )
                .await;
                return;
            }
        };
        if session.started.swap(true, Ordering::SeqCst) {
            write_error(
                &mut write_half,
                409,
                "Conflict",
                &origin,
                private,
                "upload already in progress",
            )
            .await;
            return;
        }
        let reservation = match session.reservation.lock().ok().and_then(|mut g| g.take()) {
            Some(reservation) => reservation,
            None => {
                write_error(
                    &mut write_half,
                    409,
                    "Conflict",
                    &origin,
                    private,
                    "upload was cancelled",
                )
                .await;
                return;
            }
        };
        let result = self
            .receive_upload(
                &mut reader,
                &mut write_half,
                &session,
                reservation,
                content_length,
                &origin,
                private,
            )
            .await;
        if let Err(message) = result {
            if let Ok(mut map) = self.sessions.lock() {
                map.remove(id);
            }
            write_error(
                &mut write_half,
                400,
                "Bad Request",
                &origin,
                private,
                &message,
            )
            .await;
        }
    }

    async fn receive_upload(
        &self,
        reader: &mut BufReader<tokio::net::tcp::OwnedReadHalf>,
        write_half: &mut tokio::net::tcp::OwnedWriteHalf,
        session: &UploadSession,
        reservation: UploadReservation,
        content_length: u64,
        origin: &str,
        private: bool,
    ) -> Result<(), String> {
        let temp_path = reservation.temp_path.clone();
        let id = reservation.download.id.clone();
        let open = tokio::fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&temp_path)
            .await
            .map_err(|e| format!("cannot open upload target: {e}"));
        let mut file = match open {
            Ok(file) => file,
            Err(e) => {
                let _ = std::fs::remove_file(&temp_path);
                return Err(e);
            }
        };
        let mut remaining = content_length;
        let mut buffer = vec![0u8; 64 * 1024];
        while remaining > 0 {
            if session.cancelled.load(Ordering::SeqCst) {
                drop(file);
                let _ = std::fs::remove_file(&temp_path);
                let _ = write_error(
                    write_half,
                    499,
                    "Cancelled",
                    origin,
                    private,
                    "upload cancelled",
                )
                .await;
                return Ok(());
            }
            let want = remaining.min(buffer.len() as u64) as usize;
            let n = match tokio::time::timeout(
                Duration::from_secs(60),
                reader.read(&mut buffer[..want]),
            )
            .await
            {
                Ok(Ok(0)) => {
                    drop(file);
                    let _ = std::fs::remove_file(&temp_path);
                    if let Ok(mut map) = self.sessions.lock() {
                        map.remove(&id);
                    }
                    let _ = write_error(
                        write_half,
                        400,
                        "Bad Request",
                        origin,
                        private,
                        "upload ended early",
                    )
                    .await;
                    return Ok(());
                }
                Ok(Ok(n)) => n,
                Ok(Err(e)) => {
                    drop(file);
                    let _ = std::fs::remove_file(&temp_path);
                    return Err(format!("upload read failed: {e}"));
                }
                Err(_) => {
                    drop(file);
                    let _ = std::fs::remove_file(&temp_path);
                    return Err("upload timed out".into());
                }
            };
            if let Err(e) = file.write_all(&buffer[..n]).await {
                drop(file);
                let _ = std::fs::remove_file(&temp_path);
                return Err(format!("upload write failed: {e}"));
            }
            remaining -= n as u64;
        }
        if let Err(e) = file.flush().await {
            drop(file);
            let _ = std::fs::remove_file(&temp_path);
            return Err(format!("upload flush failed: {e}"));
        }
        drop(file);
        if session.cancelled.load(Ordering::SeqCst) {
            let _ = std::fs::remove_file(&temp_path);
            let _ = write_error(
                write_half,
                499,
                "Cancelled",
                origin,
                private,
                "upload cancelled",
            )
            .await;
            return Ok(());
        }
        let engine = self.engine.clone();
        let finish = tokio::task::spawn_blocking(move || engine.finish_upload(reservation)).await;
        let download = match finish {
            Ok(Ok(dl)) => dl,
            Ok(Err(e)) => {
                let _ = std::fs::remove_file(&temp_path);
                return Err(format!("could not finalize upload: {e}"));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&temp_path);
                return Err(format!("could not finalize upload: {e}"));
            }
        };
        if let Ok(mut map) = self.sessions.lock() {
            map.remove(&id);
        }
        let body = json!({
            "ok": true,
            "id": download.id,
            "filename": download.filename,
            "totalBytes": download.total_bytes,
        });
        write_response(write_half, 200, "OK", origin, private, None, Some(&body)).await;
        Ok(())
    }
}

async fn write_error(
    stream: &mut tokio::net::tcp::OwnedWriteHalf,
    status: u16,
    reason: &str,
    origin: &str,
    private: bool,
    message: &str,
) {
    let body = json!({ "ok": false, "error": message });
    write_response(stream, status, reason, origin, private, None, Some(&body)).await;
}

async fn write_response(
    stream: &mut tokio::net::tcp::OwnedWriteHalf,
    status: u16,
    reason: &str,
    origin: &str,
    private: bool,
    extra_headers: Option<Vec<(String, String)>>,
    body: Option<&Value>,
) {
    let payload = body
        .and_then(|v| serde_json::to_vec(v).ok())
        .unwrap_or_default();
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\nAccess-Control-Allow-Origin: {origin}\r\nAccess-Control-Allow-Methods: PUT, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type, X-FDMX-Token\r\nVary: Origin\r\n",
        payload.len()
    );
    if private {
        head.push_str("Access-Control-Allow-Private-Network: true\r\n");
    }
    if body.is_some() {
        head.push_str("Content-Type: application/json\r\n");
    }
    if let Some(extra) = extra_headers {
        for (name, value) in extra {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes()).await;
    if !payload.is_empty() {
        let _ = stream.write_all(&payload).await;
    }
    let _ = stream.flush().await;
}
