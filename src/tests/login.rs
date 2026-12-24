use crate::app::{App, PcLogin};
use crate::db::Db;
use crate::login::{Logins, Step, Who};
use crate::model::{FetchError, Provider, Reading};
use crate::providers::{antigravity, claude, codex, profile};
use serde_json::json;

/// Runs `work` and fails, rather than hangs, if it does not finish in a few seconds.
fn soon<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || done.send(work()).ok());
    finished.recv_timeout(std::time::Duration::from_secs(5)).expect("finished instead of waiting on itself")
}

#[test]
fn the_pcs_own_login_is_listed_once_and_the_site_keeps_answering() {
    let app = App::new(Db::in_memory(), 4780);
    let reading = || Ok(Reading { account: Some("Me@Example.com".into()), ..Reading::default() });
    let first = app.clone();
    assert_eq!(soon(move || first.keep_pc(Provider::Codex, &reading())), PcLogin::Kept);
    let second = app.clone();
    assert_eq!(soon(move || second.keep_pc(Provider::Codex, &reading())), PcLogin::Listed, "the same account again");
    let plans = app.db().plans().unwrap();
    assert_eq!(plans.len(), 1);
    assert_eq!((plans[0].profile.as_deref(), plans[0].email.as_deref()), (None, Some("Me@Example.com")));
}

#[test]
fn a_pc_program_that_is_signed_out_adds_no_card() {
    let app = App::new(Db::in_memory(), 4780);
    assert_eq!(app.keep_pc(Provider::Codex, &Err(FetchError::SignInNeeded)), PcLogin::SignedOut);
    assert!(app.db().plans().unwrap().is_empty());
    // Any other trouble is the card's to show and retry.
    assert_eq!(app.keep_pc(Provider::Codex, &Err(FetchError::Throttled)), PcLogin::Kept);
    assert_eq!(app.db().plans().unwrap().len(), 1);
}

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

const CLAUDE: Who = Who::New(Provider::Claude);

#[test]
fn who_reads_back_from_its_key() {
    for who in [CLAUDE, Who::New(Provider::Codex), Who::Plan(7)] {
        assert_eq!(Who::parse(&who.key()), Some(who));
    }
    assert_eq!(Who::parse("manual"), None, "hand-written plans have no login");
    assert_eq!(Who::parse("nobody"), None);
}

#[tokio::test]
async fn a_login_runs_once_and_can_be_stopped() {
    let logins = Logins::default();
    let idle = || tokio::spawn(std::future::pending::<()>());
    let (first, _codes) = logins.begin(CLAUDE).expect("free");
    let task = idle();
    logins.attach(CLAUDE, first, task.abort_handle(), Some("claude-1".into()));
    assert!(logins.begin(CLAUDE).is_none(), "already running");
    assert!(logins.begin(Who::Plan(3)).is_some(), "an account signing in again is independent");

    assert_eq!(logins.stop(CLAUDE).map(|s| s.fresh), Some(Some("claude-1".into())), "its new folder is to be removed");
    assert!(task.await.unwrap_err().is_cancelled());
    assert_eq!(logins.step(CLAUDE), None);
    assert!(logins.stop(CLAUDE).is_none());
}

#[tokio::test]
async fn a_stopped_login_cannot_speak_for_the_next_one() {
    let logins = Logins::default();
    let (old, _) = logins.begin(CLAUDE).unwrap();
    logins.stop(CLAUDE);
    let (new, _) = logins.begin(CLAUDE).unwrap();
    assert!(!logins.set(CLAUDE, old, Step::Failed("old".into())));
    assert_eq!(logins.step(CLAUDE), Some(Step::Starting));
    assert!(logins.set(CLAUDE, new, Step::Failed("new".into())));
}

#[tokio::test]
async fn a_failed_login_shows_why_and_hands_back_its_folder_once() {
    let logins = Logins::default();
    let codex = Who::New(Provider::Codex);
    let (run, _) = logins.begin(codex).unwrap();
    logins.attach(codex, run, tokio::spawn(async {}).abort_handle(), Some("codex-2".into()));
    assert_eq!(logins.fail(codex, run, "সময় শেষ".into()), Some("codex-2".into()));
    assert_eq!(logins.step(codex), Some(Step::Failed("সময় শেষ".into())));
    assert_eq!(logins.stop(codex).map(|s| s.fresh), Some(None), "the folder is already gone");
    assert!(logins.begin(codex).is_some());
    assert_eq!(logins.step(codex), Some(Step::Starting));
}

#[tokio::test]
async fn a_pasted_code_reaches_the_waiting_login() {
    let logins = Logins::default();
    let (_, mut codes) = logins.begin(CLAUDE).unwrap();
    assert!(logins.send_code(CLAUDE, "abc#def".into()));
    assert_eq!(codes.recv().await.as_deref(), Some("abc#def"));
    assert!(!logins.send_code(Who::Plan(1), "abc".into()), "no login is waiting");
}

fn scratch(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("plan-tracker-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn claimed_folders_never_collide() {
    let root = scratch("claim");
    assert_eq!(profile::claim_in(&root, Provider::Codex).unwrap(), "codex-1");
    assert_eq!(profile::claim_in(&root, Provider::Codex).unwrap(), "codex-2");
    assert_eq!(profile::claim_in(&root, Provider::Claude).unwrap(), "claude-1");
    assert!(root.join("codex-1").is_dir() && root.join("codex-2").is_dir());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn an_old_shared_folder_stays_with_its_card() {
    let root = scratch("legacy");
    std::fs::create_dir_all(root.join("codex")).unwrap();
    std::fs::write(root.join("codex").join("auth.json"), "{}").unwrap();
    std::fs::create_dir_all(root.join("claude")).unwrap();
    let db = Db::in_memory();
    let codex = db.add_account(Provider::Codex, None).unwrap();
    let claude = db.add_account(Provider::Claude, None).unwrap();
    profile::settle_in(&root, &db);
    assert_eq!(db.plan(codex).unwrap().unwrap().profile.as_deref(), Some("codex"));
    assert_eq!(db.plan(claude).unwrap().unwrap().profile, None, "a login that never finished is not a login");
    assert!(!root.join("claude").exists(), "and no card uses its folder");
    // The PC's own login, added later, does not take a folder that is already a card's.
    let pc = db.add_account(Provider::Codex, None).unwrap();
    profile::settle_in(&root, &db);
    assert_eq!(db.plan(pc).unwrap().unwrap().profile, None);
    assert!(root.join("codex").join("auth.json").is_file());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn folders_no_card_uses_are_removed() {
    let root = scratch("tidy");
    for folder in ["codex-1", "codex-2", "notes", "antigravity-3", "claude"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    profile::tidy_in(&root, &["codex-2"]);
    let mut left: Vec<_> = std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    left.sort();
    assert_eq!(left, ["codex-2", "notes"]);
    std::fs::remove_dir_all(root).unwrap();
}
