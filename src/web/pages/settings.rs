//! The switches: notifications, the automatic speed test, starting with Windows, and the currency.

use super::{Tab, layout};
use crate::{settings::{Currency, SPEED_EVERY, Settings}, speedtest::MB_PER_RUN};
use maud::{Html, html};

/// What the last action on this page did.
pub enum Notice {
    Saved,
    Sent,
    AutostartFailed(String),
}

pub fn settings_page(s: &Settings, starts_with_windows: bool, notice: Option<Notice>) -> Html {
    let every = s.speed_every_hours;
    layout("সেটিংস", Tab::Settings, html! {
        div.top {
            h1 { "সেটিংস" }
            @match &notice {
                Some(Notice::Saved) => p.good role="status" { "সেভ হয়েছে।" },
                Some(Notice::Sent) => p.soft role="status" { "নমুনা পাঠানো হয়েছে। না এলে Windows-এর Settings, তারপর Notifications-এ “আমার AI প্ল্যান” চালু আছে কিনা দেখো।" },
                Some(Notice::AutostartFailed(why)) => p.bad role="alert" { "Windows-এর সাথে চালু করা যায়নি: " (why) },
                None => {},
            }
        }
        // The two extra buttons belong to their own forms, so Enter or "সেভ করো" never sends them.
        form id="sample" method="post" action="/settings/sample" {}
        form id="quit" method="post" action="/quit" {}
        form.settings method="post" action="/settings" {
            section.card aria-labelledby="alerts" {
                h2 id="alerts" { "নোটিফিকেশন" }
                p.soft { "Windows-এর কোণে আসে, সাইট খোলা না থাকলেও।" }
                (switch("alert_low", "limit কমে গেলে বা শেষ হলে", "২৫%-এর নিচে নামলে একবার, আর শেষ হলে একবার", s.wanted.low))
                (switch("alert_open", "বন্ধ limit আবার খুললে", "যেমন: ChatGPT আবার খুলেছে", s.wanted.open))
                (switch("alert_renew", "renew-এর আগে", "৩ দিন আগে আর সেদিন", s.wanted.renew))
                button.quiet type="submit" form="sample" { "নমুনা নোটিফিকেশন পাঠাও" }
            }
            section.card aria-labelledby="auto-speed" {
                h2 id="auto-speed" { "স্পিড টেস্ট" }
                p.soft { "নিজে নিজে মাপবে কিনা। প্রতিবার প্রায় " (MB_PER_RUN) " MB ডেটা লাগে।" }
                fieldset.choices {
                    legend.hidden { "কতক্ষণ পরপর নিজে মাপবে" }
                    (choice("speed_every", "off", "বন্ধ", "শুধু বাটন চাপলে", every.is_none()))
                    @for hours in SPEED_EVERY {
                        @let per_day = 24 / hours * MB_PER_RUN;
                        @let cost = if per_day >= 1000 { format!("দিনে প্রায় {} GB", per_day / 1000) } else { format!("দিনে প্রায় {per_day} MB") };
                        (choice("speed_every", &hours.to_string(), &format!("প্রতি {} ঘণ্টায়", crate::fmt::bn(hours.into())), &cost, every == Some(hours)))
                    }
                }
            }
            section.card aria-labelledby="windows" {
                h2 id="windows" { "Windows" }
                (switch("autostart", "Windows চালু হলে সাইটও চালু হবে", "কালো window খুলবে না, start.bat চাপতে হবে না", starts_with_windows))
                div.stop {
                    p.soft { "সাইট পেছনে চললে বন্ধ করার জায়গা এটা।" }
                    button.danger type="submit" form="quit" { "সাইট বন্ধ করো" }
                }
            }
            section.card aria-labelledby="money" {
                h2 id="money" { "টাকা" }
                p.soft { "প্ল্যানের দাম কোন মুদ্রায় লেখো। টাকা হলে দেখাবে “2,400 টাকা”।" }
                div.field {
                    label for="currency" { "মুদ্রা" }
                    select id="currency" name="currency" {
                        @for (c, label) in [(Currency::Taka, "টাকা"), (Currency::Dollar, "ডলার ($)")] {
                            option value=(c.as_str()) selected[c == s.currency] { (label) }
                        }
                    }
                }
            }
            div.save { button type="submit" { "সেভ করো" } }
        }
    })
}

fn switch(name: &str, label: &str, detail: &str, on: bool) -> Html {
    html! {
        div.switch {
            input type="checkbox" id=(name) name=(name) checked[on];
            label for=(name) { span { (label) } small { (detail) } }
        }
    }
}

fn choice(name: &str, value: &str, label: &str, detail: &str, on: bool) -> Html {
    let id = format!("{name}-{value}");
    html! {
        div.switch {
            input type="radio" id=(id) name=(name) value=(value) checked[on];
            label for=(id) { span { (label) } small { (detail) } }
        }
    }
}

/// After "সাইট বন্ধ করো": the page that stays in the tab.
pub fn stopped() -> Html {
    layout("সাইট বন্ধ", Tab::Other, html! {
        div.top { h1 { "সাইট বন্ধ হয়েছে" } }
        section.card { p { "আবার চালু করতে প্রজেক্ট ফোল্ডারের start.bat-এ দুইবার ক্লিক করো।" } }
    })
}
