//! Reads the add/edit plan form and says which field needs fixing.

use crate::{db::ManualPlan, model::{LimitWindow, WindowKind}, renewal::Cycle};
use jiff::{Timestamp, civil::{Date, DateTime}, tz::TimeZone};
use std::collections::HashMap;

pub type Fields = HashMap<String, String>;

/// The limits a person can type in.
pub const KINDS: [WindowKind; 4] = [WindowKind::FiveHour, WindowKind::Daily, WindowKind::Weekly, WindowKind::Monthly];

#[derive(Debug)]
pub struct FieldError {
    pub field: String,
    pub message: String,
}

pub fn parse_manual(fields: &Fields, tz: &TimeZone) -> Result<ManualPlan, Vec<FieldError>> {
    let mut errors = Vec::new();
    let (name, renewal, cycle, price) = shared(fields, &mut errors);
    let windows = KINDS.into_iter().filter_map(|kind| window(fields, kind, tz, &mut errors)).collect();
    if errors.is_empty() {
        Ok(ManualPlan { name, tier: text(fields, "tier").to_string(), renewal, cycle, price, windows })
    } else {
        Err(errors)
    }
}

/// Name, renew date, cycle and price: what an automatic plan lets you change.
pub type Renewable = (String, Option<Date>, Cycle, Option<f64>);

/// What the owner calls an account; empty means its email shows.
pub fn account_label(fields: &Fields) -> Option<String> {
    let label = text(fields, "label");
    (!label.is_empty()).then(|| label.chars().take(40).collect())
}

pub fn parse_renewal(fields: &Fields) -> Result<Renewable, Vec<FieldError>> {
    let mut errors = Vec::new();
    let parsed = shared(fields, &mut errors);
    if errors.is_empty() { Ok(parsed) } else { Err(errors) }
}

fn shared(fields: &Fields, errors: &mut Vec<FieldError>) -> (String, Option<Date>, Cycle, Option<f64>) {
    let name = text(fields, "name");
    if name.is_empty() {
        report(errors, "name", "একটা নাম দাও।");
    }
    let renewal = match text(fields, "renewal") {
        "" => None,
        typed => typed.parse().map_err(|_| report(errors, "renewal", "তারিখটা বোঝা যায়নি। ক্যালেন্ডার থেকে বেছে নাও।")).ok(),
    };
    let price = parse_price(text(fields, "price")).unwrap_or_else(|()| {
        report(errors, "price", "দামের ঘরে শুধু একটা সংখ্যা লেখো, যেমন 2,400।");
        None
    });
    (name.to_string(), renewal, Cycle::parse(text(fields, "cycle")).unwrap_or(Cycle::Monthly), price)
}

/// "1,999", "৳ 2000", "২০০০" and "$19.99" are all prices; empty means none.
pub fn parse_price(typed: &str) -> Result<Option<f64>, ()> {
    if typed.trim().is_empty() {
        return Ok(None);
    }
    let bare = ["৳", "$", "টাকা", "Tk", "tk", "TK", ","].into_iter().fold(typed.to_string(), |t, mark| t.replace(mark, ""));
    amount(bare.trim()).map(Some).ok_or(())
}

fn window(fields: &Fields, kind: WindowKind, tz: &TimeZone, errors: &mut Vec<FieldError>) -> Option<LimitWindow> {
    let field = |part: &str| format!("{}_{part}", kind.as_str());
    let (left_field, total_field, resets_field) = (field("remaining"), field("total"), field("resets"));
    let (left, total) = (text(fields, &left_field), text(fields, &total_field));
    if left.is_empty() {
        if !total.is_empty() {
            report(errors, &left_field, "মোট দিয়েছো, কতটুকু বাকি সেটাও দাও।");
        }
        return None;
    }
    let Some(remaining) = amount(left) else {
        report(errors, &left_field, "বাকি-র ঘরে 0 বা তার বেশি একটা সংখ্যা দাও।");
        return None;
    };
    let total = if total.is_empty() { Some(100.0) } else { amount(total).filter(|t| *t > 0.0) };
    let Some(total) = total else {
        report(errors, &total_field, "মোট-এর ঘরে 0-র চেয়ে বড় একটা সংখ্যা দাও।");
        return None;
    };
    if remaining > total {
        report(errors, &left_field, "বাকি কখনো মোটের চেয়ে বেশি হতে পারে না।");
        return None;
    }
    let resets_at = match text(fields, &resets_field) {
        "" => None,
        typed => match local_time(typed, tz) {
            Some(at) => Some(at),
            None => {
                report(errors, &resets_field, "reset-এর সময়টা বোঝা যায়নি।");
                return None;
            }
        },
    };
    Some(LimitWindow { group: String::new(), kind, remaining, total, resets_at })
}

fn local_time(typed: &str, tz: &TimeZone) -> Option<Timestamp> {
    tz.to_timestamp(typed.parse::<DateTime>().ok()?).ok()
}

/// Accepts Bangla digits too, since the whole page is in Bangla.
fn amount(typed: &str) -> Option<f64> {
    let latin: String = typed
        .chars()
        .map(|c| match c {
            '০'..='৯' => char::from(b'0' + (c as u32 - '০' as u32) as u8),
            other => other,
        })
        .collect();
    latin.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0)
}

fn text<'a>(fields: &'a Fields, name: &str) -> &'a str {
    fields.get(name).map_or("", |v| v.trim())
}

fn report(errors: &mut Vec<FieldError>, field: &str, message: &str) {
    errors.push(FieldError { field: field.into(), message: message.into() });
}

/// A code the user pasted from a login page. It is typed into the service's program as one
/// line, so nothing that could start a second line may pass.
pub fn login_code(text: &str) -> Option<String> {
    let code = text.trim();
    let plain = !code.is_empty() && code.len() <= 2_000 && code.bytes().all(|b| b.is_ascii_graphic());
    plain.then(|| code.to_string())
}
