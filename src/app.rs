//! Shared state, the background updater, and the running speed test.

use crate::{
    alerts::{self, Alert},
    db::{Db, Plan},
    login::{self, Logins, Step},
    model::{FetchError, Provider},
    providers::{self, Session},
    schedule,
    settings::Settings,
    speedtest::{self, Progress, Stage},
    toast,
    view::split_name,
};
use jiff::{SignedDuration, Timestamp, tz::TimeZone};
use serde::Serialize;
use std::{
    collections::HashSet,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use tokio::sync::{broadcast, mpsc};

const TICK: Duration = Duration::from_secs(15);
/// How often renewals, old history and the automatic speed test are looked at.
const SLOW_TICK: Duration = Duration::from_secs(10 * 60);
const KEEP_HISTORY: SignedDuration = SignedDuration::from_hours(35 * 24);

/// Pushed to every open page.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Event {
    /// Something on the page changed; fetch it again.
    Changed,
    Speed(Progress),
}

#[derive(Clone, Debug, Default)]
pub struct Measuring {
    pub running: bool,
    pub done: f64,
    pub ping: Option<f64>,
    pub download: Option<f64>,
    pub upload: Option<f64>,
    pub ai_download: Option<f64>,
    pub ai_upload: Option<f64>,
    pub error: Option<String>,
}

