//! Shared types: what a plan is, and what one provider reading contains.

use jiff::{Span, Timestamp, tz::TimeZone};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Provider {
    Claude,
    Codex,
    Antigravity,
    DeepSeek,
    Manual,
}

impl Provider {
    pub const AUTOMATIC: [Provider; 4] = [
        Provider::Claude,
        Provider::Codex,
        Provider::Antigravity,
        Provider::DeepSeek,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::Codex => "codex",
            Provider::Antigravity => "antigravity",
            Provider::DeepSeek => "deepseek",
            Provider::Manual => "manual",
        }
    }

    pub fn parse(s: &str) -> Option<Provider> {
        Provider::AUTOMATIC
            .into_iter()
            .chain([Provider::Manual])
            .find(|p| p.as_str() == s)
    }

    pub fn default_name(self) -> &'static str {
        match self {
            Provider::Claude => "Claude",
            Provider::Codex => "ChatGPT (Codex)",
            Provider::Antigravity => "Gemini (Antigravity)",
            Provider::DeepSeek => "DeepSeek",
            Provider::Manual => "",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WindowKind {
    FiveHour,
    Daily,
    Weekly,
    Monthly,
    Other,
}

impl WindowKind {
    pub const ALL: [WindowKind; 5] = [
        WindowKind::FiveHour,
        WindowKind::Daily,
        WindowKind::Weekly,
        WindowKind::Monthly,
        WindowKind::Other,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            WindowKind::FiveHour => "five_hour",
            WindowKind::Daily => "daily",
            WindowKind::Weekly => "weekly",
            WindowKind::Monthly => "monthly",
            WindowKind::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Option<WindowKind> {
        WindowKind::ALL.into_iter().find(|k| k.as_str() == s)
    }

    pub fn from_minutes(minutes: i64) -> WindowKind {
        match minutes {
            300 => WindowKind::FiveHour,
            1_440 => WindowKind::Daily,
            10_080 => WindowKind::Weekly,
            40_320..=44_640 => WindowKind::Monthly,
            _ => WindowKind::Other,
        }
    }
}

/// One limit, stored as "what is left", e.g. 87 of 100 percent or 12 of 50 messages.
#[derive(Clone, Debug, PartialEq)]
pub struct LimitWindow {
    /// Empty for the plan's main limits; otherwise a model family such as "Opus".
    pub group: String,
    pub kind: WindowKind,
    pub remaining: f64,
    pub total: f64,
    pub resets_at: Option<Timestamp>,
}

impl LimitWindow {
    pub fn percent(group: &str, kind: WindowKind, remaining: f64, resets_at: Option<Timestamp>) -> Self {
        LimitWindow {
            group: group.to_string(),
            kind,
            remaining: remaining.clamp(0.0, 100.0),
            total: 100.0,
            resets_at,
        }
    }

    pub fn remaining_pct(&self) -> f64 {
        if self.total <= 0.0 {
            return 0.0;
        }
        (self.remaining / self.total * 100.0).clamp(0.0, 100.0)
    }

    pub fn has_reset(&self, now: Timestamp) -> bool {
        self.resets_at.is_some_and(|at| at <= now)
    }

    /// A hand-entered limit refills by itself once its reset time passes.
    pub fn rolled_forward(&self, now: Timestamp) -> LimitWindow {
        if !self.has_reset(now) {
            return self.clone();
        }
        LimitWindow { remaining: self.total, resets_at: self.next_reset(now), ..self.clone() }
    }

    fn next_reset(&self, now: Timestamp) -> Option<Timestamp> {
        let step = match self.kind {
            WindowKind::Daily => Span::new().days(1),
            WindowKind::Weekly => Span::new().weeks(1),
            WindowKind::Monthly => Span::new().months(1),
            // These start counting on the next use, so there is no date to promise.
            WindowKind::FiveHour | WindowKind::Other => return None,
        };
        let first = self.resets_at?.to_zoned_datetime(TimeZone::system());
        (1..).map_while(|n| first.checked_add(step * n).ok()).map(|z| z.timestamp()).find(|at| *at > now)
    }
}

/// The exhausted window that keeps a group unusable the longest, if any.
pub fn blocked_by<'a>(windows: &[&'a LimitWindow], now: Timestamp) -> Option<&'a LimitWindow> {
    windows
        .iter()
        .copied()
        .filter(|w| w.remaining <= 0.0 && !w.has_reset(now))
        // An unknown reset time is treated as the longest wait.
        .max_by_key(|w| w.resets_at.unwrap_or(Timestamp::MAX))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Balance {
    pub amount: f64,
    pub currency: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub tier: Option<String>,
    pub windows: Vec<LimitWindow>,
    pub balance: Option<Balance>,
    pub renews_at: Option<Timestamp>,
    /// When the provider itself last confirmed `renews_at`.
    pub renew_checked_at: Option<Timestamp>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchError {
    NotInstalled,
    SignInNeeded,
    Throttled,
    Offline,
    Unexpected(String),
}

impl FetchError {
    pub fn needs_login(&self) -> bool {
        matches!(self, FetchError::SignInNeeded | FetchError::NotInstalled)
    }

    pub fn code(&self) -> &'static str {
        match self {
            FetchError::NotInstalled => "not_installed",
            FetchError::SignInNeeded => "sign_in",
            FetchError::Throttled => "throttled",
            FetchError::Offline => "offline",
            FetchError::Unexpected(_) => "unexpected",
        }
    }

    pub fn from_code(code: &str, detail: String) -> FetchError {
        [FetchError::NotInstalled, FetchError::SignInNeeded, FetchError::Throttled, FetchError::Offline]
            .into_iter()
            .find(|e| e.code() == code)
            .unwrap_or(FetchError::Unexpected(detail))
    }
}
