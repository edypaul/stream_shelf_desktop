//! Builds the report text in the order of contracts/diagnostics-report.md.

use std::fmt::Write;

use chrono::{DateTime, FixedOffset};

use super::{LOG_LINES, Library, ReportInput, ScanLine, redact};
use crate::models::settings::Settings;

const NOT_AVAILABLE: &str = "Not available";

/// The report as plain text with LF line endings.
pub fn render(input: &ReportInput) -> String {
    let mut out = String::with_capacity(16 * 1024 + input.log_lines.len() * 160);
    // `fmt::Write` for a `String` never fails.
    let _ = write_report(&mut out, input);
    out
}

fn write_report(out: &mut String, input: &ReportInput) -> std::fmt::Result {
    writeln!(out, "StreamShelf diagnostics report")?;
    writeln!(out, "Created: {}", input.created_at)?;
    writeln!(
        out,
        "This report contains no channel, playlist or source names, stream addresses or folders."
    )?;

    writeln!(out, "\n== App ==")?;
    writeln!(out, "Version: {}", input.app_version)?;
    let data_version = input
        .schema_version
        .map_or_else(|| "unknown".to_owned(), |v| v.to_string());
    writeln!(
        out,
        "Data version: {data_version} (supports up to {})",
        input.supported_schema_version
    )?;
    writeln!(out, "Data store: {}", input.data_store)?;
    writeln!(out, "Windows: {}", input.windows)?;

    writeln!(out, "\n== Library ==")?;
    match &input.library {
        Some(library) => write_library(out, library, input.settings.as_ref())?,
        None => writeln!(out, "{NOT_AVAILABLE}")?,
    }
    match &input.backups.newest {
        Some((version, at)) => writeln!(
            out,
            "Backups: {} (newest v{version}, {at})",
            input.backups.count
        )?,
        None => writeln!(out, "Backups: 0")?,
    }

    writeln!(out, "\n== Settings ==")?;
    match &input.settings {
        Some(s) => {
            writeln!(
                out,
                "Check on start: {}; freshness: {} h; concurrent checks: {}; timeout: {} s",
                yes_no(s.scan_on_startup),
                s.cache_ttl_hours,
                s.max_concurrent_checks,
                s.network_timeout_secs
            )?;
            writeln!(
                out,
                "Show logos: {}; keep history: {}",
                yes_no(s.show_channel_logos),
                yes_no(s.keep_playback_history)
            )?;
        }
        None => writeln!(out, "{NOT_AVAILABLE}")?,
    }

    writeln!(out, "\n== Recent scans (newest first, up to 5) ==")?;
    match &input.scans {
        Some(scans) if scans.is_empty() => writeln!(out, "No scans yet")?,
        Some(scans) => {
            for scan in scans {
                writeln!(out, "{}", scan_line(scan))?;
            }
        }
        None => writeln!(out, "{NOT_AVAILABLE}")?,
    }

    writeln!(out, "\n== Log (last {LOG_LINES} lines, filtered) ==")?;
    if input.log_lines.is_empty() {
        writeln!(out, "No log lines")?;
    }
    for line in &input.log_lines {
        writeln!(out, "{}", redact::line(line))?;
    }
    Ok(())
}

fn write_library(out: &mut String, l: &Library, settings: Option<&Settings>) -> std::fmt::Result {
    writeln!(
        out,
        "Sources: {} ({} on, {} off; {} files, {} web)",
        l.sources,
        l.sources_on,
        l.sources - l.sources_on,
        l.file_sources,
        l.web_sources
    )?;
    writeln!(
        out,
        "Channels: {} ({} shown in Discover)",
        l.channels, l.shown
    )?;
    writeln!(
        out,
        "Health: {} working, {} unstable, {} not working, {} not checked",
        l.healthy, l.degraded, l.unavailable, l.unknown
    )?;
    writeln!(
        out,
        "Playlists: {}, entries: {} ({} in your sources)",
        l.playlists, l.entries, l.connected
    )?;
    let history = settings.map_or("unknown", |s| on_off(s.keep_playback_history));
    writeln!(out, "Recently Played: {} (history {history})", l.recent)
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn on_off(value: bool) -> &'static str {
    if value { "on" } else { "off" }
}

