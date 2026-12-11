pub mod dash;
pub mod hls;

use crate::engine::http::{self, RequestContext};
use crate::error::{Error, Result};
use crate::models::{MediaProbe, MediaVariant};
use crate::util;
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct MediaPart {
    pub url: String,
    pub range: Option<(u64, u64)>,
}

impl MediaPart {
    pub fn url(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            range: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MediaPlan {
    pub init: Option<MediaPart>,
    pub parts: Vec<MediaPart>,
    pub container: String,
    pub title: Option<String>,
}

pub fn guess_kind(url: &str) -> &'static str {
    let path = url::Url::parse(url)
        .map(|u| u.path().to_ascii_lowercase())
        .unwrap_or_default();
    if path.ends_with(".m3u8") || path.contains(".m3u8?") {
        "hls"
    } else if path.ends_with(".mpd") || path.contains(".mpd?") {
        "dash"
    } else {
        "file"
    }
}

fn variant_label(height: Option<u32>, bandwidth: Option<u64>, audio_only: bool) -> String {
    if audio_only {
        return "Audio only".into();
    }
    if let Some(h) = height {
        return format!("{h}p");
    }
    if let Some(b) = bandwidth {
        let mbps = b as f64 / 1_000_000.0;
        if mbps >= 1.0 {
            return format!("{mbps:.1} Mbps");
        }
        return format!("{} kbps", (b as f64 / 1000.0).round() as u64);
    }
    "Source".into()
}

pub async fn probe(
    client: &reqwest::Client,
    url: &str,
    ctx: &RequestContext,
    default_ua: &str,
    title: Option<String>,
    source_page: Option<String>,
) -> Result<MediaProbe> {
    let kind = guess_kind(url);
    match kind {
        "hls" => probe_hls(client, url, ctx, default_ua, title, source_page).await,
        "dash" => probe_dash(client, url, ctx, default_ua, title, source_page).await,
        _ => probe_file(client, url, ctx, default_ua, title, source_page).await,
    }
}

async fn probe_hls(
    client: &reqwest::Client,
    url: &str,
    ctx: &RequestContext,
    ua: &str,
    title: Option<String>,
    page: Option<String>,
) -> Result<MediaProbe> {
    let text = http::fetch_text(client, url, ctx, ua).await?;
    let playlist = hls::parse(&text, url).map_err(Error::UnsupportedMedia)?;
    let mut variants: Vec<MediaVariant> = Vec::new();
    let mut drm: bool;
    let mut note: Option<String> = None;
    let mut duration = None;

    match playlist {
        hls::HlsPlaylist::Master(master) => {
            drm = master.session_key;
            for (i, v) in master.variants.iter().enumerate() {
                let label = variant_label(v.height, v.bandwidth, false);
                variants.push(MediaVariant {
                    id: format!("v{i}"),
                    label,
                    url: v.uri.clone(),
                    height: v.height,
                    width: v.width,
                    bandwidth: v.bandwidth,
                    codecs: v.codecs.clone(),
                    audio_only: false,
                    container: Some("mp4".into()),
                });
            }
            for (i, a) in master.audio_renditions.iter().enumerate() {
                variants.push(MediaVariant {
                    id: format!("a{i}"),
                    label: a
                        .name
                        .clone()
                        .map(|n| format!("Audio only ({n})"))
                        .unwrap_or_else(|| "Audio only".into()),
                    url: a.uri.clone(),
                    height: None,
                    width: None,
                    bandwidth: a.bandwidth,
                    codecs: None,
                    audio_only: true,
                    container: Some("ts".into()),
                });
            }
            // Inspect the best variant to detect encryption / availability.
            if let Some(best) = master.variants.first() {
                if let Ok(media_text) = http::fetch_text(client, &best.uri, ctx, ua).await {
                    if let Ok(hls::HlsPlaylist::Media(media)) = hls::parse(&media_text, &best.uri) {
                        drm = drm || media.encrypted;
                        if !media.ended {
                            note = Some("This looks like a live stream; only finished VOD playlists can be downloaded.".into());
                        }
                        if media.total_duration > 0.0 {
                            duration = Some(media.total_duration);
                        }
                    }
                }
            }
            if drm {
                note = Some("This stream is encrypted, so FDMX will not download it.".into());
            }
        }
        hls::HlsPlaylist::Media(media) => {
            drm = media.encrypted;
            if !media.ended {
                note = Some("Live streams are not supported; only finished VOD playlists can be downloaded.".into());
            }
            duration = Some(media.total_duration);
            variants.push(MediaVariant {
                id: "v0".into(),
                label: "Source (HLS)".into(),
                url: url.to_string(),
                height: None,
                width: None,
                bandwidth: None,
                codecs: None,
                audio_only: false,
                container: Some(if media.init.is_some() { "mp4" } else { "ts" }.into()),
            });
        }
    }

    variants.sort_by(|a, b| {
        b.audio_only
            .cmp(&a.audio_only)
            .then(b.height.unwrap_or(0).cmp(&a.height.unwrap_or(0)))
            .then(b.bandwidth.unwrap_or(0).cmp(&a.bandwidth.unwrap_or(0)))
    });

    Ok(MediaProbe {
        title: title.or_else(|| Some(util::filename_from_url(url))),
        kind: "hls".into(),
        url: url.to_string(),
        variants,
        drm,
        note,
        duration_secs: duration,
        source_page: page,
    })
}

async fn probe_dash(
    client: &reqwest::Client,
    url: &str,
    ctx: &RequestContext,
    ua: &str,
    title: Option<String>,
    page: Option<String>,
) -> Result<MediaProbe> {
    let text = http::fetch_text(client, url, ctx, ua).await?;
    let manifest = dash::parse(&text, url).map_err(Error::UnsupportedMedia)?;
    let mut seen: HashSet<String> = HashSet::new();
    let mut variants = Vec::new();
    for rep in &manifest.reps {
        let label = variant_label(rep.height, rep.bandwidth, rep.audio_only);
        if !seen.insert(format!("{}-{}", label, rep.audio_only)) {
            continue;
        }
        variants.push(MediaVariant {
            id: rep.id.clone(),
            label,
            url: rep.url.clone().unwrap_or_else(|| url.to_string()),
            height: rep.height,
            width: rep.width,
            bandwidth: rep.bandwidth,
            codecs: rep.codecs.clone(),
            audio_only: rep.audio_only,
            container: Some("mp4".into()),
        });
    }
    variants.sort_by(|a, b| {
        b.audio_only
            .cmp(&a.audio_only)
            .then(b.height.unwrap_or(0).cmp(&a.height.unwrap_or(0)))
            .then(b.bandwidth.unwrap_or(0).cmp(&a.bandwidth.unwrap_or(0)))
    });
    let note = if manifest.drm {
        Some("This stream is DRM protected, so FDMX will not download it.".into())
    } else if variants.iter().any(|v| v.audio_only) {
        Some("Audio and video are separate tracks. Enable FFmpeg in Settings if you want them merged.".into())
    } else {
        None
    };
    Ok(MediaProbe {
        title: title.or_else(|| Some(util::filename_from_url(url))),
        kind: "dash".into(),
        url: url.to_string(),
        variants,
        drm: manifest.drm,
        note,
        duration_secs: manifest.duration,
        source_page: page,
    })
}

async fn probe_file(
    client: &reqwest::Client,
    url: &str,
    ctx: &RequestContext,
    ua: &str,
    title: Option<String>,
    page: Option<String>,
) -> Result<MediaProbe> {
    let info = http::probe(client, url, ctx, ua).await.ok();
    let mime = info.as_ref().and_then(|i| i.mime.clone());
    let mut filename = info
        .as_ref()
        .and_then(|i| i.filename.clone())
        .unwrap_or_else(|| util::filename_from_url(url));
    filename = util::apply_mime_extension(&filename, mime.as_deref());
    filename = util::sanitize_filename(&filename);
    let ext = util::extension_of(&filename);
    let variants = vec![MediaVariant {
        id: "v0".into(),
        label: "Original".into(),
        url: url.to_string(),
        height: None,
        width: None,
        bandwidth: None,
        codecs: None,
        audio_only: ext == "mp3" || ext == "m4a" || ext == "aac" || ext == "flac" || ext == "opus",
        container: Some(ext),
    }];
    Ok(MediaProbe {
        title: title.or_else(|| Some(filename)),
        kind: "file".into(),
        url: url.to_string(),
        variants,
        drm: false,
        note: info.and_then(|i| {
            (i.total_bytes > 0).then(|| format!("Size: {}", util::human_bytes(i.total_bytes)))
        }),
        duration_secs: None,
        source_page: page,
    })
}

/// Resolves a chosen variant into a concrete list of media parts.
pub async fn resolve_plan(
    client: &reqwest::Client,
    kind: &str,
    manifest_url: &str,
    variant_id: &str,
    ctx: &RequestContext,
    ua: &str,
) -> Result<MediaPlan> {
    match kind {
        "hls" => {
            let text = http::fetch_text(client, manifest_url, ctx, ua).await?;
            let playlist = hls::parse(&text, manifest_url).map_err(Error::UnsupportedMedia)?;
            let (media_url, media) = match playlist {
                hls::HlsPlaylist::Master(master) => {
                    let chosen = variant_id
                        .strip_prefix('v')
                        .or_else(|| variant_id.strip_prefix('a'))
                        .and_then(|s| s.parse::<usize>().ok());
                    let is_audio = variant_id.starts_with('a');
                    let uris: Vec<&hls::HlsVariantInfo> = if is_audio {
                        master.audio_renditions.iter().collect()
                    } else {
                        master.variants.iter().collect()
                    };
                    let selected = chosen
                        .and_then(|i| uris.get(i).copied())
                        .or_else(|| uris.first().copied())
                        .ok_or_else(|| {
                            Error::UnsupportedMedia("selected quality is unavailable".into())
                        })?;
                    let media_text = http::fetch_text(client, &selected.uri, ctx, ua).await?;
                    let media = match hls::parse(&media_text, &selected.uri)
                        .map_err(Error::UnsupportedMedia)?
                    {
                        hls::HlsPlaylist::Media(m) => m,
                        _ => {
                            return Err(Error::UnsupportedMedia(
                                "nested master playlists are not supported".into(),
                            ))
                        }
                    };
                    (selected.uri.clone(), media)
                }
                hls::HlsPlaylist::Media(m) => (manifest_url.to_string(), m),
            };
            if media.encrypted {
                return Err(Error::UnsupportedMedia(
                    "encrypted HLS streams are not supported".into(),
                ));
            }
            if !media.ended {
                return Err(Error::UnsupportedMedia(
                    "live streams cannot be downloaded".into(),
                ));
            }
            if media.segments.is_empty() {
                return Err(Error::UnsupportedMedia(
                    "HLS playlist has no segments".into(),
                ));
            }
            let container = if media.init.is_some() { "mp4" } else { "ts" };
            let mut parts = Vec::with_capacity(media.segments.len());
            for seg in &media.segments {
                parts.push(MediaPart {
                    url: seg.uri.clone(),
                    range: seg.range,
                });
            }
            Ok(MediaPlan {
                init: media.init.as_ref().map(|s| MediaPart {
                    url: s.uri.clone(),
                    range: s.range,
                }),
                parts,
                container: container.into(),
                title: Some(media_url),
            })
        }
        "dash" => {
            let text = http::fetch_text(client, manifest_url, ctx, ua).await?;
            let manifest = dash::parse(&text, manifest_url).map_err(Error::UnsupportedMedia)?;
            if manifest.drm {
                return Err(Error::UnsupportedMedia(
                    "DRM protected streams cannot be downloaded".into(),
                ));
            }
            let plan = dash::build_plan(&manifest, variant_id, manifest_url)
                .map_err(Error::UnsupportedMedia)?;
            if plan.segments.is_empty() {
                return Err(Error::UnsupportedMedia("no DASH segments found".into()));
            }
            Ok(MediaPlan {
                init: plan.init.map(MediaPart::url),
                parts: plan.segments.into_iter().map(MediaPart::url).collect(),
                container: plan.container,
                title: None,
            })
        }
        _ => Err(Error::UnsupportedMedia(format!(
            "unknown media kind '{kind}'"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guesses_kind_from_extension() {
        assert_eq!(guess_kind("https://a.test/v.m3u8?x=1"), "hls");
        assert_eq!(guess_kind("https://a.test/v.mpd"), "dash");
        assert_eq!(guess_kind("https://a.test/v.mp4"), "file");
    }

    #[test]
    fn labels_variants_from_real_attributes() {
        assert_eq!(variant_label(Some(1080), None, false), "1080p");
        assert_eq!(variant_label(None, Some(800_000), false), "800 kbps");
        assert_eq!(variant_label(None, None, true), "Audio only");
        assert_eq!(variant_label(None, None, false), "Source");
    }
}
