//! XMLTV times (specs/009-tv-guide research.md R6): `YYYYMMDDhhmm[ss]` with an optional
//! `±hhmm` offset. Stored as UTC; no offset means UTC and is reported.

use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, TimeZone, Utc};

/// A parsed time: the UTC moment, and whether the text had an offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuideTime {
    pub at: DateTime<Utc>,
    pub had_offset: bool,
}

/// Parse an XMLTV time, or `None` when it isn't one.
pub fn parse(text: &str) -> Option<GuideTime> {
    let text = text.trim();
    let (stamp, offset) = match text.split_once(char::is_whitespace) {
        Some((stamp, offset)) => (stamp, Some(offset.trim())),
        None => (text, None),
    };
    let (date_time, seconds) = match stamp.len() {
        14 => (&stamp[..12], &stamp[12..]),
        12 => (stamp, "00"),
        _ => return None,
    };
    if !stamp.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let num = |s: &str| s.parse::<u32>().ok();
    let date = NaiveDate::from_ymd_opt(
        date_time[..4].parse().ok()?,
        num(&date_time[4..6])?,
        num(&date_time[6..8])?,
    )?;
    let naive: NaiveDateTime = date.and_hms_opt(
        num(&date_time[8..10])?,
        num(&date_time[10..12])?,
        num(seconds)?,
    )?;
    match offset {
        None | Some("") => Some(GuideTime {
            at: Utc.from_utc_datetime(&naive),
            had_offset: false,
        }),
        Some(offset) => {
            let offset = parse_offset(offset)?;
            let at = offset
                .from_local_datetime(&naive)
                .single()?
                .with_timezone(&Utc);
            Some(GuideTime {
                at,
                had_offset: true,
            })
        }
    }
}

/// `+hhmm` or `-hhmm`, at most 14 hours.
fn parse_offset(text: &str) -> Option<FixedOffset> {
    let (sign, digits) = match text.as_bytes().first()? {
        b'+' => (1, &text[1..]),
        b'-' => (-1, &text[1..]),
        _ => return None,
    };
    if digits.len() != 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hours: i32 = digits[..2].parse().ok()?;
    let minutes: i32 = digits[2..].parse().ok()?;
    if hours > 14 || minutes > 59 {
        return None;
    }
    FixedOffset::east_opt(sign * (hours * 3600 + minutes * 60))
}

// 009 T006.
#[cfg(test)]
mod tests {
    use super::*;

    fn utc(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn offsets_become_utc() {
        let t = parse("20261223200000 +0100").unwrap();
        assert_eq!(t.at, utc("2026-12-23T19:00:00Z"));
        assert!(t.had_offset);
        assert_eq!(
            parse("20261223200000 -0530").unwrap().at,
            utc("2026-12-24T01:30:00Z")
        );
        assert_eq!(
            parse("20261223200000 +0000").unwrap().at,
            utc("2026-12-23T20:00:00Z")
        );
    }

    #[test]
    fn short_forms_and_no_offset() {
        let t = parse("202612232000").unwrap();
        assert_eq!(t.at, utc("2026-12-23T20:00:00Z"));
        assert!(!t.had_offset, "no offset means UTC and is reported");
        assert_eq!(
            parse("202612232000 +0200").unwrap().at,
            utc("2026-12-23T18:00:00Z")
        );
        assert_eq!(
            parse("  20261223200030  ").unwrap().at,
            utc("2026-12-23T20:00:30Z")
        );
    }

    #[test]
    fn invalid_times_are_refused() {
        for bad in [
            "",
            "2026122320",
            "20261323200000",
            "20261232200000",
            "20261223250000",
            "20261223206000",
            "2026-12-23T20:00",
            "20261223200000 +2500",
            "20261223200000 0100",
            "20261223200000 +01",
            "2026122320000x",
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_programme_across_a_daylight_saving_change_keeps_its_length() {
        // Europe/Berlin, 2026-10-25: 01:30 +0200 (summer) to 02:30 +0100 (winter) is 2 hours.
        let start = parse("20261025013000 +0200").unwrap().at;
        let end = parse("20261025023000 +0100").unwrap().at;
        assert_eq!((end - start).num_minutes(), 120);
    }
}
