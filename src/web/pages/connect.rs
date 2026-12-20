//! Connecting each service: its own login, started and followed from here.

use super::{Tab, draw::{icon, logo}, layout, login_button, login_label, path};
use crate::{app::App, brand, db::Plan, fmt, login::Step, model::{FetchError, Provider}, tools, view::{self, split_name}};
use jiff::Timestamp;
use maud::{Html, html};

pub struct Service {
    pub provider: Provider,
    /// The service's program is on this PC, or the key is stored.
    pub ready: bool,
    /// Signed in from this page, apart from the PC's own programs.
    pub own_login: bool,
}

/// AI services that cannot be read automatically but have a logo here.
const TYPED: [(&str, &str); 14] = [
    ("Perplexity", "perplexity"), ("Grok", "grok"), ("Copilot", "copilot"), ("GitHub Copilot", "githubcopilot"),
    ("Cursor", "cursor"), ("Mistral", "mistral"), ("Kimi", "kimi"), ("Qwen", "qwen"), ("Meta AI", "meta"),
    ("NotebookLM", "notebooklm"), ("Midjourney", "midjourney"), ("Poe", "poe"), ("Z.ai", "zai"), ("Windsurf", "windsurf"),
];

pub fn connect(app: &App, services: &[Service], key_error: Option<&str>, now: Timestamp) -> Html {
    let plans = app.db().plans().unwrap_or_default();
    layout("সংযোগ", Tab::Connect, html! {
        div.top {
            div {
                h1 { "কোন AI যুক্ত করবে?" }
                p.soft { "Login হয় Claude, OpenAI আর Google-এর নিজের পেজে, তাই এই সাইট তোমার পাসওয়ার্ড দেখে না। Login জমা থাকে শুধু এই PC-তে।" }
            }
        }
        div id="board" data-src="/connect" {
            div.services {
                @for s in services {
                    (service(app, s, plans.iter().find(|p| p.provider == s.provider), key_error, now))
                }
            }
            section.card.typed aria-labelledby="typed" {
                h2 id="typed" { "অন্য AI হাতে লিখে রাখো" }
                p.soft { "এগুলোর limit নিজে থেকে আনার উপায় নেই। কতটুকু বাকি, কখন reset আর কবে renew একবার লিখে রাখলে সময় হলে হিসাবটা নিজে থেকেই এগোয়।" }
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

fn service(app: &App, s: &Service, plan: Option<&Plan>, key_error: Option<&str>, now: Timestamp) -> Html {
    let (name, _) = split_name(s.provider.default_name());
    let id = s.provider.as_str();
    html! {
        section.card.service id=(id) aria-labelledby={ (id) "-name" } {
            header { (logo(brand::of(s.provider, ""), name)) h2 id={ (id) "-name" } { (name) } (badge(plan)) }
            @if let Some(text) = detail(s, plan, app, now) { p { (text) } }
            p.soft { (covers(s.provider)) }
            @let step = app.login_step(s.provider);
            @match &step {
                Some(step) => (login_step(s.provider, name, step)),
                None if s.provider == Provider::DeepSeek => (key_form(s, plan, key_error)),
                None => (choices(s, plan)),
            }
            @if plan.is_some() && step.is_none() { (disconnect(s, name)) }
        }
    }
}

fn badge(plan: Option<&Plan>) -> Html {
    html! {
        span.state role="status" {
            @match plan.map(|p| (&p.error, p.last_try_at)) {
                None => span.soft { "যুক্ত নয়" },
                Some((_, None)) => span.soft { "তথ্য আনা হচ্ছে" },
                Some((None, _)) => span.good { (icon("check")) "কাজ করছে" },
                Some((Some(e), _)) if e.needs_login() => span.warn { "Login দরকার" },
                Some((Some(_), _)) => span.warn { "তথ্য আসছে না" },
            }
        }
    }
}

/// Which login is used and how fresh the numbers are, or what went wrong.
fn detail(s: &Service, plan: Option<&Plan>, app: &App, now: Timestamp) -> Option<String> {
    let plan = plan?;
    match view::plan_view(plan, now, &app.tz).note {
        Some(note) if note.needs_setup => None,
        Some(note) => Some(note.text),
        None => Some(format!("{}{} তথ্য এসেছে।", source(s), fmt::ago(plan.last_ok_at?, now))),
    }
}

fn source(s: &Service) -> String {
    match (pc_program(s.provider), s.own_login) {
        (None, _) => String::new(),
        (_, true) => "এখানকার login দিয়ে, ".into(),
        (Some(program), false) => format!("এই PC-র {program} login দিয়ে, "),
    }
}

/// Where a login made outside this site lives.
fn pc_program(provider: Provider) -> Option<&'static str> {
    match provider {
        Provider::Claude => Some("Claude Code"),
        Provider::Codex => Some("ChatGPT অ্যাপের"),
        Provider::Antigravity => Some("Antigravity"),
        Provider::DeepSeek | Provider::Manual => None,
    }
}

/// Which limits the numbers stand for, where that is easy to mistake.
fn covers(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "৫ ঘণ্টা আর সপ্তাহের limit, Claude-এর সব জায়গার মিলিয়ে।",
        Provider::Codex => "Codex-এর limit আর renew-এর তারিখ। সাধারণ চ্যাটের মেসেজ limit আনা যায় না।",
        Provider::Antigravity => "Antigravity-র quota। gemini.google.com-এর চ্যাট limit আলাদা, সেটা আনা যায় না।",
        Provider::DeepSeek | Provider::Manual => "API-র ব্যালেন্স। ফ্রি চ্যাটের কোনো limit দেখায় না।",
    }
}

fn choices(s: &Service, plan: Option<&Plan>) -> Html {
    let connected = plan.is_some_and(|p| !p.error.as_ref().is_some_and(FetchError::needs_login));
    html! {
        div.actions {
            (login_button(s.provider, if connected { "অন্য অ্যাকাউন্টে login" } else { login_label(s.provider) }, connected))
            @if plan.is_some() || (s.ready && !s.own_login) {
                form method="post" action=(path(s.provider, "")) data-busy="পরীক্ষা হচ্ছে" {
                    button.quiet type="submit" {
                        @if plan.is_some() { "এখনই পরীক্ষা করো" }
                        @else { "এই PC-র " (pc_program(s.provider).unwrap_or_default()) " login ব্যবহার করো" }
                    }
                }
            }
        }
        @if !s.ready {
            p.note { "প্রথমবার ওদের official প্রোগ্রামটা নিজে থেকে নেমে আসবে, প্রায় " (tools::megabytes(s.provider)) " MB।" }
        }
    }
}

fn login_step(provider: Provider, name: &str, step: &Step) -> Html {
    let site = if provider == Provider::Antigravity { "Google" } else { name };
    html! {
        div.login {
            @match step {
                Step::Starting => p { "Login শুরু হচ্ছে…" },
                Step::Downloading { done, total } => {
                    p { (name) "-এর official প্রোগ্রাম নামছে, " (done / 1_000_000) " / " (total / 1_000_000) " MB" }
                    progress value=(done) max=(total) aria-label="কতটুকু নেমেছে" {}
                }
                Step::Browser { link, takes_code, code_refused } => {
                    p { strong { "ব্রাউজারে " (site) "-এর পেজ খুলেছে।" } " সেখানে login করে অনুমতি দাও। শেষ হলে এই পাতা নিজে থেকেই বদলে যাবে।" }
                    @if let Some(link) = link.as_ref().filter(|l| l.starts_with("https://")) {
                        p { a href=(link) target="_blank" rel="noopener noreferrer" { "পেজ না খুললে এখানে চাপো" (icon("out")) } }
                    }
                    @if *takes_code { (code_form(provider, *code_refused)) }
                }
                Step::Failed(why) => {
                    p.bad role="alert" { (why) }
                    (login_button(provider, "আবার চেষ্টা করো", false))
                }
            }
            form method="post" action=(path(provider, "/cancel")) {
                button.quiet type="submit" { @if matches!(step, Step::Failed(_)) { "থাক" } @else { "Login বাদ দাও" } }
            }
        }
    }
}

fn code_form(provider: Provider, refused: bool) -> Html {
    html! {
        form.line method="post" action=(path(provider, "/code")) data-busy="পাঠানো হচ্ছে" {
            label for="code" { "পেজে কোনো code দেখালে সেটা এখানে দাও" }
            input id="code" name="code" autocomplete="off" spellcheck="false" required
                aria-invalid=[refused.then_some("true")] aria-describedby=[refused.then_some("code-error")];
            button type="submit" { "পাঠাও" }
            @if refused { p.bad id="code-error" role="alert" { "এই code নেয়নি। মাঝের # সহ পুরোটা কপি করে আবার দাও।" } }
        }
    }
}

fn key_form(s: &Service, plan: Option<&Plan>, error: Option<&str>) -> Html {
    html! {
        form.line method="post" action="/connect/deepseek/key" data-busy="পরীক্ষা হচ্ছে" {
            label for="key" { @if s.ready { "নতুন API key" } @else { "DeepSeek API key" } }
            input id="key" name="key" type="password" autocomplete="off" required
                aria-invalid=[error.map(|_| "true")] aria-describedby=[error.map(|_| "key-error")];
            button.quiet[plan.is_some_and(|p| p.error.is_none())] type="submit" { "সেভ করে পরীক্ষা করো" }
            @if let Some(error) = error { p.bad id="key-error" role="alert" { (error) } }
        }
        p.note {
            "Key থাকবে Windows Credential Manager-এ, কোনো ফাইলে বা পেজে দেখা যাবে না। "
            a href="https://platform.deepseek.com/api_keys" target="_blank" rel="noopener noreferrer" { "DeepSeek-এ key বানাও" (icon("out")) }
        }
    }
}

fn disconnect(s: &Service, name: &str) -> Html {
    let consequence = match (s.provider, s.own_login) {
        (Provider::Antigravity, _) => "এই PC-র Antigravity থেকেও sign out হবে, কারণ দুটোর login একটাই।".into(),
        (Provider::DeepSeek, _) => "Key-টা এই PC থেকে মুছে যাবে।".into(),
        (_, true) => "এখানে করা login এই PC থেকে মুছে যাবে।".into(),
        (_, false) => format!("{name} শুধু এই সাইট থেকে সরবে, তোমার নিজের প্রোগ্রাম থেকে sign out হবে না।"),
    };
    html! {
        details {
            summary { "সংযোগ বিচ্ছিন্ন করো" }
            p { (consequence) " তোমার বসানো renew তারিখও মুছবে।" }
            form method="post" action=(path(s.provider, "/disconnect")) data-busy="বিচ্ছিন্ন হচ্ছে" {
                button.danger type="submit" { (name) " বিচ্ছিন্ন করো" }
            }
        }
    }
}
