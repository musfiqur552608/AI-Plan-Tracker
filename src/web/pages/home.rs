//! The front page: which AI to use now, then everything else.

use super::{
    Tab,
    chart::{Chart, Series, legend, plot, thin},
    draw::{RINGS, icon, logo, rings, swatch},
    kind_name, layout, login_button, login_label, renewal_text,
    renewals::source,
    speed,
};
use crate::{
    app::App,
    brand::{self, Brand},
    calendar,
    db::Plan,
    fmt,
    forecast::{Forecast, forecast, path_end},
    login::{Step, Who},
    model::{Provider, WindowKind},
    order,
    settings::Settings,
    view::{self, Cell, Level, PlanView, Renewal, Row, Summary, split_name},
};
use jiff::{SignedDuration, Timestamp};
use maud::{Html, html};

/// `arrange`: the cards show buttons to move them, and can be dragged.
pub fn home(app: &App, now: Timestamp, arrange: bool) -> Html {
    layout("আমার AI প্ল্যান", Tab::Plans, html! {
        div id="board" class={ "enter" @if arrange { " arranging" } } data-src=(if arrange { "/board?arrange" } else { "/board" }) { (board(app, now, arrange)) }
    })
}

pub fn board(app: &App, now: Timestamp, arrange: bool) -> Html {
    let plans = app.db().plans().unwrap_or_default();
    let last_speed = app.db().recent_speeds(1).unwrap_or_default();
    let summary = view::summary(&plans, now, &app.tz);
    let views: Vec<_> = plans.iter().map(|p| (p, view::plan_view(p, now, &app.tz))).collect();
    let signed_out = |p: &Plan, v: &PlanView| v.rows.is_empty() && v.note.as_ref().is_some_and(|n| n.needs_setup) && p.provider != Provider::Manual;
    let usable = || views.iter().filter(|(p, v)| !signed_out(p, v));
    // The owner's order, never the recommendation: the headline names the plan to use, and the
    // first card is the big one.
    let ids: Vec<i64> = plans.iter().map(|p| p.id).collect();
    let order = order::arrange(&ids, &order::load(&app.db()));
    let mut shown: Vec<_> = usable().collect();
    shown.sort_by_key(|(p, _)| order.iter().position(|id| *id == p.id));
    let shown_ids = order::store(&shown.iter().map(|(p, _)| p.id).collect::<Vec<_>>());
    let mover = |at: usize| arrange.then(|| Mover { ids: shown_ids.clone(), first: at == 0, last: at + 1 == shown.len() });
    let main = shown.first();
    // An account whose login ran out asks for it again; a service with no account yet offers one.
    let lapsed: Vec<_> = views.iter().filter(|(p, v)| signed_out(p, v)).collect();
    let missing = Provider::AUTOMATIC.into_iter().filter(|provider| !plans.iter().any(|p| p.provider == *provider));
    html! {
        (top(app, &plans, &summary, now, arrange, shown.len() > 1))
        @if arrange {
            p.arrange-note { "কার্ড টেনে অন্য কার্ডের উপর ছাড়ো, অথবা আগে আর পরে বোতাম চাপো। প্রথম কার্ডটা বড় দেখায়, আর সাজানোটা মনে থাকে।" }
        }
        div.front {
            @match main {
                Some((plan, v)) => (plan_card(plan, v, &plans, true, mover(0))),
                None => section.card.hero.welcome aria-labelledby="welcome" {
                    div.ring {
                        (rings(None, brand::of(Provider::Manual, ""), 258.0))
                        div.ring-text.marks { @for provider in Provider::AUTOMATIC { (logo(brand::of(provider, ""), "")) } }
                    }
                    div {
                        h2 id="welcome" { "একবার login করলেই হলো" }
                        p { "কোন AI-এ কতটুকু বাকি, কখন reset আর কবে renew, সব এখানে নিজে থেকে আসবে। নিচ থেকে একটা বেছে নাও।" }
                    }
                },
            }
            (speed::card(&app.measuring(), last_speed.first(), now, false, None))
        }
        div.cards.offers[main.is_none()] {
            @for (at, (plan, v)) in shown.iter().enumerate().skip(1) { (plan_card(plan, v, &plans, false, mover(at))) }
            @for (plan, _) in &lapsed {
                @let who = Who::Plan(plan.id);
                (offer(who, plan.provider, &view::title(plan, &plans), app.login_step(who)))
            }
            @for provider in missing {
                @let who = Who::New(provider);
                (offer(who, provider, split_name(provider.default_name()).0, app.login_step(who)))
            }
        }
        (later(app, &plans, &views, now))
    }
}