pub struct App {
    pub port: u16,
    pub tz: TimeZone,
    db: Mutex<Db>,
    updating: Mutex<HashSet<i64>>,
    measuring: Mutex<Measuring>,
    logins: Logins,
    events: broadcast::Sender<Event>,
    /// When the automatic speed test last started, so one that fails is not retried every ten minutes.
    auto_speed_at: Mutex<Option<Timestamp>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl App {
    pub fn new(db: Db, port: u16) -> Arc<App> {
        Arc::new(App {
            port,
            tz: TimeZone::system(),
            db: Mutex::new(db),
            updating: Mutex::default(),
            measuring: Mutex::default(),
            logins: Logins::default(),
            events: broadcast::channel(64).0,
            auto_speed_at: Mutex::default(),
        })
    }

    pub fn db(&self) -> MutexGuard<'_, Db> {
        lock(&self.db)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    pub fn changed(&self) {
        // Nobody listening just means no page is open.
        let _ = self.events.send(Event::Changed);
    }

    pub fn is_updating(&self) -> bool {
        !lock(&self.updating).is_empty()
    }

    pub fn measuring(&self) -> Measuring {
        lock(&self.measuring).clone()
    }

    /// On the very first start, adds the services whose programs are already installed.
    pub async fn add_installed_services(&self) {
        if !self.db().take_first_run().unwrap_or(false) {
            return;
        }
        for provider in Provider::AUTOMATIC {
            if providers::is_available(provider).await {
                self.db().add_automatic(provider).ok();
            }
        }
        self.changed();
    }

    pub async fn keep_updated(self: Arc<Self>) {
        let mut tick = tokio::time::interval(TICK);
        loop {
            tick.tick().await;
            let now = Timestamp::now();
            self.update_where(|p| p.next_try_at.is_none_or(|at| at <= now));
        }
    }

    /// Renewal notifications, pruning old history, and the automatic speed test.
    pub async fn hourly(self: Arc<Self>) {
        let mut tick = tokio::time::interval(SLOW_TICK);
        loop {
            tick.tick().await;
            let now = Timestamp::now();
            let settings = Settings::load(&self.db());
            if settings.wanted.renew {
                let plans = self.db().plans().unwrap_or_default();
                let fresh = alerts::unsent(&self.db(), alerts::renew_alerts(&plans, now, &self.tz), now);
                self.send(fresh);
            }
            if let Err(e) = self.db().prune_history(now - KEEP_HISTORY) {
                eprintln!("পুরোনো ইতিহাস মোছা যায়নি: {e}");
            }
            let last_result = self.db().recent_speeds(1).ok().and_then(|r| r.first().map(|r| r.taken_at));
            let last = last_result.max(*lock(&self.auto_speed_at));
            if schedule::speed_due(last, settings.speed_every_hours, now) && !self.measuring().running {
                *lock(&self.auto_speed_at) = Some(now);
                self.start_measuring();
            }
        }
    }

    /// Shows each notification. A failure is printed and forgotten; it never stops the site.
    pub fn send(&self, alerts: Vec<Alert>) {
        let open = format!("http://127.0.0.1:{}/", self.port);
        for alert in alerts {
            let open = open.clone();
            tokio::task::spawn_blocking(move || {
                if let Err(e) = toast::show(&alert, &open) {
                    eprintln!("নোটিফিকেশন দেখানো যায়নি: {e}");
                }
            });
        }
    }

    pub fn refresh(self: &Arc<Self>) {
        let now = Timestamp::now();
        self.update_where(|p| schedule::may_refresh(p.last_try_at, now));
    }

    fn update_where(self: &Arc<Self>, due: impl Fn(&Plan) -> bool) {
        let plans = self.db().plans().unwrap_or_default();
        for plan in plans.iter().filter(|p| p.provider != Provider::Manual && due(p)) {
            tokio::spawn(self.clone().update(plan.id, plan.provider));
        }
    }

    pub async fn update(self: Arc<Self>, id: i64, provider: Provider) {
        if !lock(&self.updating).insert(id) {
            return;
        }
        self.changed();
        let outcome = providers::fetch(provider).await;
        let now = Timestamp::now();
        // The numbers as they were, to see what this reading changed.
        let before = self.db().plan(id).ok().flatten();
        if let Err(e) = self.db().record(id, now, &outcome) {
            eprintln!("ডাটাবেসে লেখা যায়নি: {e}");
        }
        if let (Ok(reading), Some(before)) = (&outcome, before) {
            if let Err(e) = self.db().add_history(id, now, &reading.windows) {
                eprintln!("ইতিহাসে লেখা যায়নি: {e}");
            }
            let wanted = Settings::load(&self.db()).wanted;
            let name = split_name(&before.name).0;
            self.send(alerts::limit_alerts(name, &before.windows, &reading.windows, now, &self.tz, wanted));
        }
        lock(&self.updating).remove(&id);
        self.changed();
    }

    pub fn login_step(&self, provider: Provider) -> Option<Step> {
        self.logins.step(provider)
    }

    pub fn start_login(self: &Arc<Self>, provider: Provider) {
        let Some((run, codes)) = self.logins.begin(provider) else { return };
        let task = tokio::spawn(self.clone().log_in(provider, run, codes));
        self.logins.attach(provider, run, task.abort_handle());
        self.changed();
    }

    async fn log_in(self: Arc<Self>, provider: Provider, run: u64, codes: mpsc::Receiver<String>) {
        let report = |step| {
            if self.logins.set(provider, run, step) {
                self.changed();
            }
        };
        let session = Session { report: &report, codes };
        let outcome = tokio::time::timeout(login::PATIENCE, providers::login(provider, session)).await;
        match outcome.unwrap_or_else(|_| Err("১৫ মিনিটেও login শেষ হয়নি। আবার চেষ্টা করো।".into())) {
            Err(why) => report(Step::Failed(why)),
            Ok(()) => {
                self.logins.finish(provider, run);
                self.add(provider).await;
            }
        }
    }

    pub fn cancel_login(&self, provider: Provider) {
        if self.logins.stop(provider) {
            self.changed();
        }
    }

    pub fn send_code(&self, provider: Provider, code: String) {
        self.logins.send_code(provider, code);
    }

    /// Puts the service on the list if it is not there yet, and asks it for numbers now.
    pub async fn add(self: &Arc<Self>, provider: Provider) {
        let added = self.db().add_automatic(provider);
        match added {
            Ok(id) => self.clone().update(id, provider).await,
            Err(e) => eprintln!("ডাটাবেসে লেখা যায়নি: {e}"),
        }
    }

    /// Signs out of the login made here and takes the service off the list.
    pub async fn disconnect(&self, provider: Provider) -> Result<(), FetchError> {
        self.logins.stop(provider);
        let outcome = providers::logout(provider).await;
        let plans = self.db().plans().unwrap_or_default();
        for plan in plans.iter().filter(|p| p.provider == provider) {
            self.db().delete(plan.id).ok();
        }
        self.changed();
        outcome
    }

    pub fn start_measuring(self: &Arc<Self>) {
        {
            let mut state = lock(&self.measuring);
            if state.running {
                return;
            }
            *state = Measuring { running: true, ..Measuring::default() };
        }
        self.changed();
        tokio::spawn(self.clone().measure());
    }

    async fn measure(self: Arc<Self>) {
        let (sender, mut receiver) = mpsc::channel(16);
        let test = tokio::spawn(speedtest::run(sender));
        while let Some(progress) = receiver.recv().await {
            {
                let mut state = lock(&self.measuring);
                state.done = progress.done;
                let slot = match progress.stage {
                    Stage::Ping => &mut state.ping,
                    Stage::Download => &mut state.download,
                    Stage::Upload => &mut state.upload,
                    Stage::AiDownload => &mut state.ai_download,
                    Stage::AiUpload => &mut state.ai_upload,
                };
                *slot = Some(progress.value);
            }
            let _ = self.events.send(Event::Speed(progress));
        }
        let error = match test.await {
            Ok(Ok(result)) => {
                let saved = self.db().add_speed(&result);
                saved.err().map(|e| e.to_string()).or_else(|| speedtest::fallback_note(&result).map(Into::into))
            }
            Ok(Err(message)) => Some(message),
            Err(_) => Some("মাপার মাঝে সমস্যা হয়েছে। আবার চেষ্টা করো।".into()),
        };
        *lock(&self.measuring) = Measuring { error, ..Measuring::default() };
        self.changed();
    }
}
