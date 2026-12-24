//! The streaming XMLTV parser (specs/009-tv-guide research.md R1, R5, R6, R11).
//!
//! One event at a time with `quick-xml`, which never loads a DTD or expands entities itself.
//! A `DOCTYPE` with an internal subset, any entity reference other than the five predefined
//! ones and character references, nesting deeper than [`DEPTH_MAX`] and declared encodings
//! other than UTF-8 refuse the file. Nothing the file names is fetched.

use std::collections::HashMap;
use std::io::BufRead;

use chrono::{DateTime, Duration, Utc};
use quick_xml::escape::EscapeError;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use super::{
    DEPTH_MAX, DESCRIPTION_MAX, GuideChannel, GuideProgramme, NAME_MAX, ParsedGuide, TITLE_MAX,
    WINDOW_AHEAD_HOURS, WINDOW_BACK_HOURS, clean, is_unpacked_limit, names, times,
};
use crate::models::guide::{GuideError, GuideSkipCount, GuideSkipReason};

/// Counts the parser enforces while reading (data-model.md "Constants").
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub channels: usize,
    pub programmes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            channels: super::GUIDE_CHANNELS_MAX,
            programmes: super::GUIDE_PROGRAMMES_MAX,
        }
    }
}

/// Parse a whole guide with the default limits.
pub fn parse(input: impl BufRead, now: DateTime<Utc>) -> Result<ParsedGuide, GuideError> {
    parse_with(input, now, Limits::default())
}

/// The text field being collected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    DisplayName,
    Title,
    Desc,
}

#[derive(Debug, Default)]
struct RawChannel {
    id: String,
    name: Option<String>,
}

#[derive(Debug, Default)]
struct RawProgramme {
    channel: String,
    start: String,
    stop: Option<String>,
    title: Option<String>,
    desc: Option<String>,
}

/// Parse a whole guide with `limits`.
pub fn parse_with(
    input: impl BufRead,
    now: DateTime<Utc>,
    limits: Limits,
) -> Result<ParsedGuide, GuideError> {
    let mut reader = Reader::from_reader(input);
    let mut buf = Vec::new();
    let mut depth = 0usize;
    let mut root_seen = false;
    let mut attribution = None;
    let mut channels: Vec<RawChannel> = Vec::new();
    let mut programmes: Vec<RawProgramme> = Vec::new();
    let mut channel: Option<RawChannel> = None;
    let mut programme: Option<RawProgramme> = None;
    let mut capture: Option<(Field, String)> = None;

    loop {
        let event = reader.read_event_into(&mut buf).map_err(map_error)?;
        match event {
            Event::Eof => break,
            Event::Decl(decl) => {
                if let Some(encoding) = decl.encoding() {
                    let encoding = encoding.map_err(|_| GuideError::Damaged)?;
                    let encoding = encoding.trim().to_ascii_lowercase();
                    if encoding != "utf-8" && encoding != "utf8" {
                        return Err(GuideError::UnsupportedEncoding);
                    }
                }
            }
            Event::DocType(doctype) => {
                // An internal subset can declare entities; a plain reference to xmltv.dtd
                // can't do anything here, since no DTD is ever loaded.
                if doctype.html_content().contains('[') {
                    return Err(GuideError::UnsafeXml);
                }
            }
            Event::Start(start) => {
                depth += 1;
                if depth > DEPTH_MAX {
                    return Err(GuideError::UnsafeXml);
                }
                open(
                    &start,
                    depth,
                    &mut root_seen,
                    &mut attribution,
                    &mut channel,
                    &mut programme,
                    &mut capture,
                    (&channels, &programmes, limits),
                )?;
            }
            Event::Empty(start) => {
                if depth + 1 > DEPTH_MAX {
                    return Err(GuideError::UnsafeXml);
                }
                open(
                    &start,
                    depth + 1,
                    &mut root_seen,
                    &mut attribution,
                    &mut channel,
                    &mut programme,
                    &mut capture,
                    (&channels, &programmes, limits),
                )?;
                close(
                    local(&start),
                    depth + 1,
                    &mut channel,
                    &mut programme,
                    &mut capture,
                    &mut channels,
                    &mut programmes,
                );
            }
            Event::End(end) => {
                let name = end.local_name();
                close(
                    name.as_ref().as_bytes(),
                    depth,
                    &mut channel,
                    &mut programme,
                    &mut capture,
                    &mut channels,
                    &mut programmes,
                );
                depth = depth.saturating_sub(1);
            }
            Event::Text(text) => {
                if let Some((_, value)) = capture.as_mut() {
                    value.push_str(&text.html_content());
                }
            }
            Event::CData(data) => {
                if let Some((_, value)) = capture.as_mut() {
                    value.push_str(&data.into_inner());
                }
            }
            Event::GeneralRef(reference) => {
                // Resolved wherever it appears, so an unknown entity anywhere refuses the file.
                let c = resolve(&reference.html_content())?;
                if let Some((_, value)) = capture.as_mut() {
                    value.push(c);
                }
            }
            _ => {}
        }
        buf.clear();
    }
    if !root_seen {
        return Err(GuideError::NotXmltv);
    }
    if depth != 0 {
        return Err(GuideError::Damaged);
    }
    Ok(finish(attribution, channels, programmes, now))
}

