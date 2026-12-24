//! One module per service. Each turns that service's own answer into a `Reading`.

pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod process;
pub mod profile;

use crate::{login::Step, model::{FetchError, Provider, Reading}, tools};
use std::{path::{Path, PathBuf}, time::Duration};
use tokio::sync::mpsc;

/// What a running login needs from the page, and how it tells the page where it stands.
pub struct Session<'a> {
    pub report: &'a (dyn Fn(Step) + Send + Sync),
    /// Codes the user pastes, for services that show one.
    pub codes: mpsc::Receiver<String>,
}

/// Runs the service's own login into an account's folder, downloading its official program first
/// if it is missing.
pub async fn login(provider: Provider, folder: &Path, mut session: Session<'_>) -> Result<(), String> {
    let exe = match program(provider).await.filter(|exe| !exe.starts_with(tools::dir())) {
        Some(on_this_pc) => on_this_pc,
        None => {
            let report = session.report;
            tools::ensure(provider, |done, total| report(Step::Downloading { done, total })).await?
        }
    };
    (session.report)(Step::Starting);
    match provider {
        Provider::Claude => claude::login(&exe, folder, &mut session).await,
        Provider::Codex => codex::login(&exe, folder, &mut session).await,
        Provider::Antigravity => antigravity::login(&exe, folder, &mut session).await,
        Provider::Manual => Err("এটার জন্য login নেই।".into()),
    }
}

/// Signs out of the login in an account's folder. The folder itself stays for the caller.
pub async fn logout(provider: Provider, folder: &Path) {
    match provider {
        Provider::Claude => claude::logout(folder).await,
        Provider::Codex => codex::logout(folder).await,
        Provider::Antigravity => antigravity::logout(folder).await,
        Provider::Manual => {}
    }
}

/// The service's program: the PC's own, or else the one downloaded here.
pub async fn program(provider: Provider) -> Option<PathBuf> {
    match provider {
        Provider::Claude => claude::find(),
        Provider::Codex => codex::find().await,
        Provider::Antigravity => antigravity::find(),
        Provider::Manual => None,
    }
}

/// One account's numbers; `folder` holds its login, or none for the PC's own program's.
pub async fn fetch(provider: Provider, folder: Option<&Path>) -> Result<Reading, FetchError> {
    match ask(provider, folder).await {
        Err(error) => Err(true_cause(error, can_reach(server(provider), 443).await)),
        reading => reading,
    }
}

/// The services' programs describe a missing connection in their own ways, or not at all.
pub fn true_cause(error: FetchError, online: bool) -> FetchError {
    match error {
        FetchError::Throttled | FetchError::Unexpected(_) if !online => FetchError::Offline,
        other => other,
    }
}

/// Only opens a connection; nothing is sent.
pub async fn can_reach(host: &str, port: u16) -> bool {
    let connecting = tokio::net::TcpStream::connect((host, port));
    matches!(tokio::time::timeout(Duration::from_secs(5), connecting).await, Ok(Ok(_)))
}

fn server(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "api.anthropic.com",
        Provider::Codex => "chatgpt.com",
        Provider::Antigravity => "antigravity.google",
        Provider::Manual => "127.0.0.1",
    }
}

async fn ask(provider: Provider, folder: Option<&Path>) -> Result<Reading, FetchError> {
    match provider {
        Provider::Claude => claude::fetch(folder).await,
        Provider::Codex => codex::fetch(folder).await,
        Provider::Antigravity => antigravity::fetch(folder).await,
        Provider::Manual => Err(FetchError::Unexpected("হাতে লেখা প্ল্যান আনা যায় না".into())),
    }
}

/// Whether the service's program is here, the PC's own or one downloaded before.
pub async fn is_available(provider: Provider) -> bool {
    program(provider).await.is_some()
}

/// Whether the owner has the service's own program, which may be signed in by itself.
pub async fn on_this_pc(provider: Provider) -> bool {
    program(provider).await.is_some_and(|exe| !exe.starts_with(tools::dir()))
}

fn title_case(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}
