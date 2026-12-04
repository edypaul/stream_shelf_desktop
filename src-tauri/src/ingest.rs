//! Import service: read → parse → apply, with logging. No Tauri types, so the commands
//! and the integration tests share exactly this path (tasks T025).

use std::path::Path;

use crate::db::channels::{self, Target};
use crate::db::sources;
use crate::discovery;
use crate::errors::AppError;
use crate::models::import::ImportReport;
use crate::models::source::ImportOutcome;
use crate::state::{AppState, ImportGuard};

/// Where an import goes.
#[derive(Debug, Clone)]
pub enum ImportTarget {
    /// Create a source. `None` uses the file name, made unique.
    New { display_name: Option<String> },
    /// Apply the file to an existing source.
    Existing { source_id: String },
}

/// File extension only: safe to log (FR-030).
fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn log_report(report: &ImportReport, ext: &str) {
    let skipped: Vec<String> = report
        .skipped
        .iter()
        .map(|s| format!("{:?}={}", s.reason, s.count))
        .collect();
    log::info!(
        "import finished (.{ext}): entries={} added={} updated={} unchanged={} removed={} combined={} skipped=[{}] replaced_chars={}",
        report.total_entries,
        report.added,
        report.updated,
        report.unchanged,
        report.removed,
        report.duplicates_combined,
        skipped.join(", "),
        report.replaced_characters,
    );
}

/// Import the file at `path`. The caller holds the import guard for the whole operation,
/// including the file picker (research.md R10).
pub fn import_from_path(
    state: &AppState,
    _guard: &ImportGuard,
    path: &Path,
    target: ImportTarget,
) -> Result<ImportOutcome, AppError> {
    let ext = extension(path);
    let parsed = discovery::read_catalog_file(path).and_then(|(bytes, file_name)| {
        discovery::parse_catalog(&bytes).map(|parsed| (parsed, file_name))
    });
    let (parsed, file_name) = parsed.map_err(|reason| {
        log::warn!("import rejected (.{ext}): {reason:?}");
        AppError::import_rejected(reason)
    })?;

    let (source, report) = state.with_db(|conn| {
        let (source_id, report) = match &target {
            ImportTarget::New { display_name } => {
                let name = match display_name {
                    Some(name) => sources::validate_display_name(name)?,
                    None => {
                        let stem = Path::new(&file_name)
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        sources::unique_default_name(conn, &stem)?
                    }
                };
                channels::apply_import(
                    conn,
                    Target::New {
                        display_name: &name,
                    },
                    &file_name,
                    &parsed,
                )?
            }
            ImportTarget::Existing { source_id } => {
                channels::apply_import(conn, Target::Existing { source_id }, &file_name, &parsed)?
            }
        };
        Ok((sources::get(conn, &source_id)?, report))
    })?;

    log_report(&report, &ext);
    Ok(ImportOutcome::Imported { source, report })
}
