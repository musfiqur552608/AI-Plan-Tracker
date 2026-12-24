use crate::model::WindowKind;
use crate::renewal::Cycle;
use crate::web::forms::{Fields, account_label, login_code, parse_manual, parse_price, parse_renewal};
use jiff::{civil::date, tz::{Offset, TimeZone}};

fn fields(pairs: &[(&str, &str)]) -> Fields {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn dhaka() -> TimeZone {
    TimeZone::fixed(Offset::constant(6))
}

#[test]
fn a_full_form_becomes_a_plan() {
    let f = fields(&[
        ("name", " Perplexity "), ("tier", "Pro"), ("renewal", "2027-01-04"), ("cycle", "yearly"),
        ("daily_remaining", "3"), ("daily_total", "5"), ("daily_resets", "2026-12-18T06:00"),
    ]);
    let p = parse_manual(&f, &dhaka()).unwrap();
    assert_eq!((p.name.as_str(), p.tier.as_str(), p.renewal, p.cycle), ("Perplexity", "Pro", Some(date(2027, 1, 4)), Cycle::Yearly));
    assert_eq!(p.windows.len(), 1);
    let w = &p.windows[0];
    assert_eq!((w.kind, w.remaining, w.total), (WindowKind::Daily, 3.0, 5.0));
    assert_eq!(w.resets_at, Some("2026-12-18T00:00:00Z".parse().unwrap()));
}

#[test]
fn a_limit_without_a_total_is_a_percentage() {
    let p = parse_manual(&fields(&[("name", "X"), ("weekly_remaining", "40")]), &dhaka()).unwrap();
    assert_eq!((p.windows[0].remaining, p.windows[0].total), (40.0, 100.0));
}

#[test]
fn bangla_digits_are_accepted() {
    let p = parse_manual(&fields(&[("name", "X"), ("daily_remaining", "১২"), ("daily_total", "৫০")]), &dhaka()).unwrap();
    assert_eq!((p.windows[0].remaining, p.windows[0].total), (12.0, 50.0));
}

#[test]
fn blank_limits_are_left_out() {
    let p = parse_manual(&fields(&[("name", "X"), ("daily_remaining", ""), ("daily_total", "")]), &dhaka()).unwrap();
    assert!(p.windows.is_empty());
}

#[test]
fn each_mistake_is_reported_against_its_field() {
    let bad = |pairs: &[(&str, &str)]| {
        let errors = parse_manual(&fields(pairs), &dhaka()).err().unwrap();
        errors.into_iter().map(|e| e.field).collect::<Vec<_>>()
    };
    assert_eq!(bad(&[("name", "  ")]), ["name"]);
    assert_eq!(bad(&[("name", "X"), ("daily_remaining", "abc")]), ["daily_remaining"]);
    assert_eq!(bad(&[("name", "X"), ("daily_remaining", "-1")]), ["daily_remaining"]);
    assert_eq!(bad(&[("name", "X"), ("daily_remaining", "60"), ("daily_total", "50")]), ["daily_remaining"]);
    assert_eq!(bad(&[("name", "X"), ("daily_total", "50")]), ["daily_remaining"], "a total alone says nothing about what is left");
    assert_eq!(bad(&[("name", "X"), ("daily_remaining", "0"), ("daily_total", "0")]), ["daily_total"]);
    assert_eq!(bad(&[("name", ""), ("renewal", "soon")]), ["name", "renewal"]);
}

#[test]
fn infinity_and_nan_are_not_amounts() {
    for text in ["inf", "NaN", "1e999"] {
        assert!(parse_manual(&fields(&[("name", "X"), ("daily_remaining", text)]), &dhaka()).is_err(), "{text}");
    }
}

#[test]
fn a_cleared_renewal_date_removes_it() {
    let (name, renewal, ..) = parse_renewal(&fields(&[("name", "Claude"), ("renewal", "")])).unwrap();
    assert_eq!((name.as_str(), renewal), ("Claude", None));
}

#[test]
fn an_account_name_is_trimmed_kept_short_and_left_out_when_blank() {
    assert_eq!(account_label(&fields(&[("label", "  অফিস ")])).as_deref(), Some("অফিস"));
    assert_eq!(account_label(&fields(&[("label", "   ")])), None);
    assert_eq!(account_label(&fields(&[])), None);
    let long = "ক".repeat(60);
    assert_eq!(account_label(&fields(&[("label", &long)])).map(|l| l.chars().count()), Some(40));
}

#[test]
fn a_login_code_is_one_plain_word() {
    assert_eq!(login_code(" abc-_#DEF \n").as_deref(), Some("abc-_#DEF"));
    for bad in ["", "  ", "two words", "line\nbreak", "কোড", "a\u{7}b"] {
        assert_eq!(login_code(bad), None, "{bad:?}");
    }
}

#[test]
fn prices_accept_commas_signs_and_bangla_digits() {
    assert_eq!(parse_price(""), Ok(None));
    assert_eq!(parse_price("  "), Ok(None));
    for (typed, want) in [("1,999", 1_999.0), ("৳ 2000", 2_000.0), ("২০০০", 2_000.0), ("$19.99", 19.99), ("2,400 টাকা", 2_400.0), ("০", 0.0), ("Tk 500", 500.0)] {
        assert_eq!(parse_price(typed), Ok(Some(want)), "{typed}");
    }
    for typed in ["-5", "abc", "1.2.3", "৳", "20 30"] {
        assert_eq!(parse_price(typed), Err(()), "{typed}");
    }
}

#[test]
fn a_price_rides_along_with_either_form() {
    let p = parse_manual(&fields(&[("name", "Perplexity"), ("price", "2,000")]), &dhaka()).unwrap();
    assert_eq!(p.price, Some(2_000.0));
    let (.., price) = parse_renewal(&fields(&[("name", "Claude"), ("price", "20")])).unwrap();
    assert_eq!(price, Some(20.0));
    let errors = parse_renewal(&fields(&[("name", "Claude"), ("price", "কুড়ি")])).unwrap_err();
    assert_eq!(errors[0].field, "price");
    assert!(parse_manual(&fields(&[("name", "Perplexity"), ("price", "-1")]), &dhaka()).is_err());
}
