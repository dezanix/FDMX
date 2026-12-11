use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct Node {
    pub name: String,
    pub attrs: HashMap<String, String>,
    pub text: String,
    pub children: Vec<Node>,
}

impl Node {
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.get(name).map(|s| s.as_str())
    }
}

pub fn parse_dom(xml: &str) -> Result<Node, String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut stack: Vec<Node> = Vec::new();
    let mut root: Option<Node> = None;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let node = Node {
                    name: local_name(e.name().as_ref()),
                    attrs: attrs_of(&e),
                    text: String::new(),
                    children: Vec::new(),
                };
                stack.push(node);
            }
            Ok(Event::Empty(e)) => {
                let node = Node {
                    name: local_name(e.name().as_ref()),
                    attrs: attrs_of(&e),
                    text: String::new(),
                    children: Vec::new(),
                };
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(node);
                } else {
                    root = Some(node);
                }
            }
            Ok(Event::Text(e)) => {
                if let Some(node) = stack.last_mut() {
                    node.text.push_str(&String::from_utf8_lossy(&e));
                }
            }
            Ok(Event::CData(e)) => {
                if let Some(node) = stack.last_mut() {
                    node.text.push_str(&String::from_utf8_lossy(&e));
                }
            }
            Ok(Event::End(_)) => {
                if let Some(node) = stack.pop() {
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(node);
                    } else {
                        root = Some(node);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("invalid MPD XML: {e}")),
            _ => {}
        }
    }
    root.ok_or_else(|| "empty MPD document".to_string())
}

fn local_name(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(bytes);
    s.rsplit(':').next().unwrap_or(&s).to_string()
}

fn attrs_of(e: &quick_xml::events::BytesStart<'_>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for attr in e.attributes().flatten() {
        let name = local_name(attr.key.as_ref());
        let value = String::from_utf8_lossy(&attr.value).to_string();
        map.insert(name, value);
    }
    map
}

#[derive(Debug, Clone, Default)]
pub struct DashS {
    pub t: Option<i64>,
    pub d: u64,
    pub r: i64,
}

#[derive(Debug, Clone, Default)]
pub struct DashTemplate {
    pub media: Option<String>,
    pub initialization: Option<String>,
    pub start_number: u64,
    pub duration: Option<u64>,
    pub timescale: u64,
    pub timeline: Vec<DashS>,
}

