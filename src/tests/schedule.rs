use crate::model::{FetchError, LimitWindow, WindowKind};
use crate::schedule::{after_failure, after_success, may_refresh, speed_due};
use jiff::Timestamp;

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap()
}

fn resets(second: i64) -> Vec<LimitWindow> {
    vec![LimitWindow::percent("", WindowKind::FiveHour, 10.0, Some(at(second)))]
}

#[test]
fn normally_waits_fifteen_minutes() {
    assert_eq!(after_success(at(0), &resets(100_000)), at(900));
}

#[test]
fn checks_again_just_after_a_limit_resets() {
    assert_eq!(after_success(at(0), &resets(300)), at(360));
}

#[test]
fn never_schedules_sooner_than_a_minute_away() {
    assert_eq!(after_success(at(1_000), &resets(970)), at(1_900), "a past reset is ignored");
    assert_eq!(after_success(at(1_000), &resets(1_001)), at(1_061));
}

#[test]
fn repeated_failures_wait_longer_up_to_an_hour() {
    let waits: Vec<i64> = [1, 2, 3, 4, 50].map(|n| after_failure(at(0), n, &FetchError::Throttled).as_second() / 60).to_vec();
    assert_eq!(waits, [5, 15, 30, 60, 60]);
}

#[test]
fn without_internet_it_keeps_looking_every_five_minutes() {
    assert_eq!(after_failure(at(0), 50, &FetchError::Offline), at(300));
}

#[test]
fn the_refresh_button_is_limited_to_once_a_minute() {
    assert!(may_refresh(None, at(0)));
    assert!(!may_refresh(Some(at(0)), at(59)));
    assert!(may_refresh(Some(at(0)), at(60)));
}

#[test]
fn an_automatic_test_waits_for_its_interval() {
    let hour = 3_600;
    assert!(!speed_due(Some(at(0)), Some(3), at(3 * hour - 60)));
    assert!(speed_due(Some(at(0)), Some(3), at(3 * hour)));
    assert!(!speed_due(Some(at(0)), Some(12), at(6 * hour)));
    assert!(speed_due(None, Some(6), at(0)), "never measured: the first one is due now");
}

#[test]
fn no_interval_means_never() {
    assert!(!speed_due(None, None, at(0)));
    assert!(!speed_due(Some(at(0)), None, at(100 * 3_600)));
}
