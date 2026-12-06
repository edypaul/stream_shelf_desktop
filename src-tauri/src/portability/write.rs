//! Atomic file writes: a temporary file in the same folder, flushed, then renamed over the
//! target (research.md R11). A failure leaves neither a partial target nor the temporary file
//! (spec FR-021).

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The temporary file next to `target`: hidden-style name, random part, `.tmp`.
fn temp_path(target: &Path) -> io::Result<PathBuf> {
    let name = target
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?;
    let mut temp = std::ffi::OsString::from(".");
    temp.push(name);
    temp.push(format!(".{}.tmp", uuid::Uuid::new_v4().simple()));
    Ok(target.with_file_name(temp))
}

/// Write `bytes` to `target`, replacing any existing file, all or nothing.
pub fn write_atomic(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = temp_path(target)?;
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, target)
    })();
    if result.is_err() {
        // The temp file may not exist (create failed); nothing else to do then.
        let _ = fs::remove_file(&temp);
    }
    result
}

/// A short reason for "The file could not be saved: <reason>." without any path.
pub fn reason(err: &io::Error) -> &'static str {
    match err.kind() {
        io::ErrorKind::PermissionDenied => "access to the folder or file was denied",
        io::ErrorKind::NotFound => "the folder no longer exists",
        io::ErrorKind::StorageFull => "the disk is full",
        io::ErrorKind::ReadOnlyFilesystem => "the disk is read-only",
        io::ErrorKind::InvalidInput | io::ErrorKind::InvalidFilename => {
            "the file name is not allowed"
        }
        _ => "the disk refused the write",
    }
}

// 006 T044.
#[cfg(test)]
mod tests {
    use super::*;

    fn leftovers(dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .map(|it| {
                it.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .filter(|n| n.ends_with(".tmp"))
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn writes_the_whole_content() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Morning News.streamshelf.json");
        let content = "x".repeat(300_000);
        write_atomic(&target, content.as_bytes()).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), content);
        assert!(leftovers(dir.path()).is_empty());
    }

    #[test]
    fn replaces_an_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("list.m3u");
        fs::write(&target, "old content that is longer than the new one").unwrap();
        write_atomic(&target, b"new").unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "new");
        assert!(leftovers(dir.path()).is_empty());
    }

    #[test]
    fn a_missing_folder_fails_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("gone").join("list.m3u");
        let err = write_atomic(&target, b"data").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
        assert_eq!(reason(&err), "the folder no longer exists");
        assert!(!target.exists());
        assert!(leftovers(dir.path()).is_empty());
    }

    /// Windows: a read-only target cannot be replaced; the old file stays, no temp file.
    #[cfg(windows)]
    #[test]
    fn a_read_only_target_fails_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("locked.streamshelf.json");
        fs::write(&target, "old").unwrap();
        let mut perms = fs::metadata(&target).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&target, perms.clone()).unwrap();

        let err = write_atomic(&target, b"new").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(fs::read_to_string(&target).unwrap(), "old");
        assert!(leftovers(dir.path()).is_empty());

        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        fs::set_permissions(&target, perms).unwrap();
    }

    /// Unix: a read-only folder refuses the temp file; nothing is left.
    #[cfg(unix)]
    #[test]
    fn a_read_only_folder_fails_and_leaves_nothing() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let locked = dir.path().join("locked");
        fs::create_dir(&locked).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
        let target = locked.join("list.m3u");
        let result = write_atomic(&target, b"data");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        if result.is_ok() {
            return; // Running as root: permissions are not enforced.
        }
        assert!(!target.exists());
        assert!(leftovers(&locked).is_empty());
    }
}
