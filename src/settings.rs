//! The choices on the settings page, kept as key/value pairs in the database.

pub use crate::alerts::Wanted;
use crate::{db::{self, Db}, web::forms::Fields};

/// How often the speed test may run by itself. Each run uses about 500 MB, both tests together.
pub const SPEED_EVERY: [u32; 3] = [3, 6, 12];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Currency {
    Taka,
    Dollar,
}

impl Currency {
    pub fn as_str(self) -> &'static str {
        match self {
            Currency::Taka => "taka",
            Currency::Dollar => "dollar",
        }
    }

    fn parse(s: &str) -> Currency {
        if s == "dollar" { Currency::Dollar } else { Currency::Taka }
    }

    /// "2,400 টাকা" or "$40". The taka sign is written out, since in this font ৳ reads as ৮.
    pub fn money(self, amount: f64) -> String {
        let number = grouped(amount);
        match self {
            Currency::Taka => format!("{number} টাকা"),
            Currency::Dollar => format!("${number}"),
        }
    }
}

/// Thousands get commas; cents only when there are any.
fn grouped(amount: f64) -> String {
    let cents = (amount * 100.0).round() as i64;
    let (whole, part) = (cents / 100, cents % 100);
    let digits = whole.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if part != 0 {
        out += &format!(".{part:02}");
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub wanted: Wanted,
    pub speed_every_hours: Option<u32>,
    pub currency: Currency,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { wanted: Wanted { low: true, open: true, renew: true }, speed_every_hours: None, currency: Currency::Taka }
    }
}

impl Settings {
    /// What is not saved yet keeps its default; a database error gives all defaults.
    pub fn load(db: &Db) -> Settings {
        let d = Settings::default();
        let get = |key| db.setting(key).ok().flatten();
        let flag = |key, default| get(key).map_or(default, |v| v == "1");
        Settings {
            wanted: Wanted { low: flag("alert_low", d.wanted.low), open: flag("alert_open", d.wanted.open), renew: flag("alert_renew", d.wanted.renew) },
            speed_every_hours: get("speed_every").and_then(|v| hours(&v)),
            currency: get("currency").map_or(d.currency, |v| Currency::parse(&v)),
        }
    }

    pub fn save(&self, db: &Db) -> db::Result<()> {
        let flag = |on: bool| if on { "1" } else { "0" };
        db.set_setting("alert_low", flag(self.wanted.low))?;
        db.set_setting("alert_open", flag(self.wanted.open))?;
        db.set_setting("alert_renew", flag(self.wanted.renew))?;
        db.set_setting("speed_every", &self.speed_every_hours.map_or("off".into(), |h| h.to_string()))?;
        db.set_setting("currency", self.currency.as_str())
    }
}

/// The settings form. A box that is not ticked is not sent at all, so missing means off.
pub fn parse(fields: &Fields) -> Settings {
    let ticked = |key: &str| fields.contains_key(key);
    Settings {
        wanted: Wanted { low: ticked("alert_low"), open: ticked("alert_open"), renew: ticked("alert_renew") },
        speed_every_hours: fields.get("speed_every").and_then(|v| hours(v)),
        currency: fields.get("currency").map_or(Currency::Taka, |v| Currency::parse(v)),
    }
}

fn hours(typed: &str) -> Option<u32> {
    typed.trim().parse().ok().filter(|h| SPEED_EVERY.contains(h))
}
