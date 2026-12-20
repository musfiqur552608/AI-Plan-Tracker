//! The home internet: the last result, a running test, the last two weeks, and earlier results.

use super::{Tab, chart::{Chart, Series, legend, plot, round_top}, draw::dial, layout};
use crate::{app::{App, Measuring}, db::SpeedResult, fmt, settings::Settings, speedtest::{MB_PER_RUN, near_link_limit}, stats::slots, view::dial_end};
use jiff::{SignedDuration, Timestamp, tz::TimeZone};
use maud::{Html, html};

const FORTNIGHT: SignedDuration = SignedDuration::from_hours(24 * 14);

/// On the front page the long explanations stay away; `full` is the page of its own, where
/// `every` says how often the automatic test runs.
pub fn card(state: &Measuring, last: Option<&SpeedResult>, now: Timestamp, full: bool, every: Option<u32>) -> Html {
    let pick = |live: Option<f64>, saved: Option<f64>| if state.running { live } else { saved };
    let down = pick(state.download, last.map(|s| s.down_mbps));
    let up = pick(state.upload, last.map(|s| s.up_mbps));
    let ping = pick(state.ping, last.map(|s| s.ping_ms));
    let ai_down = pick(state.ai_download, last.and_then(|s| s.ai_down_mbps));
    let ai_up = pick(state.ai_upload, last.and_then(|s| s.ai_up_mbps));
    // A running test keeps the last result's scale, so the dials do not jump.
    let most = |now: Option<f64>, before: Option<f64>| now.unwrap_or_default().max(before.unwrap_or_default());
    let tops = [most(down, last.map(|s| s.down_mbps)), most(up, last.map(|s| s.up_mbps))];
    let end = dial_end(tops, last.and_then(|s| s.link_mbps));
    let shown = |value: Option<f64>| value.map_or_else(|| if state.running { "..." } else { "–" }.into(), |v| format!("{v:.1}"));
    let finished = last.filter(|_| !state.running);
    let auto = html! {
        @if let Some(hours) = every { "নিজে নিজে মাপে প্রতি " (fmt::bn(hours.into())) " ঘণ্টায়, " a href="/settings#auto-speed" { "সেটিংসে বদলাও" } }
        @else { "নিজে নিজে মাপা বন্ধ, " a href="/settings#auto-speed" { "সেটিংসে চালু করো" } }
    };
    html! {
        section.card.speed.full[full] aria-labelledby="internet" {
            header {
                div.name { h2 id="internet" { @if !full { "ইন্টারনেট" } @else if finished.is_some() { "শেষ ফল" } @else { "এখনকার স্পিড" } } @if let Some(s) = last { span.soft { (s.adapter) } } }
            }
            div.dials {
                @for (id, label, value) in [("download", "ডাউনলোড", down), ("upload", "আপলোড", up)] {
                    div.dial {
                        (dial(id, value.unwrap_or_default(), end))
                        strong data-live=(id) { (shown(value)) }
                        span { (label) ", Mbps" }
                    }
                }
            }
            @if full && finished.is_some_and(|s| s.line) { p.soft { "বড় সংখ্যা দুটো OVH-এর সবচেয়ে কাছের সার্ভারে মাপা, proof.ovh.net যেটা বেছে নেয়।" } }
            @if state.running { progress id="speed-done" value=(state.done) max="1" aria-label="কতটুকু মাপা হয়েছে" {} }
            @if let Some(error) = &state.error { p.bad role="alert" { (error) } }
            @if let Some(s) = finished.filter(|s| full && near_link_limit(s.down_mbps, s.up_mbps, s.link_mbps)) {
                p.note {
                    "এই সংযোগের নিজের সীমা " (s.link_mbps.unwrap_or_default().round()) " Mbps, ফলটা তার কাছাকাছি। "
                    "তোমার প্যাকেজ এর চেয়ে বেশি স্পিডের হলে cable বা router-এর port বদলে দেখো।"
                }
            }
            footer {
                @if state.running || last.is_some() {
                    p.soft {
                        "পিং " span data-live="ping" { (shown(ping)) } " ms"
                        @if let Some(link) = last.and_then(|s| s.link_mbps) { ", লিংক " (link.round()) " Mbps" }
                        br;
                        @if state.running || finished.is_some_and(|s| s.line) {
                            "Claude আর ChatGPT-এর পথে: ডাউনলোড " span data-live="ai_download" { (shown(ai_down)) }
                            ", আপলোড " span data-live="ai_upload" { (shown(ai_up)) } " Mbps"
                        } @else {
                            "Cloudflare-এর পথে মাপা, Claude আর ChatGPT এই পথেই আসে।"
                        }
                        @if let Some(s) = finished { br; (fmt::ago(s.taken_at, now)) " মাপা" }
                        @if full { br; (auto) }
                    }
                } @else {
                    p.soft { "এখনো মাপা হয়নি। এক মিনিটের মতো লাগে, 100 Mbps লাইনে প্রায় " (MB_PER_RUN) " MB ডেটা খরচ হয়।" @if full { br; (auto) } }
                }

                form method="post" action="/speed" data-quiet {
                    button.quiet[!full] id="measure" type="submit" aria-disabled=[state.running.then_some("true")] {
                        @if state.running { "মাপা হচ্ছে" } @else { "স্পিড মাপো" }
                    }
                }
            }
        }
    }
}