fn parse(at: &str) -> Option<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(at).ok()
}

/// `2026-12-07 21:07:06 UTC  manual  stopped  checked=… working=… unstable=… not_working=…  15 min 48 s`
fn scan_line(scan: &ScanLine) -> String {
    let start = parse(&scan.started_at).map_or_else(
        || scan.started_at.clone(),
        |t| t.format("%Y-%m-%d %H:%M:%S UTC").to_string(),
    );
    let duration = match (
        parse(&scan.started_at),
        scan.ended_at.as_deref().and_then(parse),
    ) {
        (Some(from), Some(to)) => duration((to - from).num_seconds()),
        _ => "-".to_owned(),
    };
    format!(
        "{start}  {}  {}  checked={} working={} unstable={} not_working={}  {duration}",
        scan.trigger,
        scan.outcome.as_deref().unwrap_or("running"),
        scan.checked,
        scan.healthy,
        scan.degraded,
        scan.unavailable,
    )
}

fn duration(secs: i64) -> String {
    let secs = secs.max(0);
    match (secs / 3600, secs % 3600 / 60, secs % 60) {
        (0, 0, s) => format!("{s} s"),
        (0, m, s) => format!("{m} min {s} s"),
        (h, m, _) => format!("{h} h {m} min"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::Backups;

    fn input() -> ReportInput {
        ReportInput {
            created_at: "2026-12-07T21:00:00Z".into(),
            app_version: "0.1.0".into(),
            schema_version: Some(6),
            supported_schema_version: 6,
            data_store: "ready".into(),
            windows: "Windows 10 Home 22H2 (build 19045)".into(),
            library: Some(Library {
                sources: 3,
                sources_on: 2,
                file_sources: 2,
                web_sources: 1,
                channels: 12,
                shown: 10,
                healthy: 4,
                degraded: 1,
                unavailable: 2,
                unknown: 3,
                playlists: 2,
                entries: 5,
                connected: 4,
                recent: 1,
            }),
            backups: Backups {
                count: 2,
                newest: Some((5, "2026-12-07 14:46".into())),
            },
            settings: Some(Settings::default()),
            scans: Some(vec![ScanLine {
                started_at: "2026-12-07T21:07:06.123Z".into(),
                ended_at: Some("2026-12-07T21:22:53.700Z".into()),
                trigger: "manual".into(),
                outcome: Some("stopped".into()),
                checked: 1711,
                healthy: 17,
                degraded: 0,
                unavailable: 1694,
            }]),
            log_lines: vec![
                "line one".into(),
                "see https://cdn.example.com/x?k=1".into(),
            ],
        }
    }

    #[test]
    fn renders_every_section_in_order() {
        let text = render(&input());
        assert!(text.contains("Sources: 3 (2 on, 1 off; 2 files, 1 web)\n"));
        assert!(text.contains("Channels: 12 (10 shown in Discover)\n"));
        assert!(text.contains("Health: 4 working, 1 unstable, 2 not working, 3 not checked\n"));
        assert!(text.contains("Playlists: 2, entries: 5 (4 in your sources)\n"));
        assert!(text.contains("Recently Played: 1 (history on)\n"));
        assert!(text.contains("Backups: 2 (newest v5, 2026-12-07 14:46)\n"));
        assert!(text.contains(
            "Check on start: yes; freshness: 24 h; concurrent checks: 8; timeout: 10 s\n"
        ));
        assert!(text.contains(
            "2026-12-07 21:07:06 UTC  manual  stopped  checked=1711 working=17 unstable=0 \
             not_working=1694  15 min 47 s\n"
        ));
        assert!(text.ends_with("line one\nsee cdn.example.com\n"));
        assert!(!text.contains('\r'));
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(duration(9), "9 s");
        assert_eq!(duration(948), "15 min 48 s");
        assert_eq!(duration(3725), "1 h 2 min");
    }
}