/// The local name of an element as bytes.
fn local<'a>(start: &'a BytesStart<'_>) -> &'a [u8] {
    let full = start.name().into_inner().as_bytes();
    match full.iter().rposition(|&b| b == b':') {
        Some(i) => &full[i + 1..],
        None => full,
    }
}

/// An attribute value, unescaped; an unknown entity refuses the file.
fn attribute(start: &BytesStart<'_>, key: &[u8]) -> Result<Option<String>, GuideError> {
    for attr in start.attributes() {
        let attr = attr.map_err(|_| GuideError::Damaged)?;
        if attr.key.local_name().as_ref().as_bytes() == key {
            // Resolves only the five predefined entities and character references.
            return attr
                .normalized_value(XmlVersion::Implicit1_0)
                .map(|v| Some(v.into_owned()))
                .map_err(map_error);
        }
    }
    Ok(None)
}

#[allow(clippy::too_many_arguments)]
fn open(
    start: &BytesStart<'_>,
    depth: usize,
    root_seen: &mut bool,
    attribution: &mut Option<String>,
    channel: &mut Option<RawChannel>,
    programme: &mut Option<RawProgramme>,
    capture: &mut Option<(Field, String)>,
    (channels, programmes, limits): (&[RawChannel], &[RawProgramme], Limits),
) -> Result<(), GuideError> {
    let name = local(start);
    if !*root_seen {
        *root_seen = true;
        if name != b"tv" {
            return Err(GuideError::NotXmltv);
        }
        let credit = match attribute(start, b"source-info-name")? {
            Some(v) => Some(v),
            None => attribute(start, b"generator-info-name")?,
        };
        *attribution = credit.map(|v| clean(&v, 200)).filter(|v| !v.is_empty());
        return Ok(());
    }
    match (depth, name) {
        (2, b"channel") => {
            if channels.len() >= limits.channels {
                return Err(GuideError::TooManyChannels);
            }
            *channel = Some(RawChannel {
                id: attribute(start, b"id")?.unwrap_or_default(),
                name: None,
            });
        }
        (2, b"programme") => {
            if programmes.len() >= limits.programmes {
                return Err(GuideError::TooManyProgrammes);
            }
            *programme = Some(RawProgramme {
                channel: attribute(start, b"channel")?.unwrap_or_default(),
                start: attribute(start, b"start")?.unwrap_or_default(),
                stop: attribute(start, b"stop")?,
                title: None,
                desc: None,
            });
        }
        (3, b"display-name") if channel.as_ref().is_some_and(|c| c.name.is_none()) => {
            *capture = Some((Field::DisplayName, String::new()));
        }
        (3, b"title") if programme.as_ref().is_some_and(|p| p.title.is_none()) => {
            *capture = Some((Field::Title, String::new()));
        }
        (3, b"desc") if programme.as_ref().is_some_and(|p| p.desc.is_none()) => {
            *capture = Some((Field::Desc, String::new()));
        }
        _ => {}
    }
    Ok(())
}