pub fn speed(app: &App, now: Timestamp) -> Html {
    let results = app.db().recent_speeds(10).unwrap_or_default();
    let fortnight = app.db().speeds_since(now - FORTNIGHT).unwrap_or_default();
    let every = Settings::load(&app.db()).speed_every_hours;
    let trend = trend(&fortnight, now, &app.tz);
    let by_hour = by_hour(&fortnight, &app.tz);
    layout("ইন্টারনেট স্পিড", Tab::Speed, html! {
        div.top { h1 { "ইন্টারনেট স্পিড" } }
        div id="board" class="enter" data-src="/speed" {
            (card(&app.measuring(), results.first(), now, true, every))
            @if trend.is_some() || by_hour.is_some() {
                div.later { @if let Some(t) = trend { (t) } @if let Some(b) = by_hour { (b) } }
            }
            @if !results.is_empty() { (earlier(&results, &app.tz)) }
        }
    })
}

/// Download and upload over the last two weeks, once there are two results to join.
fn trend(results: &[SpeedResult], now: Timestamp, tz: &TimeZone) -> Option<Html> {
    let (first, last) = (results.first()?, results.last()?);
    if results.len() < 2 {
        return None;
    }
    let most = results.iter().map(|r| r.down_mbps.max(r.up_mbps)).fold(0.0, f64::max);
    let line = |name: &str, key: &'static str, pick: fn(&SpeedResult) -> f64| Series {
        name: name.into(),
        key,
        points: results.iter().map(|r| (r.taken_at, pick(r))).collect(),
        ahead: Vec::new(),
    };
    let (low, high) = results.iter().map(|r| r.down_mbps).fold((f64::MAX, 0.0_f64), |(lo, hi), d| (lo.min(d), hi.max(d)));
    let chart = Chart {
        label: format!("গত ১৪ দিনের স্পিড। ডাউনলোড {low:.1} থেকে {high:.1} Mbps, শেষবার {:.1}।", last.down_mbps),
        from: (first.taken_at - SignedDuration::from_hours(12)).max(now - FORTNIGHT),
        to: now,
        top: round_top(most),
        unit: " Mbps",
        series: vec![line("ডাউনলোড", "down", |r| r.down_mbps), line("আপলোড", "up", |r| r.up_mbps)],
        now: None,
        dot_every_point: true,
    };
    Some(html! {
        section.card.week aria-labelledby="trend" {
            header { h2 id="trend" { "সময়ের সাথে স্পিড" } p { "গত ১৪ দিন, Mbps" } }
            (legend(&chart))
            (plot(&chart, tz))
        }
    })
}

/// Average download by part of the day, once the tests cover two parts.
fn by_hour(results: &[SpeedResult], tz: &TimeZone) -> Option<Html> {
    let parts = slots(results, tz);
    if parts.len() < 2 {
        return None;
    }
    let (slowest, slow_down, _) = *parts.iter().min_by(|a, b| a.1.total_cmp(&b.1))?;
    let top = parts.iter().map(|p| p.1).fold(0.0, f64::max).max(1.0);
    Some(html! {
        section.card.slots aria-labelledby="slots" {
            header { h2 id="slots" { "দিনের কোন সময়" } }
            p { "সবচেয়ে ধীর " (slowest.when()) ", গড়ে ডাউনলোড " (format!("{slow_down:.1}")) " Mbps।" }
            ul {
                @for (slot, down, count) in &parts {
                    li {
                        span { (slot.name()) }
                        span.bar {
                            svg viewBox="0 0 100 24" preserveAspectRatio="none" aria-hidden="true" focusable="false" {
                                rect.fill x="0" y="0" width=(format!("{:.1}", down / top * 100.0)) height="24" rx="4" {}
                            }
                        }
                        b { (format!("{down:.1}")) }
                        small { (fmt::bn(*count as i64)) " বার মাপা" }
                    }
                }
            }
            p.chart-note { "গড় ডাউনলোড, Mbps" }
        }
    })
}

fn earlier(results: &[SpeedResult], tz: &TimeZone) -> Html {
    html! {
        section.card.earlier aria-labelledby="earlier" {
            h2 id="earlier" { "আগের ফল" }
            div.scroll tabindex="0" role="region" aria-labelledby="earlier" {
                table {
                    thead {
                        tr { @for title in ["কখন", "ডাউনলোড", "আপলোড", "AI-এর পথে ডাউনলোড", "পিং", "জিটার", "সংযোগ"] { th scope="col" { (title) } } }
                    }
                    tbody {
                        @for s in results {
                            tr {
                                th scope="row" { (fmt::date_short(s.taken_at.to_zoned_datetime(tz.clone()).date())) ", " (fmt::clock(s.taken_at, tz)) }
                                td { (format!("{:.1} Mbps", s.down_mbps)) }
                                td { (format!("{:.1} Mbps", s.up_mbps)) }
                                td { (s.ai_down().map_or_else(|| "–".into(), |v| format!("{v:.1} Mbps"))) }
                                td { (format!("{:.1} ms", s.ping_ms)) }
                                td { (format!("{:.1} ms", s.jitter_ms)) }
                                td { (s.adapter) }
                            }
                        }
                    }
                }
            }
        }
    }
}
