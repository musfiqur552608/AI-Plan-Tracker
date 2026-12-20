use crate::alerts::Wanted;
use crate::db::Db;
use crate::settings::{Currency, Settings, parse};
use crate::web::forms::Fields;

fn fields(pairs: &[(&str, &str)]) -> Fields {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[test]
fn defaults_before_anything_is_saved() {
    let s = Settings::load(&Db::in_memory());
    assert_eq!(s, Settings { wanted: Wanted { low: true, open: true, renew: true }, speed_every_hours: None, currency: Currency::Taka });
    assert_eq!(s, Settings::default());
}

#[test]
fn saved_settings_come_back() {
    let db = Db::in_memory();
    let s = Settings { wanted: Wanted { low: false, open: true, renew: false }, speed_every_hours: Some(6), currency: Currency::Dollar };
    s.save(&db).unwrap();
    assert_eq!(Settings::load(&db), s);
}

#[test]
fn a_form_without_boxes_turns_alerts_off() {
    let s = parse(&fields(&[("speed_every", "12"), ("currency", "dollar")]));
    assert_eq!(s, Settings { wanted: Wanted { low: false, open: false, renew: false }, speed_every_hours: Some(12), currency: Currency::Dollar });
    let on = parse(&fields(&[("alert_low", "on"), ("alert_renew", "on")]));
    assert_eq!((on.wanted, on.currency), (Wanted { low: true, open: false, renew: true }, Currency::Taka));
}

#[test]
fn only_known_intervals_are_taken() {
    let every = |typed| parse(&fields(&[("speed_every", typed)])).speed_every_hours;
    assert_eq!([every("3"), every("6"), every("12")], [Some(3), Some(6), Some(12)]);
    assert_eq!([every("5"), every("off"), every(""), every("-3")], [None; 4]);
}

#[test]
fn money_reads_in_the_chosen_currency() {
    assert_eq!(Currency::Taka.money(2_400.0), "2,400 টাকা");
    assert_eq!(Currency::Taka.money(1_999.5), "1,999.50 টাকা");
    assert_eq!(Currency::Dollar.money(40.0), "$40");
    assert_eq!(Currency::Dollar.money(19.99), "$19.99");
    assert_eq!(Currency::Dollar.money(1_234_567.0), "$1,234,567");
    assert_eq!(Currency::Dollar.money(0.0), "$0");
}
