//! TV guide methods of [`AppState`] (specs/009-tv-guide contracts/commands.md). Log lines
//! carry hosts and counts only: never an address, a path, a guide name or programme text
//! (FR-020).

use std::path::Path;
use std::time::Instant;

use super::{AppState, ImportGuard};
use crate::db::guides::{self, NewGuide};
use crate::errors::AppError;
use crate::guide;
use crate::guide_fetch::refused;
use crate::models::guide::{GuideKind, GuideOutcome, GuideSummary, NowNext};

/// Where a file read goes.
#[derive(Debug, Clone)]
pub enum GuideTarget {
    /// A new guide, with an optional name (default: the file name).
    New { name: Option<String> },
    /// An existing file guide, updated from a new file.
    Existing { guide_id: String },
}

impl AppState {
    /// Every guide, in precedence order (contracts/commands.md `list_guides`).
    pub fn list_guides(&self) -> Result<Vec<GuideSummary>, AppError> {
        self.with_db(|conn| guides::list(conn))
    }

    /// Read a guide file into a new or existing guide. Only the file name is stored
    /// (data-model.md `guide_sources.location`); a refused file stores nothing (FR-009).
    pub fn read_guide_file(
        &self,
        _guard: &ImportGuard,
        path: &Path,
        target: GuideTarget,
    ) -> Result<GuideOutcome, AppError> {
        let started = Instant::now();
        if let GuideTarget::Existing { guide_id } = &target {
            let (kind, _) = self.with_db(|conn| guides::location(conn, guide_id))?;
            if kind != GuideKind::File {
                return Err(AppError::invalid(
                    "This guide is a web address. Use Refresh now instead.",
                ));
            }
        }
        let parsed = match guide::read_file(path, chrono::Utc::now()) {
            Ok(parsed) => parsed,
            Err(reason) => {
                log::warn!("guide refused reason={} host=-", reason.as_str());
                return Ok(refused(reason));
            }
        };
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "guide.xml".to_owned());
        let (guide, report) = self.with_db(|conn| {
            let now = chrono::Utc::now();
            let id = match &target {
                GuideTarget::New { name } => {
                    let name = name
                        .as_deref()
                        .map(str::trim)
                        .filter(|n| !n.is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| {
                            file_name.chars().take(guides::GUIDE_NAME_MAX).collect()
                        });
                    let new = NewGuide {
                        name: &name,
                        kind: GuideKind::File,
                        location: &file_name,
                    };
                    guides::insert(conn, &new, now)?
                }
                GuideTarget::Existing { guide_id } => guide_id.clone(),
            };
            let report = guides::store(conn, &id, &parsed, now)?;
            conn.execute(
                "UPDATE guide_sources SET location = ?2 WHERE id = ?1",
                rusqlite::params![id, file_name],
            )?;
            Ok((guides::get(conn, &id)?, report))
        })?;
        log::info!(
            "guide read kind=file host=- channels={} programmes={} matched={} ms={}",
            report.guide_channels,
            report.programmes_kept,
            report.matched_channels,
            started.elapsed().as_millis()
        );
        Ok(GuideOutcome::Read { guide, report })
    }

    pub fn rename_guide(&self, guide_id: &str, name: &str) -> Result<GuideSummary, AppError> {
        self.with_db(|conn| guides::rename(conn, guide_id, name))
    }

    pub fn set_guide_enabled(
        &self,
        guide_id: &str,
        enabled: bool,
    ) -> Result<GuideSummary, AppError> {
        self.with_db(|conn| guides::set_enabled(conn, guide_id, enabled))
    }

    /// Delete a guide and its programmes. Waits for no read: it refuses while one runs.
    pub fn remove_guide(&self, guide_id: &str) -> Result<(), AppError> {
        let _guard = self.try_begin_import().ok_or_else(AppError::busy)?;
        self.with_db(|conn| guides::remove(conn, guide_id))?;
        log::info!("guide removed");
        Ok(())
    }

    /// Delete programmes that ended more than six hours ago (startup, research.md R5).
    pub fn prune_guides(&self) -> Result<usize, AppError> {
        self.with_db(|conn| guides::prune(conn, chrono::Utc::now()))
    }

    /// Now and Next for one channel (contracts/commands.md `get_now_next`).
    pub fn now_next(&self, channel_id: &str) -> Result<NowNext, AppError> {
        self.with_db(|conn| guides::now_next(conn, channel_id, chrono::Utc::now()))
    }
}