fn close(
    name: &[u8],
    depth: usize,
    channel: &mut Option<RawChannel>,
    programme: &mut Option<RawProgramme>,
    capture: &mut Option<(Field, String)>,
    channels: &mut Vec<RawChannel>,
    programmes: &mut Vec<RawProgramme>,
) {
    match (depth, name) {
        (3, b"display-name" | b"title" | b"desc") => {
            if let Some((field, value)) = capture.take() {
                match field {
                    Field::DisplayName => {
                        if let Some(c) = channel.as_mut() {
                            c.name = Some(value);
                        }
                    }
                    Field::Title => {
                        if let Some(p) = programme.as_mut() {
                            p.title = Some(value);
                        }
                    }
                    Field::Desc => {
                        if let Some(p) = programme.as_mut() {
                            p.desc = Some(value);
                        }
                    }
                }
            }
        }
        (2, b"channel") => channels.extend(channel.take()),
        (2, b"programme") => programmes.extend(programme.take()),
        _ => {}
    }
}

/// The character an entity or character reference stands for. Only the five predefined XML
/// entities and numeric references are accepted.
fn resolve(reference: &str) -> Result<char, GuideError> {
    if let Some(number) = reference.strip_prefix('#') {
        let value = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => number.parse(),
        }
        .map_err(|_| GuideError::Damaged)?;
        return char::from_u32(value).ok_or(GuideError::Damaged);
    }
    match reference {
        "lt" => Ok('<'),
        "gt" => Ok('>'),
        "amp" => Ok('&'),
        "apos" => Ok('\''),
        "quot" => Ok('"'),
        _ => Err(GuideError::UnsafeXml),
    }
}

fn map_error(err: quick_xml::Error) -> GuideError {
    match err {
        quick_xml::Error::Io(io) if is_unpacked_limit(&io) => GuideError::TooLargeUnpacked,
        quick_xml::Error::Escape(EscapeError::UnrecognizedEntity(..)) => GuideError::UnsafeXml,
        _ => GuideError::Damaged,
    }
}

