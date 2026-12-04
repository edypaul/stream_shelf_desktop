//! Error model at the command boundary (contracts/commands.md → AppError, research.md R6).
//!
//! Messages are plain language and safe to display. Internal details are logged, never
//! returned to the UI (FR-026).

use serde::Serialize;
use ts_rs::TS;

use crate::models::settings::SettingKey;

/// Machine-readable error category returned to the frontend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ErrorCode {
    Validation,
    DataStoreUnavailable,
    Internal,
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
}

impl AppError {
    pub fn validation(field: SettingKey, message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::Validation,
            message: message.into(),
            field: Some(field),
        }
    }

    pub fn data_store_unavailable() -> Self {
        Self {
            code: ErrorCode::DataStoreUnavailable,
            message: "Your local data could not be opened, so this action is unavailable."
                .to_owned(),
            field: None,
        }
    }

    /// Logs `detail` and returns a generic, safe message.
    pub fn internal(detail: impl std::fmt::Display) -> Self {
        log::error!("internal error: {detail}");
        Self {
            code: ErrorCode::Internal,
            message: "Something went wrong. Please try again.".to_owned(),
            field: None,
        }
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
    fn internal_error_hides_detail() {
        let err = AppError::internal("secret path C:\\x and stack");
        assert!(!err.message.contains("secret"));
    }
}
