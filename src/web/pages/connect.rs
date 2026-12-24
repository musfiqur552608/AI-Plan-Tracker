//! Connecting each service: its accounts, each with its own login, started and followed from here.

use super::{Tab, draw::{icon, logo}, layout, login_button, login_label};
use crate::{
    app::App,
    brand,
    db::Plan,
    fmt,
    login::{Step, Who},
    model::{FetchError, Provider},
    tools,
    view::{self, split_name},
};
use jiff::Timestamp;
use maud::{Html, html};

pub struct Service {
    pub provider: Provider,
    /// The service's program is here, so a first login downloads nothing.
    pub ready: bool,
    /// The owner's own program is on this PC, perhaps signed in by itself.
    pub on_pc: bool,
    /// The PC's own login turned out to be an account already on the list.
    pub same: bool,
    /// The PC's own program turned out not to be signed in.
    pub out: bool,
}

/// AI services that cannot be read automatically but have a logo here.
const TYPED: [(&str, &str); 15] = [
    ("DeepSeek", "deepseek"), ("Perplexity", "perplexity"), ("Grok", "grok"), ("Copilot", "copilot"), ("GitHub Copilot", "githubcopilot"),
    ("Cursor", "cursor"), ("Mistral", "mistral"), ("Kimi", "kimi"), ("Qwen", "qwen"), ("Meta AI", "meta"),
    ("NotebookLM", "notebooklm"), ("Midjourney", "midjourney"), ("Poe", "poe"), ("Z.ai", "zai"), ("Windsurf", "windsurf"),
];

pub fn connect(app: &App, services: &[Service], now: Timestamp) -> Html {
    let plans = app.db().plans().unwrap_or_default();
    // The page draws itself again from here, so a message about the PC's login stays put.
    let src = services
        .iter()
        .find_map(|s| match (s.same, s.out) {
            (true, _) => Some(format!("/connect?same={}", s.provider.as_str())),
            (_, true) => Some(format!("/connect?out={}", s.provider.as_str())),
            _ => None,
        })
        .unwrap_or_else(|| "/connect".into());
    layout("সংযোগ", Tab::Connect, html! {
        div.top {
            div {
                h1 { "কোন AI যুক্ত করবে?" }
                p.soft { "Login হয় Claude, OpenAI আর Google-এর নিজের পেজে, তাই এই সাইট তোমার পাসওয়ার্ড দেখে না। একই AI-এর যত অ্যাকাউন্ট চাও যোগ করা যায়, প্রতিটার login আলাদা থাকে, শুধু এই PC-তে।" }
            }
        }
        div id="board" data-src=(src) {
            div.services {
                @for s in services { (service(app, s, &plans, now)) }
            }
            section.card.typed aria-labelledby="typed" {
                h2 id="typed" { "অন্য AI হাতে লিখে রাখো" }
                p.soft { "এগুলোর limit নিজে থেকে আনার উপায় নেই, DeepSeek-এর ফ্রি চ্যাটও কোথাও দেখায় না কতটুকু বাকি। কতটুকু বাকি, কখন reset আর কবে renew একবার লিখে রাখলে সময় হলে হিসাবটা নিজে থেকেই এগোয়।" }
                ul {
                    @for (name, file) in TYPED {
                        li { a href=(format!("/plans/new?name={}", name.replace(' ', "+"))) {
                            img.logo src=(format!("/static/logos/{file}.svg")) alt="" width="24" height="24"; (name)
                        } }
                    }
                    li { a href="/plans/new" { (icon("plus")) "অন্য কোনো AI" } }
                }
            }
        }
    })
}

