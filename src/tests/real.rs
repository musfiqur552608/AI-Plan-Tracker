//! Downloads the real programs, so this only runs when asked for:
//! `cargo test real -- --ignored --nocapture`
//! It never starts a login: that would open a page in the user's browser.

use crate::{model::{FetchError, Provider}, providers::{claude, codex, process}, tools};
use std::time::Duration;

#[tokio::test]
#[ignore = "downloads about 750 MB"]
async fn real_programs_download_and_answer() {
    let dir = std::env::temp_dir().join("plan-tracker-real");
    std::fs::create_dir_all(dir.join("empty")).unwrap();
    std::env::set_current_dir(&dir).unwrap();
    let nobody = dir.join("empty");
    for provider in [Provider::Claude, Provider::Codex, Provider::Antigravity] {
        let exe = tools::ensure(provider, |_, _| {}).await.unwrap();
        println!("{provider:?}: {} ({} MB)", exe.display(), exe.metadata().unwrap().len() / 1_000_000);
        let minute = Duration::from_secs(60);
        match provider {
            Provider::Claude => {
                let env = [("CLAUDE_CONFIG_DIR", nobody.to_str().unwrap())];
                let out = process::run(&exe, &["auth", "status", "--json"], &env, minute).await.unwrap();
                assert_eq!(claude::parse_auth(&out.stdout), Err(FetchError::SignInNeeded));
            }
            Provider::Codex => assert_eq!(codex::read_limits(&exe, Some(&nobody)).await.map(|_| ()), Err(FetchError::SignInNeeded)),
            _ => assert!(process::run(&exe, &["help"], &[], minute).await.unwrap().success),
        }
        assert_eq!(tools::ensure(provider, |_, _| panic!("downloaded twice")).await, Ok(exe));
    }
}