fn top(app: &App, plans: &[Plan], summary: &Summary, now: Timestamp, arrange: bool, can_arrange: bool) -> Html {
    let updated = plans.iter().filter_map(|p| p.last_ok_at).max();
    let updating = app.is_updating();
    html! {
        div.top {
            h1 {
                @if let Some((name, _)) = &summary.best { "এখন " (name) " ব্যবহার করো" }
                @else if let Some((name, when)) = &summary.opens_next { "এখন সব limit শেষ। সবার আগে " (name) " খুলবে, " (when) }
                @else if plans.is_empty() { "প্রথমে একটা AI যুক্ত করো" }
                @else if updating { "তথ্য আনা হচ্ছে" }
                @else { "এখন কোনো limit জানা নেই" }
            }
            div.actions {
                span.soft role="status" {
                    @if updating { "আপডেট হচ্ছে" }
                    @else if let Some(at) = updated { (fmt::ago(at, now)) " আপডেট হয়েছে" }
                }
                form method="post" action="/refresh" data-quiet {
                    button.quiet id="refresh" type="submit" aria-disabled=[updating.then_some("true")] { (icon("refresh")) "রিফ্রেশ" }
                }
                @if arrange {
                    a.button href="/" { (icon("check")) "সাজানো শেষ" }
                } @else {
                    @if can_arrange { a.button.quiet.arrange-link href="/?arrange" { (icon("move")) span { "কার্ড সাজাও" } } }
                    a.button href="/connect" { (icon("plus")) "AI যোগ করো" }
                }
            }
        }
    }
}

/// While arranging: the order the page shows, and whether this card is at either end.
struct Mover {
    ids: String,
    first: bool,
    last: bool,
}

fn plan_card(plan: &Plan, v: &PlanView, plans: &[Plan], hero: bool, mover: Option<Mover>) -> Html {
    let brand = brand::of(plan.provider, &plan.name);
    let (name, covers) = split_name(&plan.name);
    // Two cards of one service tell themselves apart by the account under the name.
    let (title, account) = (view::title(plan, plans), view::account(plan, plans));
    let lead = v.rows.get(v.lead);
    let about = [account.as_deref(), plan.tier.as_deref(), covers].into_iter().flatten().collect::<Vec<_>>().join(", ");
    let id = format!("plan-{}", plan.id);
    html! {
        article class={ "card plan" @if hero { " hero tone-" (brand.logo.unwrap_or("other")) } } aria-labelledby=(id)
            data-id=[mover.as_ref().map(|_| plan.id)] draggable=[mover.as_ref().map(|_| "true")] {
            header {
                (logo(brand, name))
                div.name { h2 id=(id) { (name) } @if !about.is_empty() { span.soft { (about) } } }
                a.edit href=(format!("/plans/{}", plan.id)) title="নাম বা renew তারিখ বদলাও" aria-label={ (title) " বদলাও" } { (icon("pencil")) }
            }
            @if lead.is_some() || v.loading {
                div.ring { (rings(lead, brand, if hero { 258.0 } else { 140.0 })) div.ring-text { (centre(lead)) } }
            }
            div.facts {
                @if v.loading { p.soft { "তথ্য আনা হচ্ছে" } }
                @else if v.rows.is_empty() && v.note.is_none() { p.soft { "কোনো limit লেখা নেই।" } }
                @if let Some(row) = lead.filter(|r| r.blocked.is_some()) {
                    p.bad { (icon("stop")) span { (row.blocked.as_deref().unwrap_or_default()) @if let Some(left) = &row.opens_in { span.left { (left) } } } }
                }
                @if !v.rows.is_empty() { (limits(v, brand, hero)) }
                @if let Some((text, warn)) = &v.forecast {
                    p.forecast.warn[*warn] { (icon(if *warn { "trend" } else { "check" })) span { (text) } }
                }
                @if hero {
                    p.renew { span.soft { "renew" } span { (renewal_text(plan.id, &v.renewal)) } }
                }
                @if let Some(note) = &v.note {
                    p.note { (icon("clock")) span { (note.text) } }
                    @if note.needs_setup { (login_button(Who::Plan(plan.id), "আবার login", true)) }
                }
            }
            @if let Some(m) = mover {
                form.move method="post" action="/order" data-quiet {
                    input type="hidden" name="ids" value=(m.ids);
                    input type="hidden" name="id" value=(plan.id);
                    button.quiet id=(format!("earlier-{}", plan.id)) type="submit" name="to" value="earlier" aria-disabled=[m.first.then_some("true")] aria-label={ (title) " এক ঘর আগে নাও" } { (icon("earlier")) "আগে" }
                    button.quiet id=(format!("later-{}", plan.id)) type="submit" name="to" value="later" aria-disabled=[m.last.then_some("true")] aria-label={ (title) " এক ঘর পরে নাও" } { "পরে" (icon("later")) }
                }
            }
        }
    }
}