fn service(app: &App, s: &Service, plans: &[Plan], now: Timestamp) -> Html {
    let (name, _) = split_name(s.provider.default_name());
    let id = s.provider.as_str();
    let accounts: Vec<&Plan> = plans.iter().filter(|p| p.provider == s.provider).collect();
    // Only one card can stand for the PC's own login.
    let pc_free = s.on_pc && !accounts.iter().any(|p| p.profile.is_none());
    let new = Who::New(s.provider);
    let step = app.login_step(new);
    html! {
        section.card.service id=(id) aria-labelledby={ (id) "-name" } {
            header { (logo(brand::of(s.provider, ""), name)) h2 id={ (id) "-name" } { (name) } }
            p.soft { (covers(s.provider)) }
            @if !accounts.is_empty() {
                ul.accounts {
                    @for plan in &accounts { (account(app, plan, plans, now)) }
                }
            }
            @match &step {
                Some(step) => (login_step(new, s.provider, step)),
                None => {
                    div.actions {
                        @if accounts.is_empty() { (login_button(new, login_label(s.provider), false)) }
                        @else { (login_button(new, "আরেকটা অ্যাকাউন্ট যোগ করো", true)) }
                        @if pc_free {
                            form method="post" action=(format!("/connect/{id}/pc")) data-busy="পরীক্ষা হচ্ছে" {
                                button.quiet type="submit" { "এই PC-র " (pc_program(s.provider)) " login ব্যবহার করো" }
                            }
                        }
                    }
                    @if s.same {
                        p.bad role="alert" { (icon("stop")) span { "এই PC-র " (pc_program(s.provider)) " যে অ্যাকাউন্টে login করা, সেটা আগে থেকেই তালিকায় আছে।" } }
                    }
                    @if s.out {
                        p.bad role="alert" { (icon("stop")) span { "এই PC-র " (pc_program(s.provider)) " login কাজ করছে না, তাই যোগ হয়নি। এখানেই login করতে পাশের বোতাম চাপো।" } }
                    }
                    @if !accounts.is_empty() {
                        p.note { "ব্রাউজারে যে অ্যাকাউন্টে ঢোকা থাকে, সেটাই যুক্ত হয়। আরেকটা যোগ করার আগে " (site(s.provider)) "-এ সেই অ্যাকাউন্টে ঢুকে নাও।" }
                    }
                }
            }
            @if !s.ready {
                p.note { "প্রথমবার ওদের official প্রোগ্রামটা নিজে থেকে নেমে আসবে, প্রায় " (tools::megabytes(s.provider)) " MB।" }
            }
        }
    }
}

/// One account: which it is, how its numbers are coming, and what can be done with it.
fn account(app: &App, plan: &Plan, plans: &[Plan], now: Timestamp) -> Html {
    let who = Who::Plan(plan.id);
    let named = view::account(plan, plans);
    let name = named.clone().unwrap_or_else(|| if plan.profile.is_some() { "এখানে করা login".into() } else { "এই PC-র login".into() });
    let step = app.login_step(who);
    let needs_login = plan.error.as_ref().is_some_and(FetchError::needs_login);
    html! {
        li.account id=(format!("plan-{}", plan.id)) {
            div.who { strong { (name) } (badge(plan)) }
            @if let Some(text) = detail(plan, named.is_some(), app, now) { p.soft { (text) } }
            @match &step {
                Some(step) => (login_step(who, plan.provider, step)),
                None => {
                    div.actions {
                        @if needs_login { (login_button(who, "আবার login", false)) }
                        form method="post" action=(format!("/plans/{}/check", plan.id)) data-busy="পরীক্ষা হচ্ছে" {
                            button.quiet type="submit" { "এখনই পরীক্ষা করো" }
                        }
                    }
                    (remove(plan, &name))
                }
            }
        }
    }
}

fn badge(plan: &Plan) -> Html {
    html! {
        span.state role="status" {
            @match (&plan.error, plan.last_try_at) {
                (_, None) => span.soft { "তথ্য আনা হচ্ছে" },
                (None, _) => span.good { (icon("check")) "কাজ করছে" },
                (Some(e), _) if e.needs_login() => span.warn { "Login দরকার" },
                (Some(_), _) => span.warn { "তথ্য আসছে না" },
            }
        }
    }
}

/// Which login is used and how fresh the numbers are, or what went wrong. Where the account
/// has no name of its own, its name already says which login it is.
fn detail(plan: &Plan, named: bool, app: &App, now: Timestamp) -> Option<String> {
    let source = match (named, &plan.profile) {
        (false, _) => String::new(),
        (true, Some(_)) => "এখানকার login দিয়ে, ".into(),
        (true, None) => format!("এই PC-র {} login দিয়ে, ", pc_program(plan.provider)),
    };
    match view::plan_view(plan, now, &app.tz).note {
        Some(note) if note.needs_setup => None,
        Some(note) => Some(note.text),
        None => Some(format!("{source}{} তথ্য এসেছে।", fmt::ago(plan.last_ok_at?, now))),
    }
}

