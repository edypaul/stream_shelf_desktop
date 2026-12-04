//! Statuses and fetch errors → reason codes (research.md R4).

use crate::models::health::HealthReason;
use crate::net::fetch::FetchError;

/// The reason for a non-2xx status.
pub fn from_status(status: u16) -> HealthReason {
    match status {
        404 | 410 => HealthReason::NotFound,
        401 | 403 => HealthReason::AccessDenied,
        408 | 429 => HealthReason::RateLimited,
        500..=599 => HealthReason::ServerError,
        // Other 4xx, and 1xx/3xx answers that cannot be followed.
        _ => HealthReason::HttpError,
    }
}

/// The reason for a failed request, or `None` when it was cancelled (not a result).
pub fn from_fetch_error(err: FetchError) -> Option<HealthReason> {
    Some(match err {
        FetchError::InvalidAddress => HealthReason::InvalidAddress,
        FetchError::Blocked => HealthReason::BlockedAddress,
        FetchError::Dns => HealthReason::DnsFailed,
        FetchError::Connect => HealthReason::ConnectionFailed,
        FetchError::Timeout => HealthReason::Timeout,
        FetchError::TooManyRedirects => HealthReason::TooManyRedirects,
        FetchError::Cancelled => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::health::FailureKind;

    #[test]
    fn statuses_map_to_the_r4_table() {
        use HealthReason::*;
        for (status, reason, kind) in [
            (404, NotFound, FailureKind::Confirmed),
            (410, NotFound, FailureKind::Confirmed),
            (401, AccessDenied, FailureKind::Confirmed),
            (403, AccessDenied, FailureKind::Confirmed),
            (400, HttpError, FailureKind::Confirmed),
            (405, HttpError, FailureKind::Confirmed),
            (451, HttpError, FailureKind::Confirmed),
            (408, RateLimited, FailureKind::Temporary),
            (429, RateLimited, FailureKind::Temporary),
            (500, ServerError, FailureKind::Temporary),
            (502, ServerError, FailureKind::Temporary),
            (503, ServerError, FailureKind::Temporary),
            (599, ServerError, FailureKind::Temporary),
            (304, HttpError, FailureKind::Confirmed),
        ] {
            assert_eq!(from_status(status), reason, "{status}");
            assert_eq!(reason.kind(), Some(kind), "{status}");
        }
    }

    #[test]
    fn fetch_errors_map_to_the_r4_table() {
        use HealthReason::*;
        for (err, reason, kind) in [
            (FetchError::Timeout, Timeout, FailureKind::Temporary),
            (
                FetchError::Connect,
                ConnectionFailed,
                FailureKind::Temporary,
            ),
            (FetchError::Dns, DnsFailed, FailureKind::Temporary),
            (FetchError::Blocked, BlockedAddress, FailureKind::Confirmed),
            (
                FetchError::TooManyRedirects,
                TooManyRedirects,
                FailureKind::Confirmed,
            ),
            (
                FetchError::InvalidAddress,
                InvalidAddress,
                FailureKind::Confirmed,
            ),
        ] {
            assert_eq!(from_fetch_error(err), Some(reason), "{err:?}");
            assert_eq!(reason.kind(), Some(kind));
        }
        assert_eq!(from_fetch_error(FetchError::Cancelled), None);
    }
}
