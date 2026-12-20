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

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Starting,
    Downloading { done: u64, total: u64 },
    /// The service's own login page is open in the browser; `link` opens it again.
    Browser { link: Option<String>, takes_code: bool, code_refused: bool },
    Failed(String),
}

struct Login {
    run: u64,
    step: Step,
    task: Option<AbortHandle>,
    codes: mpsc::Sender<String>,
}

#[derive(Default)]
pub struct Logins {
    runs: AtomicU64,
    active: Mutex<HashMap<Provider, Login>>,
}

impl Logins {
    fn active(&self) -> MutexGuard<'_, HashMap<Provider, Login>> {
        self.active.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Starts a login unless one is already going on. The number names this attempt, so
    /// that a stopped one cannot change what the next one shows.
    pub fn begin(&self, provider: Provider) -> Option<(u64, mpsc::Receiver<String>)> {
        let mut active = self.active();
        if active.get(&provider).is_some_and(|l| !matches!(l.step, Step::Failed(_))) {
            return None;
        }
        let run = self.runs.fetch_add(1, Ordering::Relaxed);
        let (codes, receiver) = mpsc::channel(4);
        active.insert(provider, Login { run, step: Step::Starting, task: None, codes });
        Some((run, receiver))
    }

    pub fn attach(&self, provider: Provider, run: u64, task: AbortHandle) {
        if let Some(login) = self.active().get_mut(&provider).filter(|l| l.run == run) {
            login.task = Some(task);
        }
    }

    pub fn set(&self, provider: Provider, run: u64, step: Step) -> bool {
        match self.active().get_mut(&provider).filter(|l| l.run == run) {
            Some(login) => {
                login.step = step;
                true
            }
            None => false,
        }
    }

    pub fn finish(&self, provider: Provider, run: u64) -> bool {
        let mut active = self.active();
        active.get(&provider).is_some_and(|l| l.run == run) && active.remove(&provider).is_some()
    }

    /// Ending the task also ends the service's program it was running.
    pub fn stop(&self, provider: Provider) -> bool {
        let Some(login) = self.active().remove(&provider) else { return false };
        if let Some(task) = login.task {
            task.abort();
        }
        true
    }

    pub fn step(&self, provider: Provider) -> Option<Step> {
        self.active().get(&provider).map(|l| l.step.clone())
    }

    pub fn send_code(&self, provider: Provider, code: String) -> bool {
        self.active().get(&provider).is_some_and(|l| l.codes.try_send(code).is_ok())
    }
}
