//! Claude: asks the official Claude Code for `/usage`. Claude Code signs in by
//! itself, so this program never reads or sends the Claude login token. The plan's
//! start date comes from the account details Claude Code keeps in `.claude.json`.

use super::{Session, process};
use crate::{
    login::Step,
    model::{FetchError, LimitWindow, Provider, Reading, WindowKind},
    tools,
};
use jiff::{Span, Timestamp, tz::TimeZone};
use serde::Deserialize;
use std::{path::{Path, PathBuf}, process::Stdio, time::Duration};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

const TIMEOUT: Duration = Duration::from_secs(60);
/// Tells Claude Code which folder its login lives in.
const PROFILE: &str = "CLAUDE_CONFIG_DIR";
const NO_UPDATES: (&str, &str) = ("DISABLE_AUTOUPDATER", "1");

#[derive(Deserialize)]
struct Line {
    usage_report: Option<UsageReport>,
}

#[derive(Deserialize)]
struct UsageReport {
    rate_limits: Option<RateLimits>,
}

#[derive(Deserialize)]
struct RateLimits {
    limits: Option<Vec<Limit>>,
}

#[derive(Deserialize)]
struct Limit {
    group: String,
    percent: f64,
    resets_at: Option<Timestamp>,
    scope: Option<Scope>,
}

#[derive(Deserialize)]
struct Scope {
    model: Option<Named>,
    surface: Option<Named>,
}

#[derive(Deserialize)]
struct Named {
    display_name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    oauth_account: Option<Account>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Account {
    subscription_created_at: Option<Timestamp>,
    /// When Claude Code last fetched these details from Anthropic, in milliseconds.
    profile_fetched_at: Option<i64>,
}

/// The plan's next renewal, worked out from the day it started.
#[derive(Debug, PartialEq)]
pub struct Renews {
    pub at: Timestamp,
    pub checked_at: Option<Timestamp>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Auth {
    logged_in: bool,
    subscription_type: Option<String>,
    email: Option<String>,
}

/// Who is signed in, as Claude Code says it.
#[derive(Debug, PartialEq)]
pub struct Signed {
    pub tier: Option<String>,
    pub email: Option<String>,
}

pub fn find() -> Option<PathBuf> {
    on_this_pc().or_else(|| tools::installed(Provider::Claude))
}

fn on_this_pc() -> Option<PathBuf> {
    process::on_path("claude.exe")
        .or_else(|| {
            // The npm install only puts a .cmd launcher on PATH; use the program behind it.
            let shim = process::on_path("claude.cmd")?;
            let exe = shim.parent()?.join(r"node_modules\@anthropic-ai\claude-code\bin\claude.exe");
            exe.is_file().then_some(exe)
        })
        .or_else(|| {
            let exe = process::home().join(r".local\bin\claude.exe");
            exe.is_file().then_some(exe)
        })
}

/// One account's numbers: the one whose login is in `folder`, or else the PC's own Claude Code's.
pub async fn fetch(folder: Option<&Path>) -> Result<Reading, FetchError> {
    let exe = find().ok_or(FetchError::NotInstalled)?;
    let profile = folder.map(|dir| dir.to_string_lossy().into_owned());
    let env: Vec<_> = profile.iter().map(|dir| (PROFILE, dir.as_str())).chain([NO_UPDATES]).collect();
    let auth = process::run(&exe, &["auth", "status", "--json"], &env, TIMEOUT).await?;
    let Signed { tier, email } = parse_auth(&auth.stdout)?;
    let args = [
        "-p", "/usage",
        "--no-session-persistence",
        "--output-format", "stream-json",
        "--verbose",
        // Skips the user's hooks, plugins and MCP servers, which this call does not need.
        "--setting-sources", "local",
        "--strict-mcp-config",
    ];
    let usage = process::run(&exe, &args, &env, TIMEOUT).await?;
    let mut reading = parse_usage(&usage.stdout)?;
    let config_dir = folder.map_or_else(process::home, Path::to_path_buf);
    let config = std::fs::read_to_string(config_dir.join(".claude.json")).unwrap_or_default();
    if let Some(renews) = renewal_from_account(&config, tier.as_deref(), Timestamp::now()) {
        reading.renews_at = Some(renews.at);
        reading.renew_checked_at = renews.checked_at;
    }
    Ok(Reading { tier, account: email, ..reading })
}

/// A paid plan renews every month on the day and hour it started. Claude Code does not
/// say whether the plan is yearly, so a yearly plan needs its date typed in once.
pub fn renewal_from_account(config: &str, tier: Option<&str>, now: Timestamp) -> Option<Renews> {
    if tier.is_none_or(|t| t.eq_ignore_ascii_case("free")) {
        return None;
    }
    let account = serde_json::from_str::<Config>(config).ok()?.oauth_account?;
    let started = account.subscription_created_at?.to_zoned_datetime(TimeZone::UTC);
    // Each step counts from the start, so a plan begun on the 31st comes back to it after February.
    let at = (1..=1200)
        .filter_map(|months| started.checked_add(Span::new().months(months)).ok())
        .map(|renewal| renewal.timestamp())
        .find(|at| *at > now)?;
    let checked_at = account.profile_fetched_at.and_then(|ms| Timestamp::from_millisecond(ms).ok());
    Some(Renews { at, checked_at })
}

/// Runs the official login. It opens Claude's page in the browser by itself and finishes
/// when the user has agreed there; some browsers show a code to paste here instead.
pub async fn login(exe: &Path, folder: &Path, session: &mut Session<'_>) -> Result<(), String> {
    let failed = || String::from("Claude-এর login শেষ হয়নি। আবার চেষ্টা করো।");
    std::fs::create_dir_all(folder).map_err(|_| failed())?;
    let mut command = process::hidden(exe);
    command.args(["auth", "login", "--claudeai"]).env(PROFILE, folder).envs([NO_UPDATES]);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| failed())?;
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let mut complaints = BufReader::new(child.stderr.take().expect("stderr is piped")).lines();
    let (mut seen, mut buffer, mut link) = (String::new(), [0; 1024], None);
    let waiting = |link: &Option<String>, code_refused| Step::Browser { link: link.clone(), takes_code: true, code_refused };
    loop {
        tokio::select! {
            read = stdout.read(&mut buffer) => match read {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    seen.push_str(&String::from_utf8_lossy(&buffer[..n]));
                    if link.is_none() {
                        link = login_link(&seen);
                        if link.is_some() {
                            (session.report)(waiting(&link, false));
                        }
                    }
                }
            },
            Some(code) = session.codes.recv() => {
                stdin.write_all(format!("{code}\n").as_bytes()).await.map_err(|_| failed())?;
                (session.report)(waiting(&link, false));
            }
            Ok(Some(_)) = complaints.next_line() => (session.report)(waiting(&link, true)),
        }
    }
    let ended = child.wait().await.is_ok_and(|status| status.success());
    if ended { Ok(()) } else { Err(failed()) }
}

