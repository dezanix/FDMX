use std::collections::HashMap;

pub const UNKNOWN_END: u64 = u64::MAX / 2;

#[derive(Debug, Clone, Default)]
pub struct HlsVariantInfo {
    pub uri: String,
    pub bandwidth: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub codecs: Option<String>,
    pub name: Option<String>,
    pub audio_only: bool,
}

#[derive(Debug, Clone, Default)]
pub struct HlsSegment {
    pub uri: String,
    pub range: Option<(u64, u64)>,
}

#[derive(Debug, Clone, Default)]
pub struct HlsMediaPlaylist {
    pub segments: Vec<HlsSegment>,
    pub init: Option<HlsSegment>,
    pub encrypted: bool,
    pub ended: bool,
    pub target_duration: f64,
    pub total_duration: f64,
}

#[derive(Debug, Clone, Default)]
pub struct HlsMaster {
    pub variants: Vec<HlsVariantInfo>,
    pub audio_renditions: Vec<HlsVariantInfo>,
    pub session_key: bool,
}

#[derive(Debug, Clone)]
pub enum HlsPlaylist {
    Master(HlsMaster),
    Media(HlsMediaPlaylist),
}

pub fn is_master(text: &str) -> bool {
    text.lines()
        .any(|l| l.trim_start().starts_with("#EXT-X-STREAM-INF"))
}

fn parse_attributes(input: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut key = String::new();
    let mut value = String::new();
    let mut in_key = true;
    let mut in_quotes = false;
    for ch in input.chars() {
        match ch {
            '=' if in_key && !in_quotes => {
                in_key = false;
                value.clear();
            }
            ',' if !in_quotes => {
                if !key.trim().is_empty() {
                    map.insert(
                        key.trim().to_string(),
                        value.trim().trim_matches('"').to_string(),
                    );
                }
                key.clear();
                value.clear();
                in_key = true;
            }
            '"' => {
                in_quotes = !in_quotes;
                value.push(ch);
            }
            _ => {
                if in_key {
                    key.push(ch);
                } else {
                    value.push(ch);
                }
            }
        }
    }
    if !key.trim().is_empty() {
        map.insert(
            key.trim().to_string(),
            value.trim().trim_matches('"').to_string(),
        );
    }
    map
}

pub fn parse(text: &str, base_url: &str) -> Result<HlsPlaylist, String> {
    let base = url::Url::parse(base_url).map_err(|e| format!("invalid base URL: {e}"))?;
    let resolve = |uri: &str| -> Result<String, String> {
        base.join(uri)
            .map(|u| u.to_string())
            .map_err(|e| format!("invalid playlist URI '{uri}': {e}"))
    };

    if is_master(text) {
        let mut master = HlsMaster::default();
        let mut pending: Option<HlsVariantInfo> = None;
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("#EXT-X-STREAM-INF:") {
                let attrs = parse_attributes(rest);
                let (width, height) = attrs
                    .get("RESOLUTION")
                    .and_then(|r| {
                        let mut parts = r.split('x');
                        let w = parts.next()?.parse::<u32>().ok()?;
                        let h = parts.next()?.parse::<u32>().ok()?;
                        Some((w, h))
                    })
                    .unwrap_or((0, 0));
                pending = Some(HlsVariantInfo {
                    uri: String::new(),
                    bandwidth: attrs.get("BANDWIDTH").and_then(|b| b.parse().ok()),
                    width: (width > 0).then_some(width),
                    height: (height > 0).then_some(height),
                    codecs: attrs.get("CODECS").cloned(),
                    name: attrs.get("NAME").cloned(),
                    audio_only: false,
                });
            } else if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA:") {
                let attrs = parse_attributes(rest);
                if attrs.get("TYPE").map(|t| t.eq_ignore_ascii_case("AUDIO")) == Some(true) {
                    if let Some(uri) = attrs.get("URI") {
                        if let Ok(resolved) = resolve(uri) {
                            master.audio_renditions.push(HlsVariantInfo {
                                uri: resolved,
                                name: attrs.get("NAME").cloned(),
                                audio_only: true,
                                ..Default::default()
                            });
                        }
                    }
                }
            } else if let Some(rest) = line.strip_prefix("#EXT-X-SESSION-KEY:") {
                let attrs = parse_attributes(rest);
                if attrs.get("METHOD").map(|m| !m.eq_ignore_ascii_case("NONE")) == Some(true) {
                    master.session_key = true;
                }
            } else if !line.starts_with('#') {
                if let Some(mut variant) = pending.take() {
                    variant.uri = resolve(line)?;
                    master.variants.push(variant);
                }
            }
        }
        if master.variants.is_empty() && master.audio_renditions.is_empty() {
            return Err("playlist contains no playable variants".into());
        }
        Ok(HlsPlaylist::Master(master))
    } else {
        let mut playlist = HlsMediaPlaylist::default();
        let mut pending_range: Option<(u64, u64)> = None;
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("#EXT-X-KEY:") {
                let attrs = parse_attributes(rest);
                if let Some(method) = attrs.get("METHOD") {
                    if !method.eq_ignore_ascii_case("NONE") {
                        playlist.encrypted = true;
                    }
                }
            } else if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
                let attrs = parse_attributes(rest);
                if let Some(uri) = attrs.get("URI") {
                    playlist.init = Some(HlsSegment {
                        uri: resolve(uri)?,
                        range: None,
                    });
                }
            } else if let Some(rest) = line.strip_prefix("#EXTINF:") {
                if let Some(duration) = rest
                    .split(',')
                    .next()
                    .and_then(|d| d.trim().parse::<f64>().ok())
                {
                    playlist.total_duration += duration;
                }
            } else if let Some(rest) = line.strip_prefix("#EXT-X-BYTERANGE:") {
                let mut parts = rest.split('@');
                let len = parts.next().and_then(|v| v.trim().parse::<u64>().ok());
                let off = parts.next().and_then(|v| v.trim().parse::<u64>().ok());
                if let (Some(len), Some(off)) = (len, off) {
                    pending_range = Some((off, off + len - 1));
                }
            } else if let Some(rest) = line.strip_prefix("#EXT-X-TARGETDURATION:") {
                playlist.target_duration = rest.trim().parse().unwrap_or(0.0);
            } else if line == "#EXT-X-ENDLIST" {
                playlist.ended = true;
            } else if !line.starts_with('#') {
                playlist.segments.push(HlsSegment {
                    uri: resolve(line)?,
                    range: pending_range.take(),
                });
            }
        }
        Ok(HlsPlaylist::Media(playlist))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MASTER: &str = r#"#EXTM3U
