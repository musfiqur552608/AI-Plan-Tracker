//! Turns stored plans into exactly what the page says. No HTML here.

use crate::{
    db::Plan,
    fmt,
    forecast::{Forecast, forecast},
    model::{FetchError, LimitWindow, Provider, WindowKind, blocked_by},
    renewal::next_renewal,
};
use jiff::{SignedDuration, Timestamp, civil::Date, tz::TimeZone};
use std::collections::BTreeMap;

pub const LOW_PCT: f64 = 25.0;
/// Updates run every 15 minutes, so anything older than this missed one.
const FRESH_FOR: SignedDuration = SignedDuration::from_mins(20);
const SOON_DAYS: i64 = 3;
/// Closer than this, a day and month can only mean one date.
const NAMES_YEAR_AFTER_DAYS: i64 = 330;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Plenty,
    Low,
    Empty,
}

#[derive(Debug)]
pub struct Cell {
    pub pct: f64,
    pub text: String,
    pub level: Level,
    /// The moment, and how far away it is.
    pub reset: Option<(String, String)>,
    /// The window has reset since the last reading, so the stored number is void.
    pub waiting: bool,
}

impl Cell {
    /// Just the number that is left, for where "left" is already written beside it.
    pub fn left(&self) -> &str {
        self.text.split(" / ").next().unwrap_or_default()
    }
}

#[derive(Debug)]
pub struct Row {
    pub group: String,
    pub cells: BTreeMap<WindowKind, Cell>,
    pub blocked: Option<String>,
    /// While blocked: "আর ২ ঘণ্টা ১০ মিনিট".
    pub opens_in: Option<String>,
}

impl Row {
    /// The limit that runs out first, which is the one that counts.
    pub fn tightest(&self) -> Option<WindowKind> {
        let known = self.cells.iter().filter(|(_, cell)| !cell.waiting);
        known.min_by(|(_, a), (_, b)| a.pct.total_cmp(&b.pct)).map(|(kind, _)| *kind)
    }
}

#[derive(Debug, PartialEq)]
pub struct Note {
    pub text: String,
    pub needs_setup: bool,
}

#[derive(Debug, PartialEq)]
pub enum Renewal {
    Missing,
    On { date: String, when: String, soon: bool, past: bool, hint: Option<String> },
}

pub struct PlanView {
    pub rows: Vec<Row>,
    /// The row that says how usable the plan is.
    pub lead: usize,
    pub note: Option<Note>,
    pub renewal: Renewal,
    pub loading: bool,
    /// Where the tightest limit is heading, and whether that is a warning.
    pub forecast: Option<(String, bool)>,
}

pub struct Summary {
    /// The plan to use now and what it has left; the headline names it.
    pub best: Option<(String, String)>,
    /// Filled when no plan is usable: which one comes back first, and when.
    pub opens_next: Option<(String, String)>,
}

pub fn plan_view(plan: &Plan, now: Timestamp, tz: &TimeZone) -> PlanView {
    let windows = current_windows(plan, now);
    let groups = grouped(&windows);
    let lead = lead(&groups, now).unwrap_or_default();
    let heading = groups.get(lead).and_then(|(_, windows)| {
        // Any window running out before its reset outranks the ones that last: the soonest one speaks.
        let said: Vec<Forecast> = windows.iter().filter(|w| !w.has_reset(now)).filter_map(|w| forecast(w, now)).collect();
        let soonest = said.iter().filter_map(|f| match f { Forecast::EmptiesAt(at) => Some(*at), Forecast::Lasts => None }).min();
        match soonest {
            Some(at) => Some((format!("এই হারে চললে {} নাগাদ শেষ হবে", moment(at, now, tz)), true)),
            None => (!said.is_empty()).then(|| ("এই হারে চললে reset পর্যন্ত টিকবে".into(), false)),
        }
    });
    let rows = groups
        .into_iter()
        .map(|(group, windows)| {
            let blocked = blocked_by(&windows, now);
            Row {
                group: group.to_string(),
                blocked: blocked.map(|w| match w.resets_at {
                    Some(at) => format!("{} পর্যন্ত বন্ধ", moment(at, now, tz)),
                    None => "limit শেষ, এখন বন্ধ".into(),
                }),
                opens_in: blocked.and_then(|w| w.resets_at).map(|at| format!("আর {}", fmt::left(at, now))),
                cells: windows.iter().map(|w| (w.kind, cell(w, now, tz))).collect(),
            }
        })
        .collect();
    PlanView {
        rows,
        lead,
        note: note(plan, now),
        renewal: renewal(plan, now, tz),
        loading: plan.provider != Provider::Manual && plan.last_try_at.is_none(),
        forecast: heading,
    }
}

/// Which group speaks for the plan. One without a name holds the plan's own limits, and every
/// model uses those up too. Without it the groups are independent, so the fullest one counts.
fn lead(groups: &[(&str, Vec<&LimitWindow>)], now: Timestamp) -> Option<usize> {
    let own = groups.iter().position(|(name, _)| name.is_empty());
    let fullest = || (0..groups.len()).max_by(|a, b| left(&groups[*a].1, now).total_cmp(&left(&groups[*b].1, now)).then(b.cmp(a)));
    own.or_else(fullest)
}

