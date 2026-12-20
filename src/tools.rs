//! The services' official programs, downloaded into `data/tools` when this PC has none.

use crate::{model::Provider, providers::process};
use futures_util::StreamExt;
use serde_json::Value;
use sha2::{Digest, Sha256, Sha512};
use std::{path::{Path, PathBuf}, time::Duration};
use tokio::io::AsyncWriteExt;

const CLAUDE: &str = "https://downloads.claude.ai/claude-code-releases";
const CODEX: &str = "https://api.github.com/repos/openai/codex/releases/latest";
const CODEX_FILE: &str = "codex-app-server-x86_64-pc-windows-msvc.exe.zip";
const ANTIGRAVITY: &str =
    "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/windows_amd64.json";
const NO_ANSWER: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq)]
pub enum Hash {
    Sha256(String),
    Sha512(String),
}

#[derive(Debug, PartialEq)]
pub struct Download {
    pub version: String,
    pub url: String,
    pub hash: Hash,
    pub zipped: bool,
}

pub fn dir() -> PathBuf {
    crate::data_dir().join("tools")
}

/// How much the first login downloads, in megabytes, on a PC without the program.
pub fn megabytes(provider: Provider) -> u32 {
    match provider {
        Provider::Codex => 100,
        _ => 320,
    }
}

pub fn installed(provider: Provider) -> Option<PathBuf> {
    installed_in(&dir(), provider).map(|(exe, _)| exe)
}

/// The newest finished download and its version. Unfinished ones end in ".part".
pub fn installed_in(dir: &Path, provider: Provider) -> Option<(PathBuf, String)> {
    let files = std::fs::read_dir(dir).ok()?.filter_map(Result::ok);
    files
        .filter_map(|f| {
            let name = f.file_name().into_string().ok()?;
            let version = name.strip_prefix(prefix(provider)?)?.strip_suffix(".exe")?.to_string();
            Some((f.metadata().ok()?.modified().ok()?, f.path(), version))
        })
        .max_by_key(|(modified, ..)| *modified)
        .map(|(_, exe, version)| (exe, version))
}

fn prefix(provider: Provider) -> Option<&'static str> {
    match provider {
        Provider::Claude => Some("claude-"),
        Provider::Codex => Some("codex-app-server-"),
        Provider::Antigravity => Some("agy-"),
        Provider::DeepSeek | Provider::Manual => None,
    }
}

/// Returns the newest version of the program, downloading it only when it is not here yet.
pub async fn ensure(provider: Provider, report: impl Fn(u64, u64)) -> Result<PathBuf, String> {
    let dir = dir();
    let have = installed_in(&dir, provider);
    let Some(new) = latest(provider).await else {
        let missing = "Official প্রোগ্রামটা নামানো যাচ্ছে না। ইন্টারনেট দেখে আবার চেষ্টা করো।";
        return have.map(|(exe, _)| exe).ok_or(missing.into());
    };
    if let Some((exe, _)) = have.filter(|(_, version)| *version == new.version) {
        return Ok(exe);
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("data ফোল্ডারে লেখা যাচ্ছে না ({e})।"))?;
    let name = format!("{}{}.exe", prefix(provider).unwrap_or_default(), new.version);
    let part = dir.join(format!("{name}.part"));
    save(&new.url, &part, report).await?;

    let (checked, hash) = (part.clone(), new.hash.clone());
    let sound = tokio::task::spawn_blocking(move || check(&checked, &hash)).await;
    if !matches!(sound, Ok(Ok(()))) {
        let _ = std::fs::remove_file(&part);
        return Err("নামানো ফাইলটা ঠিকমতো আসেনি, তাই মুছে দিয়েছি। আবার চেষ্টা করো।".into());
    }
    let exe = dir.join(&name);
    let placed = if new.zipped { unpack(&part, &exe).await } else { std::fs::rename(&part, &exe) };
    placed.map_err(|e| format!("নামানো প্রোগ্রামটা বসানো যায়নি ({e})।"))?;
    // An older version may still be running; it is then left for the next time.
    while let Some((old, _)) = installed_in(&dir, provider).filter(|(old, _)| *old != exe) {
        if std::fs::remove_file(old).is_err() {
            break;
        }
    }
    Ok(exe)
}

async fn latest(provider: Provider) -> Option<Download> {
    match provider {
        Provider::Claude => {
            let version = text(&format!("{CLAUDE}/latest")).await?;
            let version = version.trim();
            let manifest = text(&format!("{CLAUDE}/{}/manifest.json", a_version(version)?)).await?;
            claude_download(version, &manifest)
        }
        Provider::Codex => codex_download(&text(CODEX).await?),
        Provider::Antigravity => antigravity_download(&text(ANTIGRAVITY).await?),
        Provider::DeepSeek | Provider::Manual => None,
    }
}

