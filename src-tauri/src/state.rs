//! Process-wide application state. Contains no Tauri types so it can be tested directly.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension};

use crate::db::{self, DB_FILE_NAME};
use crate::errors::AppError;
use crate::logos::{self, LogoService};
use crate::models::app_status::{AppStatus, DataStoreErrorCode, DataStoreState};
use crate::models::playback::{PlaybackFailure, PlaybackStart, PlayerChannel, RecentPage};
use crate::models::settings::{Settings, SettingsPatch};
use crate::net::Net;
use crate::playback::{PlaybackService, StartError, StartRequest};
use crate::scan::{ScanManager, ScanTuning};

mod diagnostics;
mod guides;
pub use guides::GuideTarget;
mod home;
mod playlists;

pub use diagnostics::suggested_file_name as diagnostics_file_name;

use playlists::{PendingImport, Removals};

/// The shared connection. Cloned into the scan engine; every access is serialized.
#[derive(Clone, Default)]
pub struct Db(Arc<Mutex<Option<Connection>>>);

impl Db {
    fn new(conn: Option<Connection>) -> Self {
        Self(Arc::new(Mutex::new(conn)))
    }

    /// Run `f` with the open connection, or fail with `data_store_unavailable`.
    pub fn with<T>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let mut guard = self
            .0
            .lock()
            .map_err(|_| AppError::internal("data store mutex poisoned"))?;
        match guard.as_mut() {
            Some(conn) => f(conn),
            None => Err(AppError::data_store_unavailable()),
        }
    }

    fn close(&self) {
        if let Ok(mut guard) = self.0.lock()
            && let Some(conn) = guard.take()
        {
            db::close(conn);
            log::info!("data store closed");
        }
    }
}

/// One import or catalog refresh at a time (002 research.md R10, 003 research.md R7).
#[derive(Clone, Default)]
pub struct ImportLock(Arc<AtomicBool>);

/// Held while an import runs; releases the busy flag when dropped.
#[derive(Debug)]
pub struct ImportGuard {
    flag: Arc<AtomicBool>,
}

impl Drop for ImportGuard {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::Release);
    }
}

