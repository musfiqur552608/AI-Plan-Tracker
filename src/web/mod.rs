//! Addresses the browser can call, and what each one does.

pub mod forms;
pub mod guard;
pub mod pages;

use crate::{
    app::{App, Event},
    model::Provider,
    brand,
    providers::{self, deepseek, profile},
    alerts, autostart, order,
    settings::{self, Currency, Settings},
};
use axum::{
    Form, Router,
    extract::{Path, Query, RawQuery, Request, State},
    http::{HeaderName, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response, Sse, sse},
    routing::{get, post},
};
use forms::Fields;
use futures_util::{Stream, StreamExt};
use jiff::Timestamp;
use maud::Html;
use std::{convert::Infallible, sync::Arc};
use tokio_stream::wrappers::BroadcastStream;

type Shared = State<Arc<App>>;

pub fn router(app: Arc<App>) -> Router {
    let port = app.port;
    Router::new()
        .route("/", get(home))
        .route("/board", get(board))
        .route("/events", get(events))
        .route("/refresh", post(refresh))
        .route("/speed", get(speed).post(measure))
        .route("/connect", get(connect))
        .route("/connect/{provider}", post(check))
        .route("/connect/{provider}/login", post(login))
        .route("/connect/{provider}/cancel", post(cancel_login))
        .route("/connect/{provider}/code", post(login_code))
        .route("/connect/{provider}/disconnect", post(disconnect))
        .route("/connect/deepseek/key", post(save_key))
        .route("/renewals", get(renewals))
        .route("/plans", post(create))
        .route("/plans/new", get(new_plan))
        .route("/plans/{id}", get(edit_plan).post(save_plan))
        .route("/plans/{id}/delete", post(delete_plan))
        .route("/settings", get(settings_page).post(save_settings))
        .route("/settings/sample", post(send_sample))
        .route("/quit", post(quit))
        .route("/order", post(reorder))
        .route("/static/{*file}", get(asset))
        .layer(middleware::from_fn(security_headers))
        .layer(middleware::from_fn_with_state(port, guard::guard))
        .with_state(app)
}

async fn security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let csp = "default-src 'none'; style-src 'self'; script-src 'self'; font-src 'self'; img-src 'self'; \
               connect-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'";
    for (name, value) in [
        (header::CONTENT_SECURITY_POLICY, csp),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        // Not "no-referrer": that would turn the Origin of our own forms into "null".
        (header::REFERRER_POLICY, "same-origin"),
    ] {
        response.headers_mut().insert::<HeaderName>(name, value.parse().expect("static header"));
    }
    response
}

async fn home(State(app): Shared, RawQuery(query): RawQuery) -> Html {
    pages::home(&app, Timestamp::now(), arranging(query))
}

async fn board(State(app): Shared, RawQuery(query): RawQuery) -> Html {
    pages::board(&app, Timestamp::now(), arranging(query))
}

fn arranging(query: Option<String>) -> bool {
    query.is_some_and(|q| q.split('&').any(|part| part == "arrange" || part.starts_with("arrange=")))
}

/// A new card order: `ids` is the order the page showed (or, from a drag, the new one), and `id`
/// with `to` moves one card a place earlier or later.
async fn reorder(State(app): Shared, Form(fields): Form<Fields>) -> Response {
    let seen = order::parse(fields.get("ids").map_or("", String::as_str));
    let wanted = match (fields.get("id").and_then(|id| id.parse().ok()), fields.get("to").map(String::as_str)) {
        (Some(id), Some(to @ ("earlier" | "later"))) => order::moved(&seen, id, to == "earlier"),
        _ => seen,
    };
    let ids: Vec<i64> = match app.db().plans() {
        Ok(plans) => plans.iter().map(|p| p.id).collect(),
        Err(e) => return failed(e),
    };
    // Cards the page did not show keep their old places after the ones it did.
    let before = order::arrange(&ids, &order::load(&app.db()));
    if let Err(e) = order::save(&app.db(), &order::arrange(&ids, &[wanted, before].concat())) {
        return failed(e);
    }
    app.changed();
    Redirect::to("/?arrange").into_response()
}

async fn events(State(app): Shared) -> Sse<impl Stream<Item = Result<sse::Event, Infallible>>> {
    let stream = BroadcastStream::new(app.subscribe()).map(|event| {
        // A page that fell behind only needs to redraw.
        let event = event.unwrap_or(Event::Changed);
        Ok(sse::Event::default().data(serde_json::to_string(&event).unwrap_or_default()))
    });
    Sse::new(stream).keep_alive(sse::KeepAlive::default())
}

