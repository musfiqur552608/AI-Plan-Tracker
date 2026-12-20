use crate::model::{LimitWindow, WindowKind, blocked_by};
use jiff::Timestamp;

fn ts(s: &str) -> Timestamp {
    s.parse().unwrap()
}

#[test]
fn counts_become_a_percentage() {
    let w = LimitWindow { group: String::new(), kind: WindowKind::Daily, remaining: 12.0, total: 50.0, resets_at: None };
    assert_eq!(w.remaining_pct(), 24.0);
}

#[test]
fn a_zero_total_reads_as_empty_instead_of_dividing_by_zero() {
    let w = LimitWindow { group: String::new(), kind: WindowKind::Daily, remaining: 3.0, total: 0.0, resets_at: None };
    assert_eq!(w.remaining_pct(), 0.0);
}

#[test]
fn window_counts_as_reset_only_after_its_reset_time() {
    let w = LimitWindow::percent("", WindowKind::Weekly, 10.0, Some(ts("2026-12-20T00:00:00Z")));
    assert!(!w.has_reset(ts("2026-12-19T23:59:59Z")));
    assert!(w.has_reset(ts("2026-12-20T00:00:00Z")));
}

#[test]
fn manual_weekly_limit_refills_and_moves_to_the_next_future_reset() {
    let w = LimitWindow { group: String::new(), kind: WindowKind::Weekly, remaining: 2.0, total: 50.0, resets_at: Some(ts("2026-12-01T00:00:00Z")) };
    let r = w.rolled_forward(ts("2026-12-17T00:00:00Z"));
    assert_eq!(r.remaining, 50.0);
    assert_eq!(r.resets_at, Some(ts("2026-12-22T00:00:00Z")));
}

#[test]
fn manual_five_hour_limit_refills_with_no_new_reset_because_it_starts_on_next_use() {
    let w = LimitWindow::percent("", WindowKind::FiveHour, 0.0, Some(ts("2026-12-17T00:00:00Z")));
    let r = w.rolled_forward(ts("2026-12-17T01:00:00Z"));
    assert_eq!((r.remaining, r.resets_at), (100.0, None));
}

#[test]
fn manual_limit_is_untouched_before_its_reset() {
    let w = LimitWindow::percent("", WindowKind::Daily, 30.0, Some(ts("2026-12-18T00:00:00Z")));
    assert_eq!(w.rolled_forward(ts("2026-12-17T00:00:00Z")), w);
}

#[test]
fn a_full_five_hour_window_is_still_blocked_by_an_empty_week() {
    let five = LimitWindow::percent("", WindowKind::FiveHour, 100.0, Some(ts("2026-12-17T20:00:00Z")));
    let week = LimitWindow::percent("", WindowKind::Weekly, 0.0, Some(ts("2026-12-19T09:00:00Z")));
    let blocked = blocked_by(&[&five, &week], ts("2026-12-17T18:00:00Z"));
    assert_eq!(blocked.map(|w| w.kind), Some(WindowKind::Weekly));
}

#[test]
fn an_exhausted_window_stops_blocking_once_it_resets() {
    let week = LimitWindow::percent("", WindowKind::Weekly, 0.0, Some(ts("2026-12-19T09:00:00Z")));
    assert!(blocked_by(&[&week], ts("2026-12-19T10:00:00Z")).is_none());
}

#[test]
fn the_longest_block_wins_when_two_windows_are_empty() {
    let five = LimitWindow::percent("", WindowKind::FiveHour, 0.0, Some(ts("2026-12-17T20:00:00Z")));
    let week = LimitWindow::percent("", WindowKind::Weekly, 0.0, Some(ts("2026-12-19T09:00:00Z")));
    assert_eq!(blocked_by(&[&week, &five], ts("2026-12-17T18:00:00Z")).unwrap().kind, WindowKind::Weekly);
}

#[test]
fn only_a_lost_login_asks_for_a_new_one() {
    use crate::model::FetchError::*;
    assert!(SignInNeeded.needs_login() && NotInstalled.needs_login());
    for passing in [Offline, Throttled, Unexpected("x".into())] {
        assert!(!passing.needs_login(), "{passing:?} is not cured by logging in");
    }
}
