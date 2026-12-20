//! Runs the vendors' own command-line tools without flashing a console window.

use crate::model::FetchError;
use std::{ffi::OsStr, path::{Path, PathBuf}, process::Stdio, time::Duration};
use tokio::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct Output {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

pub fn hidden(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    // An empty folder, so the tools do not pick up some project's settings.
    let cwd = crate::data_dir().join("cli");
    if std::fs::create_dir_all(&cwd).is_ok() {
        cmd.current_dir(cwd);
    }
    cmd
}

pub async fn run<S: AsRef<OsStr>>(
    exe: &Path,
    args: &[S],
    env: &[(&str, &str)],
    timeout: Duration,
) -> Result<Output, FetchError> {
    let child = hidden(exe)
        .args(args)
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .output();
    let out = match tokio::time::timeout(timeout, child).await {
        Err(_) => return Err(FetchError::Unexpected(format!("{} সময়মতো উত্তর দেয়নি", name_of(exe)))),
        Ok(Err(e)) => return Err(spawn_error(exe, &e)),
        Ok(Ok(out)) => out,
    };
    Ok(Output {
        success: out.status.success(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

pub fn spawn_error(exe: &Path, e: &std::io::Error) -> FetchError {
    match e.kind() {
        std::io::ErrorKind::NotFound => FetchError::NotInstalled,
        kind => FetchError::Unexpected(format!("{} চালু হয়নি ({kind})", name_of(exe))),
    }
}

fn name_of(exe: &Path) -> String {
    exe.file_name().unwrap_or(exe.as_os_str()).to_string_lossy().into_owned()
}

/// Shows an address in the user's own browser.
pub fn open_page(url: &str) {
    if url.starts_with("https://") || url.starts_with("http://127.0.0.1:") {
        let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    }
}

pub fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

pub fn on_path(file: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(file))
        .find(|p| p.is_file())
}
