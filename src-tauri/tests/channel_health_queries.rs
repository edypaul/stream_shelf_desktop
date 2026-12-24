//! 003 T020: the health filter on a source's channel list (FR-022) and per-source health
//! totals (data-model.md `Source.healthTotals`).

mod common;

use common::{Env, env};
use streamshelf_lib::db::{channels, sources};
use streamshelf_lib::models::health::{HealthFilter, HealthTotals};

const CHECKED: &str = "2026-01-01T00:00:00.000Z";

/// A source with two working, one unstable, two not working and one unchecked channel.
fn fixture() -> (Env, String) {
    let env = env();
    let source = env.add_playlist(
        "p.m3u",
        &[
            ("F Down", "http://f.example/live.m3u8"),
            ("A Up", "http://a.example/live.m3u8"),
            ("D New", "http://d.example/live.m3u8"),
            ("C Down", "http://c.example/live.m3u8"),
            ("B Shaky", "http://b.example/live.m3u8"),
            ("E Up", "http://e.example/live.m3u8"),
        ],
    );
    for (name, status, reason, kind) in [
        ("A Up", "healthy", None, None),
        ("E Up", "healthy", None, None),
        ("B Shaky", "degraded", Some("slow"), None),
        (
            "C Down",
            "unavailable",
            Some("not_found"),
            Some("confirmed"),
        ),
        ("F Down", "unavailable", Some("timeout"), Some("temporary")),
    ] {
        env.sql(|c| {
            c.execute(
                "UPDATE channels SET health_status = ?2, last_error = ?3, failure_kind = ?4,
                     last_checked_at = ?5
                 WHERE name = ?1",
                rusqlite::params![name, status, reason, kind, CHECKED],
            )
            .unwrap()
        });
    }
    (env, source.id)
}

fn names(env: &Env, id: &str, filter: HealthFilter) -> (Vec<String>, u32, u32) {
    env.sql(|c| {
        let page = channels::page(c, id, 0, 100, filter).unwrap();
        (
            page.items.into_iter().map(|i| i.name).collect(),
            page.total,
            page.hidden_count,
        )
    })
}

#[test]
fn each_filter_returns_the_right_rows_in_name_order() {
    let (env, id) = fixture();
    let cases = [
        (HealthFilter::Playable, vec!["A Up", "B Shaky", "E Up"]),
        (
            HealthFilter::All,
            vec!["A Up", "B Shaky", "C Down", "D New", "E Up", "F Down"],
        ),
        (HealthFilter::Unavailable, vec!["C Down", "F Down"]),
        (HealthFilter::Unknown, vec!["D New"]),
    ];
    for (filter, want) in cases {
        let (got, total, _) = names(&env, &id, filter);
        assert_eq!(got, want, "{filter:?}");
        assert_eq!(total as usize, want.len(), "{filter:?}");
    }
}

#[test]
fn hidden_count_is_the_rest_of_the_source() {
    let (env, id) = fixture();
    for (filter, hidden) in [
        (HealthFilter::Playable, 3),
        (HealthFilter::All, 0),
        (HealthFilter::Unavailable, 4),
        (HealthFilter::Unknown, 5),
    ] {
        assert_eq!(names(&env, &id, filter).2, hidden, "{filter:?}");
    }
}

#[test]
fn filtered_paging_uses_offsets_within_the_filter() {
    let (env, id) = fixture();
    let page = env.sql(|c| channels::page(c, &id, 1, 1, HealthFilter::Playable).unwrap());
    assert_eq!(page.total, 3);
    assert_eq!(page.offset, 1);
    assert_eq!(
        page.items
            .iter()
            .map(|i| i.name.as_str())
            .collect::<Vec<_>>(),
        ["B Shaky"]
    );
    let item = &page.items[0];
    assert_eq!(item.last_checked_at.as_deref(), Some(CHECKED));
    assert!(item.health_reason.is_some());
}

#[test]
fn disabled_source_returns_nothing() {
    let (env, id) = fixture();
    env.sql(|c| sources::set_enabled(c, &id, false).unwrap());
    for filter in [HealthFilter::Playable, HealthFilter::All] {
        let page = env.sql(|c| channels::page(c, &id, 0, 100, filter).unwrap());
        assert_eq!(page.total, 0, "{filter:?}");
        assert!(page.items.is_empty());
    }
}

#[test]
fn health_totals_per_source() {
    let (env, id) = fixture();
    env.add_playlist("other.m3u", &[("Z Other", "http://z.example/live.m3u8")]);
    let list = env.sql(|c| sources::list(c).unwrap());
    let ours = list.iter().find(|s| s.id == id).unwrap();
    assert_eq!(
        ours.health_totals,
        HealthTotals {
            healthy: 2,
            degraded: 1,
            unavailable: 2,
            unknown: 1,
        }
    );
    let other = list.iter().find(|s| s.id != id).unwrap();
    assert_eq!(
        other.health_totals,
        HealthTotals {
            unknown: 1,
            ..HealthTotals::default()
        }
    );
}

// ---------- 004 T032: every source of a stream, and the logo flag ----------

use common::entry;
use streamshelf_lib::errors::ErrorCode;

/// `(name, attribution, userProvided)` of each listed source.
fn listed(env: &Env, channel_id: &str) -> Vec<(String, String, bool)> {
    env.sql(|c| channels::detail(c, channel_id).unwrap())
        .sources
        .into_iter()
        .map(|s| (s.source_name, s.attribution, s.user_provided))
        .collect()
}

