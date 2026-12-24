//! StreamShelf backend.
//!
//! Domain and persistence (`models`, `db`, `state`), networking (`net`), stream checks
//! (`validation`) and the scan engine (`scan`) contain no Tauri types; `commands` is the
//! thin Tauri boundary (constitution Principle V).

pub mod catalog_fetch;
pub mod commands;
pub mod db;
pub mod diagnostics;
pub mod discovery;
pub mod display;
pub mod errors;
pub mod guide;
pub mod guide_fetch;
pub mod ingest;
pub mod logos;
pub mod models;
pub mod net;
pub mod playback;
pub mod portability;
pub mod scan;
pub mod state;
pub mod validation;

use tauri::Manager;

use crate::models::app_status::DataStoreErrorCode;
use crate::state::AppState;

/// Largest log file before it is set aside and a new one started.
const LOG_FILE_MAX_BYTES: u128 = 1_000_000;
/// Full log files kept beside the active one; older ones are deleted.
const LOG_FILES_KEPT: usize = 4;

/// The Text size last applied to the main webview, so a focus change with no new setting
/// doesn't zoom again or log.
static APPLIED_TEXT_SIZE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Zoom the main webview to the Windows Text size (007 research.md R9). Called at start and
/// whenever the window gains focus, since the setting can change while the app runs.
fn apply_text_size<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use std::sync::atomic::Ordering;
    let percent = display::text_scale_percent();
    if APPLIED_TEXT_SIZE.load(Ordering::Relaxed) == percent {
        return;
    }
    let Some(webview) = app.get_webview_window("main") else {
        return;
    };
    match webview.set_zoom(display::zoom_factor(percent)) {
        Ok(()) => {
            APPLIED_TEXT_SIZE.store(percent, Ordering::Relaxed);
            log::info!("text size {percent}%");
        }
        Err(err) => log::warn!("text size not applied: {err}"),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let log_level = if cfg!(debug_assertions) {
        log::LevelFilter::Debug
    } else {
        log::LevelFilter::Info
    };

    tauri::Builder::default()
        // Must be registered first (FR-011): a second launch focuses the existing window.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log_level)
                // Its debug output dumps full migration SQL.
                .level_for("rusqlite_migration", log::LevelFilter::Info)
                // One debug line per connection; it filled the log in development builds.
                .level_for("reqwest", log::LevelFilter::Info)
                .level_for("hyper_util", log::LevelFilter::Info)
                // Keep earlier lines of a long session (004 validation O1): files of up to
                // 1 MB, the 4 most recent full ones kept beside the active file: about 5 MB in all
                // (007 research.md R8).
                .max_file_size(LOG_FILE_MAX_BYTES)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepSome(LOG_FILES_KEPT))
                .build(),
        )
        // Native file picker, used only from Rust commands; no dialog permission is
        // granted to the webview (research.md R2).
        .plugin(tauri_plugin_dialog::init())
        // Opens folders and web pages in the system shell, called from Rust commands only; the
        // webview gets no opener permission (007 research.md R8).
        .plugin(
            tauri_plugin_opener::Builder::new()
                // No script in the webview: links there are never handed to the shell.
                .open_js_links_on_click(false)
                .build(),
        )
        // Opt-in channel logos (004 research.md R6): `http://logo.localhost/<channel_id>`.
        // Answered by the Tauri-free `LogoService`; 404 at once while logos are off.
        .register_asynchronous_uri_scheme_protocol("logo", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                let reply = match app.try_state::<AppState>() {
                    Some(state) => {
                        let logos = std::sync::Arc::clone(state.logos());
                        logos
                            .respond(request.method().as_str(), request.uri().path())
                            .await
                    }
                    None => logos::LogoResponse::not_found(),
                };
                let mut response = tauri::http::Response::builder().status(reply.status);
                for (name, value) in &reply.headers {
                    response = response.header(*name, value);
                }
                match response.body(reply.body) {
                    Ok(response) => responder.respond(response),
                    Err(err) => log::error!("logo response not built: {err}"),
                }
            });
        })
        // Playback (005 research.md R2): `http://stream.localhost/<session>/<n>`. Every
        // player request is answered by the Tauri-free gateway, which fetches upstream
        // through the safe network client; the webview never contacts a stream server.
        .register_asynchronous_uri_scheme_protocol("stream", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let header = |name: &str| {
                request
                    .headers()
                    .get(name)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_owned)
            };
            let stream_request = playback::gateway::StreamRequest {
                method: request.method().as_str().to_owned(),
                path: request.uri().path().to_owned(),
                range: header("range"),
                origin: header("origin"),
            };
            tauri::async_runtime::spawn(async move {
                let reply = match app.try_state::<AppState>() {
                    Some(state) => {
                        let service = std::sync::Arc::clone(state.playback());
                        let net = state.net().cloned();
                        playback::gateway::serve(&service, net.as_deref(), stream_request).await
                    }
                    None => playback::gateway::StreamResponse::empty(404),
                };
                let mut response = tauri::http::Response::builder().status(reply.status);
                for (name, value) in &reply.headers {
                    response = response.header(*name, value);
                }
                match response.body(reply.body) {
                    Ok(response) => responder.respond(response),
                    Err(err) => log::error!("stream response not built: {err}"),
                }
            });
        })
        .setup(|app| {
            let version = app.package_info().version.to_string();
            let state = match app.path().app_data_dir() {
                Ok(dir) => {
                    let state = AppState::initialize(&dir, version);
                    match app.path().app_cache_dir() {
                        Ok(cache) => state.with_logo_dir(cache.join(logos::CACHE_FOLDER)),
                        Err(err) => {
                            log::warn!("cannot resolve app cache folder: {err}");
                            state
                        }
                    }
                }
                Err(err) => {
                    log::error!("cannot resolve app data folder: {err}");
                    AppState::failed(
                        DataStoreErrorCode::DataDirUnwritable,
                        String::from("(unknown)"),
                        version,
                    )
                }
            };
            // 009 research.md R5: drop programmes that ended more than six hours ago.
            if state.status().data_store.is_ready()
                && let Ok(n) = state.prune_guides()
                && n > 0
            {
                log::info!("guide programmes pruned={n}");
            }
            app.manage(state);
            apply_text_size(app.handle());
            Ok(())
        })
        // Closing the main window stops playback before the app exits (FR-006).
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Focused(true) = event
                && window.label() == "main"
            {
                apply_text_size(window.app_handle());
            }
            if let tauri::WindowEvent::CloseRequested { .. } = event
                && window.label() == "main"
                && let Some(state) = window.app_handle().try_state::<AppState>()
            {
                state.stop_playback();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app::get_app_status,
            commands::app::recover_data_store,
            commands::app::open_data_folder,
            commands::app::quit_app,
            commands::app::save_diagnostics_report,
            commands::app::open_log_folder,
            commands::settings::get_settings,
            commands::settings::update_settings,
            commands::settings::reset_settings,
            commands::home::get_home,
            commands::guides::list_guides,
            commands::guides::add_guide_from_file,
            commands::guides::update_guide_from_file,
            commands::guides::add_guide_from_url,
            commands::guides::add_guide_from_source,
            commands::guides::refresh_guide,
            commands::guides::rename_guide,
            commands::guides::set_guide_enabled,
            commands::guides::remove_guide,
            commands::guides::get_now_next,
            commands::sources::list_sources,
            commands::sources::open_source_terms,
            commands::sources::add_source_from_file,
            commands::sources::update_source_from_file,
            commands::sources::rename_source,
            commands::sources::set_source_enabled,
            commands::sources::remove_source,
            commands::sources::add_source_from_url,
            commands::sources::refresh_source,
            commands::channels::list_source_channels,
            commands::channels::get_channel,
            commands::discover::discover_channels,
            commands::discover::discover_facets,
            commands::discover::list_browse_entries,
            commands::scan::start_scan,
            commands::scan::cancel_scan,
            commands::scan::get_scan_status,
            commands::scan::check_channel,
            commands::playback::start_playback,
            commands::playback::stop_playback,
            commands::playback::playback_failure,
            commands::playback::playback_started,
            commands::playback::list_recent,
            commands::playback::clear_playback_history,
            commands::playback::set_player_fullscreen,
            commands::playlists::list_playlists,
            commands::playlists::create_playlist,
            commands::playlists::update_playlist,
            commands::playlists::delete_playlist,
            commands::playlists::get_playlist,
            commands::playlists::list_playlist_entries,
            commands::playlists::playlists_for_channel,
            commands::playlists::add_to_playlist,
            commands::playlists::create_playlist_with_channel,
            commands::playlists::remove_from_playlist,
            commands::playlists::undo_remove_from_playlist,
            commands::playlists::remove_channel_from_playlist,
            commands::playlists::move_playlist_entry,
            commands::playlists::play_playlist_entry,
            commands::portability::export_playlists,
            commands::portability::export_playlist_m3u,
            commands::portability::preview_playlist_import,
            commands::portability::apply_playlist_import,
            commands::portability::cancel_playlist_import,
        ])
        .build(tauri::generate_context!())
        .expect("error while building StreamShelf")
        .run(|app, event| {
            // Close the data store cleanly so its WAL is merged into the main file.
            if let tauri::RunEvent::Exit = event
                && let Some(state) = app.try_state::<AppState>()
            {
                state.close();
            }
        });
}
