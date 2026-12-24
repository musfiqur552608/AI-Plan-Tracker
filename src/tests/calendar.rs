use crate::calendar::{dates_in, left_this_month, monthly_total, weeks};
use crate::db::Plan;
use crate::model::Provider;
use crate::renewal::Cycle;
use jiff::{Timestamp, civil::{Date, date}, tz::{Offset, TimeZone}};

fn dhaka() -> TimeZone {
    TimeZone::fixed(Offset::constant(6))
}

fn ts(s: &str) -> Timestamp {
    s.parse().unwrap()
}

fn plan(cycle: Cycle, price: Option<f64>) -> Plan {
    Plan {
        id: 1,
        provider: Provider::Manual,
        name: "Perplexity".into(),
        tier: None,
        renewal: None,
        cycle,
        price,
        profile: None,
        email: None,
        label: None,
        detected_renewal: None,
        renewal_checked_at: None,
        windows: vec![],
        error: None,
        last_ok_at: None,
        last_try_at: None,
        next_try_at: None,
    }
}

fn typed(on: Date, cycle: Cycle, price: f64) -> Plan {
    Plan { renewal: Some(on), ..plan(cycle, Some(price)) }
}

fn found(at: &str, price: f64) -> Plan {
    Plan { detected_renewal: Some(ts(at)), ..plan(Cycle::Monthly, Some(price)) }
}

const TODAY: Date = date(2026, 12, 18); // a Friday

#[test]
fn five_weeks_start_on_sunday() {
    let w = weeks(TODAY);
    assert_eq!(w.len(), 5);
    assert_eq!((w[0][0], w[0][5], w[4][6]), (date(2026, 12, 13), TODAY, date(2027, 1, 16)));
    assert_eq!(weeks(date(2026, 12, 13))[0][0], date(2026, 12, 13), "a Sunday starts its own week");
}

#[test]
fn a_monthly_plan_shows_twice_in_five_weeks_when_it_falls_so() {
    let (from, to) = (date(2026, 12, 13), date(2027, 1, 16));
    let on = |p: &Plan| dates_in(p, from, to, &dhaka());
    assert_eq!(on(&typed(date(2026, 11, 14), Cycle::Monthly, 20.0)), [date(2026, 12, 14), date(2027, 1, 14)]);
    assert_eq!(on(&found("2026-12-27T08:09:20Z", 20.0)), [date(2026, 12, 27)]);
    assert_eq!(on(&found("2026-12-12T20:00:00Z", 20.0)), [date(2026, 12, 13), date(2027, 1, 13)], "local date, then monthly");
    assert_eq!(on(&typed(date(2026, 1, 5), Cycle::Yearly, 120.0)), [date(2027, 1, 5)]);
    assert_eq!(on(&typed(date(2026, 12, 20), Cycle::Once, 50.0)), [date(2026, 12, 20)]);
    assert_eq!(on(&typed(date(2026, 11, 20), Cycle::Once, 50.0)), []);
    assert_eq!(on(&plan(Cycle::Monthly, Some(20.0))), []);
}

#[test]
fn a_yearly_plan_counts_a_twelfth() {
    let plans = [typed(TODAY, Cycle::Monthly, 20.0), typed(TODAY, Cycle::Yearly, 120.0)];
    assert_eq!(monthly_total(&plans), Some(30.0));
}

#[test]
fn a_one_time_plan_is_not_monthly() {
    assert_eq!(monthly_total(&[typed(TODAY, Cycle::Once, 50.0), typed(TODAY, Cycle::Monthly, 20.0)]), Some(20.0));
    assert_eq!(monthly_total(&[typed(TODAY, Cycle::Once, 50.0)]), None);
    assert_eq!(monthly_total(&[plan(Cycle::Monthly, None)]), None);
    assert_eq!(monthly_total(&[]), None);
}

#[test]
fn what_is_left_this_month() {
    let plans = [
        found("2026-12-27T08:09:20Z", 20.0),
        found("2026-12-17T10:40:00Z", 20.0),
        typed(TODAY, Cycle::Monthly, 15.0),
        typed(date(2027, 1, 2), Cycle::Monthly, 5.0),
        Plan { renewal: Some(date(2026, 12, 30)), ..plan(Cycle::Monthly, None) },
    ];
    assert_eq!(left_this_month(&plans, TODAY, &dhaka()), 35.0);
}
