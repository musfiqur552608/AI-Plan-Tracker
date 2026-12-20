use crate::renewal::{Cycle, next_renewal};
use jiff::civil::date;

#[test]
fn a_future_date_is_returned_as_is() {
    assert_eq!(next_renewal(date(2027, 1, 4), Cycle::Monthly, date(2026, 12, 17)), date(2027, 1, 4));
}

#[test]
fn renewing_today_still_shows_today() {
    assert_eq!(next_renewal(date(2026, 11, 17), Cycle::Monthly, date(2026, 12, 17)), date(2026, 12, 17));
}

#[test]
fn the_31st_survives_february() {
    let known = date(2026, 1, 31);
    assert_eq!(next_renewal(known, Cycle::Monthly, date(2026, 2, 10)), date(2026, 2, 28));
    assert_eq!(next_renewal(known, Cycle::Monthly, date(2026, 3, 1)), date(2026, 3, 31));
}

#[test]
fn yearly_plans_move_by_years() {
    assert_eq!(next_renewal(date(2024, 2, 29), Cycle::Yearly, date(2026, 12, 17)), date(2027, 2, 28));
}

#[test]
fn a_one_time_date_never_moves() {
    assert_eq!(next_renewal(date(2026, 1, 1), Cycle::Once, date(2026, 12, 17)), date(2026, 1, 1));
}