/// A service is only as usable as its tightest limit. Below zero when nothing is known.
fn left(windows: &[&LimitWindow], now: Timestamp) -> f64 {
    let known = windows.iter().filter(|w| !w.has_reset(now)).map(|w| w.remaining_pct());
    known.min_by(f64::total_cmp).unwrap_or(-1.0)
}

/// What the owner calls a plan where it stands alone: "ChatGPT" for the only ChatGPT account,
/// "ChatGPT (অফিস)" or "ChatGPT (me)" beside another, and "Gemini ২" when nothing else tells it apart.
pub fn title(plan: &Plan, plans: &[Plan]) -> String {
    let service = split_name(&plan.name).0;
    if plan.provider == Provider::Manual || siblings(plan, plans) < 2 {
        return service.to_string();
    }
    match plan.label.as_deref().or(plan.email.as_deref()) {
        // An email is long; the part before "@" is what tells two apart.
        Some(named) => format!("{service} ({})", named.split('@').next().unwrap_or(named)),
        None => format!("{service} {}", fmt::bn(place(plan, plans))),
    }
}

/// Which account a card is, said in full on the card: the owner's name for it, else its email,
/// else "অ্যাকাউন্ট ২" beside another account of the same service.
pub fn account(plan: &Plan, plans: &[Plan]) -> Option<String> {
    if plan.provider == Provider::Manual {
        return None;
    }
    let named = plan.label.clone().or_else(|| plan.email.clone());
    named.or_else(|| (siblings(plan, plans) > 1).then(|| format!("অ্যাকাউন্ট {}", fmt::bn(place(plan, plans)))))
}

/// How many accounts of this plan's service there are, itself included.
fn siblings(plan: &Plan, plans: &[Plan]) -> usize {
    plans.iter().filter(|p| p.provider == plan.provider && p.id != plan.id).count() + 1
}

/// The account's place among its service's, oldest first, from 1.
fn place(plan: &Plan, plans: &[Plan]) -> i64 {
    plans.iter().filter(|p| p.provider == plan.provider && p.id < plan.id).count() as i64 + 1
}

/// The card already showing this account, apart from `except` (an account signing in again).
pub fn same_account<'a>(plans: &'a [Plan], provider: Provider, email: &str, except: Option<i64>) -> Option<&'a Plan> {
    plans.iter().find(|p| {
        p.provider == provider && Some(p.id) != except && p.email.as_deref().is_some_and(|e| e.eq_ignore_ascii_case(email))
    })
}

/// "ChatGPT (Codex)" is ChatGPT, of which only Codex is covered.
pub fn split_name(name: &str) -> (&str, Option<&str>) {
    match name.strip_suffix(')').and_then(|n| n.split_once(" (")) {
        Some((short, covers)) => (short, Some(covers)),
        None => (name, None),
    }
}

/// Where the speed dials end: the link's own limit, unless the result is far below it.
pub fn dial_end(speeds: [f64; 2], link: Option<f64>) -> f64 {
    let top = speeds[0].max(speeds[1]);
    let round = [50.0, 100.0, 200.0, 500.0, 1000.0, 2500.0].into_iter().find(|end| *end >= top).unwrap_or(top);
    link.filter(|link| *link >= top && *link <= round).unwrap_or(round)
}

/// Every plan that renews, the soonest first and the ones without a date last.
pub fn renewals<'a>(plans: &'a [Plan], now: Timestamp, tz: &TimeZone) -> Vec<(&'a Plan, Renewal)> {
    let today = now.to_zoned_datetime(tz.clone()).date();
    let mut known: Vec<_> = plans.iter().map(|p| (renewal_date(p, today, tz), p, renewal(p, now, tz))).collect();
    known.sort_by_key(|(date, ..)| date.unwrap_or(Date::MAX));
    known.into_iter().map(|(_, plan, renewal)| (plan, renewal)).collect()
}

pub fn summary(plans: &[Plan], now: Timestamp, tz: &TimeZone) -> Summary {
    let mut best: Option<(&Plan, f64)> = None;
    let mut opens: Option<(&Plan, Timestamp)> = None;
    for plan in plans {
        let windows = current_windows(plan, now);
        let groups = grouped(&windows);
        let Some(index) = lead(&groups, now) else { continue };
        let pct = left(&groups[index].1, now);
        if pct > 0.0 && best.is_none_or(|(_, most)| pct > most) {
            best = Some((plan, pct));
        }
        let at = blocked_by(&groups[index].1, now).and_then(|w| w.resets_at);
        if let Some(at) = at.filter(|at| opens.is_none_or(|(_, first)| *at < first)) {
            opens = Some((plan, at));
        }
    }
    Summary {
        opens_next: opens.filter(|_| best.is_none()).map(|(p, at)| (title(p, plans), moment(at, now, tz))),
        best: best.map(|(p, pct)| (title(p, plans), fmt::percent(pct))),
    }
}

