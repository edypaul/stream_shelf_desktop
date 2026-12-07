//! Backups before a data upgrade (specs/007-release-hardening research.md R4, data-model.md
//! "Backup"). Tauri-free.
//!
//! A backup is a complete copy written with `VACUUM INTO` to
//! `<data dir>/backups/streamshelf-v<from>-<yyyyMMdd-HHmmss>.db`, then opened read-only and
//! checked with `quick_check`. At most [`KEEP`] are kept. The app never writes to a backup after
//! creating it. Logs carry file names only, never paths.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDateTime, TimeZone, Timelike};
use rusqlite::{Connection, OpenFlags};

/// The folder inside the data folder that holds the backups.
pub const BACKUP_FOLDER: &str = "backups";
/// How many backups are kept (FR-008).
pub const KEEP: usize = 3;

const PREFIX: &str = "streamshelf-v";
const STAMP: &str = "%Y%m%d-%H%M%S";

/// One backup file, as read from its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    pub path: PathBuf,
    /// The schema version the backup holds (`<from>`).
    pub schema_version: u32,
    /// Local time it was made.
    pub created_at: NaiveDateTime,
    /// 0, or a counter when two backups were made in the same second.
    seq: u32,
}

impl Backup {
    /// `created_at` as an ISO time with the local offset, for the recovery screen.
    pub fn created_at_iso(&self) -> String {
        match Local.from_local_datetime(&self.created_at).earliest() {
            Some(at) => at.to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
            None => self.created_at.format("%Y-%m-%dT%H:%M:%S").to_string(),
        }
    }

    pub fn file_name(&self) -> String {
        file_name(self.schema_version, self.created_at, self.seq)
    }
}

/// `streamshelf-v<from>-<yyyyMMdd-HHmmss>.db`, with `-<seq>` before `.db` when `seq` > 0.
pub fn file_name(from: u32, at: NaiveDateTime, seq: u32) -> String {
    let stamp = at.format(STAMP);
    if seq == 0 {
        format!("{PREFIX}{from}-{stamp}.db")
    } else {
        format!("{PREFIX}{from}-{stamp}-{seq}.db")
    }
}

/// Read a backup file name back into its version, time and counter.
fn parse(name: &str) -> Option<(u32, NaiveDateTime, u32)> {
    let rest = name.strip_prefix(PREFIX)?.strip_suffix(".db")?;
    let (version, rest) = rest.split_once('-')?;
    let version = version.parse().ok()?;
    // yyyyMMdd-HHmmss is 15 characters; an optional "-<seq>" follows.
    let stamp = rest.get(..15)?;
    let at = NaiveDateTime::parse_from_str(stamp, STAMP).ok()?;
    let seq = match &rest[15..] {
        "" => 0,
        tail => tail.strip_prefix('-')?.parse().ok()?,
    };
    Some((version, at, seq))
}

/// Every backup in `data_dir`, newest first. Ordered by the time in the name, not the name
/// itself, so versions with more digits and restored older stores sort correctly.
pub fn list_backups(data_dir: &Path) -> Vec<Backup> {
    let Ok(entries) = fs::read_dir(data_dir.join(BACKUP_FOLDER)) else {
        return Vec::new();
    };
    let mut backups: Vec<Backup> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let (schema_version, created_at, seq) = parse(&name)?;
            Some(Backup {
                path: e.path(),
                schema_version,
                created_at,
                seq,
            })
        })
        .collect();
    backups.sort_by_key(|b| std::cmp::Reverse((b.created_at, b.seq)));
    backups
}

/// True when the file at `path` opens read-only and passes `quick_check`.
pub fn is_readable(path: &Path) -> bool {
    check(path).is_ok()
}

/// Open `path` read-only and run `quick_check`; return its `user_version`.
fn check(path: &Path) -> Result<u32, String> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| e.to_string())?;
    let result: String = conn
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if result != "ok" {
        return Err(format!("quick_check: {result}"));
    }
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(|e| e.to_string())?;
    u32::try_from(version).map_err(|_| format!("user_version {version}"))
}

/// Write and check a backup of `conn` (at schema version `from`) before an upgrade. Returns
/// the new file's path. On any failure the partial file is removed and the error says why
/// (for logs only).
pub fn backup_before_upgrade(
    conn: &Connection,
    data_dir: &Path,
    from: u32,
) -> Result<PathBuf, String> {
    backup_at(conn, data_dir, from, Local::now().naive_local())
}