/// Where a login made outside this site lives.
fn pc_program(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "Claude Code-এর",
        Provider::Codex => "ChatGPT অ্যাপের",
        Provider::Antigravity => "Antigravity-র",
        Provider::Manual => "",
    }
}

/// Where in the browser the service's login page opens.
fn site(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "claude.ai",
        Provider::Codex => "chatgpt.com",
        Provider::Antigravity | Provider::Manual => "Google",
    }
}

/// Which limits the numbers stand for, where that is easy to mistake.
fn covers(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "৫ ঘণ্টা আর সপ্তাহের limit, Claude-এর সব জায়গার মিলিয়ে।",
        Provider::Codex => "Codex-এর limit আর renew-এর তারিখ। সাধারণ চ্যাটের মেসেজ limit আনা যায় না।",
        Provider::Antigravity => "Antigravity-র quota। gemini.google.com-এর চ্যাট limit আলাদা, সেটা আনা যায় না।",
        Provider::Manual => "",
    }
}

fn login_step(who: Who, provider: Provider, step: &Step) -> Html {
    let name = split_name(provider.default_name()).0;
    let key = who.key();
    html! {
        div.login {
            @match step {
                Step::Starting => p { "Login শুরু হচ্ছে…" },
                Step::Downloading { done, total } => {
                    p { (name) "-এর official প্রোগ্রাম নামছে, " (done / 1_000_000) " / " (total / 1_000_000) " MB" }
                    progress value=(done) max=(total) aria-label="কতটুকু নেমেছে" {}
                }
                Step::Browser { link, takes_code, code_refused } => {
                    p { strong { "ব্রাউজারে " (site(provider)) "-এর পেজ খুলেছে।" } " সেখানে login করে অনুমতি দাও। শেষ হলে এই পাতা নিজে থেকেই বদলে যাবে।" }
                    @if let Some(link) = link.as_ref().filter(|l| l.starts_with("https://")) {
                        p { a href=(link) target="_blank" rel="noopener noreferrer" { "পেজ না খুললে এখানে চাপো" (icon("out")) } }
                    }
                    @if *takes_code { (code_form(&key, *code_refused)) }
                }
                Step::Reading => p { "Login হয়েছে। এখন সংখ্যা আনা হচ্ছে…" },
                Step::Failed(why) => {
                    p.bad role="alert" { (why) }
                    (login_button(who, "আবার চেষ্টা করো", false))
                }
            }
            form method="post" action=(format!("/logins/{key}/cancel")) {
                button.quiet type="submit" { @if matches!(step, Step::Failed(_)) { "থাক" } @else { "Login বাদ দাও" } }
            }
        }
    }
}

fn code_form(key: &str, refused: bool) -> Html {
    let (field, error) = (format!("code-{key}"), format!("code-{key}-error"));
    html! {
        form.line method="post" action=(format!("/logins/{key}/code")) data-busy="পাঠানো হচ্ছে" {
            label for=(field) { "পেজে কোনো code দেখালে সেটা এখানে দাও" }
            input id=(field) name="code" autocomplete="off" spellcheck="false" required
                aria-invalid=[refused.then_some("true")] aria-describedby=[refused.then_some(error.as_str())];
            button type="submit" { "পাঠাও" }
            @if refused { p.bad id=(error) role="alert" { "এই code নেয়নি। মাঝের # সহ পুরোটা কপি করে আবার দাও।" } }
        }
    }
}

fn remove(plan: &Plan, name: &str) -> Html {
    let consequence = match &plan.profile {
        Some(_) => "এখানে করা এই login এই PC থেকে মুছে যাবে।".to_string(),
        None => format!("শুধু এই সাইট থেকে সরবে, এই PC-র {} login থেকে যাবে।", pc_program(plan.provider)),
    };
    html! {
        details {
            summary { "তালিকা থেকে সরাও" }
            p { (consequence) " তোমার বসানো renew তারিখও মুছবে।" }
            form method="post" action=(format!("/plans/{}/disconnect", plan.id)) data-busy="সরানো হচ্ছে" {
                button.danger type="submit" { (name) " সরাও" }
            }
        }
    }
}
