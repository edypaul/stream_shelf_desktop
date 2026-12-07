//! Opening folders and web pages in the system shell (specs/007-release-hardening research.md
//! R8). Called from commands only: the webview has no opener permission. Logs never carry a
//! path, and for a web page only its host.
//!
//! The shell call must not run on the main thread: a sync Tauri command runs there, and
//! `ShellExecuteW` on the thread WebView2 draws on can stall the window (it went black in
//! manual check M5). Commands use the `*_off_main` helpers, which run it on a blocking worker.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Runtime};
use tauri_plugin_opener::OpenerExt;
use url::Url;

use crate::errors::AppError;

const FOLDER_FAILED: &str = "The folder couldn't be opened.";
const PAGE_FAILED: &str = "The page couldn't be opened.";

/// Open `dir` in File Explorer. `what` names the folder in logs ("data", "log").
pub fn open_folder<R: Runtime>(app: &AppHandle<R>, dir: &Path, what: &str) -> Result<(), AppError> {
    if !dir.is_dir() {
        log::warn!("{what} folder not opened: it does not exist");
        return Err(AppError::open_failed(FOLDER_FAILED));
    }
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|err| {
            log::warn!("{what} folder not opened: {}", kind(&err));
            AppError::open_failed(FOLDER_FAILED)
        })?;
    log::info!("{what} folder opened");
    Ok(())
}

/// [`open_folder`] on a blocking worker thread, for async commands.
pub async fn open_folder_off_main<R: Runtime>(
    app: AppHandle<R>,
    dir: PathBuf,
    what: &'static str,
) -> Result<(), AppError> {
    tauri::async_runtime::spawn_blocking(move || open_folder(&app, &dir, what))
        .await
        .map_err(AppError::internal)?
}

/// [`open_web_page`] on a blocking worker thread, for async commands.
pub async fn open_web_page_off_main<R: Runtime>(
    app: AppHandle<R>,
    raw: String,
) -> Result<String, AppError> {
    tauri::async_runtime::spawn_blocking(move || open_web_page(&app, &raw))
        .await
        .map_err(AppError::internal)?
}

/// `raw` as a web page address the shell may open: http or https with a host, nothing else.
pub fn web_page(raw: &str) -> Option<Url> {
    let url = Url::parse(raw.trim()).ok()?;
    let web = matches!(url.scheme(), "http" | "https");
    (web && url.host_str().is_some_and(|h| !h.is_empty())).then_some(url)
}

/// Open the web page `raw` in the default browser. Returns its host for the caller's log.
pub fn open_web_page<R: Runtime>(app: &AppHandle<R>, raw: &str) -> Result<String, AppError> {
    let url = web_page(raw).ok_or_else(|| AppError::open_failed(PAGE_FAILED))?;
    let host = url.host_str().unwrap_or_default().to_owned();
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|err| {
            log::warn!("page not opened host={host}: {}", kind(&err));
            AppError::open_failed(PAGE_FAILED)
        })?;
    Ok(host)
}

/// The error's kind without its text, which may contain the path or address.
fn kind(err: &tauri_plugin_opener::Error) -> &'static str {
    match err {
        tauri_plugin_opener::Error::Io(_) => "io",
        _ => "shell",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_http_and_https_pages_with_a_host_open() {
        for ok in [
            "https://example.org/terms",
            "http://example.org",
            "  https://example.org/a?b=c  ",
        ] {
            assert!(web_page(ok).is_some(), "{ok}");
        }
        for refused in [
            "file:///C:/Windows/System32/calc.exe",
            "javascript:alert(1)",
            "ms-settings:privacy",
            "ftp://example.org/",
            "example.org/terms",
            "",
            "https://",
        ] {
            assert!(web_page(refused).is_none(), "{refused}");
        }
    }
}
