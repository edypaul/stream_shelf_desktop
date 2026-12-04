//! When a channel is due (research.md R5; data-model.md `Channel.nextCheckAt`,
//! `Channel.consecutiveFailures`, `Channel.failureKind`). Computed from stored fields and
//! the current Check freshness, never stored, so a changed setting applies at once.

use chrono::{DateTime, Duration, Utc};

use crate::models::channel::HealthStatus;
use crate::models::health::FailureKind;

/// Longest backoff for confirmed failures.
pub const MAX_CONFIRMED_BACKOFF: Duration = Duration::days(7);

/// The stored fields that decide scheduling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduleInput {
    pub status: HealthStatus,
    pub last_checked_at: Option<DateTime<Utc>>,
    pub failure_kind: Option<FailureKind>,
    pub consecutive_failures: u32,
}

fn doubled(base: Duration, failures: u32, cap: Duration) -> Duration {
    let exp = failures.saturating_sub(1).min(16);
    base.checked_mul(1 << exp).map_or(cap, |d| d.min(cap))
}

/// Time between checks for this channel; `None` when it was never checked.
pub fn interval(input: &ScheduleInput, ttl: Duration) -> Option<Duration> {
    input.last_checked_at?;
    Some(match (input.status, input.failure_kind) {
        (HealthStatus::Unavailable, Some(FailureKind::Temporary)) => {
            doubled(Duration::hours(1), input.consecutive_failures, ttl)
        }
        (HealthStatus::Unavailable, _) => doubled(
            ttl,
            input.consecutive_failures,
            MAX_CONFIRMED_BACKOFF.max(ttl),
        ),
        _ => ttl,
    })
}

/// When the next check is due; `None` means now (never checked).
pub fn next_check_at(input: &ScheduleInput, ttl: Duration) -> Option<DateTime<Utc>> {
    Some(input.last_checked_at? + interval(input, ttl)?)
}

pub fn is_due(input: &ScheduleInput, ttl: Duration, now: DateTime<Utc>) -> bool {
    next_check_at(input, ttl).is_none_or(|at| at <= now)
}

/// 1 = never checked, 2 = Working/Unstable, 3 = Not working (temporary), 4 = Not working
/// (confirmed). Lower runs first.
pub fn priority(input: &ScheduleInput) -> u8 {
    if input.last_checked_at.is_none() {
        return 1;
    }
    match (input.status, input.failure_kind) {
        (HealthStatus::Unavailable, Some(FailureKind::Temporary)) => 3,
        (HealthStatus::Unavailable, _) => 4,
        _ => 2,
    }
}

/// Order key: priority, then oldest check first (never checked sorts first in its bucket).
pub fn order_key(input: &ScheduleInput) -> (u8, Option<DateTime<Utc>>) {
    (priority(input), input.last_checked_at)
}

pub fn parse_time(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(h: i64) -> DateTime<Utc> {
        DateTime::<Utc>::from_timestamp(1_800_000_000, 0).unwrap() + Duration::hours(h)
    }

    fn input(status: HealthStatus, kind: Option<FailureKind>, n: u32) -> ScheduleInput {
        ScheduleInput {
            status,
            last_checked_at: Some(at(0)),
            failure_kind: kind,
            consecutive_failures: n,
        }
    }

    const TTL: Duration = Duration::hours(24);

    #[test]
    fn never_checked_is_due_first() {
        let i = ScheduleInput {
            status: HealthStatus::Unknown,
            last_checked_at: None,
            failure_kind: None,
            consecutive_failures: 0,
        };
        assert!(is_due(&i, TTL, at(0)));
        assert_eq!(priority(&i), 1);
        assert_eq!(next_check_at(&i, TTL), None);
    }

    #[test]
    fn working_and_unstable_wait_one_ttl() {
        for s in [HealthStatus::Healthy, HealthStatus::Degraded] {
            let i = input(s, None, 0);
            assert_eq!(priority(&i), 2);
            assert!(!is_due(&i, TTL, at(23)));
            assert!(is_due(&i, TTL, at(24)));
        }
    }

    #[test]
    fn temporary_failures_back_off_from_an_hour_up_to_the_ttl() {
        let t = Some(FailureKind::Temporary);
        let u = HealthStatus::Unavailable;
        assert_eq!(interval(&input(u, t, 1), TTL), Some(Duration::hours(1)));
        assert_eq!(interval(&input(u, t, 2), TTL), Some(Duration::hours(2)));
        assert_eq!(interval(&input(u, t, 4), TTL), Some(Duration::hours(8)));
        assert_eq!(interval(&input(u, t, 6), TTL), Some(TTL));
        assert_eq!(interval(&input(u, t, 60), TTL), Some(TTL));
        assert_eq!(priority(&input(u, t, 1)), 3);
    }

    #[test]
    fn confirmed_failures_back_off_from_the_ttl_up_to_seven_days() {
        let c = Some(FailureKind::Confirmed);
        let u = HealthStatus::Unavailable;
        assert_eq!(interval(&input(u, c, 1), TTL), Some(TTL));
        assert_eq!(interval(&input(u, c, 2), TTL), Some(Duration::hours(48)));
        assert_eq!(interval(&input(u, c, 3), TTL), Some(Duration::hours(96)));
        assert_eq!(interval(&input(u, c, 4), TTL), Some(Duration::days(7)));
        assert_eq!(interval(&input(u, c, 40), TTL), Some(Duration::days(7)));
        assert_eq!(priority(&input(u, c, 1)), 4);
    }

    #[test]
    fn ordering_is_priority_then_oldest_check() {
        let mut items = [
            input(HealthStatus::Unavailable, Some(FailureKind::Confirmed), 1),
            ScheduleInput {
                last_checked_at: Some(at(-5)),
                ..input(HealthStatus::Healthy, None, 0)
            },
            input(HealthStatus::Healthy, None, 0),
            input(HealthStatus::Unavailable, Some(FailureKind::Temporary), 1),
            ScheduleInput {
                status: HealthStatus::Unknown,
                last_checked_at: None,
                failure_kind: None,
                consecutive_failures: 0,
            },
        ];
        items.sort_by_key(order_key);
        let got: Vec<(u8, Option<DateTime<Utc>>)> = items.iter().map(order_key).collect();
        assert_eq!(
            got,
            vec![
                (1, None),
                (2, Some(at(-5))),
                (2, Some(at(0))),
                (3, Some(at(0))),
                (4, Some(at(0))),
            ]
        );
    }

    #[test]
    fn changed_ttl_applies_immediately() {
        let i = input(HealthStatus::Healthy, None, 0);
        assert!(!is_due(&i, Duration::hours(24), at(2)));
        assert!(is_due(&i, Duration::hours(1), at(2)));
        assert_eq!(next_check_at(&i, Duration::hours(1)), Some(at(1)));
    }

    #[test]
    fn next_check_matches_the_due_rule() {
        let i = input(HealthStatus::Unavailable, Some(FailureKind::Temporary), 3);
        let next = next_check_at(&i, TTL).unwrap();
        assert_eq!(next, at(4));
        assert!(!is_due(&i, TTL, next - Duration::seconds(1)));
        assert!(is_due(&i, TTL, next));
    }
}