/// The limit that runs out first, in the middle of the ring.
fn centre(row: Option<&Row>) -> Html {
    let tightest = row.and_then(|r| r.tightest().map(|kind| (kind, &r.cells[&kind])));
    html! {
        @if let Some((kind, cell)) = tightest {
            strong.bad[cell.level == Level::Empty] { (cell.left()) }
            span { (within(kind)) " বাকি" }
        }
    }
}

fn limits(v: &PlanView, brand: &Brand, hero: bool) -> Html {
    html! {
        ul.limits {
            @for (index, row) in v.rows.iter().enumerate() {
                @for (ring, (kind, cell)) in row.cells.iter().enumerate() {
                    li {
                        @if index == v.lead && ring < RINGS { (swatch(brand, ring)) } @else { span.swatch {} }
                        span { @if v.rows.len() > 1 && !row.group.is_empty() { (row.group) ", " } (kind_name(*kind)) }
                        (left(cell))
                        @if let Some((when, until)) = &cell.reset { small { "reset " (when) @if hero { ", " (until) } } }
                        @else if cell.waiting && v.note.is_none() { small { "নতুন সংখ্যা আনা হচ্ছে" } }
                    }
                }
            }
        }
    }
}

fn left(cell: &Cell) -> Html {
    html! {
        @match (cell.waiting, cell.level) {
            (true, _) => span.soft { (cell.text) },
            (_, Level::Plenty) => b { (cell.text) },
            (_, Level::Low) => b.warn { (cell.text) " কম" },
            (_, Level::Empty) => b.bad { (cell.text) " শেষ" },
        }
    }
}

fn within(kind: WindowKind) -> &'static str {
    match kind {
        WindowKind::FiveHour => "৫ ঘণ্টায়",
        WindowKind::Daily => "আজ",
        WindowKind::Weekly => "সপ্তাহে",
        WindowKind::Monthly => "মাসে",
        WindowKind::Other => "মোট",
    }
}

/// A service with no account yet, or an account whose login has run out.
fn offer(who: Who, provider: Provider, name: &str, step: Option<Step>) -> Html {
    let (text, label) = match (who, provider) {
        (Who::Plan(_), _) => ("এই অ্যাকাউন্টের login আর কাজ করছে না। আবার login করলে সংখ্যা ফিরে আসবে।", "আবার login"),
        (_, Provider::Claude) => ("Claude অ্যাকাউন্ট দিয়ে login করো, কিছু ইনস্টল করতে হবে না।", login_label(provider)),
        (_, Provider::Codex) => ("ChatGPT অ্যাকাউন্ট দিয়ে login করো, কিছু ইনস্টল করতে হবে না।", login_label(provider)),
        (_, Provider::Antigravity) => ("Google অ্যাকাউন্ট দিয়ে login করো, কিছু ইনস্টল করতে হবে না।", login_label(provider)),
        (_, Provider::Manual) => ("", ""),
    };
    let (id, page) = match who {
        Who::New(_) => (format!("offer-{}", provider.as_str()), format!("/connect#{}", provider.as_str())),
        Who::Plan(plan) => (format!("offer-{plan}"), format!("/connect#plan-{plan}")),
    };
    html! {
        article.card.offer aria-labelledby=(id) {
            header { (logo(brand::of(provider, ""), name)) h2 id=(id) { (name) } }
            @match step {
                Some(Step::Failed(why)) => { p.bad { (why) } (login_button(who, "আবার চেষ্টা করো", false)) }
                Some(_) => { p { "Login চলছে।" } a.button.quiet href=(page) { "কোথায় আছে দেখো" } }
                None => { p { (text) } (login_button(who, label, false)) }
            }
        }
    }
}

/// The week so far beside what has to be paid next.
fn later(app: &App, plans: &[Plan], views: &[(&Plan, PlanView)], now: Timestamp) -> Html {
    let week = week(app, plans, views, now);
    let renewals = view::renewals(plans, now, &app.tz);
    html! {
        @if week.is_some() || !renewals.is_empty() {
            div.later {
                @if let Some(week) = week { (week) }
                @if !renewals.is_empty() { (upcoming(app, plans, &renewals)) }
            }
        }
    }
}

const DAY: SignedDuration = SignedDuration::from_hours(24);

