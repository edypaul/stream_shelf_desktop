//! App status snapshot (data-model.md → AppStatus). Computed at startup, never stored.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Why the local data store is unavailable (data-model.md `AppStatus.dataStore`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DataStoreErrorCode {
    DataStoreCorrupt,
    DataStoreTooNew,
    DataDirUnwritable,
    MigrationFailed,
    /// 007: the backup before a data upgrade could not be written or checked, so the upgrade
    /// did not run (research.md R4).
    BackupFailed,
}

impl DataStoreErrorCode {
    /// Plain-language message shown to the user. Contains no internal error text.
    pub fn user_message(self) -> &'static str {
        match self {
            Self::DataStoreCorrupt => {
                "StreamShelf can't read its data. The file may be damaged. \
                 Nothing has been deleted."
            }
            Self::DataStoreTooNew => {
                "Your StreamShelf data was saved by a newer version of the app. \
                 Please update StreamShelf to open it."
            }
            Self::DataDirUnwritable => {
                "StreamShelf could not create or write to its data folder. \
                 Check that the disk is not full and that you have permission to write there."
            }
            Self::MigrationFailed => {
                "StreamShelf could not upgrade your data to this version. \
                 Your existing data has been left unchanged."
            }
            Self::BackupFailed => {
                "StreamShelf couldn't make a backup before updating your data, so it didn't \
                 update it. Free some disk space and start StreamShelf again."
            }
        }
    }
}

/// What the recovery screen may offer (007 data-model.md `Recovery`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Recovery {
    /// A backup passed `quick_check` when this was built; a restore checks again.
    pub can_restore: bool,
    /// ISO time of the backup a restore would use.
    pub latest_backup_at: Option<String>,
    /// Only for `data_store_corrupt`.
    pub can_start_empty: bool,
    /// False only when the data folder can't be resolved or doesn't exist.
    pub can_open_folder: bool,
}

/// The recovery screen's file actions (007 contracts/commands.md `recover_data_store`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RecoveryAction {
    RestoreLatest,
    StartEmpty,
}

impl RecoveryAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RestoreLatest => "restore_latest",
            Self::StartEmpty => "start_empty",
        }
    }
}

/// Result of `save_diagnostics_report` (007 contracts/commands.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
#[ts(export)]
pub enum DiagnosticsSaveOutcome {
    Saved,
    Cancelled,
}

/// `{ state: "ready" }` or `{ state: "error", code, message, recovery }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "state", rename_all = "snake_case")]
#[ts(export)]
pub enum DataStoreState {
    Ready,
    Error {
        code: DataStoreErrorCode,
        message: String,
        recovery: Recovery,
    },
}

impl DataStoreState {
    pub fn error(code: DataStoreErrorCode, recovery: Recovery) -> Self {
        Self::Error {
            code,
            message: code.user_message().to_owned(),
            recovery,
        }
    }

    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AppStatus {
    pub app_version: String,
    /// `PRAGMA user_version`; `None` if the store could not be opened.
    pub schema_version: Option<u32>,
    pub supported_schema_version: u32,
    pub data_store: DataStoreState,
    pub data_dir: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_state_serializes_as_tagged_object() {
        let json = serde_json::to_value(DataStoreState::Ready).unwrap();
        assert_eq!(json, serde_json::json!({ "state": "ready" }));
    }

    #[test]
    fn error_state_serializes_code_and_message() {
        let recovery = Recovery {
            can_open_folder: true,
            ..Recovery::default()
        };
        let json = serde_json::to_value(DataStoreState::error(
            DataStoreErrorCode::DataStoreTooNew,
            recovery,
        ))
        .unwrap();
        assert_eq!(json["state"], "error");
        assert_eq!(json["code"], "data_store_too_new");
        assert!(json["message"].as_str().unwrap().contains("newer version"));
        assert_eq!(
            json["recovery"],
            serde_json::json!({
                "canRestore": false,
                "latestBackupAt": null,
                "canStartEmpty": false,
                "canOpenFolder": true,
            })
        );
    }

    // T040: every code maps to a plain-language message with no internal error text.
    #[test]
    fn every_error_code_has_plain_language_message() {
        use DataStoreErrorCode::*;
        for code in [
            DataStoreCorrupt,
            DataStoreTooNew,
            DataDirUnwritable,
            MigrationFailed,
            BackupFailed,
        ] {
            let msg = code.user_message();
            assert!(msg.len() > 20, "{code:?} message too short");
            for leak in ["rusqlite", "SQLITE", "Error(", "panicked", "::"] {
                assert!(!msg.contains(leak), "{code:?} message leaks {leak}");
            }
        }
    }
}