fn current_windows(plan: &Plan, now: Timestamp) -> Vec<LimitWindow> {
    match plan.provider {
        Provider::Manual => plan.windows.iter().map(|w| w.rolled_forward(now)).collect(),
        _ => plan.windows.clone(),
    }
}

fn grouped(windows: &[LimitWindow]) -> Vec<(&str, Vec<&LimitWindow>)> {
    let mut groups: Vec<(&str, Vec<&LimitWindow>)> = Vec::new();
    for w in windows {
        match groups.iter_mut().find(|(name, _)| *name == w.group) {
            Some((_, members)) => members.push(w),
            None => groups.push((&w.group, vec![w])),
        }
    }
    groups
}

fn cell(w: &LimitWindow, now: Timestamp, tz: &TimeZone) -> Cell {
    if w.has_reset(now) {
        return Cell { pct: 0.0, text: "reset হয়েছে".into(), level: Level::Plenty, reset: None, waiting: true };
    }
    let pct = w.remaining_pct();
    Cell {
        pct,
        text: if w.total == 100.0 { fmt::percent(pct) } else { format!("{} / {}", w.remaining, w.total) },
        level: match pct {
            p if p <= 0.0 => Level::Empty,
            p if p <= LOW_PCT => Level::Low,
            _ => Level::Plenty,
        },
        reset: w.resets_at.map(|at| {
            let within_a_day = now.duration_until(at) < SignedDuration::from_hours(24);
            let when = if within_a_day { fmt::clock(at, tz) } else { fmt::date_short(at.to_zoned_datetime(tz.clone()).date()) };
            (when, fmt::until(at, now))
        }),
        waiting: false,
    }
}

/// "1:40 am" within a day, otherwise "১৯ ডিসে, 1:56 pm".
pub fn moment(at: Timestamp, now: Timestamp, tz: &TimeZone) -> String {
    let clock = fmt::clock(at, tz);
    if now.duration_until(at) < SignedDuration::from_hours(24) {
        clock
    } else {
        format!("{}, {clock}", fmt::date_short(at.to_zoned_datetime(tz.clone()).date()))
    }
}

fn note(plan: &Plan, now: Timestamp) -> Option<Note> {
    if plan.provider == Provider::Manual {
        return None;
    }
    let old = plan.last_ok_at.filter(|at| *at + FRESH_FOR < now).map(|at| format!("{}র তথ্য।", fmt::ago(at, now)));
    let reason = plan.error.as_ref().map(explain);
    let text = match (old, reason) {
        (None, None) => return None,
        (Some(old), Some(reason)) => format!("{old} {reason}"),
        (old, reason) => old.or(reason)?,
    };
    let needs_setup = plan.error.as_ref().is_some_and(FetchError::needs_login);
    Some(Note { text, needs_setup })
}

fn explain(error: &FetchError) -> String {
    match error {
        FetchError::SignInNeeded | FetchError::NotInstalled => "Login দরকার।".into(),
        FetchError::Throttled => "ওদের সার্ভার এখন সংখ্যা দিচ্ছে না। একটু পরে নিজে থেকেই আবার চেষ্টা হবে।".into(),
        FetchError::Offline => "ইন্টারনেট পাওয়া যায়নি। একটু পরে নিজে থেকেই আবার চেষ্টা হবে।".into(),
        FetchError::Unexpected(text) => format!("{}।", text.trim_end_matches('।')),
    }
}

pub fn renewal_date(plan: &Plan, today: Date, tz: &TimeZone) -> Option<Date> {
    match plan.renewal {
        Some(known) => Some(next_renewal(known, plan.cycle, today)),
        None => plan.detected_renewal.map(|at| at.to_zoned_datetime(tz.clone()).date()),
    }
}

fn renewal(plan: &Plan, now: Timestamp, tz: &TimeZone) -> Renewal {
    let today = now.to_zoned_datetime(tz.clone()).date();
    let Some(date) = renewal_date(plan, today, tz) else {
        return Renewal::Missing;
    };
    let days = today.duration_until(date).as_hours() / 24;
    let hint = (days < 0 && plan.renewal.is_none()).then(|| {
        // The provider has not confirmed a newer date, so do not assume it renewed.
        let checked = plan.renewal_checked_at.map(|at| fmt::date_short(at.to_zoned_datetime(tz.clone()).date()));
        let service = fmt::genitive(split_name(&plan.name).0);
        checked.map_or_else(String::new, |d| format!("শেষ যাচাই হয়েছে {d}। ")) + &format!("{service} সেটিংসে মিলিয়ে নাও।")
    });
    let year = if days > NAMES_YEAR_AFTER_DAYS { format!(" {}", fmt::bn(date.year().into())) } else { String::new() };
    Renewal::On {
        date: fmt::date_short(date) + &year,
        when: fmt::days_until(date, today),
        soon: (0..=SOON_DAYS).contains(&days),
        past: days < 0,
        hint,
    }
}
