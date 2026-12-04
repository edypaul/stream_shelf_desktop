//! App status snapshot (data-model.md → AppStatus). Computed at startup, never stored.

use serde::Serialize;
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
}

impl DataStoreErrorCode {
    /// Plain-language message shown to the user. Contains no internal error text.
    pub fn user_message(self) -> &'static str {
        match self {
            Self::DataStoreCorrupt => {
                "Your StreamShelf data file appears to be damaged and could not be opened. \
                 It has been left untouched."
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
        }
    }
}

/// `{ state: "ready" }` or `{ state: "error", code, message }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "state", rename_all = "snake_case")]
#[ts(export)]
pub enum DataStoreState {
    Ready,
    Error {
        code: DataStoreErrorCode,
        message: String,
    },
}

impl DataStoreState {
    pub fn error(code: DataStoreErrorCode) -> Self {
        Self::Error {
            code,
            message: code.user_message().to_owned(),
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
        let json = serde_json::to_value(DataStoreState::error(DataStoreErrorCode::DataStoreTooNew))
            .unwrap();
        assert_eq!(json["state"], "error");
        assert_eq!(json["code"], "data_store_too_new");
        assert!(json["message"].as_str().unwrap().contains("newer version"));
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
        ] {
            let msg = code.user_message();
            assert!(msg.len() > 20, "{code:?} message too short");
            for leak in ["rusqlite", "SQLITE", "Error(", "panicked", "::"] {
                assert!(!msg.contains(leak), "{code:?} message leaks {leak}");
            }
        }
    }
}
