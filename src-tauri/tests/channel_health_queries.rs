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