/// Channels deduplicated and keyed; programmes matched to them, timed, deduplicated, completed
/// and cut to the window; the report counted (research.md R5, R6, R11).
fn finish(
    attribution: Option<String>,
    raw_channels: Vec<RawChannel>,
    raw_programmes: Vec<RawProgramme>,
    now: DateTime<Utc>,
) -> ParsedGuide {
    let mut out = ParsedGuide {
        attribution,
        ..ParsedGuide::default()
    };

    // Channels: the first of each ID (ignoring case) wins.
    let mut by_key: HashMap<String, usize> = HashMap::new();
    for raw in raw_channels {
        let id = clean(&raw.id, NAME_MAX);
        if id.is_empty() {
            continue;
        }
        let id_key = names::id_key(&id);
        if by_key.contains_key(&id_key) {
            continue;
        }
        let mut display_name = clean(raw.name.as_deref().unwrap_or(""), NAME_MAX);
        if display_name.is_empty() {
            display_name = id.clone();
        }
        by_key.insert(id_key.clone(), out.channels.len());
        out.channels.push(GuideChannel {
            name_key: names::name_key(&display_name),
            channel_id: id,
            id_key,
            display_name,
            name_unique: false,
        });
    }
    let mut name_counts: HashMap<&str, usize> = HashMap::new();
    for c in &out.channels {
        *name_counts.entry(c.name_key.as_str()).or_default() += 1;
    }
    let unique: Vec<bool> = out
        .channels
        .iter()
        .map(|c| !c.name_key.is_empty() && name_counts[c.name_key.as_str()] == 1)
        .collect();
    for (c, u) in out.channels.iter_mut().zip(unique) {
        c.name_unique = u;
    }

    // Programmes per channel.
    let mut skipped: HashMap<GuideSkipReason, u32> = HashMap::new();
    let mut per_channel: Vec<Vec<(GuideProgramme, bool)>> = vec![Vec::new(); out.channels.len()];
    for raw in raw_programmes {
        let Some(&channel) = by_key.get(&names::id_key(&raw.channel)) else {
            *skipped.entry(GuideSkipReason::UnknownChannel).or_default() += 1;
            continue;
        };
        let Some(start) = times::parse(&raw.start) else {
            *skipped.entry(GuideSkipReason::InvalidTime).or_default() += 1;
            continue;
        };
        let stop = match raw.stop.as_deref().map(times::parse) {
            Some(None) => {
                *skipped.entry(GuideSkipReason::InvalidTime).or_default() += 1;
                continue;
            }
            Some(Some(stop)) => Some(stop),
            None => None,
        };
        if stop.is_some_and(|stop| stop.at <= start.at) {
            *skipped.entry(GuideSkipReason::EndsBeforeStart).or_default() += 1;
            continue;
        }
        let mut title = clean(raw.title.as_deref().unwrap_or(""), TITLE_MAX);
        if title.is_empty() {
            title = "Untitled programme".to_owned();
        }
        let description = raw
            .desc
            .as_deref()
            .map(|d| clean(d, DESCRIPTION_MAX))
            .filter(|d| !d.is_empty());
        let without_offset = !start.had_offset || stop.is_some_and(|s| !s.had_offset);
        per_channel[channel].push((
            GuideProgramme {
                channel,
                start: start.at,
                end: stop.map(|s| s.at),
                title,
                description,
            },
            without_offset,
        ));
    }

    let from = now - Duration::hours(WINDOW_BACK_HOURS);
    let until = now + Duration::hours(WINDOW_AHEAD_HOURS);
    for list in &mut per_channel {
        list.sort_by_key(|a| (a.0.start, a.0.end));
        // Exact duplicates are kept once.
        let before = list.len();
        list.dedup_by(|b, a| {
            a.0.start == b.0.start && a.0.end == b.0.end && a.0.title == b.0.title
        });
        let duplicates = (before - list.len()) as u32;
        if duplicates > 0 {
            *skipped.entry(GuideSkipReason::Duplicate).or_default() += duplicates;
        }
        // A missing end is the next start; an overlap ends where the next one starts.
        let starts: Vec<DateTime<Utc>> = list.iter().map(|(p, _)| p.start).collect();
        for (i, (p, _)) in list.iter_mut().enumerate() {
            if let Some(&next) = starts.get(i + 1) {
                p.end = Some(p.end.map_or(next, |end| end.min(next)));
            }
        }
        for (p, without_offset) in list.drain(..) {
            if p.end.is_some_and(|end| end <= p.start) {
                // Two programmes starting at the same moment: the first one is kept.
                *skipped.entry(GuideSkipReason::Duplicate).or_default() += 1;
                continue;
            }
            let in_window = p.start < until && p.end.map_or(p.start > from, |end| end > from);
            if !in_window {
                out.report.outside_window += 1;
                continue;
            }
            if without_offset {
                out.report.without_offset += 1;
            }
            out.programmes.push(p);
        }
    }

    out.report.guide_channels = out.channels.len() as u32;
    out.report.programmes_kept = out.programmes.len() as u32;
    let mut skipped: Vec<GuideSkipCount> = skipped
        .into_iter()
        .map(|(reason, count)| GuideSkipCount { reason, count })
        .collect();
    skipped.sort_by_key(|s| s.reason as u8);
    out.report.skipped = skipped;
    out
}

