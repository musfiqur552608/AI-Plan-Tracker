//! Logins made from the page live in their own folders, one per account, apart from the ones the
//! user's own programs use. Connecting or disconnecting here never signs those programs in or out.

use crate::{db::Db, model::Provider};
use std::path::{Path, PathBuf};

/// The folder of one account's login.
pub fn dir(folder: &str) -> PathBuf {
    root().join(folder)
}

fn root() -> PathBuf {
    crate::data_dir().join("profiles")
}

/// Makes a new, empty folder for an account and gives its name: "codex-1", then "codex-2".
pub fn claim(provider: Provider) -> std::io::Result<String> {
    claim_in(&root(), provider)
}

pub fn claim_in(root: &Path, provider: Provider) -> std::io::Result<String> {
    std::fs::create_dir_all(root)?;
    for n in 1.. {
        let folder = format!("{}-{n}", provider.as_str());
        // Creating it is the claim: two logins starting at once cannot get the same one.
        match std::fs::create_dir(root.join(&folder)) {
            Ok(()) => return Ok(folder),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!("there is always a next number")
}

/// Before December 2026 each service had one shared folder, named after it, that was used
/// whenever it held a finished login.
fn legacy_in(root: &Path, provider: Provider) -> Option<String> {
    // Each program writes this file when its login succeeds and removes it on sign-out.
    let proof = match provider {
        Provider::Claude => ".credentials.json",
        Provider::Codex => "auth.json",
        Provider::Antigravity | Provider::Manual => return None,
    };
    root.join(provider.as_str()).join(proof).is_file().then(|| provider.as_str().to_string())
}

/// At start: a card still on the PC's own login takes the old shared folder its numbers came
/// from, and folders that no card uses (a login that failed or was stopped) go.
pub fn settle(db: &Db) {
    settle_in(&root(), db);
}

pub fn settle_in(root: &Path, db: &Db) {
    let Ok(plans) = db.plans() else { return };
    let mut used: Vec<String> = plans.iter().filter_map(|p| p.profile.clone()).collect();
    for provider in Provider::AUTOMATIC {
        let Some(folder) = legacy_in(root, provider).filter(|f| !used.contains(f)) else { continue };
        let Some(plan) = plans.iter().find(|p| p.provider == provider && p.profile.is_none()) else { continue };
        if db.set_profile(plan.id, Some(&folder)).is_ok() {
            used.push(folder);
        }
    }
    tidy_in(root, &used.iter().map(String::as_str).collect::<Vec<_>>());
}

/// Removes the login folders no card uses. Only names this site makes are touched.
pub fn tidy_in(root: &Path, used: &[&str]) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    for entry in entries.filter_map(Result::ok) {
        let Ok(name) = entry.file_name().into_string() else { continue };
        if is_ours(&name)
            && !used.contains(&name.as_str())
            && entry.path().is_dir()
            && let Err(e) = std::fs::remove_dir_all(entry.path())
        {
            eprintln!("পুরোনো login ফোল্ডার {name} মোছা যায়নি: {e}");
        }
    }
}

/// "codex", "codex-2": a service's name, then maybe a number.
fn is_ours(name: &str) -> bool {
    let (service, number) = name.split_once('-').unwrap_or((name, "1"));
    Provider::AUTOMATIC.iter().any(|p| p.as_str() == service) && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
}

/// Deletes an account's login folder; one already gone is fine.
pub fn remove(folder: &str) {
    match std::fs::remove_dir_all(dir(folder)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => eprintln!("login ফোল্ডার {folder} মোছা যায়নি: {e}"),
        _ => {}
    }
}
