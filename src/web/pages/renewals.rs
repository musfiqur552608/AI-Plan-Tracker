//! When each plan has to be paid again, what that costs, and a calendar of it.

use super::{Tab, draw::logo, layout, renewal_text};
use crate::{
    app::App,
    brand,
    calendar::{dates_in, left_this_month, monthly_total, weeks},
    db::Plan,
    fmt,
    renewal::Cycle,
    settings::{Currency, Settings},
    view::{self, Renewal, split_name},
};
use jiff::{Span, Timestamp, civil::Date, tz::TimeZone};
use maud::{Html, html};

pub fn renewals(app: &App, now: Timestamp) -> Html {
    let plans = app.db().plans().unwrap_or_default();
    let currency = Settings::load(&app.db()).currency;
    let renewals = view::renewals(&plans, now, &app.tz);
    let today = now.to_zoned_datetime(app.tz.clone()).date();
    layout("কবে renew", Tab::Renewals, html! {
        div.top { h1 { "কবে কোনটা renew করতে হবে" } }
        div id="board" data-src="/renewals" {
            @if renewals.is_empty() {
                section.card { p.soft { "এখনো কোনো প্ল্যান নেই।" } a.button href="/connect" { "AI যোগ করো" } }
            } @else {
                (sums(&plans, today, &app.tz, currency))
                (month(&plans, today, &app.tz, currency))
                ul.card.renewals {
                    @for (plan, renewal) in &renewals {
                        @let (name, covers) = (view::title(plan, &plans), split_name(&plan.name).1);
                        li {
                            (logo(brand::of(plan.provider, &plan.name), &name))
                            div {
                                strong { (name) }
                                " " span.soft { ([plan.tier.as_deref(), covers].into_iter().flatten().collect::<Vec<_>>().join(", ")) }
                                p.soft { (source(renewal, plan.renewal.map(|_| plan.cycle))) }
                            }
                            span.price {
                                @match plan.price {
                                    Some(price) => (currency.money(price)),
                                    None => a href=(format!("/plans/{}#price", plan.id)) aria-label={ (name) ": দাম বসাও" } { "দাম বসাও" },
                                }
                            }
                            @let action = if *renewal == Renewal::Missing { "তারিখ বসাও" } else { "তারিখ বদলাও" };
                            @if *renewal != Renewal::Missing { div.when { (renewal_text(plan.id, renewal)) } }
                            a.button.quiet href=(format!("/plans/{}#renewal", plan.id)) aria-label={ (name) ": " (action) } { (action) }
                        }
                    }
                }
            }
        }
    })
}

/// Where the date comes from, or what to check about it.
pub(super) fn source(renewal: &Renewal, typed: Option<Cycle>) -> String {
    match (renewal, typed) {
        (Renewal::On { hint: Some(hint), .. }, _) => hint.clone(),
        (Renewal::On { .. }, Some(Cycle::Monthly)) => "তোমার বসানো তারিখ, প্রতি মাসে নিজে থেকে এগোয়".into(),
        (Renewal::On { .. }, Some(Cycle::Yearly)) => "তোমার বসানো তারিখ, প্রতি বছরে নিজে থেকে এগোয়".into(),
        (Renewal::On { .. }, Some(Cycle::Once)) => "তোমার বসানো তারিখ, একবারই".into(),
        (Renewal::On { .. }, None) => "তোমার অ্যাকাউন্ট থেকে পাওয়া তারিখ".into(),
        _ => "এই তারিখটা নিজে থেকে পাওয়া যায় না, একবার বসিয়ে দাও".into(),
    }
}

/// "Claude, ২৭ ডিসে" for each renew day in the range, of `plans` among `all`.
fn who_when(plans: &[Plan], all: &[Plan], from: Date, to: Date, tz: &TimeZone) -> Vec<(Date, String)> {
    let mut days: Vec<_> = plans
        .iter()
        .flat_map(|p| dates_in(p, from, to, tz).into_iter().map(move |d| (d, format!("{}, {}", view::title(p, all), fmt::date_short(d)))))
        .collect();
    days.sort();
    days
}

fn sums(plans: &[Plan], today: Date, tz: &TimeZone, currency: Currency) -> Html {
    let total = monthly_total(plans);
    let priced = plans.iter().filter(|p| p.price.is_some() && p.cycle != Cycle::Once).count();
    let priced_plans: Vec<Plan> = plans.iter().filter(|p| p.price.is_some()).cloned().collect();
    let this_month = who_when(&priced_plans, plans, today, today.last_of_month(), tz);
    let a_year_on = today.checked_add(Span::new().years(1)).unwrap_or(today);
    let next = who_when(plans, plans, today, a_year_on, tz).into_iter().next();
    html! {
        div.sums {
            section.card.sum {
                span { "মাসে মোট" }
                @match total {
                    Some(total) => { strong { (currency.money(total)) } small { (fmt::bn(priced as i64)) "টা প্ল্যান, মাসের হিসাবে" } }
                    None => { p.soft { "প্ল্যানের দাম বসালে এখানে যোগ হবে।" } }
                }
            }
            @if total.is_some() {
                section.card.sum {
                    span { "এই মাসে আর কাটবে" }
                    strong { (currency.money(left_this_month(plans, today, tz))) }
                    small { @if this_month.is_empty() { "এই মাসে আর কিছু নেই" } @else { (this_month.iter().map(|(_, w)| w.as_str()).collect::<Vec<_>>().join(", ")) } }
                }
            }
            @if let Some((date, who)) = next {
                section.card.sum {
                    span { "সবার আগে" }
                    strong { @match today.duration_until(date).as_hours() / 24 { 0 => "আজ", 1 => "কাল", days => { (fmt::bn(days)) " দিন" } } }
                    small { (who) }
                }
            }
        }
    }
}

/// Five weeks from this Sunday, each renew day with its logo and price.
fn month(plans: &[Plan], today: Date, tz: &TimeZone, currency: Currency) -> Html {
    let rows = weeks(today);
    let (first, last) = (rows[0][0], rows[rows.len() - 1][6]);
    let title = if first.month() == last.month() { fmt::month_name(first).to_string() } else { format!("{} থেকে {}", fmt::month_name(first), fmt::month_name(last)) };
    let names = [("রবি", "র"), ("সোম", "সো"), ("মঙ্গল", "ম"), ("বুধ", "বু"), ("বৃহস্পতি", "বৃ"), ("শুক্র", "শু"), ("শনি", "শ")];
    html! {
        section.card.month aria-labelledby="cal" {
            header { h2 id="cal" { (title) } span.soft { "আজ " (fmt::date_short(today)) } }
            ol.days aria-hidden="true" { @for (full, short) in names { li { span.full { (full) } span.short { (short) } } } }
            ol.calendar {
                @for day in rows.iter().flatten() {
                    @let bills: Vec<&Plan> = plans.iter().filter(|p| dates_in(p, *day, *day, tz).len() == 1).collect();
                    @let gone = *day < today;
                    li.today[*day == today].gone-by[gone && bills.is_empty()] aria-current=[(*day == today).then_some("date")] {
                        span.num data-month=[(day.day() == 1).then(|| fmt::month_short(*day))] { (fmt::bn(day.day().into())) }
                        @for plan in bills {
                            @let name = view::title(plan, plans);
                            span.bill.past[gone] {
                                @if let Some(file) = brand::of(plan.provider, &plan.name).logo { img src=(format!("/static/logos/{file}.svg")) alt="" width="16" height="16"; }
                                span.who { (name) " " }
                                @if let Some(price) = plan.price { span { (currency.money(price)) } }
                            }
                        }
                    }
                }
            }
        }
    }
}