async fn refresh(State(app): Shared) -> Redirect {
    app.refresh();
    Redirect::to("/")
}

async fn speed(State(app): Shared) -> Html {
    pages::speed(&app, Timestamp::now())
}

async fn measure(State(app): Shared) -> Redirect {
    app.start_measuring();
    Redirect::to("/speed")
}

async fn connect(State(app): Shared) -> Html {
    connect_page(&app, None).await
}

async fn connect_page(app: &App, key_error: Option<&str>) -> Html {
    let mut services = Vec::new();
    for provider in Provider::AUTOMATIC {
        let ready = providers::is_available(provider).await;
        services.push(pages::Service { provider, ready, own_login: profile::signed_in(provider).is_some() });
    }
    pages::connect(app, &services, key_error, Timestamp::now())
}

async fn renewals(State(app): Shared) -> Html {
    pages::renewals(&app, Timestamp::now())
}

fn service(name: &str) -> Result<Provider, StatusCode> {
    Provider::parse(name).filter(|p| *p != Provider::Manual).ok_or(StatusCode::NOT_FOUND)
}

fn back_to(provider: Provider) -> Redirect {
    Redirect::to(&format!("/connect#{}", provider.as_str()))
}

/// Uses the login this PC already has.
async fn check(State(app): Shared, Path(name): Path<String>) -> Result<Redirect, StatusCode> {
    let provider = service(&name)?;
    app.add(provider).await;
    Ok(back_to(provider))
}

async fn login(State(app): Shared, Path(name): Path<String>) -> Result<Redirect, StatusCode> {
    let provider = service(&name)?;
    app.start_login(provider);
    Ok(back_to(provider))
}

async fn cancel_login(State(app): Shared, Path(name): Path<String>) -> Result<Redirect, StatusCode> {
    let provider = service(&name)?;
    app.cancel_login(provider);
    Ok(back_to(provider))
}

async fn login_code(State(app): Shared, Path(name): Path<String>, Form(fields): Form<Fields>) -> Result<Redirect, StatusCode> {
    let provider = service(&name)?;
    if let Some(code) = fields.get("code").and_then(|text| forms::login_code(text)) {
        app.send_code(provider, code);
    }
    Ok(back_to(provider))
}

async fn disconnect(State(app): Shared, Path(name): Path<String>) -> Result<Response, StatusCode> {
    let provider = service(&name)?;
    Ok(match app.disconnect(provider).await {
        Ok(()) => back_to(provider).into_response(),
        Err(e) => failed(format!("{e:?}")),
    })
}

async fn save_key(State(app): Shared, Form(fields): Form<Fields>) -> Response {
    let key = fields.get("key").map_or("", |k| k.trim());
    if key.is_empty() || !key.is_ascii() || key.contains(char::is_whitespace) {
        let page = connect_page(&app, Some("এটা API key-র মতো দেখাচ্ছে না। পুরো key-টা কপি করে আবার দাও।")).await;
        return (StatusCode::UNPROCESSABLE_ENTITY, page).into_response();
    }
    if let Err(e) = deepseek::save_key(key) {
        return failed(format!("{e:?}"));
    }
    app.add(Provider::DeepSeek).await;
    back_to(Provider::DeepSeek).into_response()
}

/// The name may already be chosen on the connect page.
async fn new_plan(State(app): Shared, Query(fields): Query<Fields>) -> Html {
    pages::plan_form(None, &fields, &[], currency(&app))
}

fn currency(app: &App) -> Currency {
    Settings::load(&app.db()).currency
}

async fn create(State(app): Shared, Form(fields): Form<Fields>) -> Response {
    match forms::parse_manual(&fields, &app.tz) {
        Err(errors) => (StatusCode::UNPROCESSABLE_ENTITY, pages::plan_form(None, &fields, &errors, currency(&app))).into_response(),
        Ok(plan) => {
            let outcome = app.db().save_manual(None, &plan).map(|_| ());
            saved(&app, outcome)
        }
    }
}

async fn edit_plan(State(app): Shared, Path(id): Path<i64>) -> Response {
    let plan = app.db().plan(id);
    match plan {
        Ok(Some(plan)) => {
            let fields = pages::fields_of(&plan, &app.tz, Timestamp::now());
            pages::plan_form(Some(&plan), &fields, &[], currency(&app)).into_response()
        }
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => failed(e),
    }
}

