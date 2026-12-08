//! Home method of [`AppState`] (specs/008-home-screen contracts/commands.md `get_home`).
//! The log line carries the state and counts only, never a name.

use std::time::Instant;

use super::AppState;
use crate::db;
use crate::errors::AppError;
use crate::models::home::HomeView;

impl AppState {
    /// Everything Home shows, read under one lock (research.md R1).
    pub fn home(&self) -> Result<HomeView, AppError> {
        let started = Instant::now();
        let view = self.with_db(|conn| db::home::home(conn))?;
        log::debug!(
            "home loaded state={} rows={} ms={}",
            view.state.as_str(),
            view.rows.len(),
            started.elapsed().as_millis()
        );
        Ok(view)
    }
}
