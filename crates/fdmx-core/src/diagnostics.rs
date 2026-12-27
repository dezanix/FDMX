use serde_json::{json, Value};
use std::io::Write;

pub fn env_enabled() -> bool {
    std::env::var("FDMX_DIAGNOSTICS")
        .map(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

pub fn sanitize_url(raw: &str) -> String {
    if let Ok(mut url) = url::Url::parse(raw.trim()) {
        url.set_query(None);
        url.set_fragment(None);
        return url.to_string();
    }
    raw.split(['?', '#'])
        .next()
        .unwrap_or(raw)
        .trim()
        .to_string()
}

fn log_path() -> std::path::PathBuf {
    if let Some(base) = std::env::var_os("LOCALAPPDATA") {
        return std::path::PathBuf::from(base)
            .join("FDMX")
            .join("diagnostics.log");
    }
    std::env::temp_dir().join("fdmx-diagnostics.log")
}

pub fn sanitize_text(raw: &str) -> String {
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

fn sanitize_fields(value: Value) -> Value {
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
                out.insert(key, sanitize_fields(item));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sanitize_fields).collect()),
        Value::String(text) => {
            let text = sanitize_text(&text);
            if text.chars().count() > 1000 {
                Value::String(text.chars().take(1000).collect())
            } else {
                Value::String(text)
            }
        }
        other => other,
    }
}

pub fn append(component: &str, event: &str, fields: Value) -> std::io::Result<()> {
    let path = log_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let line = json!({
        "at": crate::util::now_rfc3339(),
        "component": component,
        "event": event,
        "data": sanitize_fields(fields),
    });
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(file, "{}", line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_url_tokens() {
        assert_eq!(
            sanitize_url("https://example.com/file.zip?token=secret#frag"),
            "https://example.com/file.zip"
        );
        assert_eq!(sanitize_url("not a url?token=secret"), "not a url");
        assert_eq!(
            sanitize_text("HTTP 403 for https://example.com/a?token=secret and more"),
            "HTTP 403 for https://example.com/a and more"
        );
        let cleaned = sanitize_fields(json!({
            "url": "https://example.com/file?token=secret",
            "error": "failed at https://example.com/x?key=secret",
            "cookies": "sid=secret",
            "headers": {"authorization": "secret"},
            "hasCookies": true
        }));
        let text = cleaned.to_string();
        assert!(!text.contains("secret"));
        assert!(text.contains("hasCookies"));
    }
}
