//! A private page, on this PC only, showing how much is left of each AI plan.

mod alerts;
mod app;
mod autostart;
mod brand;
mod calendar;
mod db;
mod fmt;
mod forecast;
mod login;
mod model;
mod order;
mod net;
mod providers;
mod renewal;
mod schedule;
mod settings;
mod speedtest;
mod stats;
mod toast;
#[cfg(test)]
mod tests;
mod tools;
mod view;
mod web;

use model::Provider;
use std::{net::Ipv4Addr, path::PathBuf};

const PORT: u16 = 4780;
const USAGE: &str = "plan-tracker [check] [--no-open] [--autostart] [--port N]";

/// In the folder the program is started from, so the whole tracker stays in one place.
pub fn data_dir() -> PathBuf {
    std::env::current_dir().unwrap_or_default().join("data")
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "check") {
        return check().await;
    }
    let at_sign_in = args.iter().any(|a| a == autostart::FLAG);
    if at_sign_in {
        autostart::settle();
    }
    let open_pages = !at_sign_in && !args.iter().any(|a| a == "--no-open");
    let port = match args.iter().position(|a| a == "--port").map(|at| args.get(at + 1).map(|n| n.parse())) {
        None => PORT,
        Some(Some(Ok(port))) => port,
        Some(_) => return eprintln!("{USAGE}"),
    };
    let url = format!("http://127.0.0.1:{port}");
    let show = || {
        if open_pages {
            providers::process::open_page(&url);
        }
    };

    let Ok(listener) = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await else {
        println!("ট্র্যাকার আগে থেকেই চালু আছে: {url}");
        return show();
    };
    let folder = std::fs::create_dir_all(data_dir()).map_err(|e| e.to_string());
    let opened = folder.and_then(|()| db::Db::open(&data_dir().join("tracker.db")).map_err(|e| e.to_string()));
    let db = match opened {
        Ok(db) => db,
        Err(e) => {
            eprintln!("data ফোল্ডারের ডাটাবেস খোলা যায়নি: {e}");
            std::process::exit(1);
        }
    };

    providers::profile::settle(&db);
    toast::register();
    let app = app::App::new(db, port);
    let background = app.clone();
    tokio::spawn(async move {
        background.add_installed_services().await;
        background.keep_updated().await;
    });
    tokio::spawn(app.clone().hourly());
    println!("চালু হয়েছে: {url}\nবন্ধ করতে এই window বন্ধ করো।");
    show();
    if let Err(e) = axum::serve(listener, web::router(app)).await {
        eprintln!("সার্ভার থেমে গেছে: {e}");
    }
}

/// `plan-tracker check`: prints what every provider answers right now.
async fn check() {
    for provider in Provider::AUTOMATIC {
        println!("{}", provider.default_name());
        match providers::fetch(provider, None).await {
            Err(e) => println!("  {}: {e:?}", e.code()),
            Ok(r) => {
                println!("  tier {:?}, renews {:?}", r.tier, r.renews_at);
                for w in &r.windows {
                    let (kind, left) = (w.kind.as_str(), w.remaining_pct());
                    println!("  {:<24} {kind:<10} {left:>5.1}% left, resets {:?}", w.group, w.resets_at);
                }
            }
        }
    }
}
