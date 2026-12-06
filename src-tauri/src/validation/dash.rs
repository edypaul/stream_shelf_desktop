//! DASH manifests (research.md R3 stage 4): protection, and the URL of a first segment
//! (initialization if there is one) for the media sample.

use roxmltree::{Document, Node};
use url::Url;

use super::sniff;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DashError {
    /// A `ContentProtection` element.
    Protected,
    /// Not parseable, or no segment URL can be resolved.
    Unsupported,
}

/// Whether `bytes` are an XML document whose root is `MPD`.
pub fn is_mpd(bytes: &[u8]) -> bool {
    let start = sniff::text_start(bytes);
    if !start.starts_with(b"<") {
        return false;
    }
    let text = String::from_utf8_lossy(start);
    Document::parse(&text).is_ok_and(|doc| doc.root_element().tag_name().name() == "MPD")
}

/// Whether text that starts like XML names an `MPD` element early on, even when it was cut
/// short before the end (a manifest read up to a cap).
pub fn looks_like_mpd(bytes: &[u8]) -> bool {
    let start = sniff::text_start(bytes);
    start.starts_with(b"<") && start.windows(4).any(|w| w == b"<MPD" || w == b":MPD")
}

/// Whether a manifest declares `ContentProtection` (research.md R4). A manifest that does
/// not parse is searched as text.
pub fn is_protected(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(sniff::text_start(bytes));
    match Document::parse(&text) {
        Ok(doc) => doc
            .descendants()
            .any(|n| n.is_element() && n.tag_name().name() == "ContentProtection"),
        Err(_) => text.contains("ContentProtection"),
    }
}

fn children<'a, 'i>(node: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children()
        .filter(move |n| n.is_element() && n.tag_name().name() == name)
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &'static str) -> Option<Node<'a, 'i>> {
    children(node, name).next()
}

/// Apply this element's `BaseURL` (if any) to `base`.
fn with_base(node: Node<'_, '_>, base: &Url) -> Result<Url, DashError> {
    match child(node, "BaseURL").and_then(|b| b.text()) {
        Some(text) if !text.trim().is_empty() => {
            base.join(text.trim()).map_err(|_| DashError::Unsupported)
        }
        _ => Ok(base.clone()),
    }
}

fn has_own_base(node: Node<'_, '_>) -> bool {
    child(node, "BaseURL")
        .and_then(|b| b.text())
        .is_some_and(|t| !t.trim().is_empty())
}

/// Substitute `$RepresentationID$`, `$Bandwidth$` and `$Number$` (with `%0Nd` widths).
/// `$Time$` cannot be resolved without the timeline, so it is unsupported.
fn fill_template(template: &str, id: &str, bandwidth: &str, number: u64) -> Option<String> {
    let mut out = String::new();
    let mut parts = template.split('$');
    out.push_str(parts.next().unwrap_or(""));
    let mut inside = true;
    for part in parts {
        if inside {
            if part.is_empty() {
                out.push('$'); // "$$" escape
            } else {
                let (name, width) = match part.split_once('%') {
                    Some((n, fmt)) => (
                        n,
                        fmt.trim_start_matches('0')
                            .trim_end_matches('d')
                            .parse::<usize>()
                            .ok(),
                    ),
                    None => (part, None),
                };
                let value = match name {
                    "RepresentationID" => id.to_owned(),
                    "Bandwidth" => bandwidth.to_owned(),
                    "Number" => number.to_string(),
                    _ => return None,
                };
                match width {
                    Some(w) => out.push_str(&format!("{value:0>w$}")),
                    None => out.push_str(&value),
                }
            }
        } else {
            out.push_str(part);
        }
        inside = !inside;
    }
    // Balanced only if the last part was outside a `$…$` pair.
    inside.then_some(out)
}

fn is_kind(node: Node<'_, '_>, kind: &str) -> bool {
    node.attribute("contentType") == Some(kind)
        || node
            .attribute("mimeType")
            .is_some_and(|m| m.starts_with(&format!("{kind}/")))
        || children(node, "Representation").any(|r| {
            r.attribute("mimeType")
                .is_some_and(|m| m.starts_with(&format!("{kind}/")))
        })
}

