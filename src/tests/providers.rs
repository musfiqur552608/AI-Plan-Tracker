use crate::model::{FetchError, LimitWindow, WindowKind};
use crate::providers::{antigravity, can_reach, claude, codex, true_cause};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use jiff::Timestamp;

const CLAUDE: &str = include_str!("../../tests/fixtures/claude_usage.jsonl");
const CODEX: &str = include_str!("../../tests/fixtures/codex_rate_limits.json");
const ANTIGRAVITY: &str = include_str!("../../tests/fixtures/antigravity_usage.json");

fn ts(s: &str) -> Timestamp {
    s.parse().unwrap()
}

#[test]
fn claude_used_percent_becomes_remaining_percent() {
    let r = claude::parse_usage(CLAUDE).unwrap();
    let five = r.windows.iter().find(|w| w.kind == WindowKind::FiveHour).unwrap();
    assert_eq!((five.remaining, five.resets_at), (87.0, Some(ts("2026-12-17T19:40:00Z"))));
    let week = r.windows.iter().find(|w| w.kind == WindowKind::Weekly && w.group.is_empty()).unwrap();
    assert_eq!(week.remaining, 97.0);
}

#[test]
fn claude_model_specific_week_gets_its_own_group() {
    let r = claude::parse_usage(CLAUDE).unwrap();
    let opus = r.windows.iter().find(|w| w.group == "Opus").unwrap();
    assert_eq!((opus.kind, opus.remaining), (WindowKind::Weekly, 60.0));
}

#[test]
fn claude_without_limits_is_throttled_not_zero() {
    let line = r#"{"type":"assistant","usage_report":{"session":{},"rate_limits":null}}"#;
    assert_eq!(claude::parse_usage(line), Err(FetchError::Throttled));
}

