//! Bangla wording for numbers, dates and durations.
//! Measured values (percent, clock, Mbps) keep Latin digits, like the AI apps show them.

use jiff::{Timestamp, civil::Date, tz::TimeZone};

const MONTHS: [&str; 12] = ["জানু", "ফেব্রু", "মার্চ", "এপ্রিল", "মে", "জুন", "জুলাই", "আগস্ট", "সেপ্টে", "অক্টো", "নভে", "ডিসে"];

const MONTH_NAMES: [&str; 12] = ["জানুয়ারি", "ফেব্রুয়ারি", "মার্চ", "এপ্রিল", "মে", "জুন", "জুলাই", "আগস্ট", "সেপ্টেম্বর", "অক্টোবর", "নভেম্বর", "ডিসেম্বর"];

/// "ডিসেম্বর".
pub fn month_name(date: Date) -> &'static str {
    MONTH_NAMES[usize::from(date.month().unsigned_abs()) - 1]
}

/// "ডিসে".
pub fn month_short(date: Date) -> &'static str {
    MONTHS[usize::from(date.month().unsigned_abs()) - 1]
}

pub fn bn(n: i64) -> String {
    n.to_string()
        .chars()
        .map(|c| c.to_digit(10).and_then(|d| char::from_u32('০' as u32 + d)).unwrap_or(c))
        .collect()
}

pub fn percent(value: f64) -> String {
    if value > 0.0 && value < 1.0 { "<1%".into() } else { format!("{}%", value.floor()) }
}

pub fn date_short(date: Date) -> String {
    format!("{} {}", bn(date.day().into()), MONTHS[usize::from(date.month().unsigned_abs()) - 1])
}

pub fn days_until(date: Date, today: Date) -> String {
    match today.duration_until(date).as_hours() / 24 {
        0 => "আজ".into(),
        1 => "কাল".into(),
        days @ 2.. => format!("{} দিন পরে", bn(days)),
        days => format!("{} দিন আগে", bn(-days)),
    }
}

pub fn ago(then: Timestamp, now: Timestamp) -> String {
    let minutes = then.duration_until(now).as_secs() / 60;
    match minutes {
        ..1 => "এইমাত্র".into(),
        1..60 => format!("{} মিনিট আগে", bn(minutes)),
        60..1_440 => format!("{} ঘণ্টা আগে", bn(minutes / 60)),
        _ => format!("{} দিন আগে", bn(minutes / 1_440)),
    }
}

pub fn until(then: Timestamp, now: Timestamp) -> String {
    let minutes = (now.duration_until(then).as_secs() / 60).max(1);
    let (hours, rest) = (minutes / 60, minutes % 60);
    match (hours, rest) {
        (0, m) => format!("{} মিনিট পরে", bn(m)),
        (24.., _) => format!("{} দিন পরে", bn(hours / 24)),
        (h, 0) => format!("{} ঘণ্টা পরে", bn(h)),
        (h, m) => format!("{} ঘণ্টা {} মিনিট পরে", bn(h), bn(m)),
    }
}

/// How long until then, for a countdown: "২ ঘণ্টা ১০ মিনিট", "১ দিন ১৫ ঘণ্টা".
pub fn left(then: Timestamp, now: Timestamp) -> String {
    let minutes = (now.duration_until(then).as_secs() / 60).max(1);
    let (days, hours, rest) = (minutes / 1_440, minutes / 60 % 24, minutes % 60);
    match (days, hours, rest) {
        (0, 0, m) => format!("{} মিনিট", bn(m)),
        (0, h, 0) => format!("{} ঘণ্টা", bn(h)),
        (0, h, m) => format!("{} ঘণ্টা {} মিনিট", bn(h), bn(m)),
        (d, 0, _) => format!("{} দিন", bn(d)),
        (d, h, _) => format!("{} দিন {} ঘণ্টা", bn(d), bn(h)),
    }
}

/// "Claude-এর", "ChatGPT-র": the ending follows how the name's last sound is said.
pub fn genitive(name: &str) -> String {
    let Some(last) = name.chars().last() else { return String::new() };
    let said_with_a_vowel = match last {
        // Bangla script: a vowel sign or a vowel takes র, a consonant takes ের, joined.
        '\u{0985}'..='\u{0994}' | '\u{09BE}'..='\u{09CC}' => return format!("{name}র"),
        '\u{0980}'..='\u{09FF}' => return format!("{name}ের"),
        // Capitals are read as letters: "GPT" ends in টি, "GLM" in এম.
        'A'..='Z' => "ABCDEGIJKOPQTUVWY".contains(last),
        _ => "aiouy".contains(last),
    };
    format!("{name}-{}", if said_with_a_vowel { "র" } else { "এর" })
}

pub fn clock(at: Timestamp, tz: &TimeZone) -> String {
    let local = at.to_zoned_datetime(tz.clone());
    let (hour, half) = (local.hour(), if local.hour() < 12 { "am" } else { "pm" });
    // A no-break space keeps "pm" on the line with its time.
    format!("{}:{:02}\u{a0}{half}", if hour % 12 == 0 { 12 } else { hour % 12 }, local.minute())
}

pub fn money(amount: f64, currency: &str) -> String {
    match currency {
        "USD" => format!("${amount:.2}"),
        "CNY" => format!("¥{amount:.2}"),
        other => format!("{amount:.2} {other}"),
    }
}
