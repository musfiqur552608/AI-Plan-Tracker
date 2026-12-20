//! The HTML of every page.

pub mod chart;
mod connect;
mod draw;
mod form;
mod home;
mod renewals;
mod settings;
pub mod speed;

pub use connect::{Service, connect};
pub use form::{fields_of, plan_form};
pub use home::{board, home};
pub use renewals::renewals;
pub use settings::{Notice, settings_page, stopped};
pub use speed::speed;

use crate::{model::{Provider, WindowKind}, view::Renewal};
use draw::icon;
use maud::{DOCTYPE, Html, html};

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Plans,
    Speed,
    Connect,
    Renewals,
    Settings,
    Other,
}

fn layout(title: &str, tab: Tab, body: Html) -> Html {
    let tabs = [
        (Tab::Plans, "/", "home", "প্ল্যান"),
        (Tab::Speed, "/speed", "gauge", "ইন্টারনেট স্পিড"),
        (Tab::Connect, "/connect", "plug", "সংযোগ"),
        (Tab::Renewals, "/renewals", "calendar", "কবে renew"),
        (Tab::Settings, "/settings", "sliders", "সেটিংস"),
    ];
    html! {
        (DOCTYPE)
        html lang="bn" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content="dark";
                title { (title) }
                link rel="icon" href="/static/icon.svg" type="image/svg+xml";
                link rel="preload" href="/static/fonts/anek-bangla-bengali.woff2" as="font" type="font/woff2" crossorigin;
                link rel="stylesheet" href="/static/app.css";
                script src="/static/app.js" defer {}
            }
            body {
                a.skip href="#main" { "মূল অংশে যাও" }
                header.side {
                    a.title href="/" { "আমার AI প্ল্যান" }
                    nav aria-label="পাতা" {
                        @for (id, href, picture, label) in tabs {
                            a href=(href) aria-current=[(id == tab).then_some("page")] { (icon(picture)) span { (label) } }
                        }
                    }
                }
                main id="main" { (body) }
            }
        }
    }
}

/// The limit as a label: "সপ্তাহ".
fn kind_name(kind: WindowKind) -> &'static str {
    match kind {
        WindowKind::FiveHour => "৫ ঘণ্টা",
        WindowKind::Daily => "দিন",
        WindowKind::Weekly => "সপ্তাহ",
        WindowKind::Monthly => "মাস",
        WindowKind::Other => "অন্য limit",
    }
}

fn path(provider: Provider, action: &str) -> String {
    format!("/connect/{}{action}", provider.as_str())
}

/// The button that starts a service's own login.
fn login_button(provider: Provider, label: &str, quiet: bool) -> Html {
    html! {
        form method="post" action=(path(provider, "/login")) data-busy="শুরু হচ্ছে" {
            button.quiet[quiet] type="submit" { (label) }
        }
    }
}

fn login_label(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "Claude দিয়ে login",
        Provider::Codex => "ChatGPT দিয়ে login",
        Provider::Antigravity => "Google দিয়ে login",
        Provider::DeepSeek | Provider::Manual => "API key দাও",
    }
}

/// "৪ জানু, ১৮ দিন পরে", or a way to fill it in.
fn renewal_text(plan_id: i64, renewal: &Renewal) -> Html {
    html! {
        @match renewal {
            Renewal::NotApplicable => "লাগে না",
            Renewal::Missing => a href=(format!("/plans/{plan_id}#renewal")) { "তারিখ বসাও" },
            Renewal::On { date, past: true, .. } => span.bad { (date) " পার হয়েছে" },
            Renewal::On { date, when, soon, .. } => span.warn[*soon] { (date) ", " (when) },
        }
    }
}