#[test]
fn claude_output_with_no_usage_report_is_unexpected() {
    let got = claude::parse_usage(r#"{"type":"result","subtype":"success"}"#);
    assert!(matches!(got, Err(FetchError::Unexpected(_))), "{got:?}");
}

#[test]
fn claude_auth_gives_tier_or_asks_for_sign_in() {
    let pro = claude::Signed { tier: Some("Pro".into()), email: None };
    assert_eq!(claude::parse_auth(r#"{"loggedIn":true,"subscriptionType":"pro"}"#), Ok(pro));
    assert_eq!(claude::parse_auth(r#"{"loggedIn":false}"#), Err(FetchError::SignInNeeded));
}

#[test]
fn claude_auth_gives_the_email() {
    let json = r#"{"loggedIn":true,"authMethod":"claude.ai","email":"me@example.com","subscriptionType":"max"}"#;
    assert_eq!(claude::parse_auth(json).map(|s| s.email), Ok(Some("me@example.com".into())));
}

#[test]
fn codex_account_gives_the_email() {
    let read = serde_json::json!({"account": {"type": "chatgpt", "email": "me@example.com", "planType": "plus"}, "requiresOpenaiAuth": true});
    assert_eq!(codex::account_email(&read).as_deref(), Some("me@example.com"));
    assert_eq!(codex::account_email(&serde_json::json!({"account": null})), None);
}

#[test]
fn antigravity_in_a_folder_keeps_its_own_login() {
    let folder = std::path::Path::new(r"E:	rackerdataprofilesantigravity-1");
    let env = antigravity::env(Some(folder));
    assert!(env.contains(&("USERPROFILE", folder.display().to_string())), "{env:?}");
    assert!(env.contains(&("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "true".into())), "the PC's own login stays in Credential Manager");
    assert_eq!(antigravity::env(None), [("AGY_CLI_DISABLE_AUTO_UPDATE", "true".to_string())]);
}

/// The account part of the `.claude.json` that Claude Code keeps, cut down to what is read.
fn claude_account(created: &str) -> String {
    format!(r#"{{"numStartups":3,"oauthAccount":{{"billingType":"google_play_subscription","subscriptionCreatedAt":{created},"profileFetchedAt":1797518864688}}}}"#)
}

#[test]
fn claude_account_gives_the_next_monthly_renewal() {
    let account = claude_account(r#""2026-11-27T08:09:20.510031Z""#);
    let got = claude::renewal_from_account(&account, Some("Pro"), ts("2026-12-18T00:00:00Z")).unwrap();
    assert_eq!(got.at, ts("2026-12-27T08:09:20.510031Z"));
    assert_eq!(got.checked_at, Some(Timestamp::from_millisecond(1_797_518_864_688).unwrap()));
}

#[test]
fn claude_renewal_already_charged_today_moves_a_month_on() {
    let account = claude_account(r#""2026-11-27T08:09:20Z""#);
    let got = claude::renewal_from_account(&account, Some("Pro"), ts("2026-12-27T09:00:00Z")).unwrap();
    assert_eq!(got.at, ts("2027-01-27T08:09:20Z"));
}

#[test]
fn claude_renewal_on_the_31st_survives_a_short_month() {
    let account = claude_account(r#""2027-01-31T10:00:00Z""#);
    let renews = |now| claude::renewal_from_account(&account, Some("Max"), ts(now)).unwrap().at;
    assert_eq!(renews("2027-02-10T00:00:00Z"), ts("2027-02-28T10:00:00Z"));
    assert_eq!(renews("2027-03-05T00:00:00Z"), ts("2027-03-31T10:00:00Z"));
}

#[test]
fn claude_account_without_a_paid_plan_gives_no_renewal() {
    let now = ts("2026-12-18T00:00:00Z");
    let old = claude_account(r#""2026-11-27T08:09:20Z""#);
    assert!(claude::renewal_from_account(&old, None, now).is_none(), "no plan");
    assert!(claude::renewal_from_account(&old, Some("Free"), now).is_none(), "free plan");
    assert!(claude::renewal_from_account(&claude_account("null"), Some("Pro"), now).is_none(), "no date");
    assert!(claude::renewal_from_account("{}", Some("Pro"), now).is_none(), "no account");
    assert!(claude::renewal_from_account("not json", Some("Pro"), now).is_none(), "broken file");
}

#[test]
fn codex_reads_both_windows_and_the_plan() {
    let r = codex::parse_rate_limits(&serde_json::from_str(CODEX).unwrap()).unwrap();
    assert_eq!(r.tier.as_deref(), Some("Plus"));
    let got: Vec<_> = r.windows.iter().map(|w| (w.group.as_str(), w.kind, w.remaining)).collect();
    assert_eq!(got, [("", WindowKind::FiveHour, 100.0), ("", WindowKind::Weekly, 0.0)]);
    assert_eq!(r.windows[1].resets_at, Some(Timestamp::from_second(1797666983).unwrap()));
}

#[test]
fn codex_weekly_only_plan_has_no_invented_five_hour_window() {
    let v = serde_json::json!({"rateLimits":{"limitId":"codex","primary":null,"secondary":{"usedPercent":25,"windowDurationMins":10080,"resetsAt":1797666983},"planType":"free"}});
    let r = codex::parse_rate_limits(&v).unwrap();
    assert_eq!(r.windows.len(), 1);
    assert_eq!((r.windows[0].kind, r.windows[0].remaining), (WindowKind::Weekly, 75.0));
}

#[test]
fn codex_subscription_dates_come_from_the_id_token_claims() {
    let claims = r#"{"https://api.openai.com/auth":{"chatgpt_subscription_active_until":"2026-12-17T16:40:22+00:00","chatgpt_subscription_last_checked":"2026-12-07T12:51:32.458634+00:00"}}"#;
    let jwt = format!("h.{}.s", BASE64_URL_SAFE_NO_PAD.encode(claims));
    let s = codex::subscription_from_id_token(&jwt).unwrap();
    assert_eq!(s.active_until, ts("2026-12-17T16:40:22Z"));
    assert_eq!(s.checked_at, Some(ts("2026-12-07T12:51:32.458634Z")));
}

#[test]
fn codex_free_account_has_no_subscription_date() {
    let jwt = format!("h.{}.s", BASE64_URL_SAFE_NO_PAD.encode(r#"{"https://api.openai.com/auth":{"chatgpt_plan_type":"free"}}"#));
    assert_eq!(codex::subscription_from_id_token(&jwt), None);
}

#[test]
fn antigravity_keeps_model_families_apart() {
    let r = antigravity::parse_usage(ANTIGRAVITY).unwrap();
    let got: Vec<_> = r.windows.iter().map(|w| (w.group.as_str(), w.kind, w.remaining.round())).collect();
    assert_eq!(
        got,
        [
            ("Gemini Models", WindowKind::Weekly, 86.0),
            ("Gemini Models", WindowKind::FiveHour, 100.0),
            ("Claude and GPT models", WindowKind::Weekly, 95.0),
        ],
        "the bucket with no remaining_fraction must be left out, not shown as 0 or 100"
    );
}

#[test]
fn antigravity_reads_the_answer_this_pc_really_gave() {
    let real = r#"{"status":"SUCCESS","response":"Gemini Models\tWeekly Limit Remaining\t100%\t2026-12-24T19:41:17Z\n",
        "command":{"name":"usage","data":{"description":"Within each group, models share a weekly limit.","groups":[
        {"name":"Gemini Models","description":"","buckets":[{"id":"gemini-weekly","name":"Weekly Limit Remaining",
        "window":"weekly","remaining_fraction":1,"reset_time":"2026-12-24T19:41:17Z"}]}]}}}"#;
    let windows = antigravity::parse_usage(real).unwrap().windows;
    assert_eq!(windows, [LimitWindow::percent("Gemini Models", WindowKind::Weekly, 100.0, Some(ts("2026-12-24T19:41:17Z")))]);
}

#[test]
fn antigravity_signed_out_message_asks_for_sign_in() {
    let real = "Error: Please sign in to view account usage. Launch the CLI without arguments to sign in.";
    assert_eq!(antigravity::classify_failure(real), FetchError::SignInNeeded);
    assert_eq!(antigravity::classify_failure("You are not logged into Antigravity"), FetchError::SignInNeeded);
    assert_eq!(antigravity::classify_failure("dial tcp: lookup x: no such host"), FetchError::Offline);
}

#[test]
fn without_internet_the_service_is_not_blamed() {
    assert_eq!(true_cause(FetchError::Throttled, false), FetchError::Offline);
    assert_eq!(true_cause(FetchError::Unexpected("x".into()), false), FetchError::Offline);
    assert_eq!(true_cause(FetchError::Throttled, true), FetchError::Throttled);
    assert_eq!(true_cause(FetchError::SignInNeeded, false), FetchError::SignInNeeded, "known without the internet");
    assert_eq!(true_cause(FetchError::NotInstalled, false), FetchError::NotInstalled, "known without the internet");
}

#[tokio::test]
async fn a_server_is_reachable_only_while_it_listens() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    assert!(can_reach("127.0.0.1", port).await);
    drop(listener);
    assert!(!can_reach("127.0.0.1", port).await);
}

