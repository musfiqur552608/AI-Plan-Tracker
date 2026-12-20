use crate::model::Provider;
use crate::tools::{self, Download, Hash};
use std::path::PathBuf;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("plan-tracker-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn claude_manifest_gives_the_windows_program() {
    let json = r#"{"version":"2.1.352","platforms":{
        "darwin-x64":{"binary":"claude","checksum":"11","size":1},
        "win32-x64":{"binary":"claude.exe","checksum":"AB12","size":321807008}}}"#;
    assert_eq!(tools::claude_download("2.1.352", json), Some(Download {
        version: "2.1.352".into(),
        url: "https://downloads.claude.ai/claude-code-releases/2.1.352/win32-x64/claude.exe".into(),
        hash: Hash::Sha256("ab12".into()),
        zipped: false,
    }));
}

#[test]
fn claude_version_must_look_like_one() {
    let json = r#"{"platforms":{"win32-x64":{"checksum":"ab"}}}"#;
    assert_eq!(tools::claude_download("../../evil", json), None);
    assert_eq!(tools::claude_download("<html>", json), None);
}

#[test]
fn codex_release_gives_the_zipped_windows_server() {
    let json = r#"{"tag_name":"rust-v0.178.0","assets":[
        {"name":"codex-app-server-aarch64-pc-windows-msvc.exe.zip","browser_download_url":"https://github.com/a","digest":"sha256:00"},
        {"name":"codex-app-server-x86_64-pc-windows-msvc.exe.zip","browser_download_url":"https://github.com/b","digest":"sha256:EF68"}]}"#;
    assert_eq!(tools::codex_download(json), Some(Download {
        version: "rust-v0.178.0".into(),
        url: "https://github.com/b".into(),
        hash: Hash::Sha256("ef68".into()),
        zipped: true,
    }));
}

#[test]
fn a_download_without_a_checksum_is_refused() {
    let json = r#"{"tag_name":"rust-v1","assets":[
        {"name":"codex-app-server-x86_64-pc-windows-msvc.exe.zip","browser_download_url":"https://github.com/b","digest":null}]}"#;
    assert_eq!(tools::codex_download(json), None);
}

#[test]
fn antigravity_manifest_is_read_and_must_use_https() {
    let json = r#"{"version":"1.6.0","url":"https://storage.googleapis.com/x/cli.exe","sha512":"46EE"}"#;
    assert_eq!(tools::antigravity_download(json), Some(Download {
        version: "1.6.0".into(),
        url: "https://storage.googleapis.com/x/cli.exe".into(),
        hash: Hash::Sha512("46ee".into()),
        zipped: false,
    }));
    assert_eq!(tools::antigravity_download(&json.replace("https:", "http:")), None);
}

#[test]
fn finds_only_a_finished_download_of_that_service() {
    let dir = folder("find");
    assert_eq!(tools::installed_in(&dir, Provider::Claude), None);
    std::fs::write(dir.join("claude-2.1.352.exe.part"), "half").unwrap();
    std::fs::write(dir.join("codex-app-server-rust-v0.178.0.exe"), "x").unwrap();
    assert_eq!(tools::installed_in(&dir, Provider::Claude), None);
    std::fs::write(dir.join("claude-2.1.352.exe"), "x").unwrap();
    let (exe, version) = tools::installed_in(&dir, Provider::Claude).unwrap();
    assert_eq!((exe, version.as_str()), (dir.join("claude-2.1.352.exe"), "2.1.352"));
}

#[test]
fn a_damaged_file_never_becomes_the_program() {
    let dir = folder("damaged");
    let part = dir.join("claude-1.exe.part");
    std::fs::write(&part, "not the real program").unwrap();
    let good = Hash::Sha256("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08".into());
    assert!(tools::check(&part, &good).is_err());
    std::fs::write(&part, "test").unwrap();
    assert!(tools::check(&part, &good).is_ok());
}
