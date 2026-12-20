//! Renew days laid out in time, and what they add up to.

use crate::{db::Plan, renewal::Cycle};
use jiff::{Span, civil::Date, tz::TimeZone};

/// Five rows of seven days, from the Sunday on or before today.
pub fn weeks(today: Date) -> Vec<[Date; 7]> {
    let back = i64::from(today.weekday().to_sunday_zero_offset());
    let start = today.checked_sub(Span::new().days(back)).unwrap_or(today);
    let day = |n: i64| start.checked_add(Span::new().days(n)).unwrap_or(start);
    (0..5).map(|week| std::array::from_fn(|d| day(week * 7 + d as i64))).collect()
}

/// Every renew day of the plan between `from` and `to`, both included. A typed date wins over one
/// found by the service, and either repeats by the plan's cycle, counted from that date onwards.
pub fn dates_in(plan: &Plan, from: Date, to: Date, tz: &TimeZone) -> Vec<Date> {
    let found = || plan.detected_renewal.map(|at| at.to_zoned_datetime(tz.clone()).date());
    let Some(known) = plan.renewal.or_else(found) else { return Vec::new() };
    let step = match plan.cycle {
        Cycle::Once => return if (from..=to).contains(&known) { vec![known] } else { Vec::new() },
        Cycle::Monthly => Span::new().months(1),
        Cycle::Yearly => Span::new().years(1),
    };
    (0..)
        .map_while(|n| known.checked_add(step * n).ok())
        .take_while(|date| *date <= to)
        .filter(|date| *date >= from)
        .collect()
}

/// What the plans cost a month: monthly prices, plus a twelfth of yearly ones. One-time plans
/// are not a monthly cost. Nothing when no repeating plan has a price.
pub fn monthly_total(plans: &[Plan]) -> Option<f64> {
    let per_month = plans.iter().filter_map(|p| match p.cycle {
        Cycle::Monthly => p.price,
        Cycle::Yearly => p.price.map(|price| price / 12.0),
        Cycle::Once => None,
    });
    per_month.reduce(|a, b| a + b)
}

/// The prices of renew days from today to the end of the month.
pub fn left_this_month(plans: &[Plan], today: Date, tz: &TimeZone) -> f64 {
    let end = today.last_of_month();
    plans.iter().map(|p| p.price.unwrap_or(0.0) * dates_in(p, today, end, tz).len() as f64).sum()
}
