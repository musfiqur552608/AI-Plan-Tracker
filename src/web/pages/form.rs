//! Adding a plan by hand, and changing one.

use super::{Tab, draw::logo, kind_name, layout};
use crate::{
    brand,
    db::Plan,
    model::Provider,
    renewal::Cycle,
    settings::Currency,
    view::split_name,
    web::forms::{FieldError, Fields, KINDS},
};
use jiff::{Timestamp, tz::TimeZone};
use maud::{Html, html};

/// The form values that reproduce a stored plan.
pub fn fields_of(plan: &Plan, tz: &TimeZone, now: Timestamp) -> Fields {
    let mut fields = Fields::from([
        ("name".into(), plan.name.clone()),
        ("tier".into(), plan.tier.clone().unwrap_or_default()),
        ("label".into(), plan.label.clone().unwrap_or_default()),
        ("renewal".into(), plan.renewal.map(|d| d.to_string()).unwrap_or_default()),
        ("cycle".into(), plan.cycle.as_str().into()),
        ("price".into(), plan.price.map(|p| p.to_string()).unwrap_or_default()),
    ]);
    for w in plan.windows.iter().map(|w| w.rolled_forward(now)) {
        let key = w.kind.as_str();
        fields.insert(format!("{key}_remaining"), w.remaining.to_string());
        fields.insert(format!("{key}_total"), w.total.to_string());
        if let Some(at) = w.resets_at {
            let local = at.to_zoned_datetime(tz.clone()).strftime("%Y-%m-%dT%H:%M").to_string();
            fields.insert(format!("{key}_resets"), local);
        }
    }
    fields
}

pub fn plan_form(plan: Option<&Plan>, fields: &Fields, errors: &[FieldError], currency: Currency) -> Html {
    let manual = plan.is_none_or(|p| p.provider == Provider::Manual);
    let value = |name: &str| fields.get(name).map_or("", String::as_str);
    let wrong = |name: &str| errors.iter().any(|e| e.field == name).then_some("true");
    let title = match plan {
        Some(p) => format!("{} বদলাও", split_name(&p.name).0),
        None if value("name").is_empty() => "হাতে লিখে যোগ করো".into(),
        None => format!("{} যোগ করো", value("name")),
    };
    let action = plan.map_or("/plans".into(), |p| format!("/plans/{}", p.id));
    let cycle = Cycle::parse(value("cycle")).unwrap_or(Cycle::Monthly);
    let cycles = [(Cycle::Monthly, "প্রতি মাসে"), (Cycle::Yearly, "প্রতি বছরে"), (Cycle::Once, "একবারই, আর renew হবে না")];
    let provider = plan.map_or(Provider::Manual, |p| p.provider);
    layout(&title, Tab::Other, html! {
        div.top { h1.with-logo { (logo(brand::of(provider, value("name")), value("name"))) (title) } }
        @if !errors.is_empty() {
            div.card.errors role="alert" {
                p { "সেভ হয়নি। এগুলো ঠিক করো:" }
                ul { @for e in errors { li { a href=(format!("#{}", e.field)) { (e.message) } } } }
            }
        }
        form.card.form method="post" action=(action) {
            div.pair {
                div.field {
                    label for="name" { "নাম" }
                    input id="name" name="name" value=(value("name")) required maxlength="60" autocomplete="off" aria-invalid=[wrong("name")];
                }
                @if manual {
                    div.field {
                        label for="tier" { "প্ল্যান " span.soft { "(যেমন Free, Pro)" } }
                        input id="tier" name="tier" value=(value("tier")) maxlength="30" autocomplete="off";
                    }
                } @else {
                    div.field {
                        label for="label" { "অ্যাকাউন্টের নাম " span.soft { "(যেমন অফিস, ফাঁকা রাখলে email দেখায়)" } }
                        input id="label" name="label" value=(value("label")) maxlength="40" autocomplete="off"
                            placeholder=[plan.and_then(|p| p.email.as_deref())];
                    }
                }
            }
            div.pair {
                div.field {
                    label for="renewal" { "পরের renew তারিখ" }
                    input id="renewal" name="renewal" type="date" value=(value("renewal")) aria-invalid=[wrong("renewal")];
                }
                div.field {
                    label for="cycle" { "কতদিন পরপর" }
                    select id="cycle" name="cycle" {
                        @for (c, label) in cycles { option value=(c.as_str()) selected[c == cycle] { (label) } }
                    }
                }
                div.field {
                    label for="price" { "দাম " span.soft { (match currency { Currency::Taka => "(টাকায়, প্রতিবার)", Currency::Dollar => "(ডলারে, প্রতিবার)" }) } }
                    input id="price" name="price" value=(value("price")) inputmode="decimal" autocomplete="off" aria-invalid=[wrong("price")];
                }
            }
            @if manual { (limit_inputs(&value, &wrong)) }
            @else { p.note { "কতটুকু বাকি সেটা নিজে থেকেই আসে। এখানে নাম, renew তারিখ আর দাম বসানো যায়।" } }
            div.actions {
                button type="submit" { "সেভ করো" }
                a.button.quiet href="/" { "বাদ দাও" }
            }
        }
        @if let Some(plan) = plan { (remove_plan(plan, manual)) }
    })
}

