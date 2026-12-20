//! Where a limit is heading if it keeps being used the way it has been since it last reset.

use crate::model::{LimitWindow, WindowKind};
use jiff::{SignedDuration, Timestamp};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forecast {
    /// At this rate it runs out before its reset, at this moment.
    EmptiesAt(Timestamp),
    /// At this rate it is still there when it resets.
    Lasts,
}

/// Too little to say anything about the rate yet.
const LEAST_USED_PCT: f64 = 2.0;

pub fn length(kind: WindowKind) -> Option<SignedDuration> {
    match kind {
        WindowKind::FiveHour => Some(SignedDuration::from_hours(5)),
        WindowKind::Daily => Some(SignedDuration::from_hours(24)),
        WindowKind::Weekly => Some(SignedDuration::from_hours(7 * 24)),
        WindowKind::Monthly => Some(SignedDuration::from_hours(30 * 24)),
        WindowKind::Other => None,
    }
}

/// Averages the use since the window began, which is its reset minus its length.
/// Silent when the window is unknown, over, empty, untouched or too young to judge.
pub fn forecast(w: &LimitWindow, now: Timestamp) -> Option<Forecast> {
    let reset = w.resets_at.filter(|at| *at > now)?;
    let window = length(w.kind)?;
    let elapsed = (reset - window).duration_until(now);
    let left = w.remaining_pct();
    let used = 100.0 - left;
    if elapsed < window / 10 || used < LEAST_USED_PCT || left <= 0.0 {
        return None;
    }
    let lasts_for = SignedDuration::from_secs((elapsed.as_secs_f64() * left / used).round() as i64);
    let empties = now + lasts_for;
    Some(if empties < reset { Forecast::EmptiesAt(empties) } else { Forecast::Lasts })
}

/// Where the dashed "at this rate" line ends: where it runs out, or what is left at the reset.
pub fn path_end(w: &LimitWindow, now: Timestamp) -> Option<(Timestamp, f64)> {
    let reset = w.resets_at?;
    match forecast(w, now)? {
        Forecast::EmptiesAt(at) => Some((at, 0.0)),
        Forecast::Lasts => {
            let elapsed = (reset - length(w.kind)?).duration_until(now).as_secs_f64();
            let left = w.remaining_pct();
            let more = (100.0 - left) * (now.duration_until(reset).as_secs_f64() / elapsed);
            Some((reset, (left - more).max(0.0)))
        }
    }
}