/// The URL of the segment to sample for a manifest fetched from `base`.
pub fn sample_url(bytes: &[u8], base: &Url) -> Result<Url, DashError> {
    let text = String::from_utf8_lossy(sniff::text_start(bytes));
    let doc = Document::parse(&text).map_err(|_| DashError::Unsupported)?;
    let mpd = doc.root_element();
    if mpd.tag_name().name() != "MPD" {
        return Err(DashError::Unsupported);
    }
    if mpd
        .descendants()
        .any(|n| n.is_element() && n.tag_name().name() == "ContentProtection")
    {
        return Err(DashError::Protected);
    }

    let base = with_base(mpd, base)?;
    let period = child(mpd, "Period").ok_or(DashError::Unsupported)?;
    let base = with_base(period, &base)?;
    let sets: Vec<Node<'_, '_>> = children(period, "AdaptationSet").collect();
    let set = sets
        .iter()
        .find(|s| is_kind(**s, "video"))
        .or_else(|| sets.iter().find(|s| is_kind(**s, "audio")))
        .or_else(|| sets.first())
        .copied()
        .ok_or(DashError::Unsupported)?;
    let base = with_base(set, &base)?;
    let rep = child(set, "Representation").ok_or(DashError::Unsupported)?;
    let rep_base = with_base(rep, &base)?;
    let id = rep.attribute("id").unwrap_or("");
    let bandwidth = rep.attribute("bandwidth").unwrap_or("");

    // SegmentTemplate: the nearest one wins.
    if let Some(template) = [rep, set, period]
        .into_iter()
        .find_map(|n| child(n, "SegmentTemplate"))
    {
        let start: u64 = template
            .attribute("startNumber")
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);
        for attr in ["initialization", "media"] {
            if let Some(t) = template.attribute(attr)
                && let Some(path) = fill_template(t, id, bandwidth, start)
            {
                return rep_base.join(&path).map_err(|_| DashError::Unsupported);
            }
        }
        return Err(DashError::Unsupported);
    }
    // SegmentBase / SegmentList initialization, or the first listed segment.
    for container in ["SegmentBase", "SegmentList"] {
        if let Some(node) = [rep, set, period]
            .into_iter()
            .find_map(|n| child(n, container))
        {
            if let Some(src) = child(node, "Initialization").and_then(|i| i.attribute("sourceURL"))
            {
                return rep_base.join(src).map_err(|_| DashError::Unsupported);
            }
            if let Some(media) = child(node, "SegmentURL").and_then(|s| s.attribute("media")) {
                return rep_base.join(media).map_err(|_| DashError::Unsupported);
            }
        }
    }
    // A single-file representation: its own BaseURL is the media file.
    if has_own_base(rep) {
        return Ok(rep_base);
    }
    Err(DashError::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/media/");

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!("{FIX}{name}")).unwrap()
    }

    fn base() -> Url {
        Url::parse("https://cdn.example.com/dash/live/manifest.mpd").unwrap()
    }

    #[test]
    fn detects_mpd_documents() {
        assert!(is_mpd(&fixture("dash_plain.mpd")));
        assert!(!is_mpd(b"<html><body>MPD</body></html>"));
        assert!(!is_mpd(b"#EXTM3U"));
    }

    #[test]
    fn content_protection_is_protected() {
        assert_eq!(
            sample_url(&fixture("dash_drm.mpd"), &base()),
            Err(DashError::Protected)
        );
    }

    #[test]
    fn init_url_from_template_with_nested_base_urls() {
        let url = sample_url(&fixture("dash_plain.mpd"), &base()).unwrap();
        assert_eq!(
            url.as_str(),
            "https://cdn.example.com/dash/live/video/v720/init-2500000.mp4"
        );
    }

    #[test]
    fn unresolvable_manifest_is_unsupported() {
        assert_eq!(
            sample_url(&fixture("dash_unresolvable.mpd"), &base()),
            Err(DashError::Unsupported)
        );
        assert_eq!(sample_url(b"<MPD", &base()), Err(DashError::Unsupported));
    }

    #[test]
    fn segment_base_and_single_file_representations() {
        let mpd = br#"<MPD xmlns="urn:mpeg:dash:schema:mpd:2011"><Period><AdaptationSet mimeType="audio/mp4">
            <Representation id="a" bandwidth="1"><BaseURL>audio.mp4</BaseURL>
            <SegmentBase><Initialization sourceURL="audio-init.mp4"/></SegmentBase></Representation>
            </AdaptationSet></Period></MPD>"#;
        assert_eq!(
            sample_url(mpd, &base()).unwrap().as_str(),
            "https://cdn.example.com/dash/live/audio-init.mp4"
        );
        let single = br#"<MPD><Period><AdaptationSet><Representation id="v"><BaseURL>https://media.example.com/v.mp4</BaseURL></Representation></AdaptationSet></Period></MPD>"#;
        assert_eq!(
            sample_url(single, &base()).unwrap().as_str(),
            "https://media.example.com/v.mp4"
        );
    }

    #[test]
    fn template_substitution() {
        assert_eq!(
            fill_template("$RepresentationID$/seg-$Number%05d$.m4s", "v1", "9", 7).as_deref(),
            Some("v1/seg-00007.m4s")
        );
        assert_eq!(fill_template("a$$b", "", "", 1).as_deref(), Some("a$b"));
        assert_eq!(fill_template("$Time$.m4s", "", "", 1), None);
        assert_eq!(fill_template("broken$Number", "", "", 1), None);
    }
}