fn limit_inputs<'a>(value: &impl Fn(&str) -> &'a str, wrong: &impl Fn(&str) -> Option<&'static str>) -> Html {
    html! {
        fieldset {
            legend { "কতটুকু বাকি" }
            p.note { "যেগুলো আছে শুধু সেগুলো লেখো। শতাংশ হলে মোট ফাঁকা রাখো। reset-এর সময় পার হলে নিজে থেকেই আবার পুরো হয়ে যাবে।" }
            table.entry {
                thead { tr { th scope="col" { "Limit" } th scope="col" { "বাকি" } th scope="col" { "মোট" } th scope="col" { "কখন reset" } } }
                tbody {
                    @for kind in KINDS {
                        @let label = kind_name(kind);
                        @let [left, total, resets] = ["remaining", "total", "resets"].map(|part| format!("{}_{part}", kind.as_str()));
                        tr {
                            th scope="row" { (label) }
                            td data-label="বাকি" {
                                input id=(left) name=(left) value=(value(&left)) inputmode="decimal" autocomplete="off" aria-label={ (label) " বাকি" } aria-invalid=[wrong(&left)];
                            }
                            td data-label="মোট" {
                                input id=(total) name=(total) value=(value(&total)) inputmode="decimal" autocomplete="off" placeholder="100" aria-label={ (label) " মোট" } aria-invalid=[wrong(&total)];
                            }
                            td data-label="কখন reset" {
                                input id=(resets) name=(resets) type="datetime-local" value=(value(&resets)) aria-label={ (label) " কখন reset" } aria-invalid=[wrong(&resets)];
                            }
                        }
                    }
                }
            }
        }
    }
}

fn remove_plan(plan: &Plan, manual: bool) -> Html {
    html! {
        details.remove {
            summary { "তালিকা থেকে সরাও" }
            p {
                @if manual { (plan.name) "-এর সব তথ্য মুছে যাবে, ফেরত আনা যাবে না।" }
                @else if plan.profile.is_some() { "এই অ্যাকাউন্ট তালিকা থেকে সরবে, আর এখানে করা এর login এই PC থেকে মুছে যাবে। সংযোগ পাতা থেকে আবার যোগ করা যাবে।" }
                @else { "শুধু এই তালিকা থেকে সরবে, এই PC-র নিজের login থেকে যাবে। সংযোগ পাতা থেকে আবার যোগ করা যাবে।" }
            }
            form method="post" action=(format!("/plans/{}/delete", plan.id)) { button.danger type="submit" { (plan.name) " সরাও" } }
        }
    }
}
