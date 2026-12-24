//! Shared state, the background updater, and the running speed test.

use crate::{
    alerts::{self, Alert},
    db::{Db, Plan},
    login::{self, Logins, Step, Who},
    model::{FetchError, Provider, Reading},
    providers::{self, Session, profile},
    schedule,
    settings::Settings,
    speedtest::{self, Progress, Stage},
    toast,
    view,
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

/// What came of using the PC's own login of a service.
#[derive(Debug, PartialEq, Eq)]
pub enum PcLogin {
    /// On the list now, or was already.
    Kept,
    /// Its account is on the list through a login made here.
    Listed,
    /// The PC's program is not signed in, so nothing was added.
    SignedOut,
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
                self.db().add_account(provider, None).ok();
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
            tokio::spawn(self.clone().update(plan.id));
        }
    }

    /// Asks one account for its numbers now.
    pub async fn update(self: Arc<Self>, id: i64) {
        // The numbers as they were, to see what this reading changed.
        let Ok(Some(before)) = self.db().plan(id) else { return };
        if !lock(&self.updating).insert(id) {
            return;
        }
        self.changed();
        let folder = before.profile.as_deref().map(profile::dir);
        let outcome = providers::fetch(before.provider, folder.as_deref()).await;
        self.store(&before, &outcome);
        lock(&self.updating).remove(&id);
        self.changed();
    }

    /// Keeps a reading, adds it to the history, and tells what it changed.
    fn store(&self, before: &Plan, outcome: &Result<Reading, FetchError>) {
        let now = Timestamp::now();
        if let Err(e) = self.db().record(before.id, now, outcome) {
            eprintln!("ডাটাবেসে লেখা যায়নি: {e}");
        }
        if let Ok(reading) = outcome {
            if let Err(e) = self.db().add_history(before.id, now, &reading.windows) {
                eprintln!("ইতিহাসে লেখা যায়নি: {e}");
            }
            let wanted = Settings::load(&self.db()).wanted;
            let plans = self.db().plans().unwrap_or_default();
            let name = view::title(before, &plans);
            self.send(alerts::limit_alerts(&name, &before.windows, &reading.windows, now, &self.tz, wanted));
        }
    }

    pub fn login_step(&self, who: Who) -> Option<Step> {
        self.logins.step(who)
    }

    /// Signs one more account in, or an account on the list again, each into its own folder.
    pub fn start_login(self: &Arc<Self>, who: Who) {
        let (provider, folder) = match who {
            Who::New(provider) => (provider, None),
            Who::Plan(id) => match self.db().plan(id) {
                Ok(Some(plan)) if plan.provider != Provider::Manual => (plan.provider, plan.profile),
                _ => return,
            },
        };
        let Some((run, codes)) = self.logins.begin(who) else { return };
        // An account on the PC's own login gets a folder of its own from now on.
        let (folder, fresh) = match folder {
            Some(folder) => (folder, None),
            None => match profile::claim(provider) {
                Ok(folder) => (folder.clone(), Some(folder)),
                Err(e) => {
                    self.logins.fail(who, run, format!("login-এর ফোল্ডার বানানো যায়নি ({e})"));
                    return self.changed();
                }
            },
        };
        let task = tokio::spawn(self.clone().log_in(who, provider, folder, run, codes));
        self.logins.attach(who, run, task.abort_handle(), fresh);
        self.changed();
    }

    async fn log_in(self: Arc<Self>, who: Who, provider: Provider, folder: String, run: u64, codes: mpsc::Receiver<String>) {
        let report = |step| {
            if self.logins.set(who, run, step) {
                self.changed();
            }
        };
        let dir = profile::dir(&folder);
        let session = Session { report: &report, codes };
        let outcome = tokio::time::timeout(login::PATIENCE, providers::login(provider, &dir, session)).await;
        if let Err(why) = outcome.unwrap_or_else(|_| Err("১৫ মিনিটেও login শেষ হয়নি। আবার চেষ্টা করো।".into())) {
            return self.give_up(who, run, why);
        }
        report(Step::Reading);
        let reading = providers::fetch(provider, Some(&dir)).await;
        let except = match who {
            Who::Plan(id) => Some(id),
            Who::New(_) => None,
        };
        if let Ok(Reading { account: Some(email), .. }) = &reading
            && view::same_account(&self.db().plans().unwrap_or_default(), provider, email, except).is_some()
        {
            // The browser was still signed into an account that is already here.
            let why = format!("এই অ্যাকাউন্ট ({email}) আগে থেকেই আছে। ব্রাউজারে অন্য অ্যাকাউন্টে ঢুকে আবার চেষ্টা করো।");
            return self.give_up(who, run, why);
        }
        let saved = match who {
            Who::New(_) => self.db().add_account(provider, Some(&folder)),
            Who::Plan(id) => self.db().set_profile(id, Some(&folder)).map(|()| id),
        };
        let plan = saved.and_then(|id| self.db().plan(id));
        match plan {
            Ok(Some(plan)) => {
                self.logins.finish(who, run);
                self.store(&plan, &reading);
                self.changed();
            }
            Ok(None) => self.give_up(who, run, "অ্যাকাউন্টটা তালিকা থেকে সরানো হয়েছে।".into()),
            Err(e) => self.give_up(who, run, format!("ডাটাবেসে লেখা যায়নি ({e})")),
        }
    }

    fn give_up(&self, who: Who, run: u64, why: String) {
        if let Some(folder) = self.logins.fail(who, run, why) {
            profile::remove(&folder);
        }
        self.changed();
    }

    pub fn cancel_login(&self, who: Who) {
        let Some(stopped) = self.logins.stop(who) else { return };
        if let Some(folder) = stopped.fresh {
            // The program the login ran is ending; its files are free a moment later.
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(2)).await;
                profile::remove(&folder);
            });
        }
        self.changed();
    }

    pub fn send_code(&self, who: Who, code: String) {
        self.logins.send_code(who, code);
    }

    /// Adds the account the PC's own program is signed into.
    pub async fn add_pc(self: &Arc<Self>, provider: Provider) -> PcLogin {
        let plans = self.db().plans().unwrap_or_default();
        if plans.iter().any(|p| p.provider == provider && p.profile.is_none()) {
            return PcLogin::Kept;
        }
        let reading = providers::fetch(provider, None).await;
        self.keep_pc(provider, &reading)
    }

    /// Lists the PC's own login with what it read, unless its account is on the list already
    /// or the program is not signed in at all.
    pub fn keep_pc(&self, provider: Provider, reading: &Result<Reading, FetchError>) -> PcLogin {
        match reading {
            Err(e) if e.needs_login() => return PcLogin::SignedOut,
            Ok(Reading { account: Some(email), .. })
                if view::same_account(&self.db().plans().unwrap_or_default(), provider, email, None).is_some() =>
            {
                return PcLogin::Listed;
            }
            _ => {}
        }
        // Two statements: one lock is let go before the next is taken.
        let id = self.db().add_account(provider, None);
        let added = id.and_then(|id| self.db().plan(id));
        match added {
            Ok(Some(plan)) => self.store(&plan, reading),
            Ok(None) => {}
            Err(e) => eprintln!("ডাটাবেসে লেখা যায়নি: {e}"),
        }
        self.changed();
        PcLogin::Kept
    }

    /// Takes an account off the list. A login made here is signed out and its folder deleted;
    /// the PC's own programs are never signed out.
    pub async fn disconnect(&self, id: i64) -> crate::db::Result<()> {
        self.cancel_login(Who::Plan(id));
        let Some(plan) = self.db().plan(id)? else { return Ok(()) };
        if let Some(folder) = &plan.profile {
            providers::logout(plan.provider, &profile::dir(folder)).await;
        }
        self.db().delete(id)?;
        if let Some(folder) = &plan.profile {
            profile::remove(folder);
        }
        self.changed();
        Ok(())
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