/// [`backup_before_upgrade`] at a given local time.
pub fn backup_at(
    conn: &Connection,
    data_dir: &Path,
    from: u32,
    at: NaiveDateTime,
) -> Result<PathBuf, String> {
    // Names hold whole seconds; compare at that precision.
    let at = at.with_nanosecond(0).unwrap_or(at);
    let folder = data_dir.join(BACKUP_FOLDER);
    fs::create_dir_all(&folder).map_err(|e| format!("backup folder: {}", e.kind()))?;
    // Backups made in the same second (whatever their version) get a rising counter, so the
    // newest still sorts first.
    let first_seq = list_backups(data_dir)
        .iter()
        .filter(|b| b.created_at == at)
        .map(|b| b.seq + 1)
        .max()
        .unwrap_or(0);
    let path = (first_seq..)
        .map(|seq| folder.join(file_name(from, at, seq)))
        .find(|p| !p.exists())
        .expect("an unused name");
    let result = write_checked(conn, &path, from);
    if result.is_err() {
        remove_partial(&path);
    }
    result.map(|()| path)
}

fn write_checked(conn: &Connection, path: &Path, from: u32) -> Result<(), String> {
    let target = path.to_str().ok_or("backup path is not valid text")?;
    conn.execute("VACUUM INTO ?1", [target])
        .map_err(|e| format!("write: {e}"))?;
    match check(path)? {
        v if v == from => Ok(()),
        v => Err(format!("backup holds version {v}, expected {from}")),
    }
}