/// The address is only complete once something follows it.
pub fn login_link(output: &str) -> Option<String> {
    let link = &output[output.find("https://")?..];
    link.find(char::is_whitespace).map(|end| link[..end].to_string())
}

pub async fn logout(folder: &Path) {
    let Some(exe) = find() else { return };
    let dir = folder.to_string_lossy();
    let _ = process::run(&exe, &["auth", "logout"], &[(PROFILE, &*dir), NO_UPDATES], TIMEOUT).await;
}

pub fn parse_auth(json: &str) -> Result<Signed, FetchError> {
    let auth: Auth = serde_json::from_str(json)
        .map_err(|_| FetchError::Unexpected("Claude-এর login অবস্থা পড়া যায়নি".into()))?;
    if !auth.logged_in {
        return Err(FetchError::SignInNeeded);
    }
    Ok(Signed { tier: auth.subscription_type.map(|t| super::title_case(&t)), email: auth.email })
}

pub fn parse_usage(jsonl: &str) -> Result<Reading, FetchError> {
    let report = jsonl
        .lines()
        .filter_map(|l| serde_json::from_str::<Line>(l).ok())
        .find_map(|l| l.usage_report)
        .ok_or_else(|| FetchError::Unexpected("Claude Code usage রিপোর্ট দেয়নি। আপডেট লাগতে পারে।".into()))?;
    // Claude Code sends null here when its usage server refuses or rate-limits the request.
    let limits = report.rate_limits.and_then(|r| r.limits).ok_or(FetchError::Throttled)?;
    let windows = limits
        .into_iter()
        .map(|l| {
            let kind = match l.group.as_str() {
                "session" => WindowKind::FiveHour,
                "weekly" => WindowKind::Weekly,
                "monthly" => WindowKind::Monthly,
                _ => WindowKind::Other,
            };
            let group = l.scope.and_then(|s| s.model.or(s.surface)).map(|n| n.display_name).unwrap_or_default();
            LimitWindow::percent(&group, kind, 100.0 - l.percent, l.resets_at)
        })
        .collect();
    Ok(Reading { windows, ..Reading::default() })
}
