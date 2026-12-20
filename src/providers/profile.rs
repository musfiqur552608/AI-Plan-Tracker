//! Logins made from the page live in their own folder, apart from the ones the user's own
//! programs use. Connecting or disconnecting here never signs those programs in or out.

use crate::model::Provider;
use std::path::{Path, PathBuf};

pub fn dir(provider: Provider) -> PathBuf {
    root().join(provider.as_str())
}

fn root() -> PathBuf {
    crate::data_dir().join("profiles")
}

/// The folder of the login made here, if there is one. Without it the PC's own is used.
pub fn signed_in(provider: Provider) -> Option<PathBuf> {
    signed_in_under(&root(), provider)
}

pub fn signed_in_under(root: &Path, provider: Provider) -> Option<PathBuf> {
    // Each program writes this file when its login succeeds and removes it on sign-out.
    let proof = match provider {
        Provider::Claude => ".credentials.json",
        Provider::Codex => "auth.json",
        Provider::Antigravity | Provider::DeepSeek | Provider::Manual => return None,
    };
    let dir = root.join(provider.as_str());
    dir.join(proof).is_file().then_some(dir)
}
