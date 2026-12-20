use crate::login::{Logins, Step};
use crate::model::Provider;
use crate::providers::{antigravity, claude, codex, profile};
use serde_json::json;

#[test]
fn claude_login_link_is_found_once_it_is_complete() {
    let start = "Opening browser to sign in…\nIf the browser didn't open, visit:\nhttps://claude.ai/oauth/auth";
    assert_eq!(claude::login_link(start), None);
    let all = format!("{start}orize?z-YK\nPaste code here if prompted > ");
    assert_eq!(claude::login_link(&all).as_deref(), Some("https://claude.ai/oauth/authorize?z-YK"));
}

#[test]
fn codex_login_result_belongs_to_our_login() {
    let done = |id: &str, success: bool| json!({"method": "account/login/completed",
        "params": {"loginId": id, "success": success, "error": if success { None } else { Some("denied") }}});
    assert_eq!(codex::login_result(&done("a", true), "a"), Some(true));
    assert_eq!(codex::login_result(&done("a", false), "a"), Some(false));
    assert_eq!(codex::login_result(&done("other", true), "a"), None);
    assert_eq!(codex::login_result(&json!({"method": "account/updated", "params": {}}), "a"), None);
}

#[test]
fn antigravity_login_answers_yes_or_no() {
    assert_eq!(antigravity::login_result(&json!({"id": 2, "result": {}})), Some(true));
    assert_eq!(antigravity::login_result(&json!({"id": 2, "error": {"code": -32000, "message": "x"}})), Some(false));
    assert_eq!(antigravity::login_result(&json!({"id": 1, "result": {}})), None);
    assert_eq!(antigravity::login_result(&json!({"method": "session/update"})), None);
}

#[tokio::test]
async fn a_login_runs_once_and_can_be_stopped() {
    let logins = Logins::default();
    let idle = || tokio::spawn(std::future::pending::<()>());
    let (first, _codes) = logins.begin(Provider::Claude).expect("free");
    let task = idle();
    logins.attach(Provider::Claude, first, task.abort_handle());
    assert!(logins.begin(Provider::Claude).is_none(), "already running");
    assert!(logins.begin(Provider::Codex).is_some(), "others are independent");

    assert!(logins.stop(Provider::Claude));
    assert!(task.await.unwrap_err().is_cancelled());
    assert_eq!(logins.step(Provider::Claude), None);
}

#[tokio::test]
async fn a_stopped_login_cannot_speak_for_the_next_one() {
    let logins = Logins::default();
    let (old, _) = logins.begin(Provider::Claude).unwrap();
    logins.stop(Provider::Claude);
    let (new, _) = logins.begin(Provider::Claude).unwrap();
    assert!(!logins.set(Provider::Claude, old, Step::Failed("old".into())));
    assert_eq!(logins.step(Provider::Claude), Some(Step::Starting));
    assert!(logins.set(Provider::Claude, new, Step::Failed("new".into())));
}

#[tokio::test]
async fn a_failed_login_shows_why_and_can_start_again() {
    let logins = Logins::default();
    let (run, _) = logins.begin(Provider::Codex).unwrap();
    logins.set(Provider::Codex, run, Step::Failed("সময় শেষ".into()));
    assert_eq!(logins.step(Provider::Codex), Some(Step::Failed("সময় শেষ".into())));
    assert!(logins.begin(Provider::Codex).is_some());
    assert_eq!(logins.step(Provider::Codex), Some(Step::Starting));
}

#[tokio::test]
async fn a_pasted_code_reaches_the_waiting_login() {
    let logins = Logins::default();
    let (_, mut codes) = logins.begin(Provider::Claude).unwrap();
    assert!(logins.send_code(Provider::Claude, "abc#def".into()));
    assert_eq!(codes.recv().await.as_deref(), Some("abc#def"));
    assert!(!logins.send_code(Provider::Codex, "abc".into()), "no login is waiting");
}

#[test]
fn only_a_completed_login_here_replaces_the_pcs_own() {
    let root = std::env::temp_dir().join(format!("plan-tracker-profiles-{}", std::process::id()));
    let claude = root.join("claude");
    std::fs::create_dir_all(&claude).unwrap();
    assert_eq!(profile::signed_in_under(&root, Provider::Claude), None, "a started login is not a login");
    std::fs::write(claude.join(".credentials.json"), "{}").unwrap();
    assert_eq!(profile::signed_in_under(&root, Provider::Claude), Some(claude));
    assert_eq!(profile::signed_in_under(&root, Provider::Codex), None);
    std::fs::remove_dir_all(root).unwrap();
}
