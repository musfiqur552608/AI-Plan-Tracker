//! Gemini through Antigravity: runs the official `agy usage --json`.

use super::{Session, process};
use crate::{
    login::Step,
    model::{FetchError, LimitWindow, Provider, Reading, WindowKind},
    tools,
};
use jiff::Timestamp;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{path::{Path, PathBuf}, process::Stdio, time::Duration};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const TIMEOUT: Duration = Duration::from_secs(90);
const NO_UPDATES: (&str, &str) = ("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
const HELLO: i64 = 1;
const ASKED: i64 = 2;

#[derive(Deserialize)]
struct Report {
    command: Option<CommandResult>,
}

#[derive(Deserialize)]
struct CommandResult {
    data: Summary,
}

#[derive(Deserialize)]
struct Summary {
    #[serde(default)]
    groups: Vec<Group>,
}

#[derive(Deserialize)]
struct Group {
    #[serde(alias = "display_name", default)]
    name: String,
    #[serde(default)]
    buckets: Vec<Bucket>,
}

#[derive(Deserialize)]
struct Bucket {
    #[serde(default)]
    window: String,
    remaining_fraction: Option<f64>,
    reset_time: Option<String>,
}

pub fn find() -> Option<PathBuf> {
    on_this_pc().or_else(|| tools::installed(Provider::Antigravity))
}

fn on_this_pc() -> Option<PathBuf> {
    let home = process::home();
    process::on_path("agy.exe").or_else(|| {
        [r".gemini\bin\agy.exe", r"AppData\Local\agy\bin\agy.exe"]
            .into_iter()
            .map(|p| home.join(p))
            .find(|p| p.is_file())
    })
}

pub async fn fetch() -> Result<Reading, FetchError> {
    let exe = find().ok_or(FetchError::NotInstalled)?;
    let out = process::run(&exe, &["usage", "--json"], &[NO_UPDATES], TIMEOUT).await?;
    if !out.success {
        return Err(classify_failure(&format!("{}\n{}", out.stdout, out.stderr)));
    }
    parse_usage(&out.stdout)
}

/// Asks Antigravity's own agent protocol to sign in. It opens Google's page by itself.
/// The login is shared with any Antigravity on this PC; it keeps only one.
pub async fn login(exe: &Path, session: &mut Session<'_>) -> Result<(), String> {
    (session.report)(Step::Browser { link: None, takes_code: false, code_refused: false });
    let agreed = talk(exe, "authenticate", json!({"methodId": "oauth-personal"})).await;
    if agreed == Some(true) { Ok(()) } else { Err("Google-এর login শেষ হয়নি। আবার চেষ্টা করো।".into()) }
}

pub async fn logout() {
    let Some(exe) = find() else { return };
    let _ = tokio::time::timeout(TIMEOUT, talk(&exe, "logout", json!({}))).await;
}

async fn talk(exe: &Path, method: &str, params: Value) -> Option<bool> {
    let mut command = process::hidden(exe);
    command.arg("acp").envs([NO_UPDATES]);
    let spawned = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let mut child = spawned.ok()?;
    let mut stdin = child.stdin.take()?;
    let mut lines = BufReader::new(child.stdout.take()?).lines();
    let client = json!({"name": "plan-tracker", "version": env!("CARGO_PKG_VERSION")});
    let hello = json!({"protocolVersion": 1, "clientCapabilities": {}, "clientInfo": client});
    for (id, method, params) in [(HELLO, "initialize", hello), (ASKED, method, params)] {
        let message = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        stdin.write_all(format!("{message}\n").as_bytes()).await.ok()?;
    }
    let answer = loop {
        let message = serde_json::from_str(&lines.next_line().await.ok()??).unwrap_or_default();
        if let Some(answer) = login_result(&message) {
            break answer;
        }
    };
    drop(stdin);
    let _ = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
    Some(answer)
}

pub fn login_result(message: &Value) -> Option<bool> {
    (message["id"] == ASKED && message.get("method").is_none()).then(|| message.get("error").is_none())
}

pub fn parse_usage(json: &str) -> Result<Reading, FetchError> {
    let report: Report = serde_json::from_str(json)
        .map_err(|_| FetchError::Unexpected("agy-এর উত্তরের গঠন বদলে গেছে".into()))?;
    let groups = report.command.map(|c| c.data.groups).unwrap_or_default();
    let windows: Vec<_> = groups
        .iter()
        .flat_map(|g| g.buckets.iter().map(move |b| (g, b)))
        .filter_map(|(g, b)| {
            let kind = match b.window.to_lowercase().as_str() {
                "5h" | "session" | "five_hour" | "five-hour" => WindowKind::FiveHour,
                "daily" => WindowKind::Daily,
                "weekly" => WindowKind::Weekly,
                "monthly" => WindowKind::Monthly,
                _ => WindowKind::Other,
            };
            let resets_at = b.reset_time.as_deref().and_then(|t| t.parse::<Timestamp>().ok());
            Some(LimitWindow::percent(&g.name, kind, b.remaining_fraction? * 100.0, resets_at))
        })
        .collect();
    if windows.is_empty() {
        return Err(FetchError::Unexpected("agy কোনো quota পাঠায়নি".into()));
    }
    Ok(Reading { windows, ..Reading::default() })
}

pub fn classify_failure(output: &str) -> FetchError {
    let text = output.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| text.contains(n));
    if has(&["sign in", "not logged in", "authentication required"]) {
        FetchError::SignInNeeded
    } else if has(&["no such host", "dial tcp", "network is unreachable"]) {
        FetchError::Offline
    } else if has(&["429", "rate limit"]) {
        FetchError::Throttled
    } else {
        FetchError::Unexpected("agy usage ব্যর্থ হয়েছে".into())
    }
}
