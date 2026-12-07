//! Error model at the command boundary (contracts/commands.md → AppError, research.md R6).
//!
//! Messages are plain language and safe to display. Internal details are logged, never
//! returned to the UI (FR-026).

use serde::Serialize;
use ts_rs::TS;

use crate::models::import::ImportRejectReason;
use crate::models::settings::SettingKey;

/// Machine-readable error category returned to the frontend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ErrorCode {
    Validation,
    DataStoreUnavailable,
    Internal,
    ImportRejected,
    NotFound,
    Busy,
}

/// Error returned by every Tauri command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
#[error("{message}")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    /// Present only when `code` is `validation`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub field: Option<SettingKey>,
    /// Present only when `code` is `import_rejected`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reject_reason: Option<ImportRejectReason>,
}

impl AppError {
    pub fn validation(field: SettingKey, message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::Validation,
            message: message.into(),
            field: Some(field),
            reject_reason: None,
        }
    }

    pub fn data_store_unavailable() -> Self {
        Self {
            code: ErrorCode::DataStoreUnavailable,
            message: "Your local data could not be opened, so this action is unavailable."
                .to_owned(),
            field: None,
            reject_reason: None,
        }
    }

    /// Logs `detail` and returns a generic, safe message.
    pub fn internal(detail: impl std::fmt::Display) -> Self {
        log::error!("internal error: {detail}");
        Self {
            code: ErrorCode::Internal,
            message: "Something went wrong. Please try again.".to_owned(),
            field: None,
            reject_reason: None,
        }
    }
}

impl AppError {
    fn plain(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            field: None,
            reject_reason: None,
        }
    }

    /// A validation error that is not about a setting (e.g. a source name).
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::plain(ErrorCode::Validation, message)
    }

    pub fn import_rejected(reason: ImportRejectReason) -> Self {
        Self {
            reject_reason: Some(reason),
            ..Self::plain(ErrorCode::ImportRejected, reason.message())
        }
    }

    /// Like [`AppError::import_rejected`] with a specific message, for example one that
    /// names the host a download failed from. Never pass a full address.
    pub fn import_rejected_with(reason: ImportRejectReason, message: impl Into<String>) -> Self {
        Self {
            reject_reason: Some(reason),
            ..Self::plain(ErrorCode::ImportRejected, message)
        }
    }

    /// `what` is a plain noun such as "source" or "channel".
    pub fn not_found(what: &str) -> Self {
        Self::plain(
            ErrorCode::NotFound,
            format!("This {what} no longer exists. Refresh the list and try again."),
        )
    }

    /// Like [`AppError::not_found`] with a specific message, such as "This playlist no
    /// longer exists."
    pub fn gone(message: impl Into<String>) -> Self {
        Self::plain(ErrorCode::NotFound, message)
    }

    /// A playback start that a newer Play, Close or app exit replaced (005). The player
    /// ignores it: the newer request decides what is shown.
    pub fn replaced() -> Self {
        Self::plain(
            ErrorCode::Busy,
            "This playback was replaced by a newer one.",
        )
    }

    /// A second playlist export or import dialog (specs/006 contracts/commands.md "Busy").
    pub fn dialog_busy() -> Self {
        Self::plain(ErrorCode::Busy, "Another file dialog is already open.")
    }

    /// A playlist file refused before the preview (specs/006 contracts/commands.md
    /// `preview_playlist_import`).
    pub fn file_refused(message: impl Into<String>) -> Self {
        Self::plain(ErrorCode::ImportRejected, message)
    }

    /// "The file could not be saved: <reason>." (specs/006 contracts/commands.md).
    pub fn save_failed(reason: &str) -> Self {
        Self::plain(
            ErrorCode::Internal,
            format!("The file could not be saved: {reason}."),
        )
    }

    /// A folder or web page that the system shell would not open (specs/007 contracts/commands.md).
    pub fn open_failed(message: impl Into<String>) -> Self {
        Self::plain(ErrorCode::Internal, message)
    }

    pub fn busy() -> Self {
        Self::plain(
            ErrorCode::Busy,
            "Another import is still running. Try again when it has finished.",
        )
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(err: rusqlite::Error) -> Self {
        Self::internal(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_error_serializes_field_in_camel_case() {
        let err = AppError::validation(SettingKey::NetworkTimeoutSecs, "bad");
        let json = serde_json::to_value(&err).unwrap();
        assert_eq!(json["code"], "validation");
        assert_eq!(json["field"], "networkTimeoutSecs");
    }

    #[test]
    fn non_validation_error_omits_field() {
        let json = serde_json::to_value(AppError::data_store_unavailable()).unwrap();
        assert_eq!(json["code"], "data_store_unavailable");
        assert!(json.get("field").is_none());
    }

    #[test]
    fn import_rejected_carries_reason_and_plain_message() {
        let json =
            serde_json::to_value(AppError::import_rejected(ImportRejectReason::FileTooLarge))
                .unwrap();
        assert_eq!(json["code"], "import_rejected");
        assert_eq!(json["rejectReason"], "file_too_large");
        assert!(json["message"].as_str().unwrap().contains("20 MB"));
        assert!(json.get("field").is_none());
    }

    #[test]
    fn other_new_codes_omit_optional_fields() {
        for (err, code) in [
            (AppError::not_found("source"), "not_found"),
            (AppError::busy(), "busy"),
            (
                AppError::invalid("Source name must be 1–80 characters."),
                "validation",
            ),
        ] {
            let json = serde_json::to_value(err).unwrap();
            assert_eq!(json["code"], code);
            assert!(json.get("rejectReason").is_none());
            assert!(json.get("field").is_none());
        }
    }

    #[test]
    fn internal_error_hides_detail() {
        let err = AppError::internal("secret path C:\\x and stack");
        assert!(!err.message.contains("secret"));
    }
}
