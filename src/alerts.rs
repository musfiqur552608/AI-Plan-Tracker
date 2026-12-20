//! Which notifications a change deserves. Sending them is someone else's job.

use crate::{
    db::{Db, Plan},
    fmt,
    model::{LimitWindow, WindowKind},
    view::{self, LOW_PCT, split_name},
};
use jiff::{Timestamp, tz::TimeZone};

/// The switches on the settings page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// A limit running low, or out.
    pub low: bool,
    /// A closed limit opening again.
    pub open: bool,
    /// A renewal coming up.
    pub renew: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    pub title: String,
    /// May be empty.
    pub body: String,
}

/// Compares each limit with the same one in the reading before. A limit with no partner on the
/// other side (a model group that came or went) says nothing.
pub fn limit_alerts(name: &str, before: &[LimitWindow], after: &[LimitWindow], now: Timestamp, tz: &TimeZone, wanted: Wanted) -> Vec<Alert> {
    after
        .iter()
        .filter_map(|new| {
            let old = before.iter().find(|w| w.group == new.group && w.kind == new.kind)?;
            let (was, is) = (old.remaining_pct(), new.remaining_pct());
            let whose = if new.group.is_empty() { name.to_string() } else { format!("{name} {}", new.group) };
            let limit = format!("{} {} limit", fmt::genitive(&whose), of_kind(new.kind));
            let when = |what: &str| new.resets_at.map(|at| format!("{what} {}", view::moment(at, now, tz))).unwrap_or_default();
            let alert = |title: String, body: String| Some(Alert { title, body });
            if was <= 0.0 && is > 0.0 {
                if !wanted.open { return None }
                alert(format!("{whose} আবার খুলেছে"), format!("{} limit-এ {} বাকি", of_kind(new.kind), fmt::percent(is)))
            } else if was > 0.0 && is <= 0.0 {
                if !wanted.low { return None }
                alert(format!("{limit} শেষ"), when("খুলবে"))
            } else if was > LOW_PCT && is <= LOW_PCT {
                if !wanted.low { return None }
                alert(format!("{limit} {}-এ নেমেছে", fmt::percent(is)), when("reset"))
            } else {
                None
            }
        })
        .collect()
}

/// Every renewal three days or less away, or today, with the key that says it was sent.
/// Days 3 to 1 share a key, so a PC that was off three days before still hears it once.
pub fn renew_alerts(plans: &[Plan], now: Timestamp, tz: &TimeZone) -> Vec<(String, Alert)> {
    let today = now.to_zoned_datetime(tz.clone()).date();
    plans
        .iter()
        .filter_map(|plan| {
            let date = view::renewal_date(plan, today, tz)?;
            let name = split_name(&plan.name).0;
            let (mark, title) = match today.duration_until(date).as_hours() / 24 {
                0 => (0, format!("আজ {name} renew")),
                1..=3 => (3, format!("{name} renew {}, {}", fmt::date_short(date), fmt::days_until(date, today))),
                _ => return None,
            };
            Some((format!("renew:{}:{date}:{mark}", plan.id), Alert { title, body: String::new() }))
        })
        .collect()
}

/// The ones not sent before. Each key is remembered, so a restart does not repeat them.
pub fn unsent(db: &Db, alerts: Vec<(String, Alert)>, now: Timestamp) -> Vec<Alert> {
    alerts.into_iter().filter(|(key, _)| db.mark_notified(key, now).unwrap_or(false)).map(|(_, alert)| alert).collect()
}

/// What the settings page sends to show how notifications look.
pub fn sample() -> Alert {
    Alert { title: "নমুনা নোটিফিকেশন".into(), body: "limit কমলে, শেষ হলে বা renew কাছে এলে এভাবে জানাবে।".into() }
}

fn of_kind(kind: WindowKind) -> &'static str {
    match kind {
        WindowKind::FiveHour => "৫ ঘণ্টার",
        WindowKind::Daily => "দিনের",
        WindowKind::Weekly => "সপ্তাহের",
        WindowKind::Monthly => "মাসের",
        WindowKind::Other => "একটা",
    }
}
