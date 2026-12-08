//! 002 T040: source repository — rename, switch on/off, remove, default names.

use rusqlite::Connection;
use streamshelf_lib::db::{self, channels, sources};
use streamshelf_lib::discovery::parse_catalog;
use streamshelf_lib::errors::ErrorCode;
use streamshelf_lib::models::health::HealthFilter;

fn open() -> (tempfile::TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    let opened = db::open_verified(&dir.path().join(db::DB_FILE_NAME)).unwrap();
    (dir, opened.conn)
}

fn add(conn: &mut Connection, name: &str) -> String {
    let parsed = parse_catalog(
        b"#EXTM3U\n#EXTINF:-1,One\nhttps://one.example.com/live\n#EXTINF:-1,Two\nhttps://two.example.com/live\n",
    )
    .unwrap();
    let (id, _) = channels::apply_import(
        conn,
        channels::Target::New { display_name: name },
        "two.m3u",
        &parsed,
    )
    .unwrap();
    id
}

fn updated_at(conn: &Connection, id: &str) -> String {
    conn.query_row("SELECT updated_at FROM sources WHERE id = ?1", [id], |r| {
        r.get(0)
    })
    .unwrap()
}

#[test]
fn rename_validates_and_trims() {
    let (_dir, mut conn) = open();
    let id = add(&mut conn, "News");
    conn.execute("UPDATE sources SET updated_at = 'old' WHERE id = ?1", [&id])
        .unwrap();

    for bad in ["", "   ", &"x".repeat(81)] {
        let err = sources::rename(&conn, &id, bad).unwrap_err();
        assert_eq!(err.code, ErrorCode::Validation, "{bad:?}");
        assert!(err.field.is_none());
    }
    assert_eq!(sources::get(&conn, &id).unwrap().display_name, "News");
    assert_eq!(
        updated_at(&conn, &id),
        "old",
        "failed rename writes nothing"
    );

    let renamed = sources::rename(&conn, &id, "  My news  ").unwrap();
    assert_eq!(renamed.display_name, "My news");
    assert_ne!(updated_at(&conn, &id), "old", "Source.updatedAt refreshed");
    assert!(sources::rename(&conn, &id, &"y".repeat(80)).is_ok());
}

#[test]
fn set_enabled_keeps_channels_and_hides_them_from_pages() {
    let (_dir, mut conn) = open();
    let id = add(&mut conn, "News");
    let off = sources::set_enabled(&mut conn, &id, false).unwrap();
    assert!(!off.enabled);
    assert_eq!(off.channel_count, 2, "channels are kept");
    let page = channels::page(&conn, &id, 0, 50, HealthFilter::All).unwrap();
    assert_eq!((page.total, page.items.len()), (0, 0));

    let on = sources::set_enabled(&mut conn, &id, true).unwrap();
    assert!(on.enabled);
    assert_eq!(
        channels::page(&conn, &id, 0, 50, HealthFilter::All)
            .unwrap()
            .total,
        2
    );
}

#[test]
fn remove_deletes_source_and_channels() {
    let (_dir, mut conn) = open();
    let keep = add(&mut conn, "Keep");
    let gone = add(&mut conn, "Gone");
    sources::remove(&mut conn, &gone).unwrap();
    let left = sources::list(&conn).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].id, keep);
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM channels WHERE source_id = ?1",
            [&gone],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn unknown_ids_are_not_found() {
    let (_dir, mut conn) = open();
    assert_eq!(
        sources::get(&conn, "src_x").unwrap_err().code,
        ErrorCode::NotFound
    );
    assert_eq!(
        sources::rename(&conn, "src_x", "A").unwrap_err().code,
        ErrorCode::NotFound
    );
    assert_eq!(
        sources::set_enabled(&mut conn, "src_x", true)
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    assert_eq!(
        sources::remove(&mut conn, "src_x").unwrap_err().code,
        ErrorCode::NotFound
    );
}

#[test]
fn default_names_are_unique_case_insensitively() {
    let (_dir, mut conn) = open();
    assert_eq!(sources::unique_default_name(&conn, "news").unwrap(), "news");
    add(&mut conn, "News");
    assert_eq!(
        sources::unique_default_name(&conn, "news").unwrap(),
        "news (2)"
    );
    add(&mut conn, "news (2)");
    assert_eq!(
        sources::unique_default_name(&conn, "news").unwrap(),
        "news (3)"
    );
    assert_eq!(
        sources::unique_default_name(&conn, "   ").unwrap(),
        "Playlist"
    );
    let long = sources::unique_default_name(&conn, &"z".repeat(200)).unwrap();
    assert!(long.chars().count() <= 80);
}

#[test]
fn list_is_ordered_by_name() {
    let (_dir, mut conn) = open();
    add(&mut conn, "beta");
    add(&mut conn, "Alpha");
    add(&mut conn, "gamma");
    let names: Vec<String> = sources::list(&conn)
        .unwrap()
        .into_iter()
        .map(|s| s.display_name)
        .collect();
    assert_eq!(names, ["Alpha", "beta", "gamma"]);
}

// 007 T047 (contracts/commands.md `open_source_terms`): a source without a terms page is
// refused before anything is opened; a user-added source shows no attribution of its own.
#[test]
fn open_source_terms_refuses_a_source_without_a_terms_page() {
    let (_dir, mut conn) = open();
    let id = add(&mut conn, "Home");
    let summary = sources::get(&conn, &id).unwrap();
    assert!(!summary.has_terms);
    assert_eq!(summary.terms_host, None);
    assert_eq!(summary.attribution, None, "shown as Added by you");
    let err = sources::terms_url(&conn, &id).unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
    assert_eq!(err.message, "This source has no terms page.");

    conn.execute(
        "UPDATE sources SET terms_url = 'https://example.org/terms', attribution = 'By Example'
         WHERE id = ?1",
        [&id],
    )
    .unwrap();
    let summary = sources::get(&conn, &id).unwrap();
    assert!(summary.has_terms);
    assert_eq!(summary.terms_host.as_deref(), Some("example.org"));
    assert_eq!(summary.attribution.as_deref(), Some("By Example"));
    assert_eq!(
        sources::terms_url(&conn, &id).unwrap().host_str(),
        Some("example.org")
    );
}