impl DashTemplate {
    fn inherit(&self, parent: &DashTemplate) -> DashTemplate {
        DashTemplate {
            media: self.media.clone().or_else(|| parent.media.clone()),
            initialization: self
                .initialization
                .clone()
                .or_else(|| parent.initialization.clone()),
            start_number: if self.start_number == 0 {
                parent.start_number
            } else {
                self.start_number
            },
            duration: self.duration.or(parent.duration),
            timescale: if self.timescale == 0 {
                parent.timescale
            } else {
                self.timescale
            },
            timeline: if self.timeline.is_empty() {
                parent.timeline.clone()
            } else {
                self.timeline.clone()
            },
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DashSegmentList {
    pub initialization: Option<String>,
    pub media: Vec<String>,
    pub duration: Option<u64>,
    pub timescale: u64,
}

#[derive(Debug, Clone, Default)]
pub struct DashRep {
    pub id: String,
    pub bandwidth: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub codecs: Option<String>,
    pub mime: Option<String>,
    pub audio_only: bool,
    pub url: Option<String>,
    pub base: Option<String>,
    pub template: Option<DashTemplate>,
    pub segment_list: Option<DashSegmentList>,
    pub direct: bool,
}

#[derive(Debug, Clone, Default)]
pub struct DashManifest {
    pub duration: Option<f64>,
    pub reps: Vec<DashRep>,
    pub drm: bool,
}

#[derive(Debug, Clone)]
struct Ctx {
    base: String,
    template: Option<DashTemplate>,
    segment_list: Option<DashSegmentList>,
    content_type: Option<String>,
    mime: Option<String>,
}

pub fn parse(xml: &str, base_url: &str) -> Result<DashManifest, String> {
    let dom = parse_dom(xml)?;
    if dom.name != "MPD" {
        return Err("document is not an MPD manifest".into());
    }
    let mut manifest = DashManifest {
        duration: dom
            .attr("mediaPresentationDuration")
            .and_then(parse_iso8601_duration),
        ..Default::default()
    };
    let ctx = Ctx {
        base: base_url.to_string(),
        template: None,
        segment_list: None,
        content_type: None,
        mime: None,
    };
    walk(&dom, &ctx, &mut manifest);
    if manifest.reps.is_empty() {
        return Err("MPD contains no representations".into());
    }
    Ok(manifest)
}

fn resolve(base: &str, reference: &str) -> String {
    if reference.trim().is_empty() {
        return base.to_string();
    }
    url::Url::parse(base)
        .and_then(|b| b.join(reference.trim()))
        .map(|u| u.to_string())
        .unwrap_or_else(|_| reference.trim().to_string())
}

fn walk(node: &Node, ctx: &Ctx, manifest: &mut DashManifest) {
    let mut current = ctx.clone();
    for child in &node.children {
        match child.name.as_str() {
            "BaseURL" => {
                let text = child.text.trim();
                if !text.is_empty() {
                    current.base = resolve(&current.base, text);
                }
            }
            "SegmentTemplate" => {
                let parsed = parse_template(child);
                current.template = Some(match &current.template {
                    Some(parent) => parsed.inherit(parent),
                    None => parsed,
                });
            }
            "SegmentList" => {
                current.segment_list = Some(parse_segment_list(child, &current.base));
            }
            "ContentProtection" => {
                let scheme = child.attr("schemeIdUri").unwrap_or_default();
                let value = child.attr("value").unwrap_or_default();
                let lt = scheme.to_ascii_lowercase();
                if lt.contains("widevine")
                    || lt.contains("edef8ba9")
                    || lt.contains("playready")
                    || lt.contains("9a04f079")
                    || lt.contains("mp4protection")
                    || value.to_ascii_lowercase().contains("cenc")
                {
                    manifest.drm = true;
                }
            }
            "Period" => {
                if let Some(d) = child.attr("duration").and_then(parse_iso8601_duration) {
                    if manifest.duration.is_none() {
                        manifest.duration = Some(d);
                    }
                }
                walk(child, &current, manifest);
            }
            "AdaptationSet" => {
                let mut next = current.clone();
                if let Some(ct) = child.attr("contentType") {
                    next.content_type = Some(ct.to_string());
                }
                if let Some(mime) = child.attr("mimeType") {
                    next.mime = Some(mime.to_string());
                }
                walk(child, &next, manifest);
            }
            "Representation" => {
                let mut rep_ctx = current.clone();
                for sub in &child.children {
                    match sub.name.as_str() {
                        "BaseURL" => {
                            let text = sub.text.trim();
                            if !text.is_empty() {
                                rep_ctx.base = resolve(&rep_ctx.base, text);
                            }
                        }
                        "SegmentTemplate" => {
                            let parsed = parse_template(sub);
                            rep_ctx.template = Some(match &rep_ctx.template {
                                Some(parent) => parsed.inherit(parent),
                                None => parsed,
                            });
                        }
                        "SegmentList" => {
                            rep_ctx.segment_list = Some(parse_segment_list(sub, &rep_ctx.base));
                        }
                        _ => {}
                    }
                }
                let mime = child
                    .attr("mimeType")
                    .map(|s| s.to_string())
                    .or_else(|| rep_ctx.mime.clone());
                let mut audio_only = rep_ctx
                    .content_type
                    .as_deref()
                    .map(|c| c.eq_ignore_ascii_case("audio"))
                    .unwrap_or(false);
                if mime.as_deref().map(|m| m.starts_with("audio/")) == Some(true) {
                    audio_only = true;
                }
                let template = rep_ctx.template.clone();
                let segment_list = rep_ctx.segment_list.clone();
                let direct_url = if template.is_none() && segment_list.is_none() {
                    Some(rep_ctx.base.clone())
                } else {
                    None
                };
                manifest.reps.push(DashRep {
                    id: child.attr("id").unwrap_or_default().to_string(),
                    bandwidth: child.attr("bandwidth").and_then(|v| v.parse().ok()),
                    width: child.attr("width").and_then(|v| v.parse().ok()),
                    height: child.attr("height").and_then(|v| v.parse().ok()),
                    codecs: child.attr("codecs").map(|s| s.to_string()),
                    mime,
                    audio_only,
                    url: template.is_none().then_some(rep_ctx.base.clone()),
                    base: Some(rep_ctx.base.clone()),
                    template,
                    segment_list,
                    direct: direct_url.is_some(),
                });
            }
            _ => walk(child, &current, manifest),
        }
    }
}

fn parse_template(node: &Node) -> DashTemplate {
    let mut t = DashTemplate {
        media: node.attr("media").map(|s| s.to_string()),
        initialization: node.attr("initialization").map(|s| s.to_string()),
        start_number: node
            .attr("startNumber")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1),
        duration: node.attr("duration").and_then(|v| v.parse().ok()),
        timescale: node
            .attr("timescale")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1),
        timeline: Vec::new(),
    };
    if let Some(timeline) = node.child("SegmentTimeline") {
        for s in &timeline.children {
            if s.name == "S" {
                t.timeline.push(DashS {
                    t: s.attr("t").and_then(|v| v.parse().ok()),
                    d: s.attr("d").and_then(|v| v.parse().ok()).unwrap_or(0),
                    r: s.attr("r").and_then(|v| v.parse().ok()).unwrap_or(0),
                });
            }
        }
    }
    t
}

fn parse_segment_list(node: &Node, base: &str) -> DashSegmentList {
    let mut list = DashSegmentList {
        initialization: node.attr("initialization").map(|s| s.to_string()),
        duration: node.attr("duration").and_then(|v| v.parse().ok()),
        timescale: node
            .attr("timescale")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1),
        media: Vec::new(),
    };
    for child in &node.children {
        if child.name == "SegmentURL" {
            if let Some(media) = child.attr("media") {
                list.media.push(resolve(base, media));
            }
        }
    }
    list
}

