//! ChatGPT / Codex: talks to the Codex program bundled with the ChatGPT app over
//! its documented `app-server` protocol. The only thing read from the login file
//! is the subscription date; no token is stored or sent anywhere.

use super::process;
use super::Session;
use crate::{
    login::Step,
    model::{FetchError, LimitWindow, Provider, Reading, WindowKind},
    tools,
};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use jiff::Timestamp;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::{Path, PathBuf}, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout},
    sync::Mutex,
};

const TIMEOUT: Duration = Duration::from_secs(40);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Limits {
    rate_limits: Option<Snapshot>,
    rate_limits_by_limit_id: Option<BTreeMap<String, Snapshot>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    limit_id: Option<String>,
    limit_name: Option<String>,
    primary: Option<Window>,
    secondary: Option<Window>,
    plan_type: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Window {
    used_percent: f64,
    window_duration_mins: Option<i64>,
    resets_at: Option<i64>,
}

#[derive(Debug, PartialEq)]
pub struct Subscription {
    pub active_until: Timestamp,
    pub checked_at: Option<Timestamp>,
}

/// Asking Windows where the Store app lives takes about a second, so the answer is kept.
/// The folder name changes with every app update; the old file is gone then, and it asks again.
pub async fn find() -> Option<PathBuf> {
    static KNOWN: Mutex<Option<PathBuf>> = Mutex::const_new(None);
    let mut known = KNOWN.lock().await;
    if !known.as_ref().is_some_and(|exe| exe.is_file()) {
        *known = look_up().await.or_else(|| tools::installed(Provider::Codex));
    }
    known.clone()
}

async fn look_up() -> Option<PathBuf> {
    if let Some(exe) = process::on_path("codex.exe") {
        return Some(exe);
    }
    let powershell = process::on_path("powershell.exe")?;
    let script = "(Get-AppxPackage -Name 'OpenAI.Codex').InstallLocation";
    let out = process::run(&powershell, &["-NoProfile", "-Command", script], &[], TIMEOUT).await.ok()?;
    let root = out.stdout.lines().map(str::trim).find(|l| !l.is_empty())?;
    let exe = PathBuf::from(root).join(r"app\resources\codex.exe");
    exe.is_file().then_some(exe)
}

/// One account's numbers: the one whose login is in `folder`, or else the ChatGPT app's own.
pub async fn fetch(folder: Option<&Path>) -> Result<Reading, FetchError> {
    let exe = find().await.ok_or(FetchError::NotInstalled)?;
    let (limits, email) = tokio::time::timeout(TIMEOUT, read_limits(&exe, folder))
        .await
        .map_err(|_| FetchError::Unexpected("Codex সময়মতো উত্তর দেয়নি".into()))??;
    let mut reading = parse_rate_limits(&limits)?;
    reading.account = email;
    if let Some(sub) = read_subscription(folder) {
        reading.renews_at = Some(sub.active_until);
        reading.renew_checked_at = sub.checked_at;
    }
    Ok(reading)
}

/// The limits, and the email of the account they belong to.
pub async fn read_limits(exe: &Path, profile: Option<&Path>) -> Result<(Value, Option<String>), FetchError> {
    let mut server = Server::start(exe, profile).await?;
    let account = server.ask("account/read", json!({"refreshToken": false})).await?;
    if account["account"].is_null() {
        return Err(FetchError::SignInNeeded);
    }
    Ok((server.ask("account/rateLimits/read", Value::Null).await?, account_email(&account)))
}

pub fn account_email(read: &Value) -> Option<String> {
    read["account"]["email"].as_str().map(str::to_string)
}

/// Runs the official login: opens ChatGPT's page and waits until the user has agreed there.
pub async fn login(exe: &Path, folder: &Path, session: &mut Session<'_>) -> Result<(), String> {
    let failed = || String::from("ChatGPT-এর login শেষ হয়নি। আবার চেষ্টা করো।");
    std::fs::create_dir_all(folder).map_err(|_| failed())?;
    let mut server = Server::start(exe, Some(folder)).await.map_err(|_| failed())?;
    let started = server.ask("account/login/start", json!({"type": "chatgpt"})).await.map_err(|_| failed())?;
    let (Some(id), Some(link)) = (started["loginId"].as_str(), started["authUrl"].as_str()) else {
        return Err(failed());
    };
    process::open_page(link);
    (session.report)(Step::Browser { link: Some(link.into()), takes_code: false, code_refused: false });
    let agreed = loop {
        let Ok(Some(line)) = server.lines.next_line().await else { return Err(failed()) };
        let message = serde_json::from_str(&line).unwrap_or_default();
        if let Some(agreed) = login_result(&message, id) {
            break agreed;
        }
    };
    server.close().await;
    if agreed { Ok(()) } else { Err(failed()) }
}

/// Whether this message ends our login, and how.
pub fn login_result(message: &Value, id: &str) -> Option<bool> {
    let ours = message["method"] == "account/login/completed" && message["params"]["loginId"] == id;
    ours.then(|| message["params"]["success"] == true)
}

pub async fn logout(folder: &Path) {
    let Some(exe) = find().await else { return };
    let leave = async {
        let mut server = Server::start(&exe, Some(folder)).await?;
        server.ask("account/logout", Value::Null).await?;
        server.close().await;
        Ok::<_, FetchError>(())
    };
    let _ = tokio::time::timeout(TIMEOUT, leave).await;
}

/// One conversation with the Codex program. It ends when this is dropped.
struct Server {
    child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
    asked: i64,
}

impl Server {
    async fn start(exe: &Path, profile: Option<&Path>) -> Result<Server, FetchError> {
        let mut command = process::hidden(exe);
        // The downloaded program is only the server; the one in the ChatGPT app has to be told.
        if exe.file_stem().is_some_and(|name| name == "codex") {
            command.arg("app-server");
        }
        if let Some(dir) = profile {
            command.env("CODEX_HOME", dir);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| process::spawn_error(exe, &e))?;
        let stdin = child.stdin.take().expect("stdin is piped");
        let lines = BufReader::new(child.stdout.take().expect("stdout is piped")).lines();
        let mut server = Server { child, stdin, lines, asked: 0 };
        let client = json!({"name": "plan_tracker", "title": "Plan Tracker", "version": env!("CARGO_PKG_VERSION")});
        server.ask("initialize", json!({"clientInfo": client})).await?;
        server.send(json!({"method": "initialized"})).await?;
        Ok(server)
    }

    async fn send(&mut self, message: Value) -> Result<(), FetchError> {
        self.stdin.write_all(format!("{message}\n").as_bytes()).await.map_err(|_| closed())
    }

    async fn ask(&mut self, method: &str, params: Value) -> Result<Value, FetchError> {
        self.asked += 1;
        let id = self.asked;
        let mut question = json!({"id": id, "method": method});
        if !params.is_null() {
            question["params"] = params;
        }
        self.send(question).await?;
        reply(&mut self.lines, id).await
    }

    /// Lets the program finish writing its files before it ends.
    async fn close(self) {
        let Server { mut child, stdin, .. } = self;
        drop(stdin);
        let _ = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
    }
}

async fn reply<R: tokio::io::AsyncBufRead + Unpin>(
    lines: &mut tokio::io::Lines<R>,
    id: i64,
) -> Result<Value, FetchError> {
    while let Some(line) = lines.next_line().await.map_err(|_| closed())? {
        // Notifications arrive in between; skip everything that is not our answer.
        let Ok(mut message) = serde_json::from_str::<Value>(&line) else { continue };
        if message["id"] != id || message.get("method").is_some() {
            continue;
        }
        if let Some(error) = message.get("error") {
            let text = error["message"].as_str().unwrap_or("অজানা সমস্যা");
            return Err(FetchError::Unexpected(format!("Codex তথ্য দিতে পারেনি ({text})")));
        }
        return Ok(message["result"].take());
    }
    Err(closed())
}

fn closed() -> FetchError {
    FetchError::Unexpected("Codex উত্তর না দিয়ে বন্ধ হয়ে গেছে".into())
}

pub fn parse_rate_limits(result: &Value) -> Result<Reading, FetchError> {
    let limits = Limits::deserialize(result)
        .map_err(|_| FetchError::Unexpected("Codex-এর উত্তরের গঠন বদলে গেছে".into()))?;
    let snapshots: Vec<Snapshot> = match limits.rate_limits_by_limit_id {
        Some(by_id) if !by_id.is_empty() => by_id.into_values().collect(),
        _ => limits.rate_limits.into_iter().collect(),
    };
    let mut reading = Reading::default();
    for s in snapshots {
        let id = s.limit_id.unwrap_or_default();
        let group = if id == "codex" { String::new() } else { s.limit_name.unwrap_or(id) };
        reading.tier = reading.tier.or(s.plan_type.map(|p| super::title_case(&p)));
        for w in [s.primary, s.secondary].into_iter().flatten() {
            let kind = w.window_duration_mins.map_or(WindowKind::Other, WindowKind::from_minutes);
            let resets_at = w.resets_at.and_then(|s| Timestamp::from_second(s).ok());
            reading.windows.push(LimitWindow::percent(&group, kind, 100.0 - w.used_percent, resets_at));
        }
    }
    if reading.windows.is_empty() {
        return Err(FetchError::Unexpected("Codex কোনো limit পাঠায়নি".into()));
    }
    Ok(reading)
}

fn read_subscription(folder: Option<&Path>) -> Option<Subscription> {
    let dir = folder
        .map(Path::to_path_buf)
        .or_else(|| std::env::var_os("CODEX_HOME").map(PathBuf::from))
        .unwrap_or_else(|| process::home().join(".codex"));
    let auth: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("auth.json")).ok()?).ok()?;
    subscription_from_id_token(auth["tokens"]["id_token"].as_str()?)
}

pub fn subscription_from_id_token(jwt: &str) -> Option<Subscription> {
    let payload = BASE64_URL_SAFE_NO_PAD.decode(jwt.split('.').nth(1)?).ok()?;
    let claims: Value = serde_json::from_slice(&payload).ok()?;
    let auth = &claims["https://api.openai.com/auth"];
    let time = |key: &str| auth[key].as_str().and_then(|s| s.parse().ok());
    Some(Subscription {
        active_until: time("chatgpt_subscription_active_until")?,
        checked_at: time("chatgpt_subscription_last_checked"),
    })
}
