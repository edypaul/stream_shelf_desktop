//! Diagnostics report on the app state (007 research.md R7): gathered under the data-store
//! lock, rendered and written outside it.

use std::path::Path;

use crate::diagnostics::{self, report};
use crate::errors::AppError;
use crate::portability::write;

use super::AppState;

/// `StreamShelf diagnostics <yyyy-MM-dd>.txt`, in local time.
pub fn suggested_file_name() -> String {
    format!(
        "StreamShelf diagnostics {}.txt",
        chrono::Local::now().format("%Y-%m-%d")
    )
}

/// `path` with `.txt` added when the typed name has another or no extension.
pub fn with_txt(path: &Path) -> std::path::PathBuf {
    let has_txt = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("txt"));
    if has_txt {
        path.to_path_buf()
    } else {
        let mut name = path.as_os_str().to_owned();
        name.push(".txt");
        name.into()
    }
}

impl AppState {
    /// The report text and the number of log lines in it. Works in the error state too; the
    /// data-store sections then say "Not available".
    pub fn diagnostics_report(&self, log_dir: &Path) -> (String, usize) {
        let windows = diagnostics::windows_version();
        let input = self
            .db()
            .with(|conn| {
                Ok(diagnostics::gather(
                    Some(&*conn),
                    self.status(),
                    log_dir,
                    windows.clone(),
                ))
            })
            .unwrap_or_else(|_| diagnostics::gather(None, self.status(), log_dir, windows));
        (report::render(&input), input.log_lines.len())
    }

    /// Build the report and write it to `target` all or nothing. Returns the number of log
    /// lines included.
    pub fn save_diagnostics_report(
        &self,
        target: &Path,
        log_dir: &Path,
    ) -> Result<usize, AppError> {
        let (text, lines) = self.diagnostics_report(log_dir);
        write::write_atomic(&with_txt(target), text.as_bytes()).map_err(|err| {
            log::warn!("diagnostics report not saved kind={:?}", err.kind());
            AppError::save_failed(write::reason(&err))
        })?;
        log::info!("diagnostics report saved lines={lines}");
        Ok(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_txt_extension_is_added_when_missing() {
        assert_eq!(
            with_txt(Path::new("a/report.txt")),
            Path::new("a/report.txt")
        );
        assert_eq!(
            with_txt(Path::new("a/report.TXT")),
            Path::new("a/report.TXT")
        );
        assert_eq!(with_txt(Path::new("a/report")), Path::new("a/report.txt"));
        assert_eq!(with_txt(Path::new("a/v1.2")), Path::new("a/v1.2.txt"));
        assert!(suggested_file_name().starts_with("StreamShelf diagnostics 20"));
        assert!(suggested_file_name().ends_with(".txt"));
    }
}