pub fn claude_download(version: &str, manifest: &str) -> Option<Download> {
    let manifest: Value = serde_json::from_str(manifest).ok()?;
    Some(Download {
        version: a_version(version)?.into(),
        url: format!("{CLAUDE}/{version}/win32-x64/claude.exe"),
        hash: Hash::Sha256(manifest["platforms"]["win32-x64"]["checksum"].as_str()?.to_lowercase()),
        zipped: false,
    })
}

pub fn codex_download(release: &str) -> Option<Download> {
    let release: Value = serde_json::from_str(release).ok()?;
    let asset = release["assets"].as_array()?.iter().find(|a| a["name"] == CODEX_FILE)?;
    Some(Download {
        version: a_version(release["tag_name"].as_str()?)?.into(),
        url: secure(asset["browser_download_url"].as_str()?)?,
        hash: Hash::Sha256(asset["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase()),
        zipped: true,
    })
}

pub fn antigravity_download(manifest: &str) -> Option<Download> {
    let manifest: Value = serde_json::from_str(manifest).ok()?;
    Some(Download {
        version: a_version(manifest["version"].as_str()?)?.into(),
        url: secure(manifest["url"].as_str()?)?,
        hash: Hash::Sha512(manifest["sha512"].as_str()?.to_lowercase()),
        zipped: false,
    })
}

/// Versions become part of a file name and an address, so nothing else may pass.
fn a_version(s: &str) -> Option<&str> {
    let plain = s.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c));
    (plain && s.starts_with(|c: char| c.is_ascii_alphanumeric()) && !s.contains("..")).then_some(s)
}

fn secure(url: &str) -> Option<String> {
    url.starts_with("https://").then(|| url.to_string())
}

fn client() -> Option<reqwest::Client> {
    let builder = reqwest::Client::builder().user_agent("plan-tracker").https_only(true);
    builder.connect_timeout(NO_ANSWER).read_timeout(NO_ANSWER).build().ok()
}

async fn text(url: &str) -> Option<String> {
    client()?.get(url).send().await.ok()?.error_for_status().ok()?.text().await.ok()
}

async fn save(url: &str, to: &Path, report: impl Fn(u64, u64)) -> Result<(), String> {
    let broken = || String::from("নামানোর মাঝে ইন্টারনেট কেটে গেছে। আবার চেষ্টা করো।");
    let response = client().ok_or_else(broken)?.get(url).send().await.map_err(|_| broken())?;
    let response = response.error_for_status().map_err(|_| broken())?;
    let total = response.content_length().unwrap_or_default();
    let unwritable = |e: std::io::Error| format!("data ফোল্ডারে লেখা যাচ্ছে না ({e})।");
    let mut file = tokio::fs::File::create(to).await.map_err(unwritable)?;
    let mut body = response.bytes_stream();
    let (mut done, mut told) = (0, None);
    while let Some(chunk) = body.next().await {
        let chunk = chunk.map_err(|_| broken())?;
        file.write_all(&chunk).await.map_err(unwritable)?;
        done += chunk.len() as u64;
        let percent = (done * 100).checked_div(total);
        if told != percent {
            told = percent;
            report(done, total);
        }
    }
    file.flush().await.map_err(unwritable)
}

pub fn check(file: &Path, expected: &Hash) -> std::io::Result<()> {
    let mut file = std::fs::File::open(file)?;
    let (actual, wanted) = match expected {
        Hash::Sha256(wanted) => (digest::<Sha256>(&mut file)?, wanted),
        Hash::Sha512(wanted) => (digest::<Sha512>(&mut file)?, wanted),
    };
    if actual == *wanted { Ok(()) } else { Err(std::io::Error::other("checksum mismatch")) }
}

fn digest<D: Digest>(file: &mut std::fs::File) -> std::io::Result<String> {
    use std::io::Read;
    let (mut hasher, mut buffer) = (D::new(), vec![0; 1 << 20]);
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect()),
            n => hasher.update(&buffer[..n]),
        }
    }
}

/// Windows has its own unpacker, so this needs no extra library.
async fn unpack(zip: &Path, exe: &Path) -> std::io::Result<()> {
    let failed = || std::io::Error::other("zip খোলা যায়নি");
    let folder = exe.with_extension("unpacked");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder)?;
    let system = std::env::var_os("SystemRoot").ok_or_else(failed)?;
    let tar = Path::new(&system).join(r"System32\tar.exe");
    let args = [std::ffi::OsStr::new("-xf"), zip.as_os_str(), "-C".as_ref(), folder.as_os_str()];
    let out = process::run(&tar, &args, &[], Duration::from_secs(120)).await.map_err(|_| failed())?;
    let inside = folder.join(CODEX_FILE.trim_end_matches(".zip"));
    let moved = if out.success { std::fs::rename(inside, exe) } else { Err(failed()) };
    let _ = std::fs::remove_dir_all(&folder);
    let _ = std::fs::remove_file(zip);
    moved
}
