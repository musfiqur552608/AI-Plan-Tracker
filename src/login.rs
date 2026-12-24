//! Signing in from the page. Each service's own program runs its own login;
//! this only keeps track of where that stands, so the page can show it.

use crate::model::Provider;
use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, atomic::{AtomicU64, Ordering}},
    time::Duration,
};
use tokio::{sync::mpsc, task::AbortHandle};

/// Long enough to find a password, short enough not to wait for ever.
pub const PATIENCE: Duration = Duration::from_secs(15 * 60);

/// Whose login it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    /// One more account of this service.
    New(Provider),
    /// An account already on the list, signing in again.
    Plan(i64),
}

impl Who {
    /// How the page names it in an address: "claude", or the card's number.
    pub fn key(self) -> String {
        match self {
            Who::New(provider) => provider.as_str().into(),
            Who::Plan(id) => id.to_string(),
        }
    }

    pub fn parse(key: &str) -> Option<Who> {
        match key.parse() {
            Ok(id) => Some(Who::Plan(id)),
            Err(_) => Provider::parse(key).filter(|p| *p != Provider::Manual).map(Who::New),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Starting,
    Downloading { done: u64, total: u64 },
    /// The service's own login page is open in the browser; `link` opens it again.
    Browser { link: Option<String>, takes_code: bool, code_refused: bool },
    /// Signed in; the first numbers are on their way.
    Reading,
    Failed(String),
}

/// A login that was ended from the page.
pub struct Stopped {
    /// The folder made for it, which nothing uses now.
    pub fresh: Option<String>,
}

struct Login {
    run: u64,
    step: Step,
    task: Option<AbortHandle>,
    codes: mpsc::Sender<String>,
    fresh: Option<String>,
}

#[derive(Default)]
pub struct Logins {
    runs: AtomicU64,
    active: Mutex<HashMap<Who, Login>>,
}

impl Logins {
    fn active(&self) -> MutexGuard<'_, HashMap<Who, Login>> {
        self.active.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Starts a login unless one is already going on. The number names this attempt, so
    /// that a stopped one cannot change what the next one shows.
    pub fn begin(&self, who: Who) -> Option<(u64, mpsc::Receiver<String>)> {
        let mut active = self.active();
        if active.get(&who).is_some_and(|l| !matches!(l.step, Step::Failed(_))) {
            return None;
        }
        let run = self.runs.fetch_add(1, Ordering::Relaxed);
        let (codes, receiver) = mpsc::channel(4);
        active.insert(who, Login { run, step: Step::Starting, task: None, codes, fresh: None });
        Some((run, receiver))
    }

    /// `fresh` is the folder made for this login, removed if it does not finish.
    pub fn attach(&self, who: Who, run: u64, task: AbortHandle, fresh: Option<String>) {
        if let Some(login) = self.active().get_mut(&who).filter(|l| l.run == run) {
            login.task = Some(task);
            login.fresh = fresh;
        }
    }

    pub fn set(&self, who: Who, run: u64, step: Step) -> bool {
        match self.active().get_mut(&who).filter(|l| l.run == run) {
            Some(login) => {
                login.step = step;
                true
            }
            None => false,
        }
    }

    /// Shows why it ended, and hands back its new folder once, for the caller to remove.
    pub fn fail(&self, who: Who, run: u64, why: String) -> Option<String> {
        let mut active = self.active();
        let login = active.get_mut(&who).filter(|l| l.run == run)?;
        login.step = Step::Failed(why);
        login.fresh.take()
    }

    pub fn finish(&self, who: Who, run: u64) -> bool {
        let mut active = self.active();
        active.get(&who).is_some_and(|l| l.run == run) && active.remove(&who).is_some()
    }

    /// Ending the task also ends the service's program it was running.
    pub fn stop(&self, who: Who) -> Option<Stopped> {
        let login = self.active().remove(&who)?;
        if let Some(task) = login.task {
            task.abort();
        }
        Some(Stopped { fresh: login.fresh })
    }

    pub fn step(&self, who: Who) -> Option<Step> {
        self.active().get(&who).map(|l| l.step.clone())
    }

    pub fn send_code(&self, who: Who, code: String) -> bool {
        self.active().get(&who).is_some_and(|l| l.codes.try_send(code).is_ok())
    }
}