/// Each service's weekly limit over the last seven days, and where it is heading.
fn week(app: &App, plans: &[Plan], views: &[(&Plan, PlanView)], now: Timestamp) -> Option<Html> {
    let history = app.db().history_since(now - DAY * 7).unwrap_or_default();
    let (mut series, mut running_out, mut to) = (Vec::new(), Vec::new(), now + DAY);
    for (plan, v) in views {
        let Some(key) = brand::of(plan.provider, &plan.name).logo.filter(|k| ["claude", "openai", "gemini"].contains(k)) else { continue };
        // A second account of one service gets the one more colour that still reads apart from all three.
        let key = if series.iter().any(|s: &Series| s.key == key) { "extra" } else { key };
        let group = v.rows.get(v.lead).map_or("", |r| r.group.as_str());
        let Some(w) = plan.windows.iter().find(|w| w.group == group && w.kind == WindowKind::Weekly) else { continue };
        let mut points: Vec<_> = history
            .iter()
            .filter(|h| h.plan_id == plan.id && h.group == group && h.kind == WindowKind::Weekly)
            .map(|h| (h.at, h.pct))
            .collect();
        let live = !w.has_reset(now);
        if live && points.last().is_none_or(|(at, _)| *at < now) {
            points.push((now, w.remaining_pct()));
        }
        let points = thin(&points, SignedDuration::from_mins(50));
        if points.is_empty() {
            continue;
        }
        let name = view::title(plan, plans);
        let end = live.then(|| path_end(w, now)).flatten();
        if let Some((at, _)) = end {
            to = to.max(at);
        }
        if live && matches!(forecast(w, now), Some(Forecast::EmptiesAt(_))) {
            running_out.push(name.clone());
        }
        let ahead = end.map(|end| vec![(now, w.remaining_pct()), end]).unwrap_or_default();
        series.push(Series { name, key, points, ahead });
    }
    let first = series.iter().filter_map(|s| s.points.first().map(|p| p.0)).min()?;
    let left = series.iter().filter_map(|s| s.points.last().map(|p| format!("{} {}", s.name, fmt::percent(p.1)))).collect::<Vec<_>>().join(", ");
    let warning = if running_out.is_empty() { String::new() } else { format!(" এই হারে চললে {} reset-এর আগে শেষ হবে।", running_out.join(" আর ")) };
    let chart = Chart {
        label: format!("সপ্তাহের limit: এখন {left} বাকি।{warning}"),
        from: (first - SignedDuration::from_hours(6)).max(now - DAY * 7),
        to: to.min(now + DAY * 7),
        top: 100.0,
        unit: "%",
        series,
        now: Some(now),
        dot_every_point: false,
    };
    let young = first > now - DAY;
    Some(html! {
        section.card.week aria-labelledby="week" {
            header { h2 id="week" { "সপ্তাহের limit" } p { @if young { "এখন পর্যন্ত, আর এই হারে চললে সামনে" } @else { "গত ৭ দিন, আর এই হারে চললে সামনে" } } }
            (legend(&chart))
            (plot(&chart, &app.tz))
            p.chart-note {
                @if young { "প্রতি ১৫ মিনিটে নতুন বিন্দু যোগ হয়, এক সপ্তাহে পুরো ছবি দেখা যাবে। ফোঁটা দাগ: এই হারে চললে কোথায় নামবে।" }
                @else { "ফোঁটা দাগ: এই হারে চললে কোথায় নামবে। কোনো দাগ খাড়া উঠে গেলে সেখানে limit reset হয়েছে।" }
            }
        }
    })
}

/// What renews next, with prices and the monthly total.
fn upcoming(app: &App, plans: &[Plan], renewals: &[(&Plan, Renewal)]) -> Html {
    let currency = Settings::load(&app.db()).currency;
    html! {
        section.card.upcoming aria-labelledby="coming" {
            header { h2 id="coming" { "কবে renew" } }
            ul {
                @for (plan, renewal) in renewals {
                    @let name = view::title(plan, plans);
                    li {
                        (logo(brand::of(plan.provider, &plan.name), &name))
                        span { (name) }
                        span.when { (renewal_text(plan.id, renewal)) }
                        @if matches!(renewal, Renewal::On { .. }) {
                            small {
                                @if let Some(price) = plan.price { (currency.money(price)) ", " }
                                (source(renewal, plan.renewal.map(|_| plan.cycle)))
                            }
                        }
                    }
                }
            }
            @if let Some(total) = calendar::monthly_total(plans) {
                p.total { span.soft { "মাসে মোট" } strong { (currency.money(total)) } }
            }
        }
    }
}
