use crate::db::SpeedResult;
use crate::stats::{Slot, slots};
use jiff::{Timestamp, tz::{Offset, TimeZone}};

fn dhaka() -> TimeZone {
    TimeZone::fixed(Offset::constant(6))
}

fn result(at: &str, down: f64) -> SpeedResult {
    SpeedResult { taken_at: at.parse::<Timestamp>().unwrap(), down_mbps: down, up_mbps: 90.0, ping_ms: 4.3, jitter_ms: 0.6, adapter: "Ethernet".into(), link_mbps: Some(100.0), line: false, ai_down_mbps: None, ai_up_mbps: None }
}

#[test]
fn night_runs_from_nine_to_six() {
    let of = |hours: &[i8]| hours.iter().map(|h| Slot::of(*h)).collect::<Vec<_>>();
    assert_eq!(of(&[21, 23, 0, 5]), [Slot::Night; 4]);
    assert_eq!(of(&[6, 11]), [Slot::Morning; 2]);
    assert_eq!(of(&[12, 16]), [Slot::Noon; 2]);
    assert_eq!(of(&[17, 20]), [Slot::Evening; 2]);
    assert_eq!([Slot::Morning, Slot::Noon, Slot::Evening, Slot::Night].map(Slot::name), ["সকাল", "দুপুর", "সন্ধ্যা", "রাত"]);
}

#[test]
fn slots_average_download_by_time_of_day() {
    let results = [
        result("2026-12-18T01:33:00Z", 58.9), // 7:33 am in Dhaka
        result("2026-12-17T16:10:00Z", 48.9), // 10:10 pm
        result("2026-12-17T08:10:00Z", 57.1), // 2:10 pm
        result("2026-12-17T04:10:00Z", 55.1), // 10:10 am
        result("2026-12-17T17:30:00Z", 41.1), // 11:30 pm
    ];
    let got = slots(&results, &dhaka());
    let rounded: Vec<_> = got.iter().map(|(slot, down, n)| (*slot, (down * 10.0).round() / 10.0, *n)).collect();
    assert_eq!(rounded, [(Slot::Morning, 57.0, 2), (Slot::Noon, 57.1, 1), (Slot::Night, 45.0, 2)]);
    assert!(slots(&[], &dhaka()).is_empty());
}

#[test]
fn each_part_of_the_day_says_when() {
    assert_eq!(Slot::ALL.map(Slot::when), ["সকালে", "দুপুরে", "সন্ধ্যায়", "রাতে"]);
}
