//! The stream gateway (research.md R2, R3, R7): answers `stream` scheme requests for the
//! current session by fetching its resources through the safe network client. No Tauri
//! types here (constitution Principle V).

use super::PlaybackService;
use crate::net::Net;

/// One `stream` scheme request, as the scheme handler in `lib.rs` hands it over.
#[derive(Debug, Clone, Default)]
pub struct StreamRequest {
    pub method: String,
    /// `/<session_id>/<n>`.
    pub path: String,
    /// The `Range` header, if any.
    pub range: Option<String>,
    /// The `Origin` header, if any.
    pub origin: Option<String>,
}

/// The answer the scheme handler sends back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamResponse {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl StreamResponse {
    /// An empty answer with the headers every gateway response carries.
    pub fn empty(status: u16) -> Self {
        Self {
            status,
            headers: vec![
                ("Cache-Control", "no-store".to_owned()),
                ("X-Content-Type-Options", "nosniff".to_owned()),
            ],
            body: Vec::new(),
        }
    }
}

/// Answer one request. Until the gateway is built (005 T025) every request is `404`.
pub async fn serve(
    _service: &PlaybackService,
    _net: Option<&Net>,
    _request: StreamRequest,
) -> StreamResponse {
    StreamResponse::empty(404)
}