impl ImportLock {
    /// Start an import, or `None` if one is already running.
    pub fn try_begin(&self) -> Option<ImportGuard> {
        self.0
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| ImportGuard {
                flag: Arc::clone(&self.0),
            })
    }

    pub fn is_busy(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// How long closing waits for a stopped scan to end.
const CLOSE_SCAN_WAIT: Duration = Duration::from_secs(5);

/// The Network timeout setting as a start limit.
pub(crate) fn start_timeout(settings: &Settings) -> Duration {
    Duration::from_secs(u64::from(settings.network_timeout_secs.unsigned_abs()))
}

pub struct AppState {
    db: Db,
    status: AppStatus,
    imports: ImportLock,
    net: Option<Arc<Net>>,
    scans: ScanManager,
    logos: Arc<LogoService>,
    playback: Arc<PlaybackService>,
    /// Recently removed playlist entries, for Undo (specs/006 contracts/commands.md).
    removals: Mutex<Removals>,
    /// One playlist export or import dialog at a time (specs/006 contracts/commands.md "Busy").
    file_dialogs: ImportLock,
    /// The one import preview kept between preview and apply (specs/006 research.md R9).
    pending_import: Mutex<Option<PendingImport>>,
}

fn build_net() -> Option<Arc<Net>> {
    match Net::strict() {
        Ok(net) => Some(Arc::new(net)),
        Err(err) => {
            log::error!("cannot build the network client: {err}");
            None
        }
    }
}

impl AppState {
    /// Create the data folder if needed and open the verified data store inside it, with
    /// the production network policy. Never panics: failures are reported through
    /// `status().data_store`.
    pub fn initialize(data_dir: &Path, app_version: String) -> Self {
        Self::initialize_with(data_dir, app_version, build_net(), ScanTuning::default())
    }

    /// Like [`AppState::initialize`] with a given client and scan timing. Integration
    /// tests use it with `NetPolicy::for_tests`; commands never do.
    pub fn initialize_with(
        data_dir: &Path,
        app_version: String,
        net: Option<Arc<Net>>,
        tuning: ScanTuning,
    ) -> Self {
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
                let interrupted = db::scans::mark_interrupted(&opened.conn).unwrap_or(0);
                if interrupted > 0 {
                    log::info!("marked {interrupted} interrupted scan(s) as stopped");
                }
                let db = Db::new(Some(opened.conn));
                let imports = ImportLock::default();
                let scans = ScanManager::new(db.clone(), net.clone(), imports.clone(), tuning);
                let logos = Arc::new(LogoService::new(
                    db.clone(),
                    net.clone(),
                    data_dir.join(logos::CACHE_FOLDER),
                ));
                Self {
                    logos,
                    playback: Arc::new(PlaybackService::new()),
                    removals: Mutex::default(),
                    file_dialogs: ImportLock::default(),
                    pending_import: Mutex::default(),
                    db,
                    imports,
                    net,
                    scans,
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

    /// State with no usable data store. `recovery` says what the recovery screen may offer
    /// (007 research.md R5); with at most 3 backups to check, building it is cheap.
    pub fn failed(code: DataStoreErrorCode, data_dir: String, app_version: String) -> Self {
        let recovery = db::recovery::recovery_for(code, Some(Path::new(&data_dir)));
        let db = Db::new(None);
        let imports = ImportLock::default();
        Self {
            scans: ScanManager::new(db.clone(), None, imports.clone(), ScanTuning::default()),
            logos: Arc::new(LogoService::new(
                db.clone(),
                None,
                PathBuf::from(&data_dir).join(logos::CACHE_FOLDER),
            )),
            playback: Arc::new(PlaybackService::new()),
            removals: Mutex::default(),
            file_dialogs: ImportLock::default(),
            pending_import: Mutex::default(),
            db,
            imports,
            net: None,
            status: AppStatus {
                app_version,
                schema_version: None,
                supported_schema_version: db::supported_schema_version(),
                data_store: DataStoreState::error(code, recovery),
                data_dir,
            },
        }
    }

    /// Keep downloaded logos in `dir` (the app cache directory) instead of the data folder.
    pub fn with_logo_dir(mut self, dir: PathBuf) -> Self {
        self.logos = Arc::new(LogoService::new(self.db.clone(), self.net.clone(), dir));
        self
    }

    pub fn logos(&self) -> &Arc<LogoService> {
        &self.logos
    }

    /// The single playback session (005 research.md R5).
    pub fn playback(&self) -> &Arc<PlaybackService> {
        &self.playback
    }

    /// Start playing a channel (005 contracts/commands.md `start_playback`). A missing
    /// channel is `not_found` and a turned-off source is `validation`; a stream that cannot
    /// play is a `failed` result, not an error. Never writes health or history (FR-017).
    pub async fn start_playback(&self, channel_id: &str) -> Result<PlaybackStart, AppError> {
        let (target, settings) = self.with_db(|conn| {
            Ok((
                db::channels::playback_target(conn, channel_id)?,
                db::settings::load(conn)?,
            ))
        })?;
        if !target.source_enabled {
            return Err(AppError::invalid(
                "This channel's source is turned off. Turn it on in Settings to play it.",
            ));
        }
        let request = StartRequest {
            channel_id: channel_id.to_owned(),
            stream_key: target.stream_key,
            saved_name: None,
            address: target.stream_url,
            timeout: start_timeout(&settings),
        };
        self.run_start(request, target.channel).await
    }

    /// Start a session for `request` and describe it with `channel` (shared by channels and
    /// playlist entries no source lists, specs/006 research.md R12).
    pub(crate) async fn run_start(
        &self,
        request: StartRequest,
        channel: PlayerChannel,
    ) -> Result<PlaybackStart, AppError> {
        let Some(net) = self.net.clone() else {
            return Err(AppError::internal("network client unavailable"));
        };
        match self.playback.start(&net, request).await {
            Ok(session) => Ok(PlaybackStart::Ready {
                src: format!("{}/0", session.prefix()),
                session_id: session.id.clone(),
                kind: session.kind,
                channel,
                sound_note: session.sound_note.clone(),
            }),
            Err(StartError::Failed(failure)) => Ok(PlaybackStart::Failed {
                failure,
                detail: None,
                channel,
            }),
            Err(StartError::UnsupportedVideo(name)) => Ok(PlaybackStart::Failed {
                failure: PlaybackFailure::UnsupportedVideo,
                detail: Some(name.to_owned()),
                channel,
            }),
            Err(StartError::Cancelled) => Err(AppError::replaced()),
        }
    }

    /// Stop session `id` (contracts/commands.md `stop_playback`). Unknown IDs are ignored.
    pub fn stop_playback_session(&self, id: &str) {
        if let Some(session) = self.playback.stop(id) {
            crate::playback::log_stopped(&session);
        }
    }

    /// The reason session `id` failed, as recorded by the gateway (contracts/commands.md
    /// `playback_failure`). `None` for an unknown or stopped session.
    pub fn playback_failure(&self, id: &str) -> Option<PlaybackFailure> {
        self.playback.current(id).and_then(|s| s.failure())
    }

    /// The first frame played (contracts/commands.md `playback_started`): while Keep
    /// playback history is on, record the session's stream for Recently Played. Unknown
    /// or old sessions are ignored.
    pub fn playback_started(&self, id: &str) -> Result<(), AppError> {
        let Some(session) = self.playback.current(id) else {
            return Ok(());
        };
        self.with_db(|conn| {
            if !db::settings::load(conn)?.keep_playback_history {
                return Ok(());
            }
            let name: Option<String> = conn
                .query_row(
                    "SELECT name FROM channels WHERE id = ?1",
                    [&session.channel_id],
                    |r| r.get(0),
                )
                .optional()?;
            // A playlist entry no source lists is named by its saved name (006 R12).
            match name.or_else(|| session.saved_name.clone()) {
                Some(name) => db::history::record(conn, &session.stream_key, &name, &db::now()),
                // Removed while playing: nothing to name the entry by.
                None => Ok(()),
            }
        })
    }

    /// Recently Played, newest first (contracts/commands.md `list_recent`).
    pub fn list_recent(&self, offset: u32, limit: u32) -> Result<RecentPage, AppError> {
        self.with_db(|conn| db::history::list_recent(conn, offset, limit))
    }

    /// Delete all playback history (contracts/commands.md `clear_playback_history`).
    pub fn clear_playback_history(&self) -> Result<(), AppError> {
        self.with_db(|conn| db::history::clear(conn))
    }

    /// Stop playback when the main window closes or the app exits (contracts/commands.md
    /// "App close"): in-flight stream requests end at once.
    pub fn stop_playback(&self) {
        if let Some(session) = self.playback.stop_current() {
            crate::playback::log_stopped(&session);
        }
    }

    /// Save a settings change. Turning Show channel logos off cancels logo downloads and
    /// deletes the logo cache before returning (FR-020c).
    pub fn update_settings(&self, patch: &SettingsPatch) -> Result<Settings, AppError> {
        let settings = self.with_db(|conn| db::settings::update(conn, patch))?;
        if patch.show_channel_logos == Some(false) {
            self.logos.clear()?;
        }
        Ok(settings)
    }

    /// Restore defaults, which turns logos off and deletes the cache (contracts/ui.md).
    pub fn reset_settings(&self) -> Result<Settings, AppError> {
        let settings = self.with_db(db::settings::reset)?;
        if !settings.show_channel_logos {
            self.logos.clear()?;
        }
        Ok(settings)
    }

    /// Close the data store on app exit so the WAL is checkpointed into the main file.
    /// Later database access fails with `data_store_unavailable`.
    pub fn close(&self) {
        self.stop_playback();
        self.scans.cancel_quietly();
        self.logos.cancel_downloads();
        // 007: let a stopped scan store what it has and record its end before the store
        // closes; otherwise its last writes fail and log errors (found in M5/M6). A stop ends
        // within 5 seconds (003 SC-005). The scan runs on the async workers, not this thread.
        let deadline = std::time::Instant::now() + CLOSE_SCAN_WAIT;
        while self.scans.is_running() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        if self.scans.is_running() {
            log::warn!("closing while a scan is still stopping");
        }
        self.db.close();
    }

    /// Start an import, or `None` if one is already running.
    pub fn try_begin_import(&self) -> Option<ImportGuard> {
        self.imports.try_begin()
    }

    pub fn is_importing(&self) -> bool {
        self.imports.is_busy()
    }

    /// Start a playlist export or import dialog, or `None` if one is already open.
    pub fn try_begin_file_dialog(&self) -> Option<ImportGuard> {
        self.file_dialogs.try_begin()
    }

    pub fn imports(&self) -> &ImportLock {
        &self.imports
    }

    pub fn status(&self) -> &AppStatus {
        &self.status
    }

    pub fn db(&self) -> &Db {
        &self.db
    }

    /// The shared client, or `None` if it could not be built.
    pub fn net(&self) -> Option<&Arc<Net>> {
        self.net.as_ref()
    }

    pub fn scans(&self) -> &ScanManager {
        &self.scans
    }

    /// Run `f` with the open connection, or fail with `data_store_unavailable`.
    pub fn with_db<T>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        self.db.with(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::ErrorCode;
    use crate::models::app_status::Recovery;

    #[test]
    fn initialize_creates_folder_and_reports_ready() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().join("nested").join("data");
        let state = AppState::initialize(&data_dir, "0.1.0".into());
        assert!(state.status().data_store.is_ready());
        assert_eq!(
            state.status().schema_version,
            Some(crate::db::supported_schema_version())
        );
        assert!(data_dir.join(DB_FILE_NAME).exists());
    }

    #[test]
    fn production_state_uses_the_strict_policy() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::initialize(dir.path(), "0.1.0".into());
        assert!(state.net().expect("client builds").policy().is_strict());
    }

    #[test]
    fn interrupted_scans_are_marked_stopped_on_start() {
        let dir = tempfile::tempdir().unwrap();
        {
            let state = AppState::initialize(dir.path(), "0.1.0".into());
            state
                .with_db(|conn| {
                    conn.execute(
                        "INSERT INTO scans (started_at, trigger, outcome) VALUES ('t', 'manual', 'running')",
                        [],
                    )?;
                    Ok(())
                })
                .unwrap();
            state.close();
        }
        let state = AppState::initialize(dir.path(), "0.1.0".into());
        let outcome: String = state
            .with_db(|conn| Ok(conn.query_row("SELECT outcome FROM scans", [], |r| r.get(0))?))
            .unwrap();
        assert_eq!(outcome, "stopped", "data-model.md Scan.outcome");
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
            DataStoreState::error(DataStoreErrorCode::DataDirUnwritable, Recovery::default())
        );
    }
}
