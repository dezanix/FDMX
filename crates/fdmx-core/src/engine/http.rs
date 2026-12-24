use crate::error::{Error, Result};
use crate::models::Download;
use futures_util::StreamExt;
use reqwest::header::{
    ACCEPT_RANGES, AUTHORIZATION, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE,
    COOKIE, ETAG, LAST_MODIFIED, RANGE, REFERER, USER_AGENT,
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
pub struct ProbeInfo {
    pub final_url: String,
    pub total_bytes: u64,
    pub resumable: bool,
    pub filename: Option<String>,
    pub mime: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub status: u16,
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

/// Probes a URL using HEAD, falling back to a 1-byte ranged GET when the
/// origin does not implement HEAD correctly.
pub async fn probe(
    client: &Client,
    url: &str,
    ctx: &RequestContext,
    default_ua: &str,
) -> Result<ProbeInfo> {
    let parsed = url::Url::parse(url).map_err(|_| Error::InvalidUrl(url.to_string()))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(Error::UnsupportedMedia(format!(
            "scheme '{}' is not supported",
            parsed.scheme()
        )));
    }

    let mut info = ProbeInfo::default();

    let head = apply_ctx(client.head(url), ctx, default_ua).send().await;
    if let Ok(resp) = head {
        if resp.status().is_success() || resp.status().as_u16() == 206 {
            info.status = resp.status().as_u16();
            info.final_url = resp.url().to_string();
            let accept_ranges = header_str(&resp, ACCEPT_RANGES)
                .map(|v| v.to_ascii_lowercase().contains("bytes"))
                .unwrap_or(false);
            let clen = header_str(&resp, CONTENT_LENGTH)
                .and_then(|v| v.trim().parse::<u64>().ok())
                .unwrap_or(0);
            info.total_bytes = clen;
            info.resumable = accept_ranges && clen > 0;
            info.filename = header_str(&resp, CONTENT_DISPOSITION)
                .as_deref()
                .and_then(crate::util::parse_content_disposition);
            info.mime = header_str(&resp, CONTENT_TYPE);
            info.etag = header_str(&resp, ETAG);
            info.last_modified = header_str(&resp, LAST_MODIFIED);
            if info.total_bytes > 0 {
                return Ok(info);
            }
        } else if resp.status().as_u16() == 404 || resp.status().as_u16() == 410 {
            return Err(Error::Status {
                status: resp.status().as_u16(),
                url: url.to_string(),
            });
        }
    }

    let resp = apply_ctx(client.get(url), ctx, default_ua)
        .header(RANGE, "bytes=0-0")
        .send()
        .await?;
    let status = resp.status().as_u16();
    if !resp.status().is_success() && status != 206 {
        return Err(Error::Status {
            status,
            url: url.to_string(),
        });
    }
    info.status = status;
    info.final_url = resp.url().to_string();
    info.mime = header_str(&resp, CONTENT_TYPE);
    info.etag = header_str(&resp, ETAG);
    info.last_modified = header_str(&resp, LAST_MODIFIED);
    info.filename = header_str(&resp, CONTENT_DISPOSITION)
        .as_deref()
        .and_then(crate::util::parse_content_disposition);

    if status == 206 {
        let content_range = header_str(&resp, CONTENT_RANGE).unwrap_or_default();
        if let Some(total) = total_from_content_range(&content_range) {
            info.total_bytes = total;
            info.resumable = total > 0;
        }
    } else {
        info.total_bytes = header_str(&resp, CONTENT_LENGTH)
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(0);
        info.resumable = false;
    }
    drop(resp);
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