// 009 T008.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide::{GuideProgramme, read_bytes};
    use crate::models::guide::{GuideSkipCount, GuideSkipReason};
    use chrono::{Duration, FixedOffset, TimeZone};
    use std::io::Write;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap()
    }

    fn at(minutes: i64) -> DateTime<Utc> {
        now() + Duration::minutes(minutes)
    }

    /// Fill `{T<minutes>,<form>}` and `{LONG}` placeholders relative to [`now`].
    pub(crate) fn fill(text: &str) -> String {
        let re = regex::Regex::new(r"\{T([+-]\d+),([^}]+)\}").unwrap();
        let out = re.replace_all(text, |c: &regex::Captures<'_>| {
            let t = at(c[1].parse().unwrap());
            match &c[2] {
                "none" => t.format("%Y%m%d%H%M%S").to_string(),
                "short" => t.format("%Y%m%d%H%M").to_string(),
                offset => {
                    let sign = if offset.starts_with('-') { -1 } else { 1 };
                    let h: i32 = offset[1..3].parse().unwrap();
                    let m: i32 = offset[3..5].parse().unwrap();
                    let tz = FixedOffset::east_opt(sign * (h * 3600 + m * 60)).unwrap();
                    format!("{} {offset}", t.with_timezone(&tz).format("%Y%m%d%H%M%S"))
                }
            }
        });
        out.replace("{LONG}", &"X".repeat(300))
    }

    fn fixture(name: &str) -> String {
        let path = format!(
            "{}/tests/fixtures/guides/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        fill(&std::fs::read_to_string(path).unwrap())
    }

    fn sample() -> ParsedGuide {
        read_bytes(fixture("sample.xml").as_bytes(), now()).unwrap()
    }

    fn gzip(bytes: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        e.write_all(bytes).unwrap();
        e.finish().unwrap()
    }

    fn programme<'a>(g: &'a ParsedGuide, title: &str) -> &'a GuideProgramme {
        g.programmes
            .iter()
            .find(|p| p.title == title)
            .unwrap_or_else(|| panic!("no programme {title:?} in {:#?}", g.programmes))
    }

    #[test]
    fn channels_keep_the_first_of_an_id_and_know_shared_names() {
        let g = sample();
        let ids: Vec<_> = g.channels.iter().map(|c| c.channel_id.as_str()).collect();
        assert_eq!(ids, ["News.One", "movies.two", "dup.a", "dup.b"]);
        let names: Vec<_> = g.channels.iter().map(|c| c.display_name.as_str()).collect();
        assert_eq!(
            names,
            ["News One", "Movies Two", "Shared Name", "Shared-Name"]
        );
        let unique: Vec<_> = g.channels.iter().map(|c| c.name_unique).collect();
        assert_eq!(unique, [true, true, false, false]);
        assert_eq!(g.channels[0].id_key, "news.one");
        assert_eq!(g.channels[1].name_key, "moviestwo");
        assert_eq!(g.attribution.as_deref(), Some("Sample Guide Co."));
    }

    #[test]
    fn programmes_are_cleaned_timed_and_completed() {
        let g = sample();
        let news = programme(&g, "Evening & News \u{2014} live");
        assert_eq!((news.start, news.end), (at(-30), Some(at(30))));
        assert_eq!(news.description.as_deref(), Some("Today's news."));
        assert_eq!(g.channels[news.channel].channel_id, "News.One");

        // A programme for "news.one" belongs to "News.One": IDs are compared ignoring case.
        let weather = programme(&g, "Weather");
        assert_eq!(weather.channel, news.channel);
        assert_eq!((weather.start, weather.end), (at(30), Some(at(60))));

        // No stop: it ends when the next one starts.
        let late = programme(&g, "Late Show");
        assert_eq!((late.start, late.end), (at(60), Some(at(90))));
        assert_eq!(programme(&g, "Night").end, Some(at(120)));

        // Overlap: the later-starting programme wins from its start.
        assert_eq!(programme(&g, "Film A").end, Some(at(10)));
        assert_eq!(programme(&g, "Film B").start, at(10));

        // The last programme of a channel without stop has no end; titles are capped.
        let long = programme(&g, &"X".repeat(200));
        assert_eq!((long.start, long.end), (at(80), None));

        assert_eq!(programme(&g, "Untitled programme").start, at(-5));
    }

    #[test]
    fn the_report_counts_what_was_kept_and_left_out() {
        let g = sample();
        let r = &g.report;
        assert_eq!(r.guide_channels, 4);
        assert_eq!(r.programmes_kept, 8);
        assert_eq!(g.programmes.len(), 8);
        assert_eq!(r.outside_window, 2);
        assert_eq!(r.without_offset, 2, "Late Show and Night");
        assert_eq!(r.matched_channels, 0, "filled when stored");
        let mut skipped = r.skipped.clone();
        skipped.sort_by_key(|s| format!("{:?}", s.reason));
        assert_eq!(
            skipped,
            [
                GuideSkipCount {
                    reason: GuideSkipReason::Duplicate,
                    count: 1
                },
                GuideSkipCount {
                    reason: GuideSkipReason::EndsBeforeStart,
                    count: 1
                },
                GuideSkipCount {
                    reason: GuideSkipReason::InvalidTime,
                    count: 1
                },
                GuideSkipCount {
                    reason: GuideSkipReason::UnknownChannel,
                    count: 1
                },
            ]
        );
    }

    #[test]
    fn only_the_window_is_kept() {
        let g = sample();
        for p in &g.programmes {
            assert!(p.end.unwrap_or(p.start) > at(-6 * 60), "{}", p.title);
            assert!(p.start < at(72 * 60), "{}", p.title);
        }
        assert!(
            g.programmes
                .iter()
                .all(|p| p.title != "Far ahead" && p.title != "Long ago")
        );
    }

    #[test]
    fn gzip_is_detected_by_its_bytes() {
        let plain = fixture("sample.xml");
        assert_eq!(
            read_bytes(&gzip(plain.as_bytes()), now()).unwrap(),
            sample()
        );
    }

    #[test]
    fn a_plain_doctype_is_accepted_but_one_that_defines_anything_is_not() {
        // sample.xml starts with `<!DOCTYPE tv SYSTEM "xmltv.dtd">`, as most real guides do;
        // the DTD it names is never fetched.
        assert_eq!(sample().channels.len(), 4);
        for (name, error) in [
            ("doctype.xml", GuideError::UnsafeXml),
            ("external.xml", GuideError::UnsafeXml),
            ("entity.xml", GuideError::UnsafeXml),
            ("nesting.xml", GuideError::UnsafeXml),
            ("latin1.xml", GuideError::UnsupportedEncoding),
            ("not_xmltv.xml", GuideError::NotXmltv),
        ] {
            assert_eq!(
                read_bytes(fixture(name).as_bytes(), now()),
                Err(error),
                "{name}"
            );
        }
    }

    #[test]
    fn damaged_files_are_refused() {
        let gz = gzip(fixture("sample.xml").as_bytes());
        assert_eq!(
            read_bytes(&gz[..gz.len() / 2], now()),
            Err(GuideError::Damaged)
        );
        assert_eq!(
            read_bytes(b"<tv><channel id=\"a\">", now()),
            Err(GuideError::Damaged)
        );
        assert_eq!(read_bytes(b"", now()), Err(GuideError::NotXmltv));
        assert_eq!(
            read_bytes(&[0xff, 0xfe, 0x00], now()),
            Err(GuideError::Damaged)
        );
    }

    #[test]
    fn counts_over_the_limits_are_refused() {
        let small = Limits {
            channels: 3,
            programmes: 5,
        };
        let text = fixture("sample.xml");
        assert_eq!(
            parse_with(text.as_bytes(), now(), small),
            Err(GuideError::TooManyChannels)
        );
        let small = Limits {
            channels: 10,
            programmes: 5,
        };
        assert_eq!(
            parse_with(text.as_bytes(), now(), small),
            Err(GuideError::TooManyProgrammes)
        );
    }

    #[test]
    fn a_gzip_bomb_stops_at_the_unpacked_limit() {
        // 2 MB of spaces inside <tv>, unpacked against a 1 MB limit.
        let mut bomb = b"<tv>".to_vec();
        bomb.extend(std::iter::repeat_n(b' ', 2 * 1024 * 1024));
        bomb.extend(b"</tv>");
        let gz = gzip(&bomb);
        assert!(gz.len() < 20 * 1024, "it compresses well: {}", gz.len());
        assert_eq!(
            crate::guide::read_bytes_with_limit(&gz, now(), 1024 * 1024),
            Err(GuideError::TooLargeUnpacked)
        );
    }

    // 009 T027: the shipped sample reads cleanly, also when an editor saved it with a BOM.
    #[test]
    fn the_docs_sample_guide_reads() {
        let sample = include_str!("../../../docs/samples/guide_sample.xml");
        let noon = Utc.with_ymd_and_hms(2026, 12, 24, 12, 0, 0).unwrap();
        for text in [sample.to_owned(), format!("\u{feff}{sample}")] {
            let guide = read_bytes(text.as_bytes(), noon).unwrap();
            assert_eq!(guide.channels.len(), 4);
            assert_eq!(
                guide.report.programmes_kept + guide.report.outside_window,
                64
            );
            assert_eq!(guide.report.without_offset, 0);
            assert!(guide.report.skipped.is_empty());
        }
    }
}
