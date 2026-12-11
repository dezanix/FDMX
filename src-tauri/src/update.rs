use fdmx_core::VERSION;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;

const RELEASES_API: &str = "https://api.github.com/repos/dezanix/FDMX/releases/latest";
const RELEASE_PREFIX: &str = "https://github.com/dezanix/FDMX/releases/download/";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub available: bool,
    pub url: String,
    pub notes: String,
    pub published_at: Option<String>,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    pub checksum_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRequest {
    pub latest: String,
    pub asset_name: Option<String>,
    pub asset_url: String,
    pub checksum_url: Option<String>,
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(format!("FDMX/{VERSION}"))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())
}

fn asset_name(asset: &serde_json::Value) -> &str {
    asset.get("name").and_then(|v| v.as_str()).unwrap_or("")
}

fn asset_url(asset: &serde_json::Value) -> Option<String> {
    asset
        .get("browser_download_url")
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

pub async fn check() -> Result<UpdateInfo, String> {
    let response = client()?
        .get(RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("update check failed: {e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "GitHub returned {} while checking for updates",
            response.status()
        ));
    }
    let json: serde_json::Value = response
        .json()
        .await
        .map_err(|e| format!("invalid update response: {e}"))?;

    let latest = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim_start_matches(['v', 'V'])
        .to_string();
    if latest.is_empty() {
        return Err("GitHub release has no version tag".into());
    }

    let assets = json
        .get("assets")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let setup = assets.iter().find(|asset| {
        let name = asset_name(asset).to_ascii_lowercase();
        name.ends_with("-setup.exe") || name.ends_with("setup.exe")
    });
    let checksums = assets
        .iter()
        .find(|asset| asset_name(asset).eq_ignore_ascii_case("SHA256SUMS.txt"));

    Ok(UpdateInfo {
        current: VERSION.to_string(),
        latest: latest.clone(),
        available: is_newer(&latest, VERSION),
        url: json
            .get("html_url")
            .and_then(|v| v.as_str())
            .unwrap_or("https://github.com/dezanix/FDMX/releases")
            .to_string(),
        notes: json
            .get("body")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        published_at: json
            .get("published_at")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        asset_name: setup.map(|asset| asset_name(asset).to_string()),
        asset_url: setup.and_then(asset_url),
        asset_size: setup.and_then(|asset| asset.get("size").and_then(|v| v.as_u64())),
        checksum_url: checksums.and_then(asset_url),
    })
}

pub async fn download(req: &DownloadRequest) -> Result<String, String> {
    if !req.asset_url.starts_with(RELEASE_PREFIX) {
        return Err("refusing to download an update from an untrusted URL".into());
    }
    let checksum_url = req
        .checksum_url
        .as_deref()
        .filter(|url| !url.trim().is_empty())
        .ok_or_else(|| "release has no SHA256SUMS.txt; refusing unverified update".to_string())?;
    if !checksum_url.starts_with(RELEASE_PREFIX) {
        return Err("refusing to use an untrusted checksum URL".into());
    }

    let response = client()?
        .get(&req.asset_url)
        .send()
        .await
        .map_err(|e| format!("update download failed: {e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "GitHub returned {} while downloading the update",
            response.status()
        ));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("could not read update: {e}"))?;

    let fallback = req
        .asset_url
        .rsplit('/')
        .next()
        .unwrap_or("FDMX-update-setup.exe");
    let raw_name = req.asset_name.as_deref().unwrap_or(fallback);
    let name = safe_file_name(raw_name);

    let text = client()?
        .get(checksum_url)
        .send()
        .await
        .map_err(|e| format!("checksum download failed: {e}"))?
        .text()
        .await
        .map_err(|e| format!("could not read checksum: {e}"))?;
    let expected = checksum_for(&text, raw_name)
        .or_else(|| checksum_for(&text, &name))
        .ok_or_else(|| "update checksum not found in SHA256SUMS.txt".to_string())?;
    let actual = hex(&Sha256::digest(&bytes));
    if !expected.eq_ignore_ascii_case(&actual) {
        return Err("update checksum mismatch; download discarded".into());
    }

    let dir = std::env::temp_dir().join("fdmx-updates");
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("could not create update folder: {e}"))?;
    let path = dir.join(name);
    tokio::fs::write(&path, &bytes)
        .await
        .map_err(|e| format!("could not save update: {e}"))?;
    let _ = req.latest;
    Ok(path.to_string_lossy().into_owned())
}

fn safe_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches(['.', '_', '-']);
    if cleaned.to_ascii_lowercase().ends_with(".exe") {
        cleaned.to_string()
    } else {
        "FDMX-update-setup.exe".into()
    }
}

fn checksum_for(text: &str, name: &str) -> Option<String> {
    let wanted = name.rsplit(['\\', '/']).next().unwrap_or(name);
    text.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let file = parts.next()?.trim_start_matches('*');
        if file.eq_ignore_ascii_case(wanted) && hash.len() == 64 {
            Some(hash.to_string())
        } else {
            None
        }
    })
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn version_parts(version: &str) -> Vec<u64> {
    version
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['.', '-', '+'])
        .filter_map(|part| part.parse::<u64>().ok())
        .collect()
}

fn is_newer(latest: &str, current: &str) -> bool {
    let latest = version_parts(latest);
    let current = version_parts(current);
    for index in 0..latest.len().max(current.len()) {
        let left = latest.get(index).copied().unwrap_or(0);
        let right = current.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("v1.1.0", "1.0.0"));
        assert!(is_newer("1.0.1", "1.0.0"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("0.9.9", "1.0.0"));
        assert!(is_newer("v1.10.0", "1.9.9"));
    }

    #[test]
    fn finds_checksum_line() {
        let first = "a".repeat(64);
        let second = "b".repeat(64);
        let text = format!("{first}  FDMX_1.0.0_x64-setup.exe\n{second}  other.zip\n");
        assert_eq!(checksum_for(&text, "FDMX_1.0.0_x64-setup.exe"), Some(first));
        assert!(checksum_for(&text, "missing.exe").is_none());
    }

    #[test]
    fn rejects_paths_in_file_names() {
        assert_eq!(safe_file_name("../../evil.exe"), "evil.exe");
        assert_eq!(safe_file_name("setup.bin"), "FDMX-update-setup.exe");
    }
}