#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360,CODECS="avc1.4d401e,mp4a.40.2"
360/index.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080
1080/index.m3u8
"#;

    const MEDIA: &str = r#"#EXTM3U
#EXT-X-VERSION:3
#EXT-X-TARGETDURATION:10
#EXT-X-MEDIA-SEQUENCE:0
#EXTINF:9.0,
seg0.ts
#EXTINF:8.5,
seg1.ts
#EXT-X-ENDLIST
"#;

    #[test]
    fn parses_master_playlist() {
        let playlist = parse(MASTER, "https://cdn.example.com/video/master.m3u8").unwrap();
        let HlsPlaylist::Master(master) = playlist else {
            panic!("expected master");
        };
        assert_eq!(master.variants.len(), 2);
        assert_eq!(master.variants[0].height, Some(360));
        assert_eq!(master.variants[1].width, Some(1920));
        assert_eq!(
            master.variants[1].uri,
            "https://cdn.example.com/video/1080/index.m3u8"
        );
    }

    #[test]
    fn parses_media_playlist() {
        let playlist = parse(MEDIA, "https://cdn.example.com/a/b/media.m3u8").unwrap();
        let HlsPlaylist::Media(media) = playlist else {
            panic!("expected media");
        };
        assert_eq!(media.segments.len(), 2);
        assert!(media.ended);
        assert_eq!(media.segments[1].uri, "https://cdn.example.com/a/b/seg1.ts");
        assert!((media.total_duration - 17.5).abs() < 0.01);
    }

    #[test]
    fn detects_encryption() {
        let text =
            "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"\n#EXTINF:4,\na.ts\n#EXT-X-ENDLIST";
        let playlist = parse(text, "https://x.test/p.m3u8").unwrap();
        let HlsPlaylist::Media(media) = playlist else {
            panic!()
        };
        assert!(media.encrypted);
    }

    #[test]
    fn parses_audio_only_rendition() {
        let text = "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"English\",URI=\"audio.m3u8\"\n#EXT-X-STREAM-INF:BANDWIDTH=100,RESOLUTION=1280x720\na/index.m3u8";
        let playlist = parse(text, "https://x.test/master.m3u8").unwrap();
        let HlsPlaylist::Master(master) = playlist else {
            panic!()
        };
        assert_eq!(master.audio_renditions.len(), 1);
        assert_eq!(master.audio_renditions[0].uri, "https://x.test/audio.m3u8");
    }
}
