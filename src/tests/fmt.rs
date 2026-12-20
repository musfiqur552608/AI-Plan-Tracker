use crate::fmt::{ago, bn, clock, date_short, days_until, genitive, left, money, percent, until};
use jiff::{Timestamp, civil::date, tz::{Offset, TimeZone}};

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap()
}

#[test]
fn numbers_in_bangla() {
    assert_eq!(bn(1805), "১৮০৫");
}

#[test]
fn percent_never_rounds_something_to_nothing_or_to_full() {
    assert_eq!(percent(87.0), "87%");
    assert_eq!(percent(0.4), "<1%");
    assert_eq!(percent(99.7), "99%");
    assert_eq!((percent(0.0), percent(100.0)), ("0%".into(), "100%".into()));
}

#[test]
fn dates_and_countdowns() {
    assert_eq!(date_short(date(2027, 1, 4)), "৪ জানু");
    let today = date(2026, 12, 17);
    assert_eq!(days_until(date(2026, 12, 17), today), "আজ");
    assert_eq!(days_until(date(2026, 12, 18), today), "কাল");
    assert_eq!(days_until(date(2027, 1, 4), today), "১৮ দিন পরে");
    assert_eq!(days_until(date(2026, 12, 14), today), "৩ দিন আগে");
}

#[test]
fn ages() {
    assert_eq!(ago(at(0), at(20)), "এইমাত্র");
    assert_eq!(ago(at(0), at(150)), "২ মিনিট আগে");
    assert_eq!(ago(at(0), at(3 * 3600 + 60)), "৩ ঘণ্টা আগে");
    assert_eq!(ago(at(0), at(2 * 86_400)), "২ দিন আগে");
}

#[test]
fn time_remaining_until_a_reset() {
    assert_eq!(until(at(45 * 60), at(0)), "৪৫ মিনিট পরে");
    assert_eq!(until(at(3 * 3600 + 12 * 60), at(0)), "৩ ঘণ্টা ১২ মিনিট পরে");
    assert_eq!(until(at(5 * 3600), at(0)), "৫ ঘণ্টা পরে");
    assert_eq!(until(at(6 * 86_400 + 7200), at(0)), "৬ দিন পরে");
    assert_eq!(until(at(20), at(0)), "১ মিনিট পরে");
}

#[test]
fn clock_uses_local_time() {
    let dhaka = TimeZone::fixed(Offset::constant(6));
    assert_eq!(clock("2026-12-17T19:40:00Z".parse().unwrap(), &dhaka), "1:40\u{a0}am");
    assert_eq!(clock("2026-12-17T06:05:00Z".parse().unwrap(), &dhaka), "12:05\u{a0}pm");
}

#[test]
fn balances() {
    assert_eq!(money(4.2, "USD"), "$4.20");
    assert_eq!(money(30.0, "CNY"), "¥30.00");
    assert_eq!(money(1.5, "EUR"), "1.50 EUR");
}

#[test]
fn fmt_left_reads_hours_and_minutes() {
    assert_eq!(left(at(45 * 60), at(0)), "৪৫ মিনিট");
    assert_eq!(left(at(2 * 3600 + 10 * 60), at(0)), "২ ঘণ্টা ১০ মিনিট");
    assert_eq!(left(at(5 * 3600), at(0)), "৫ ঘণ্টা");
    assert_eq!(left(at(3 * 86_400), at(0)), "৩ দিন");
    assert_eq!(left(at(86_400 + 15 * 3600 + 26 * 60), at(0)), "১ দিন ১৫ ঘণ্টা");
    assert_eq!(left(at(20), at(0)), "১ মিনিট");
}

#[test]
fn possessive_follows_the_sound_of_the_name() {
    for (name, of) in [
        ("Claude", "Claude-এর"), ("ChatGPT", "ChatGPT-র"), ("Gemini", "Gemini-র"), ("DeepSeek", "DeepSeek-এর"),
        ("Perplexity", "Perplexity-র"), ("Claude Opus", "Claude Opus-এর"), ("GLM", "GLM-এর"), ("Copilot", "Copilot-এর"),
        ("ক্লড", "ক্লডের"), ("জেমিনি", "জেমিনির"),
    ] {
        assert_eq!(genitive(name), of);
    }
}

#[test]
fn a_clock_time_never_breaks_before_am_or_pm() {
    let dhaka = jiff::tz::TimeZone::fixed(jiff::tz::Offset::constant(6));
    assert_eq!(clock("2026-12-18T12:33:00Z".parse().unwrap(), &dhaka), "6:33\u{a0}pm");
}
