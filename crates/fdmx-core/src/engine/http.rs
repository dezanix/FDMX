use crate::error::{Error, Result};
use crate::models::Download;
use futures_util::StreamExt;
use reqwest::header::{
    ACCEPT_ENCODING, AUTHORIZATION, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE,
    CONTENT_TYPE, COOKIE, ETAG, LAST_MODIFIED, RANGE, REFERER, USER_AGENT,
};
use reqwest::{Client, Response};
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Default)]
pub struct RequestContext {
    pub headers: Vec<(String, String)>,
    pub cookies: Option<String>,
    pub user_agent: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub referer: Option<String>,
    pub method: Option<String>,
    pub body: Option<String>,
    pub content_type: Option<String>,
}

impl RequestContext {
    pub fn from_download(dl: &Download, default_ua: &str) -> Self {
        let meta = dl.meta.as_ref();
        let headers = meta
            .and_then(|m| m.get("headers"))
            .and_then(|h| serde_json::from_value::<Vec<(String, String)>>(h.clone()).ok())
            .unwrap_or_default();
        let cookies = meta
            .and_then(|m| m.get("cookiesEnc"))
            .and_then(|v| v.as_str())
            .and_then(crate::secret::unprotect);
        let password = meta
            .and_then(|m| m.get("passwordEnc"))
            .and_then(|v| v.as_str())
            .and_then(crate::secret::unprotect);
        let username = meta
            .and_then(|m| m.get("username"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let user_agent = meta
            .and_then(|m| m.get("userAgent"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| Some(default_ua.to_string()));
        let referer = meta
            .and_then(|m| m.get("referer"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let method = meta
            .and_then(|m| m.get("method"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let body = meta
            .and_then(|m| m.get("postBodyEnc"))
            .and_then(|v| v.as_str())
            .and_then(crate::secret::unprotect);
        let content_type = meta
            .and_then(|m| m.get("contentType"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        Self {
            headers,
            cookies,
            user_agent,
            username,
            password,
            referer,
            method,
            body,
            content_type,
        }
    }
}

pub fn build_client(proxy: &str, timeout_secs: u64) -> Result<Client> {
    let mut builder = Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(timeout_secs.max(5)))
        .redirect(reqwest::redirect::Policy::limited(10))
        .pool_max_idle_per_host(16)
        .tcp_keepalive(Duration::from_secs(30));
    if !proxy.trim().is_empty() {
        let proxy = reqwest::Proxy::all(proxy.trim())
            .map_err(|e| Error::Message(format!("invalid proxy: {e}")))?;
        builder = builder.proxy(proxy);
    }
    builder.build().map_err(Error::from)
}

fn apply_ctx(
    mut req: reqwest::RequestBuilder,
    ctx: &RequestContext,
    default_ua: &str,
) -> reqwest::RequestBuilder {
    let ua = ctx.user_agent.as_deref().unwrap_or(default_ua);
    req = req.header(USER_AGENT, ua);
    for (k, v) in &ctx.headers {
        let lower = k.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "host" | "content-length" | "connection" | "transfer-encoding"
        ) {
            continue;
        }
        req = req.header(k.as_str(), v.as_str());
    }
    if let Some(cookies) = &ctx.cookies {
        req = req.header(COOKIE, cookies);
    }
    if let Some(referer) = &ctx.referer {
        req = req.header(REFERER, referer);
    }
    if let (Some(user), Some(pass)) = (&ctx.username, &ctx.password) {
        req = req.basic_auth(user, Some(pass));
    } else if let Some(token) = ctx.headers.iter().find_map(|(k, v)| {
        if k.eq_ignore_ascii_case("authorization") {
            Some(v.clone())
        } else {
            None
        }
    }) {
        req = req.header(AUTHORIZATION, token);
    }
    req
}

pub fn request(
    client: &Client,
    url: &str,
    ctx: &RequestContext,
    default_ua: &str,
) -> reqwest::RequestBuilder {
    apply_ctx(client.get(url), ctx, default_ua)
}

pub fn send_post(
    client: &Client,
    url: &str,
    ctx: &RequestContext,
    default_ua: &str,
) -> reqwest::RequestBuilder {
    let mut req = apply_ctx(client.post(url), ctx, default_ua);
    if let Some(content_type) = &ctx.content_type {
        req = req.header(CONTENT_TYPE, content_type.as_str());
    }
    req.body(ctx.body.clone().unwrap_or_default())
}

#[derive(Debug, Clone, Default)]
pub struct ProbeResponseTrace {
    pub status: u16,
    pub final_url: String,
    pub mime: Option<String>,
    pub content_disposition: Option<String>,
    pub filename: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ProbeInfo {
    pub final_url: String,
    pub total_bytes: u64,
    pub resumable: bool,
    pub filename: Option<String>,
    pub content_disposition: Option<String>,
    pub mime: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub status: u16,
    pub used_get: bool,
    pub fallback_reason: Option<String>,
    pub first_bytes: Vec<u8>,
    pub head: Option<ProbeResponseTrace>,
}

impl ProbeInfo {
    pub fn magic_extension(&self) -> Option<&'static str> {
        crate::util::extension_for_magic(&self.first_bytes)
    }

    pub fn looks_like_html(&self) -> bool {
        is_html_mime(self.mime.as_deref()) || looks_like_html(&self.first_bytes)
    }
}

pub fn is_html_mime(mime: Option<&str>) -> bool {
    let kind = mime
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    matches!(kind.as_str(), "text/html" | "application/xhtml+xml")
}

pub fn looks_like_html(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes);
    let trimmed = text
        .trim_start_matches('\u{feff}')
        .trim_start()
        .to_ascii_lowercase();
    trimmed.starts_with("<!doctype html")
        || trimmed.starts_with("<html")
        || trimmed.starts_with("<head")
        || trimmed.starts_with("<body")
}

fn header_str(resp: &Response, name: reqwest::header::HeaderName) -> Option<String> {
    resp.headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
}

fn total_from_content_range(value: &str) -> Option<u64> {
    value.rsplit('/').next()?.trim().parse::<u64>().ok()
}

fn response_trace(resp: &Response) -> ProbeResponseTrace {
    let disposition = header_str(resp, CONTENT_DISPOSITION);
    ProbeResponseTrace {
        status: resp.status().as_u16(),
        final_url: resp.url().to_string(),
        mime: header_str(resp, CONTENT_TYPE),
        filename: disposition
            .as_deref()
            .and_then(crate::util::parse_content_disposition),
        content_disposition: disposition,
    }
}

fn apply_headers(info: &mut ProbeInfo, resp: &Response) {
    let trace = response_trace(resp);
    info.status = trace.status;
    info.final_url = trace.final_url;
    info.mime = trace.mime;
    info.etag = header_str(resp, ETAG);
    info.last_modified = header_str(resp, LAST_MODIFIED);
    info.filename = trace.filename;
    info.content_disposition = trace.content_disposition;
}

async fn read_prefix(resp: Response, max: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut stream = resp.bytes_stream();
    while out.len() < max {
        match stream.next().await {
            Some(Ok(chunk)) => {
                if chunk.is_empty() {
                    continue;
                }
                let remaining = max - out.len();
                out.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
            }
            Some(Err(e)) => return Err(e.into()),
            None => break,
        }
    }
    Ok(out)
}

fn validate_url(url: &str) -> Result<url::Url> {
    let parsed = url::Url::parse(url).map_err(|_| Error::InvalidUrl(url.to_string()))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(Error::UnsupportedMedia(format!(
            "scheme '{}' is not supported",
            parsed.scheme()
        )));
    }
    Ok(parsed)
}

/// Probes a URL with HEAD for a quick metadata snapshot, then always performs
/// an actual ranged GET (falling back to a plain GET) because the GET response
/// carries the authoritative Content-Disposition and final redirect URL.
pub async fn probe(
    client: &Client,
    url: &str,
    ctx: &RequestContext,
    default_ua: &str,
) -> Result<ProbeInfo> {
    validate_url(url)?;
    let mut fallback_reason = None;
    let mut head_trace = None;

    match apply_ctx(client.head(url), ctx, default_ua).send().await {
        Ok(resp) => {
            let trace = response_trace(&resp);
            if resp.status().is_success() || resp.status().as_u16() == 206 {
                if is_html_mime(trace.mime.as_deref()) {
                    fallback_reason = Some("head returned an HTML content-type; using GET".into());
                }
            } else {
                fallback_reason = Some(format!("head returned HTTP {}", resp.status().as_u16()));
            }
            head_trace = Some(trace);
        }
        Err(e) => {
            fallback_reason = Some(format!("head failed: {}", e.without_url()));
        }
    }

    let mut info = ProbeInfo {
        head: head_trace,
        ..ProbeInfo::default()
    };

    let mut resp = apply_ctx(client.get(url), ctx, default_ua)
        .header(RANGE, "bytes=0-65535")
        .header(ACCEPT_ENCODING, "identity")
        .send()
        .await?;
    let mut status = resp.status();
    if !status.is_success() && status.as_u16() != 206 {
        fallback_reason = Some(format!(
            "range GET returned HTTP {}; trying a plain GET",
            status.as_u16()
        ));
        resp = apply_ctx(client.get(url), ctx, default_ua)
            .header(ACCEPT_ENCODING, "identity")
            .send()
            .await?;
        status = resp.status();
        if !status.is_success() {
            return Err(Error::Status {
                status: status.as_u16(),
                url: url.to_string(),
            });
        }
        apply_headers(&mut info, &resp);
        info.total_bytes = header_str(&resp, CONTENT_LENGTH)
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(0);
        info.resumable = false;
        info.used_get = true;
        info.first_bytes = read_prefix(resp, 512).await?;
        info.fallback_reason = fallback_reason;
        return Ok(info);
    }

    apply_headers(&mut info, &resp);
    if status.as_u16() == 206 {
        let content_range = header_str(&resp, CONTENT_RANGE).unwrap_or_default();
        info.total_bytes = total_from_content_range(&content_range)
            .or_else(|| {
                header_str(&resp, CONTENT_LENGTH).and_then(|v| v.trim().parse::<u64>().ok())
            })
            .unwrap_or(0);
        info.resumable = info.total_bytes > 0;
    } else {
        info.total_bytes = header_str(&resp, CONTENT_LENGTH)
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(0);
        info.resumable = false;
    }
    info.used_get = true;
    info.first_bytes = read_prefix(resp, 512).await?;
    info.fallback_reason = fallback_reason;
    Ok(info)
}

/// Performs a single GET (range first, plain GET fallback) and requires at
/// least one body byte. Used to confirm a browser handoff before discarding the
/// browser's paused download.
pub async fn verify_download(
    client: &Client,
    url: &str,
    ctx: &RequestContext,
    default_ua: &str,
) -> Result<ProbeInfo> {
    validate_url(url)?;
    let mut info = ProbeInfo::default();
    let mut resp = apply_ctx(client.get(url), ctx, default_ua)
        .header(RANGE, "bytes=0-65535")
        .header(ACCEPT_ENCODING, "identity")
        .send()
        .await?;
    let mut status = resp.status();
    if !status.is_success() && status.as_u16() != 206 {
        info.fallback_reason = Some(format!(
            "range GET returned HTTP {}; trying a plain GET",
            status.as_u16()
        ));
        resp = apply_ctx(client.get(url), ctx, default_ua)
            .header(ACCEPT_ENCODING, "identity")
            .send()
            .await?;
        status = resp.status();
    }
    if !status.is_success() && status.as_u16() != 206 {
        return Err(Error::Status {
            status: status.as_u16(),
            url: url.to_string(),
        });
    }
    apply_headers(&mut info, &resp);
    if status.as_u16() == 206 {
        let content_range = header_str(&resp, CONTENT_RANGE).unwrap_or_default();
        info.total_bytes = total_from_content_range(&content_range)
            .or_else(|| {
                header_str(&resp, CONTENT_LENGTH).and_then(|v| v.trim().parse::<u64>().ok())
            })
            .unwrap_or(0);
        info.resumable = info.total_bytes > 0;
    } else {
        info.total_bytes = header_str(&resp, CONTENT_LENGTH)
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(0);
        info.resumable = false;
    }
    info.used_get = true;
    info.first_bytes = read_prefix(resp, 512).await?;
    if info.first_bytes.is_empty() {
        return Err(Error::Message(
            "the server returned an empty response".into(),
        ));
    }
    Ok(info)
}

pub async fn fetch_bytes(
    client: &Client,
    url: &str,
    ctx: &RequestContext,
    default_ua: &str,
    max_bytes: usize,
) -> Result<Vec<u8>> {
    let resp = request(client, url, ctx, default_ua).send().await?;
    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        return Err(Error::Status {
            status,
            url: url.to_string(),
        });
    }
    let mut buf = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        if buf.len() + chunk.len() > max_bytes {
            return Err(Error::UnsupportedMedia("playlist is too large".into()));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

pub async fn fetch_text(
    client: &Client,
    url: &str,
    ctx: &RequestContext,
    default_ua: &str,
) -> Result<String> {
    let bytes = fetch_bytes(client, url, ctx, default_ua, 16 * 1024 * 1024).await?;
    Ok(String::from_utf8_lossy(&bytes).to_string())
}

pub fn hash_file(path: &Path, algorithm: &str) -> Result<String> {
    use sha2::Digest;
    use std::io::Read;

    let mut file = std::fs::File::open(path)?;
    let algo = algorithm.to_ascii_lowercase().replace('-', "");
    let mut buf = vec![0u8; 1024 * 64];
    let hex: String = match algo.as_str() {
        "md5" => {
            let mut hasher = md5::Md5::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            format!("{:x}", hasher.finalize())
        }
        "sha1" => {
            let mut hasher = sha1::Sha1::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            format!("{:x}", hasher.finalize())
        }
        "sha512" => {
            let mut hasher = sha2::Sha512::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            format!("{:x}", hasher.finalize())
        }
        _ => {
            let mut hasher = sha2::Sha256::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            format!("{:x}", hasher.finalize())
        }
    };
    Ok(hex)
}

pub fn ranges_equal(a: &(u64, u64), b: &(u64, u64)) -> bool {
    a.0 == b.0 && a.1 == b.1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_content_range_total() {
        assert_eq!(total_from_content_range("bytes 0-0/123456"), Some(123456));
        assert_eq!(total_from_content_range("bytes 0-0/*"), None);
    }

    #[tokio::test]
    async fn probe_falls_back_when_head_is_unauthorized() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 1024];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = socket.read(&mut chunk).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                let method = String::from_utf8_lossy(&buf)
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .to_string();
                if method == "HEAD" {
                    socket
                        .write_all(
                            b"HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                        )
                        .await
                        .unwrap();
                } else {
                    socket
                        .write_all(
                            b"HTTP/1.1 206 Partial Content\r\ncontent-length: 1\r\ncontent-range: bytes 0-0/7\r\naccept-ranges: bytes\r\ncontent-type: application/octet-stream\r\nconnection: close\r\n\r\na",
                        )
                        .await
                        .unwrap();
                }
                socket.shutdown().await.ok();
            }
        });

        let client = build_client("", 5).unwrap();
        let url = format!("http://{addr}/file.bin");
        let info = probe(&client, &url, &RequestContext::default(), "test-agent")
            .await
            .unwrap();
        server.await.unwrap();
        assert_eq!(info.status, 206);
        assert_eq!(info.total_bytes, 7);
        assert!(info.resumable);
    }

    fn raw_response(status: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
        let mut head = format!("HTTP/1.1 {status}\r\n");
        for (name, value) in headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str(&format!(
            "content-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        ));
        let mut out = head.into_bytes();
        out.extend_from_slice(body);
        out
    }

    async fn scripted_server(responses: Vec<Vec<u8>>) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            for response in responses {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = Vec::new();
                let mut chunk = [0u8; 1024];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = match socket.read(&mut chunk).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    buf.extend_from_slice(&chunk[..n]);
                }
                let _ = socket.write_all(&response).await;
                let _ = socket.shutdown().await;
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn probe_uses_get_after_head_rejection_and_reads_disposition() {
        let body = b"MZ\x90\x00payload";
        let base = scripted_server(vec![
            raw_response("405 Method Not Allowed", &[], b""),
            raw_response(
                "200 OK",
                &[
                    ("content-type", "application/octet-stream"),
                    (
                        "content-disposition",
                        "attachment; filename=\"GooglePlayGames.exe\"",
                    ),
                ],
                body,
            ),
        ])
        .await;
        let client = build_client("", 5).unwrap();
        let info = probe(
            &client,
            &format!("{base}/download?id=secret"),
            &RequestContext::default(),
            "test-agent",
        )
        .await
        .unwrap();
        assert_eq!(info.status, 200);
        assert!(info.used_get);
        assert!(!info.resumable);
        assert_eq!(info.total_bytes, body.len() as u64);
        assert_eq!(info.filename.as_deref(), Some("GooglePlayGames.exe"));
        assert_eq!(info.magic_extension(), Some("exe"));
        assert!(info
            .fallback_reason
            .as_deref()
            .is_some_and(|reason| reason.contains("405")));
    }

    #[tokio::test]
    async fn probe_reads_get_disposition_even_when_head_succeeds_without_one() {
        let body = b"MZpayload";
        let head = b"HTTP/1.1 200 OK\r\ncontent-length: 9\r\ncontent-type: application/x-msdownload\r\nconnection: close\r\n\r\n".to_vec();
        let base = scripted_server(vec![
            head,
            raw_response(
                "206 Partial Content",
                &[
                    ("content-type", "application/x-msdownload"),
                    ("content-range", "bytes 0-8/9"),
                    ("accept-ranges", "bytes"),
                    (
                        "content-disposition",
                        "attachment; filename*=UTF-8''Install-GooglePlayGames.exe",
                    ),
                ],
                body,
            ),
        ])
        .await;
        let client = build_client("", 5).unwrap();
        let info = probe(
            &client,
            &format!("{base}/download?id=secret"),
            &RequestContext::default(),
            "test-agent",
        )
        .await
        .unwrap();
        let head = info.head.as_ref().expect("head trace");
        assert_eq!(head.status, 200);
        assert_eq!(head.filename, None);
        assert_eq!(head.content_disposition, None);
        assert_eq!(info.status, 206);
        assert!(info.used_get);
        assert!(info.resumable);
        assert_eq!(info.total_bytes, 9);
        assert_eq!(
            info.filename.as_deref(),
            Some("Install-GooglePlayGames.exe")
        );
        assert_eq!(
            info.content_disposition.as_deref(),
            Some("attachment; filename*=UTF-8''Install-GooglePlayGames.exe")
        );
        assert_eq!(info.magic_extension(), Some("exe"));
    }

    #[tokio::test]
    async fn probe_replaces_head_html_metadata_with_get_response() {
        let body = b"%PDF-1x";
        let base = scripted_server(vec![
            raw_response(
                "200 OK",
                &[
                    ("content-type", "text/html; charset=utf-8"),
                    ("content-disposition", "attachment; filename=\"login.html\""),
                ],
                b"",
            ),
            raw_response(
                "206 Partial Content",
                &[
                    ("content-type", "application/pdf"),
                    ("content-range", "bytes 0-6/7"),
                    ("accept-ranges", "bytes"),
                ],
                body,
            ),
        ])
        .await;
        let client = build_client("", 5).unwrap();
        let info = probe(
            &client,
            &format!("{base}/file"),
            &RequestContext::default(),
            "test-agent",
        )
        .await
        .unwrap();
        assert_eq!(info.status, 206);
        assert!(info.used_get);
        assert!(info.resumable);
        assert_eq!(info.total_bytes, 7);
        assert_eq!(info.mime.as_deref(), Some("application/pdf"));
        assert_eq!(info.filename, None);
        assert_eq!(info.magic_extension(), Some("pdf"));
        assert!(!info.looks_like_html());
        assert!(info.fallback_reason.as_deref().is_some());
    }

    #[tokio::test]
    async fn probe_falls_back_to_plain_get_when_ranges_are_rejected() {
        let body = b"not-html-file";
        let base = scripted_server(vec![
            raw_response(
                "200 OK",
                &[("content-type", "application/octet-stream")],
                b"",
            ),
            raw_response("416 Range Not Satisfiable", &[], b""),
            raw_response("200 OK", &[("content-type", "application/pdf")], body),
        ])
        .await;
        let client = build_client("", 5).unwrap();
        let info = probe(
            &client,
            &format!("{base}/file"),
            &RequestContext::default(),
            "test-agent",
        )
        .await
        .unwrap();
        assert_eq!(info.status, 200);
        assert!(info.used_get);
        assert!(!info.resumable);
        assert_eq!(info.mime.as_deref(), Some("application/pdf"));
        assert_eq!(info.first_bytes, body);
    }

    #[tokio::test]
    async fn verify_download_rejects_empty_body() {
        let base = scripted_server(vec![raw_response(
            "200 OK",
            &[("content-type", "application/octet-stream")],
            b"",
        )])
        .await;
        let client = build_client("", 5).unwrap();
        let error = verify_download(
            &client,
            &format!("{base}/empty"),
            &RequestContext::default(),
            "test-agent",
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("empty"));
    }

    #[test]
    fn hashes_known_vectors() {
        let dir = std::env::temp_dir().join(format!("fdmx-hash-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("abc.txt");
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            hash_file(&path, "md5").unwrap(),
            "900150983cd24fb0d6963f7d28e17f72"
        );
        assert_eq!(
            hash_file(&path, "sha256").unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        std::fs::remove_dir_all(dir).ok();
    }
}
