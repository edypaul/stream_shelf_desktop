//! Process-wide application state. Contains no Tauri types so it can be tested directly.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rusqlite::Connection;

use crate::db::{self, DB_FILE_NAME};
use crate::errors::AppError;
use crate::models::app_status::{AppStatus, DataStoreErrorCode, DataStoreState};

pub struct AppState {
    db: Mutex<Option<Connection>>,
    status: AppStatus,
    importing: Arc<AtomicBool>,
}

/// Held while an import runs; releases the busy flag when dropped (research.md R10).
#[derive(Debug)]
pub struct ImportGuard {
    flag: Arc<AtomicBool>,
}

impl Drop for ImportGuard {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::Release);
    }
}

impl AppState {
    /// Create the data folder if needed and open the verified data store inside it.
    /// Never panics: failures are reported through `status().data_store`.
    pub fn initialize(data_dir: &Path, app_version: String) -> Self {
        let data_dir_display = data_dir.display().to_string();

        if let Err(err) = fs::create_dir_all(data_dir) {
            log::error!("cannot create data folder: {err}");
            return Self::failed(
                DataStoreErrorCode::DataDirUnwritable,
                data_dir_display,
                app_version,
            );
        }

        match db::open_verified(&data_dir.join(DB_FILE_NAME)) {
            Ok(opened) => {
                log::info!("data store ready (schema v{})", opened.schema_version);
                Self {
                    importing: Arc::default(),
                    db: Mutex::new(Some(opened.conn)),
                    status: AppStatus {
                        app_version,
                        schema_version: Some(opened.schema_version),
                        supported_schema_version: db::supported_schema_version(),
                        data_store: DataStoreState::Ready,
                        data_dir: data_dir_display,
                    },
                }
            }
            Err(err) => {
                log::error!("data store unavailable: {err}");
                Self::failed(err.code, data_dir_display, app_version)
            }
        }
    }

    /// State with no usable data store.
    pub fn failed(code: DataStoreErrorCode, data_dir: String, app_version: String) -> Self {
        Self {
            importing: Arc::default(),
            db: Mutex::new(None),
            status: AppStatus {
                app_version,
                schema_version: None,
                supported_schema_version: db::supported_schema_version(),
                data_store: DataStoreState::error(code),
                data_dir,
            },
        }
    }

    /// Close the data store on app exit so the WAL is checkpointed into the main file.
    /// Later database access fails with `data_store_unavailable`.
    pub fn close(&self) {
        if let Ok(mut guard) = self.db.lock()
            && let Some(conn) = guard.take()
        {
            db::close(conn);
            log::info!("data store closed");
        }
    }

    /// Start an import, or `None` if one is already running.
    pub fn try_begin_import(&self) -> Option<ImportGuard> {
        self.importing
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| ImportGuard {
                flag: Arc::clone(&self.importing),
            })
    }

    pub fn is_importing(&self) -> bool {
        self.importing.load(Ordering::Acquire)
    }

    pub fn status(&self) -> &AppStatus {
        &self.status
    }

    /// Run `f` with the open connection, or fail with `data_store_unavailable`.
    pub fn with_db<T>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let mut guard = self
            .db
            .lock()
            .map_err(|_| AppError::internal("data store mutex poisoned"))?;
        match guard.as_mut() {
            Some(conn) => f(conn),
            None => Err(AppError::data_store_unavailable()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::ErrorCode;

    #[test]
    fn initialize_creates_folder_and_reports_ready() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().join("nested").join("data");
        let state = AppState::initialize(&data_dir, "0.1.0".into());
        assert!(state.status().data_store.is_ready());
        assert_eq!(state.status().schema_version, Some(2));
        assert!(data_dir.join(DB_FILE_NAME).exists());
    }

    #[test]
    fn close_checkpoints_wal_and_releases_connection() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::initialize(dir.path(), "0.1.0".into());
        state
            .with_db(|conn| {
                conn.execute(
                    "INSERT INTO settings (key, value, updated_at) VALUES ('scan_on_startup', 'false', 't')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        state.close();
        assert!(!dir.path().join(format!("{DB_FILE_NAME}-wal")).exists());
        let err = state.with_db(|_| Ok(())).unwrap_err();
        assert_eq!(err.code, ErrorCode::DataStoreUnavailable);
    }

    #[test]
    fn only_one_import_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::initialize(dir.path(), "0.1.0".into());
        let guard = state.try_begin_import().expect("first import starts");
        assert!(state.is_importing());
        assert!(state.try_begin_import().is_none(), "second import is busy");
        drop(guard);
        assert!(!state.is_importing());
        assert!(
            state.try_begin_import().is_some(),
            "flag released after drop"
        );
    }

    #[test]
    fn failed_state_rejects_db_access() {
        let state = AppState::failed(
            DataStoreErrorCode::DataStoreCorrupt,
            "C:\\x".into(),
            "0.1.0".into(),
        );
        let err = state.with_db(|_| Ok(())).unwrap_err();
        assert_eq!(err.code, ErrorCode::DataStoreUnavailable);
        assert_eq!(state.status().schema_version, None);
    }

    #[test]
    fn unwritable_data_dir_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        // A file where the folder should be makes create_dir_all fail.
        let blocker = dir.path().join("blocker");
        fs::write(&blocker, b"x").unwrap();
        let state = AppState::initialize(&blocker.join("data"), "0.1.0".into());
        assert_eq!(
            state.status().data_store,
            DataStoreState::error(DataStoreErrorCode::DataDirUnwritable)
        );
    }
}