pub fn parse_iso8601_duration(input: &str) -> Option<f64> {
    let input = input.trim();
    let rest = input.strip_prefix('P')?;
    let mut total = 0.0;
    let mut in_time = false;
    let mut number = String::new();
    for ch in rest.chars() {
        match ch {
            'T' => {
                in_time = true;
                number.clear();
            }
            '0'..='9' | '.' => number.push(ch),
            'D' | 'H' | 'M' | 'S' if !number.is_empty() => {
                let value: f64 = number.parse().ok()?;
                total += match ch {
                    'D' => value * 86400.0,
                    'H' => value * 3600.0,
                    'M' => {
                        if in_time {
                            value * 60.0
                        } else {
                            value * 30.0 * 86400.0
                        }
                    }
                    'S' => value,
                    _ => 0.0,
                };
                number.clear();
            }
            _ => number.clear(),
        }
    }
    let _ = rest;
    Some(total)
}

fn format_number(value: u64, fmt: Option<&str>) -> String {
    match fmt {
        Some(f) if f.starts_with('%') => {
            let digits: usize = f
                .trim_start_matches('%')
                .trim_end_matches('d')
                .trim_start_matches('0')
                .parse()
                .unwrap_or(0);
            if digits > 0 {
                format!("{value:0width$}", width = digits)
            } else {
                value.to_string()
            }
        }
        _ => value.to_string(),
    }
}

