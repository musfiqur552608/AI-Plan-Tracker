use crate::alerts::{Alert, Wanted, limit_alerts, renew_alerts, unsent};
use crate::db::{Db, Plan};
use crate::model::{LimitWindow, Provider, WindowKind};
use crate::renewal::Cycle;
use jiff::{Timestamp, civil::date, tz::{Offset, TimeZone}};

const NOW: &str = "2026-12-18T08:00:00Z"; // 2 pm in Dhaka
const OPENS: &str = "2026-12-18T09:39:00Z"; // 3:39 pm

fn ts(s: &str) -> Timestamp {
    s.parse().unwrap()
}

fn dhaka() -> TimeZone {
    TimeZone::fixed(Offset::constant(6))
}

const ALL: Wanted = Wanted { low: true, open: true, renew: true };

fn five(left: f64) -> LimitWindow {
    LimitWindow::percent("", WindowKind::FiveHour, left, Some(ts(OPENS)))
}

fn alerts(name: &str, before: &[LimitWindow], after: &[LimitWindow], wanted: Wanted) -> Vec<Alert> {
    limit_alerts(name, before, after, ts(NOW), &dhaka(), wanted)
}

fn alert(title: &str, body: &str) -> Alert {
    Alert { title: title.into(), body: body.into() }
}

#[test]
fn a_limit_dropping_under_a_quarter_warns_once() {
    assert_eq!(alerts("Claude", &[five(40.0)], &[five(18.0)], ALL), [alert("Claude-এর ৫ ঘণ্টার limit 18%-এ নেমেছে", "reset 3:39\u{a0}pm")]);
    assert_eq!(alerts("Claude", &[five(18.0)], &[five(10.0)], ALL), []);
    assert_eq!(alerts("Claude", &[five(25.5)], &[five(25.0)], ALL).len(), 1, "25% itself is low, like the amber card");
}

#[test]
fn an_empty_limit_says_when_it_opens() {
    let empty = [alert("ChatGPT-র ৫ ঘণ্টার limit শেষ", "খুলবে 3:39\u{a0}pm")];
    assert_eq!(alerts("ChatGPT", &[five(10.0)], &[five(0.0)], ALL), empty);
    assert_eq!(alerts("ChatGPT", &[five(60.0)], &[five(0.0)], ALL), empty, "straight to empty is not also low");
    let unknown = LimitWindow { resets_at: None, ..five(0.0) };
    assert_eq!(alerts("ChatGPT", &[five(10.0)], &[unknown], ALL), [alert("ChatGPT-র ৫ ঘণ্টার limit শেষ", "")]);
}

#[test]
fn a_jump_from_empty_to_full_is_only_open_again() {
    assert_eq!(alerts("ChatGPT", &[five(0.0)], &[five(100.0)], ALL), [alert("ChatGPT আবার খুলেছে", "৫ ঘণ্টার limit-এ 100% বাকি")]);
    assert_eq!(alerts("ChatGPT", &[five(0.0)], &[five(12.0)], ALL).len(), 1, "open again, even if it is low");
}

#[test]
fn windows_without_a_partner_raise_nothing() {
    let opus = LimitWindow::percent("Opus", WindowKind::Weekly, 0.0, None);
    assert_eq!(alerts("Claude", &[five(40.0)], &[five(40.0), opus.clone()], ALL), []);
    assert_eq!(alerts("Claude", &[opus], &[], ALL), []);
    let week = LimitWindow::percent("", WindowKind::Weekly, 10.0, None);
    assert_eq!(alerts("Claude", &[five(40.0)], &[week], ALL), [], "same group, other kind");
}

#[test]
fn switched_off_alerts_are_not_made() {
    let no_low = Wanted { low: false, ..ALL };
    assert_eq!(alerts("Claude", &[five(40.0)], &[five(18.0)], no_low), []);
    assert_eq!(alerts("Claude", &[five(40.0)], &[five(0.0)], no_low), []);
    assert_eq!(alerts("Claude", &[five(0.0)], &[five(100.0)], no_low).len(), 1);
    let no_open = Wanted { open: false, ..ALL };
    assert_eq!(alerts("Claude", &[five(0.0)], &[five(100.0)], no_open), []);
    assert_eq!(alerts("Claude", &[five(40.0)], &[five(18.0)], no_open).len(), 1);
}

#[test]
fn a_model_group_is_named() {
    let opus = |left| LimitWindow::percent("Opus", WindowKind::Weekly, left, Some(ts("2026-12-24T02:00:00Z")));
    assert_eq!(alerts("Claude", &[opus(30.0)], &[opus(20.0)], ALL), [alert("Claude Opus-এর সপ্তাহের limit 20%-এ নেমেছে", "reset ২৪ ডিসে, 8:00\u{a0}am")]);
}

fn plan(id: i64, provider: Provider, name: &str) -> Plan {
    Plan {
        id,
        provider,
        name: name.into(),
        tier: None,
        renewal: None,
        cycle: Cycle::Monthly,
        price: None,
        detected_renewal: None,
        renewal_checked_at: None,
        balance: None,
        windows: vec![],
        error: None,
        last_ok_at: None,
        last_try_at: None,
        next_try_at: None,
    }
}

#[test]
fn renewals_alert_three_days_before_and_on_the_day() {
    let plans = [
        Plan { renewal: Some(date(2026, 12, 21)), ..plan(1, Provider::Claude, "Claude") },
        Plan { detected_renewal: Some(ts("2026-12-18T10:00:00Z")), ..plan(2, Provider::Codex, "ChatGPT (Codex)") },
        Plan { renewal: Some(date(2026, 12, 23)), ..plan(3, Provider::Antigravity, "Gemini (Antigravity)") },
        Plan { renewal: Some(date(2026, 12, 20)), ..plan(4, Provider::Manual, "Perplexity") },
        Plan { detected_renewal: Some(ts("2026-12-17T10:00:00Z")), ..plan(5, Provider::Manual, "Kimi") },
        plan(6, Provider::DeepSeek, "DeepSeek"),
    ];
    let got = renew_alerts(&plans, ts(NOW), &dhaka());
    assert_eq!(got, [
        ("renew:1:2026-12-21:3".to_string(), alert("Claude renew ২১ ডিসে, ৩ দিন পরে", "")),
        ("renew:2:2026-12-18:0".to_string(), alert("আজ ChatGPT renew", "")),
        // The PC was off three days before: the warning still comes, once, under the same key.
        ("renew:4:2026-12-20:3".to_string(), alert("Perplexity renew ২০ ডিসে, ২ দিন পরে", "")),
    ]);
}

#[test]
fn a_renew_alert_is_sent_once() {
    let db = Db::in_memory();
    let list = || vec![("renew:1:2026-12-21:3".to_string(), alert("Claude renew ২১ ডিসে, ৩ দিন পরে", ""))];
    assert_eq!(unsent(&db, list(), ts(NOW)), [alert("Claude renew ২১ ডিসে, ৩ দিন পরে", "")]);
    assert_eq!(unsent(&db, list(), ts(NOW)), []);
}
