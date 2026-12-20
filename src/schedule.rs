//! Decides when each service is asked again.

use crate::model::{FetchError, LimitWindow};
use jiff::{SignedDuration, Timestamp};

const REGULAR: SignedDuration = SignedDuration::from_mins(15);
const MINIMUM: SignedDuration = SignedDuration::from_mins(1);

/// Every 15 minutes, or a minute after a limit resets if that comes first.
pub fn after_success(now: Timestamp, windows: &[LimitWindow]) -> Timestamp {
    let just_after_reset = windows.iter().filter_map(|w| w.resets_at).filter(|at| *at > now).map(|at| at + MINIMUM).min();
    just_after_reset.map_or(now + REGULAR, |at| at.min(now + REGULAR))
}

/// Backs off, because the usage servers refuse callers that keep retrying.
/// Without internet no server is bothered, so there is nothing to back off from.
pub fn after_failure(now: Timestamp, failures: i64, error: &FetchError) -> Timestamp {
    let minutes = match failures {
        _ if *error == FetchError::Offline => 5,
        ..=1 => 5,
        2 => 15,
        3 => 30,
        _ => 60,
    };
    now + SignedDuration::from_mins(minutes)
}

pub fn may_refresh(last_try: Option<Timestamp>, now: Timestamp) -> bool {
    last_try.is_none_or(|at| now >= at + MINIMUM)
}

/// The automatic speed test runs when it is switched on and the last one is that many hours old.
pub fn speed_due(last: Option<Timestamp>, every_hours: Option<u32>, now: Timestamp) -> bool {
    every_hours.is_some_and(|hours| last.is_none_or(|at| now >= at + SignedDuration::from_hours(i64::from(hours))))
}