fn row(name: &str, attribution: &str, user: bool) -> (String, String, bool) {
    (name.to_owned(), attribution.to_owned(), user)
}

#[test]
fn detail_lists_every_turned_on_source_primary_first() {
    let env = env();
    let shared = "https://shared.invalid/live.m3u8";
    let zeta = env.add_library(
        "zeta.m3u",
        &[entry("Shared", shared).logo("https://logo.invalid/s.png")],
    );
    let alpha = env.add_library("alpha.m3u", &[entry("Shared Alpha", shared)]);
    let beta = env.add_library(
        "beta.m3u",
        &[
            entry("Shared Beta", shared),
            entry("Only Beta", "https://b.invalid/x"),
        ],
    );
    // A web catalog carries the "User-provided" attribution.
    env.sql(|c| {
        c.execute(
            "UPDATE sources SET attribution = 'User-provided' WHERE id = ?1",
            [&alpha.id],
        )
        .unwrap()
    });
    let beta_ids = env.ids_by_name(&beta.id);
    let from_beta = &beta_ids["Shared Beta"];

    // Opened from any copy: the primary's source (oldest) first, then by name.
    let all = vec![
        row("zeta", "Imported from zeta.m3u", false),
        row("alpha", "User-provided", true),
        row("beta", "Imported from beta.m3u", false),
    ];
    assert_eq!(listed(&env, from_beta), all);
    assert_eq!(listed(&env, &env.ids_by_name(&zeta.id)["Shared"]), all);
    assert_eq!(
        listed(&env, &beta_ids["Only Beta"]),
        vec![row("beta", "Imported from beta.m3u", false)]
    );

    // A turned-off source is left out; turning off the primary's source moves it.
    env.sql(|c| sources::set_enabled(c, &alpha.id, false).unwrap());
    assert_eq!(
        listed(&env, from_beta),
        vec![
            row("zeta", "Imported from zeta.m3u", false),
            row("beta", "Imported from beta.m3u", false),
        ]
    );
    env.sql(|c| sources::set_enabled(c, &alpha.id, true).unwrap());
    env.sql(|c| sources::set_enabled(c, &zeta.id, false).unwrap());
    assert_eq!(
        listed(&env, from_beta),
        vec![
            row("alpha", "User-provided", true),
            row("beta", "Imported from beta.m3u", false),
        ]
    );
}

#[test]
fn detail_has_logo_follows_the_stored_address() {
    let env = env();
    let s = env.add_library(
        "l.m3u",
        &[
            entry("With Logo", "https://a.invalid/x").logo("https://logo.invalid/a.png"),
            entry("Without Logo", "https://b.invalid/x"),
        ],
    );
    let ids = env.ids_by_name(&s.id);
    let has_logo = |name: &str| env.sql(|c| channels::detail(c, &ids[name]).unwrap().has_logo);
    assert!(has_logo("With Logo"));
    assert!(!has_logo("Without Logo"));
    let json = env
        .sql(|c| serde_json::to_string(&channels::detail(c, &ids["With Logo"]).unwrap()))
        .unwrap();
    assert!(
        !json.contains("logo.invalid"),
        "the logo address is never sent"
    );
}

#[test]
fn detail_of_a_removed_channel_is_not_found() {
    let env = env();
    let s = env.add_library("gone.m3u", &[entry("Gone", "https://g.invalid/x")]);
    let id = env.ids_by_name(&s.id)["Gone"].clone();
    env.sql(|c| sources::remove(c, &s.id).unwrap());
    let err = env.sql(|c| channels::detail(c, &id).unwrap_err());
    assert_eq!(err.code, ErrorCode::NotFound);
}

// ---------- 010 T024: the stored playability code ----------

#[test]
fn checks_store_the_playability_code_on_pass_and_clear_it_on_fail() {
    use common::Check;
    use streamshelf_lib::models::health::CannotPlay;
    let env = env();
    env.add_library(
        "one.m3u",
        &[entry("One", "https://one.example.com/live.ts")],
    );
    let id = env.id_of("One");
    let code = |env: &Env| -> Option<String> {
        env.sql(|c| {
            c.query_row(
                "SELECT cannot_play FROM channels WHERE name = 'One'",
                [],
                |r| r.get(0),
            )
            .unwrap()
        })
    };
    env.record_history(&id, &[Check::Unplayable(CannotPlay::Dash)]);
    assert_eq!(code(&env).as_deref(), Some("dash"));
    let detail = env.sql(|c| channels::detail(c, &id).unwrap());
    assert_eq!(detail.summary.cannot_play, Some(CannotPlay::Dash));
    env.record_history(&id, &[Check::Fail]);
    assert_eq!(code(&env), None, "a failed check clears it");

    // The event a scan sends carries it.
    let updates = env.sql(|c| {
        streamshelf_lib::db::health::record_results(
            c,
            &[streamshelf_lib::db::health::CheckResult {
                channel_ids: vec![id.clone()],
                outcome: Check::Unplayable(CannotPlay::VideoMpeg2).outcome(),
                checked_at: streamshelf_lib::db::now(),
            }],
        )
        .unwrap()
    });
    assert_eq!(updates[0].cannot_play, Some(CannotPlay::VideoMpeg2));
}
