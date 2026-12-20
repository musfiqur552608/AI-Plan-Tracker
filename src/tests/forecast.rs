use crate::forecast::{Forecast, forecast, length, path_end};
use crate::model::{LimitWindow, WindowKind};
use jiff::{SignedDuration, Timestamp};

const NOW: &str = "2026-12-18T08:00:00Z";

fn now() -> Timestamp {
    NOW.parse().unwrap()
}

fn hours(h: i64) -> SignedDuration {
    SignedDuration::from_hours(h)
}

fn week(left: f64, resets_in: SignedDuration) -> LimitWindow {
    LimitWindow::percent("", WindowKind::Weekly, left, Some(now() + resets_in))
}

#[test]
fn windows_have_known_lengths() {
    assert_eq!(length(WindowKind::FiveHour), Some(hours(5)));
    assert_eq!(length(WindowKind::Daily), Some(hours(24)));
    assert_eq!(length(WindowKind::Weekly), Some(hours(7 * 24)));
    assert_eq!(length(WindowKind::Monthly), Some(hours(30 * 24)));
    assert_eq!(length(WindowKind::Other), None);
}

#[test]
fn a_steady_week_runs_out_before_its_reset() {
    // Four days in, 60% used: 15% a day, so the 40% left lasts 64 hours, before the reset in 72.
    assert_eq!(forecast(&week(40.0, hours(72)), now()), Some(Forecast::EmptiesAt(now() + hours(64))));
}

#[test]
fn a_light_week_lasts_until_reset() {
    assert_eq!(forecast(&week(80.0, hours(72)), now()), Some(Forecast::Lasts));
}

#[test]
fn no_forecast_without_a_known_live_window() {
    let silent = |w: LimitWindow| assert_eq!(forecast(&w, now()), None, "{w:?}");
    silent(week(40.0, hours(-1)));
    silent(week(100.0, hours(72)));
    silent(week(98.5, hours(72)));
    silent(week(0.0, hours(72)));
    silent(week(40.0, hours(7 * 24 - 12)));
    silent(LimitWindow::percent("", WindowKind::Other, 40.0, Some(now() + hours(72))));
    silent(LimitWindow::percent("", WindowKind::Weekly, 40.0, None));
}

#[test]
fn five_hours_are_forecast_too() {
    // Two hours in, half used: the other half lasts two more hours, before the reset in three.
    let w = LimitWindow::percent("", WindowKind::FiveHour, 50.0, Some(now() + hours(3)));
    assert_eq!(forecast(&w, now()), Some(Forecast::EmptiesAt(now() + hours(2))));
}

#[test]
fn the_dashed_line_ends_where_the_rate_says() {
    assert_eq!(path_end(&week(40.0, hours(72)), now()), Some((now() + hours(64), 0.0)));
    // 20% in 96 hours: 15% more by the reset in 72.
    assert_eq!(path_end(&week(80.0, hours(72)), now()), Some((now() + hours(72), 65.0)));
    assert_eq!(path_end(&week(100.0, hours(72)), now()), None);
}