pub fn substitute(
    template: &str,
    number: Option<u64>,
    time: Option<u64>,
    rep_id: &str,
    bandwidth: Option<u64>,
) -> String {
    let mut out = String::with_capacity(template.len() + 8);
    let bytes = template.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' {
            if let Some(end) = template[i + 1..].find('$') {
                let token = &template[i + 1..i + 1 + end];
                let (name, fmt) = match token.split_once('%') {
                    Some((n, f)) => (n, Some(format!("%{f}"))),
                    None => (token, None),
                };
                match name {
                    "Number" => {
                        if let Some(n) = number {
                            out.push_str(&format_number(n, fmt.as_deref()));
                        }
                    }
                    "Time" => {
                        if let Some(t) = time {
                            out.push_str(&format_number(t, fmt.as_deref()));
                        }
                    }
                    "RepresentationID" => out.push_str(rep_id),
                    "Bandwidth" => {
                        if let Some(b) = bandwidth {
                            out.push_str(&bandwidth_id(b));
                        }
                    }
                    "$$" => out.push('$'),
                    _ => {
                        out.push('$');
                        out.push_str(token);
                        out.push('$');
                    }
                }
                i += end + 2;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

fn bandwidth_id(b: u64) -> String {
    b.to_string()
}

#[derive(Debug, Clone, Default)]
pub struct DashPlan {
    pub init: Option<String>,
    pub segments: Vec<String>,
    pub container: String,
}

pub fn build_plan(
    manifest: &DashManifest,
    rep_id: &str,
    base_url: &str,
) -> Result<DashPlan, String> {
    let rep = manifest
        .reps
        .iter()
        .find(|r| r.id == rep_id)
        .ok_or_else(|| "selected representation is no longer available".to_string())?;
    let base = rep.base.clone().unwrap_or_else(|| base_url.to_string());
    if rep.direct {
        let url = rep.url.clone().unwrap_or_else(|| base.clone());
        return Ok(DashPlan {
            init: None,
            segments: vec![url],
            container: "mp4".into(),
        });
    }
    if let Some(list) = &rep.segment_list {
        return Ok(DashPlan {
            init: list.initialization.as_deref().map(|u| resolve(&base, u)),
            segments: list.media.clone(),
            container: "mp4".into(),
        });
    }
    let Some(tpl) = &rep.template else {
        return Err("this DASH stream uses an unsupported addressing scheme".into());
    };
    let Some(media) = &tpl.media else {
        return Err("DASH segment template has no media pattern".into());
    };
    let timescale = tpl.timescale.max(1);
    let mut segments = Vec::new();
    let mut init = None;
    if let Some(ini) = &tpl.initialization {
        init = Some(resolve(
            &base,
            &substitute(ini, None, None, &rep.id, rep.bandwidth),
        ));
    }

    if !tpl.timeline.is_empty() {
        let mut number = tpl.start_number.max(1);
        let mut time_cursor: i64 = 0;
        for s in &tpl.timeline {
            let mut t = s.t.unwrap_or(time_cursor);
            let mut repeats = s.r + 1;
            if s.r < 0 {
                let total = manifest.duration.unwrap_or(0.0);
                let end = (total * timescale as f64) as i64;
                repeats = ((end - t) / s.d.max(1) as i64).max(1);
            }
            for _ in 0..repeats.max(1) {
                let url = substitute(
                    media,
                    Some(number),
                    Some(t.max(0) as u64),
                    &rep.id,
                    rep.bandwidth,
                );
                segments.push(resolve(&base, &url));
                number += 1;
                t += s.d as i64;
                time_cursor = t;
            }
        }
    } else if let Some(duration) = tpl.duration {
        let total_duration = manifest
            .duration
            .ok_or_else(|| "DASH manifest is missing a duration".to_string())?;
        let seg_duration = duration as f64 / timescale as f64;
        if seg_duration <= 0.0 {
            return Err("invalid DASH segment duration".into());
        }
        let count = (total_duration / seg_duration).ceil() as u64;
        for i in 0..count {
            let number = tpl.start_number.max(1) + i;
            let t = (i * duration) as u64;
            let url = substitute(media, Some(number), Some(t), &rep.id, rep.bandwidth);
            segments.push(resolve(&base, &url));
        }
    } else {
        return Err("DASH template has neither duration nor timeline".into());
    }

    Ok(DashPlan {
        init,
        segments,
        container: "mp4".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_iso_durations() {
        assert_eq!(parse_iso8601_duration("PT1H2M3S"), Some(3723.0));
        assert_eq!(parse_iso8601_duration("PT30.5S"), Some(30.5));
        assert_eq!(parse_iso8601_duration("P1DT1H"), Some(90000.0));
        assert_eq!(parse_iso8601_duration("nope"), None);
    }

    #[test]
    fn substitutes_tokens() {
        let out = substitute(
            "seg-$Number%05d$-$Time$-$RepresentationID$.m4s",
            Some(7),
            Some(0),
            "v0",
            None,
        );
        assert_eq!(out, "seg-00007-0-v0.m4s");
    }

    #[test]
    fn parses_dash_template_manifest() {
        let xml = r#"<?xml version="1.0"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" mediaPresentationDuration="PT10S">
  <Period>
    <AdaptationSet contentType="video" mimeType="video/mp4">
      <SegmentTemplate timescale="1000" duration="2000" startNumber="1"
         media="video/$RepresentationID$/seg-$Number$.m4s"
         initialization="video/$RepresentationID$/init.mp4"/>
      <Representation id="v0" bandwidth="2000000" width="1920" height="1080" codecs="avc1.640028"/>
      <Representation id="v1" bandwidth="800000" width="1280" height="720"/>
    </AdaptationSet>
    <AdaptationSet contentType="audio" mimeType="audio/mp4">
      <SegmentTemplate timescale="1000" duration="4000" media="audio/seg-$Number$.m4s" initialization="audio/init.mp4"/>
      <Representation id="a0" bandwidth="128000"/>
    </AdaptationSet>
  </Period>
</MPD>"#;
        let manifest = parse(xml, "https://cdn.test/movie/manifest.mpd").unwrap();
        assert_eq!(manifest.reps.len(), 3);
        assert!(!manifest.drm);
        let plan = build_plan(&manifest, "v0", "https://cdn.test/movie/manifest.mpd").unwrap();
        assert_eq!(
            plan.init.as_deref(),
            Some("https://cdn.test/movie/video/v0/init.mp4")
        );
        assert_eq!(plan.segments.len(), 5);
        assert_eq!(
            plan.segments[0],
            "https://cdn.test/movie/video/v0/seg-1.m4s"
        );
        let audio = build_plan(&manifest, "a0", "https://cdn.test/movie/manifest.mpd").unwrap();
        assert_eq!(audio.segments.len(), 3);
    }

    #[test]
    fn detects_drm() {
        let xml = r#"<MPD mediaPresentationDuration="PT4S"><Period><AdaptationSet mimeType="video/mp4">
        <ContentProtection schemeIdUri="urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed"/>
        <Representation id="v" bandwidth="100"><BaseURL>file.mp4</BaseURL></Representation>
        </AdaptationSet></Period></MPD>"#;
        let manifest = parse(xml, "https://cdn.test/m.mpd").unwrap();
        assert!(manifest.drm);
        assert!(manifest.reps[0].direct);
    }

    #[test]
    fn resolves_nested_base_url() {
        let xml = r#"<MPD mediaPresentationDuration="PT4S"><BaseURL>https://cdn.test/path/</BaseURL><Period>
        <AdaptationSet mimeType="video/mp4"><Representation id="v" bandwidth="100"><BaseURL>file.mp4</BaseURL></Representation></AdaptationSet>
        </Period></MPD>"#;
        let manifest = parse(xml, "https://ignored.test/m.mpd").unwrap();
        assert_eq!(
            manifest.reps[0].url.as_deref(),
            Some("https://cdn.test/path/file.mp4")
        );
    }
}