fn remove_partial(path: &Path) {
    for p in [
        path.to_path_buf(),
        sibling(path, "-journal"),
        sibling(path, "-wal"),
        sibling(path, "-shm"),
    ] {
        if p.exists() && fs::remove_file(&p).is_err() {
            log::warn!("partial backup file not removed");
        }
    }
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Delete all but the `keep` newest backups. Returns how many were deleted.
pub fn prune(data_dir: &Path, keep: usize) -> usize {
    let mut removed = 0;
    for old in list_backups(data_dir).into_iter().skip(keep) {
        match fs::remove_file(&old.path) {
            Ok(()) => removed += 1,
            Err(err) => log::warn!("old backup {} not removed: {}", old.file_name(), err.kind()),
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap()
    }

    fn store(dir: &Path, version: i64) -> Connection {
        let conn = Connection::open(dir.join("streamshelf.db")).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode = WAL; CREATE TABLE t (x); INSERT INTO t VALUES (42);",
        )
        .unwrap();
        conn.pragma_update(None, "user_version", version).unwrap();
        conn
    }

    fn touch(dir: &Path, name: &str) {
        let folder = dir.join(BACKUP_FOLDER);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(name), b"x").unwrap();
    }

    fn names(dir: &Path) -> Vec<String> {
        list_backups(dir).iter().map(Backup::file_name).collect()
    }

    #[test]
    fn file_name_carries_version_and_local_time() {
        assert_eq!(
            file_name(5, at("2026-12-07 09:04:05"), 0),
            "streamshelf-v5-20261207-090405.db"
        );
        assert_eq!(
            file_name(12, at("2026-12-07 09:04:05"), 2),
            "streamshelf-v12-20261207-090405-2.db"
        );
        assert_eq!(
            parse("streamshelf-v5-20261207-090405.db"),
            Some((5, at("2026-12-07 09:04:05"), 0))
        );
        assert_eq!(
            parse("streamshelf-v12-20261207-090405-2.db"),
            Some((12, at("2026-12-07 09:04:05"), 2))
        );
        for bad in [
            "streamshelf.db",
            "streamshelf-v5-20261207.db",
            "streamshelf-vX-20261207-090405.db",
            "streamshelf-v5-20261207-090405.db-wal",
            "streamshelf-v5-20261307-090405.db",
            "streamshelf-v5-20261207-090405-.db",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn backups_list_newest_first_by_time() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "streamshelf-v9-20261201-120000.db",
            "streamshelf-v10-20261203-120000.db",
            "streamshelf-v5-20261205-120000.db",
            "streamshelf-v10-20261203-120000-1.db",
            "notes.txt",
        ] {
            touch(dir.path(), name);
        }
        assert_eq!(
            names(dir.path()),
            [
                "streamshelf-v5-20261205-120000.db",
                "streamshelf-v10-20261203-120000-1.db",
                "streamshelf-v10-20261203-120000.db",
                "streamshelf-v9-20261201-120000.db",
            ]
        );
        assert_eq!(
            list_backups(dir.path())[0].created_at_iso().get(..19),
            Some("2026-12-05T12:00:00")
        );
    }

    #[test]
    fn no_backup_folder_means_no_backups() {
        let dir = tempfile::tempdir().unwrap();
        assert!(list_backups(dir.path()).is_empty());
        assert_eq!(prune(dir.path(), KEEP), 0);
    }

    #[test]
    fn pruning_keeps_the_three_newest() {
        let dir = tempfile::tempdir().unwrap();
        for day in 1..=5 {
            touch(
                dir.path(),
                &format!("streamshelf-v6-2026120{day}-080000.db"),
            );
        }
        assert_eq!(prune(dir.path(), KEEP), 2);
        assert_eq!(
            names(dir.path()),
            [
                "streamshelf-v6-20261205-080000.db",
                "streamshelf-v6-20261204-080000.db",
                "streamshelf-v6-20261203-080000.db",
            ]
        );
    }

    #[test]
    fn backup_is_a_checked_copy_of_the_store() {
        let dir = tempfile::tempdir().unwrap();
        let conn = store(dir.path(), 5);
        let path = backup_at(&conn, dir.path(), 5, at("2026-12-07 10:00:00")).unwrap();
        assert_eq!(
            path.file_name().unwrap(),
            "streamshelf-v5-20261207-100000.db"
        );
        assert_eq!(check(&path), Ok(5));
        let copy = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let x: i64 = copy.query_row("SELECT x FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(x, 42);
        drop(copy);
        let leftovers: Vec<_> = fs::read_dir(dir.path().join(BACKUP_FOLDER))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(leftovers.len(), 1, "no -wal or -shm beside the backup");
    }

    #[test]
    fn two_backups_in_one_second_get_distinct_names() {
        let dir = tempfile::tempdir().unwrap();
        let conn = store(dir.path(), 5);
        // Sub-second precision, as from the clock, must not defeat the counter.
        let when = at("2026-12-07 10:00:00") + chrono::Duration::milliseconds(250);
        let first = backup_at(&conn, dir.path(), 5, when).unwrap();
        let second = backup_at(&conn, dir.path(), 5, when).unwrap();
        assert_ne!(first, second);
        assert_eq!(list_backups(dir.path())[0].path, second);
        // A later upgrade in the same second, at another version, still sorts first.
        conn.pragma_update(None, "user_version", 6).unwrap();
        let third = backup_at(&conn, dir.path(), 6, when).unwrap();
        assert_eq!(
            third.file_name().unwrap(),
            "streamshelf-v6-20261207-100000-2.db"
        );
        assert_eq!(list_backups(dir.path())[0].path, third);
    }

    #[test]
    fn a_failed_backup_removes_the_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let conn = store(dir.path(), 5);
        // The copy is written, then fails its check: it holds 5, not the 4 claimed.
        let err = backup_at(&conn, dir.path(), 4, at("2026-12-07 10:00:00")).unwrap_err();
        assert!(err.contains("expected 4"), "{err}");
        assert!(list_backups(dir.path()).is_empty());
        assert_eq!(
            fs::read_dir(dir.path().join(BACKUP_FOLDER))
                .unwrap()
                .count(),
            0
        );
    }

    #[test]
    fn a_backup_folder_that_is_a_file_fails_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let conn = store(dir.path(), 5);
        fs::write(dir.path().join(BACKUP_FOLDER), b"not a folder").unwrap();
        assert!(backup_at(&conn, dir.path(), 5, at("2026-12-07 10:00:00")).is_err());
        assert!(dir.path().join(BACKUP_FOLDER).is_file());
    }

    #[test]
    fn readability_check_rejects_damaged_files() {
        let dir = tempfile::tempdir().unwrap();
        let conn = store(dir.path(), 5);
        let good = backup_at(&conn, dir.path(), 5, at("2026-12-07 10:00:00")).unwrap();
        assert!(is_readable(&good));
        let mut bytes = b"SQLite format 3\0".to_vec();
        bytes.extend(std::iter::repeat_n(0xA5u8, 8192));
        let bad = dir.path().join("bad.db");
        fs::write(&bad, bytes).unwrap();
        assert!(!is_readable(&bad));
        assert!(!is_readable(&dir.path().join("missing.db")));
    }
}