async fn save_plan(State(app): Shared, Path(id): Path<i64>, Form(fields): Form<Fields>) -> Response {
    let found = app.db().plan(id);
    let plan = match found {
        Ok(Some(plan)) => plan,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => return failed(e),
    };
    let result = if plan.provider == Provider::Manual {
        forms::parse_manual(&fields, &app.tz).map(|p| app.db().save_manual(Some(id), &p).map(|_| ()))
    } else {
        forms::parse_renewal(&fields).map(|(name, date, cycle, price)| {
            let db = app.db();
            db.set_renewal(id, &name, date, cycle).and_then(|()| db.set_price(id, price))
        })
    };
    match result {
        Err(errors) => (StatusCode::UNPROCESSABLE_ENTITY, pages::plan_form(Some(&plan), &fields, &errors, currency(&app))).into_response(),
        Ok(outcome) => saved(&app, outcome),
    }
}

async fn delete_plan(State(app): Shared, Path(id): Path<i64>) -> Response {
    let outcome = app.db().delete(id);
    saved(&app, outcome)
}

async fn settings_page(State(app): Shared, Query(asked): Query<Fields>) -> Html {
    let notice = if asked.contains_key("saved") {
        Some(pages::Notice::Saved)
    } else if asked.contains_key("sent") {
        Some(pages::Notice::Sent)
    } else {
        asked.get("autostart_failed").map(|why| pages::Notice::AutostartFailed(why.clone()))
    };
    let settings = Settings::load(&app.db());
    pages::settings_page(&settings, autostart::enabled(), notice)
}

async fn save_settings(State(app): Shared, Form(fields): Form<Fields>) -> Response {
    let saved = settings::parse(&fields).save(&app.db());
    if let Err(e) = saved {
        return failed(e);
    }
    app.changed();
    // Only touches the registry when the switch really changed.
    let wanted = fields.contains_key("autostart");
    if wanted != autostart::enabled()
        && let Err(why) = autostart::set(wanted)
    {
        let query: String = form_urlencoded_one("autostart_failed", &why);
        return Redirect::to(&format!("/settings?{query}")).into_response();
    }
    Redirect::to("/settings?saved").into_response()
}

fn form_urlencoded_one(key: &str, value: &str) -> String {
    let encoded: String = value.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    format!("{key}={encoded}")
}

async fn send_sample(State(app): Shared) -> Redirect {
    app.send(vec![alerts::sample()]);
    Redirect::to("/settings?sent")
}

/// Answers first, then ends the program, so the tab shows that it stopped.
async fn quit() -> Html {
    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        std::process::exit(0);
    });
    pages::stopped()
}

fn saved(app: &App, outcome: crate::db::Result<()>) -> Response {
    match outcome {
        Ok(()) => {
            app.changed();
            Redirect::to("/").into_response()
        }
        Err(e) => failed(e),
    }
}

fn failed(e: impl std::fmt::Display) -> Response {
    eprintln!("সমস্যা: {e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "সেভ করা যায়নি। আবার চেষ্টা করো।").into_response()
}

async fn asset(Path(file): Path<String>) -> Response {
    const FONT: (&str, &str) = ("font/woff2", "max-age=31536000, immutable");
    let ((kind, cache), bytes): ((&str, &str), &'static [u8]) = match file.as_str() {
        "app.css" => (("text/css; charset=utf-8", "no-cache"), include_bytes!("../../static/app.css")),
        "app.js" => (("text/javascript; charset=utf-8", "no-cache"), include_bytes!("../../static/app.js")),
        "icon.svg" => (("image/svg+xml", "no-cache"), include_bytes!("../../static/icon.svg")),
        "fonts/anek-bangla-bengali.woff2" => (FONT, include_bytes!("../../static/fonts/anek-bangla-bengali.woff2")),
        "fonts/anek-bangla-latin.woff2" => (FONT, include_bytes!("../../static/fonts/anek-bangla-latin.woff2")),
        _ => match file.strip_prefix("logos/").and_then(brand::logo_file) {
            Some(bytes) => (("image/svg+xml", "max-age=86400"), bytes),
            None => return StatusCode::NOT_FOUND.into_response(),
        },
    };
    ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, cache)], bytes).into_response()
}
