use crate::web::pages::chart::{Chart, Series, Size, legend, place, plot, thin};
use jiff::{SignedDuration, Timestamp, tz::{Offset, TimeZone}};

fn ts(s: &str) -> Timestamp {
    s.parse().unwrap()
}

const FROM: &str = "2026-12-11T08:00:00Z";
const MID: &str = "2026-12-14T20:00:00Z";
const TO: &str = "2026-12-18T08:00:00Z";

fn series(name: &str, key: &'static str, value: f64) -> Series {
    Series { name: name.into(), key, points: vec![(ts(FROM), 50.0), (ts(TO), value)], ahead: vec![] }
}

fn chart(series: Vec<Series>) -> Chart {
    Chart { label: "সপ্তাহের limit".into(), from: ts(FROM), to: ts(TO), top: 100.0, unit: "%", series, now: None, dot_every_point: false }
}

#[test]
fn the_corners_of_the_plot() {
    let c = chart(vec![]);
    assert_eq!(place(&c, Size::Wide, ts(FROM), 0.0), (44.0, 226.0));
    assert_eq!(place(&c, Size::Wide, ts(TO), 100.0), (632.0, 16.0));
    assert_eq!(place(&c, Size::Narrow, ts(FROM), 0.0), (38.0, 196.0));
    assert_eq!(place(&c, Size::Narrow, ts(TO), 100.0), (332.0, 16.0));
    assert_eq!(place(&c, Size::Wide, ts(MID), 50.0), (338.0, 121.0));
}

#[test]
fn values_beyond_the_top_are_clipped() {
    let c = chart(vec![]);
    assert_eq!(place(&c, Size::Wide, ts(MID), 250.0).1, 16.0);
    assert_eq!(place(&c, Size::Wide, ts(MID), -5.0).1, 226.0);
}

#[test]
fn one_series_has_no_legend() {
    assert_eq!(legend(&chart(vec![series("Claude", "claude", 86.0)])).into_string(), "");
    let two = legend(&chart(vec![series("Claude", "claude", 86.0), series("ChatGPT", "openai", 84.4)])).into_string();
    assert!(two.contains("Claude") && two.contains("86%") && two.contains("ChatGPT") && two.contains("84%"), "{two}");
}

#[test]
fn the_plot_carries_its_numbers_for_the_readout_and_a_summary() {
    let html = plot(&chart(vec![series("Claude", "claude", 86.0)]), &TimeZone::fixed(Offset::constant(6))).into_string();
    assert!(html.contains("class=\"plot wide\"") && html.contains("class=\"plot narrow\""));
    assert!(html.contains("data-points=") && html.contains("aria-label=\"সপ্তাহের limit\""));
    assert!(html.contains("class=\"line claude\""));
    assert!(!html.contains("style="), "the CSP forbids style attributes");
}

#[test]
fn thinning_keeps_reset_jumps() {
    // A reading every 15 minutes for four hours, falling, with a reset after two.
    let start = ts(FROM);
    let points: Vec<_> = (0..16)
        .map(|i| (start + SignedDuration::from_mins(15 * i), if i < 9 { 50.0 - 3.0 * i as f64 } else { 100.0 - (i - 9) as f64 }))
        .collect();
    let kept = thin(&points, SignedDuration::from_mins(50));
    assert!(kept.len() < 10, "{kept:?}");
    assert_eq!(kept.first(), points.first());
    assert_eq!(kept.last(), points.last());
    assert!(kept.contains(&points[8]) && kept.contains(&points[9]), "the low just before the reset, and the reset itself");
}

#[test]
fn the_speed_scale_rounds_up_to_a_plain_number() {
    use crate::web::pages::chart::round_top;
    assert_eq!([0.0, 12.0, 50.0, 58.9, 93.4, 101.0, 480.0, 940.0, 3000.0].map(round_top), [50.0, 50.0, 50.0, 100.0, 100.0, 200.0, 500.0, 1000.0, 2500.0]);
}
