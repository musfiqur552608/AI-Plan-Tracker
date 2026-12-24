//! Everything the site remembers, in one SQLite file.

use crate::model::{FetchError, LimitWindow, Provider, Reading, WindowKind};
use crate::renewal::Cycle;
use crate::schedule;
use jiff::{Timestamp, civil::Date};
use rusqlite::{Connection, Row, params};
use std::path::Path;

pub type Result<T> = rusqlite::Result<T>;

const SCHEMA: &str = "
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS plans (
    id INTEGER PRIMARY KEY,
    provider TEXT NOT NULL,
    name TEXT NOT NULL,
    tier TEXT,
    renewal TEXT,
    cycle TEXT NOT NULL DEFAULT 'monthly',
    detected_renewal INTEGER,
    renewal_checked_at INTEGER,
    balance_amount REAL,
    balance_currency TEXT,
    error TEXT,
    error_detail TEXT,
    failures INTEGER NOT NULL DEFAULT 0,
    last_ok_at INTEGER,
    last_try_at INTEGER,
    next_try_at INTEGER,
    price REAL
);
CREATE TABLE IF NOT EXISTS windows (
    plan_id INTEGER NOT NULL REFERENCES plans(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    grouping TEXT NOT NULL,
    kind TEXT NOT NULL,
    remaining REAL NOT NULL,
    total REAL NOT NULL,
    resets_at INTEGER,
    PRIMARY KEY (plan_id, position)
);
CREATE TABLE IF NOT EXISTS speedtests (
    id INTEGER PRIMARY KEY,
    taken_at INTEGER NOT NULL,
    down_mbps REAL NOT NULL,
    up_mbps REAL NOT NULL,
    ping_ms REAL NOT NULL,
    jitter_ms REAL NOT NULL,
    adapter TEXT NOT NULL,
    link_mbps REAL,
    line INTEGER NOT NULL DEFAULT 0,
    ai_down_mbps REAL,
    ai_up_mbps REAL
);
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS usage_history (
    plan_id INTEGER NOT NULL REFERENCES plans(id) ON DELETE CASCADE,
    grouping TEXT NOT NULL,
    kind TEXT NOT NULL,
    at INTEGER NOT NULL,
    pct REAL NOT NULL,
    resets_at INTEGER
);
CREATE INDEX IF NOT EXISTS usage_history_at ON usage_history(at);
CREATE TABLE IF NOT EXISTS notified (key TEXT PRIMARY KEY, at INTEGER NOT NULL);
";

/// Columns added after the first version, for files made by it.
const ADDED_COLUMNS: [(&str, &str, &str); 7] = [
    ("plans", "price", "REAL"),
    ("plans", "profile", "TEXT"),
    ("plans", "email", "TEXT"),
    ("plans", "label", "TEXT"),
    ("speedtests", "line", "INTEGER NOT NULL DEFAULT 0"),
    ("speedtests", "ai_down_mbps", "REAL"),
    ("speedtests", "ai_up_mbps", "REAL"),
];

#[derive(Clone, Debug)]
pub struct Plan {
    pub id: i64,
    pub provider: Provider,
    pub name: String,
    pub tier: Option<String>,
    /// Typed by the user; wins over `detected_renewal`.
    pub renewal: Option<Date>,
    pub cycle: Cycle,
    /// What one cycle costs, in the currency chosen in settings.
    pub price: Option<f64>,
    /// The folder under `data/profiles` that holds this account's login; none means the PC's own program's.
    pub profile: Option<String>,
    /// The login's email, as the service last said it.
    pub email: Option<String>,
    /// What the owner calls this account; wins over the email.
    pub label: Option<String>,
    pub detected_renewal: Option<Timestamp>,
    pub renewal_checked_at: Option<Timestamp>,
    pub windows: Vec<LimitWindow>,
    pub error: Option<FetchError>,
    pub last_ok_at: Option<Timestamp>,
    pub last_try_at: Option<Timestamp>,
    pub next_try_at: Option<Timestamp>,
}

pub struct ManualPlan {
    pub name: String,
    pub tier: String,
    pub renewal: Option<Date>,
    pub cycle: Cycle,
    pub price: Option<f64>,
    pub windows: Vec<LimitWindow>,
}

/// One limit as it stood at one reading.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryPoint {
    pub plan_id: i64,
    pub group: String,
    pub kind: WindowKind,
    pub at: Timestamp,
    pub pct: f64,
    pub resets_at: Option<Timestamp>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpeedResult {
    pub taken_at: Timestamp,
    pub down_mbps: f64,
    pub up_mbps: f64,
    pub ping_ms: f64,
    pub jitter_ms: f64,
    pub adapter: String,
    pub link_mbps: Option<f64>,
    /// The big numbers came from OVH's nearest test server (fast.com's, for one test on 18 Dec 2026);
    /// false when Cloudflare was all there was.
    pub line: bool,
    /// Cloudflare, the way Claude and ChatGPT come, measured beside the line: only when `line` is true.
    pub ai_down_mbps: Option<f64>,
    pub ai_up_mbps: Option<f64>,
}

impl SpeedResult {
    /// On a test of Cloudflare alone the big number is that way already.
    pub fn ai_down(&self) -> Option<f64> {
        if self.line { self.ai_down_mbps } else { Some(self.down_mbps) }
    }
}

pub struct Db {
    conn: Connection,
}

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        Db::prepare(Connection::open(path)?)
    }

    #[cfg(test)]
    pub fn in_memory() -> Db {
        Db::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    #[cfg(test)]
    pub fn from_connection(conn: Connection) -> Result<Db> {
        Db::prepare(conn)
    }

    fn prepare(conn: Connection) -> Result<Db> {
        conn.execute_batch(SCHEMA)?;
        for (table, column, kind) in ADDED_COLUMNS {
            let present: bool = conn.query_row(
                &format!("SELECT count(*) FROM pragma_table_info('{table}') WHERE name = ?"),
                [column],
                |r| r.get(0),
            )?;
            if !present {
                conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}"))?;
            }
        }
        // One card per service until December 2026.
        conn.execute_batch("DROP INDEX IF EXISTS one_per_service")?;
        // DeepSeek was read with an API key until December 2026; its cards are hand-written now.
        conn.execute("UPDATE plans SET provider = 'manual' WHERE provider = 'deepseek'", [])?;
        Ok(Db { conn })
    }

    pub fn plans(&self) -> Result<Vec<Plan>> {
        let mut plans: Vec<Plan> = self
            .conn
            .prepare_cached("SELECT * FROM plans ORDER BY id")?
            .query_map([], plan_from_row)?
            .collect::<Result<_>>()?;
        for plan in &mut plans {
            plan.windows = self.windows(plan.id)?;
        }
        Ok(plans)
    }

    pub fn plan(&self, id: i64) -> Result<Option<Plan>> {
        Ok(self.plans()?.into_iter().find(|p| p.id == id))
    }

    fn windows(&self, plan_id: i64) -> Result<Vec<LimitWindow>> {
        self.conn
            .prepare_cached("SELECT * FROM windows WHERE plan_id = ? ORDER BY position")?
            .query_map([plan_id], |row| {
                Ok(LimitWindow {
                    group: row.get("grouping")?,
                    kind: WindowKind::parse(&row.get::<_, String>("kind")?).unwrap_or(WindowKind::Other),
                    remaining: row.get("remaining")?,
                    total: row.get("total")?,
                    resets_at: time(row, "resets_at")?,
                })
            })?
            .collect()
    }

    fn replace_windows(&self, plan_id: i64, windows: &[LimitWindow]) -> Result<()> {
        self.conn.execute("DELETE FROM windows WHERE plan_id = ?", [plan_id])?;
        for (position, w) in windows.iter().enumerate() {
            self.conn.execute(
                "INSERT INTO windows VALUES (?, ?, ?, ?, ?, ?, ?)",
                params![plan_id, position as i64, w.group, w.kind.as_str(), w.remaining, w.total, w.resets_at.map(|t| t.as_second())],
            )?;
        }
        Ok(())
    }

/// A new card for one account of a service; `profile` is the folder of its login.
    pub fn add_account(&self, provider: Provider, profile: Option<&str>) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO plans (provider, name, profile) VALUES (?, ?, ?)",
            params![provider.as_str(), provider.default_name(), profile],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn set_profile(&self, id: i64, profile: Option<&str>) -> Result<()> {
        self.conn.execute("UPDATE plans SET profile = ? WHERE id = ?", params![profile, id])?;
        Ok(())
    }

    pub fn set_label(&self, id: i64, label: Option<&str>) -> Result<()> {
        self.conn.execute("UPDATE plans SET label = ? WHERE id = ?", params![label, id])?;
        Ok(())
    }

    pub fn save_manual(&self, id: Option<i64>, plan: &ManualPlan) -> Result<i64> {
        let tx = self.conn.unchecked_transaction()?;
        let id = match id {
            Some(id) => id,
            None => {
                tx.execute("INSERT INTO plans (provider, name) VALUES ('manual', '')", [])?;
                tx.last_insert_rowid()
            }
        };
        tx.execute("UPDATE plans SET tier = NULLIF(?, ''), price = ? WHERE id = ?", params![plan.tier, plan.price, id])?;
        self.set_renewal(id, &plan.name, plan.renewal, plan.cycle)?;
        self.replace_windows(id, &plan.windows)?;
        tx.commit()?;
        Ok(id)
    }

    pub fn set_renewal(&self, id: i64, name: &str, renewal: Option<Date>, cycle: Cycle) -> Result<()> {
        self.conn.execute(
            "UPDATE plans SET name = ?, renewal = ?, cycle = ? WHERE id = ?",
            params![name, renewal.map(|d| d.to_string()), cycle.as_str(), id],
        )?;
        Ok(())
    }

    pub fn set_price(&self, id: i64, price: Option<f64>) -> Result<()> {
        self.conn.execute("UPDATE plans SET price = ? WHERE id = ?", params![price, id])?;
        Ok(())
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        self.conn
            .query_row("SELECT value FROM settings WHERE key = ?", [key], |r| r.get(0))
            .map(Some)
            .or_else(|e| if e == rusqlite::Error::QueryReturnedNoRows { Ok(None) } else { Err(e) })
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute("INSERT INTO settings VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value", [key, value])?;
        Ok(())
    }

    pub fn add_history(&self, plan_id: i64, at: Timestamp, windows: &[LimitWindow]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for w in windows {
            tx.execute(
                "INSERT INTO usage_history VALUES (?, ?, ?, ?, ?, ?)",
                params![plan_id, w.group, w.kind.as_str(), at.as_second(), w.remaining_pct(), w.resets_at.map(|t| t.as_second())],
            )?;
        }
        tx.commit()
    }

    /// Oldest first.
    pub fn history_since(&self, since: Timestamp) -> Result<Vec<HistoryPoint>> {
        self.conn
            .prepare_cached("SELECT * FROM usage_history WHERE at >= ? ORDER BY at, rowid")?
            .query_map([since.as_second()], |row| {
                Ok(HistoryPoint {
                    plan_id: row.get("plan_id")?,
                    group: row.get("grouping")?,
                    kind: WindowKind::parse(&row.get::<_, String>("kind")?).unwrap_or(WindowKind::Other),
                    at: time(row, "at")?.unwrap_or(Timestamp::UNIX_EPOCH),
                    pct: row.get("pct")?,
                    resets_at: time(row, "resets_at")?,
                })
            })?
            .collect()
    }

    pub fn prune_history(&self, before: Timestamp) -> Result<usize> {
        self.conn.execute("DELETE FROM usage_history WHERE at < ?", [before.as_second()])
    }

    /// True only the first time a key is seen, so each notification goes out once.
    pub fn mark_notified(&self, key: &str, at: Timestamp) -> Result<bool> {
        Ok(self.conn.execute("INSERT OR IGNORE INTO notified VALUES (?, ?)", params![key, at.as_second()])? == 1)
    }

    /// A success replaces the numbers; a failure only notes the reason and keeps them.
    pub fn record(&self, id: i64, now: Timestamp, outcome: &std::result::Result<Reading, FetchError>) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        match outcome {
            Ok(r) => {
                tx.execute(
                    "UPDATE plans SET tier = COALESCE(?, tier), email = COALESCE(?, email), detected_renewal = ?, renewal_checked_at = ?,
                     error = NULL, error_detail = NULL, failures = 0,
                     last_ok_at = ?, last_try_at = ?, next_try_at = ? WHERE id = ?",
                    params![
                        r.tier,
                        r.account,
                        r.renews_at.map(|t| t.as_second()),
                        r.renew_checked_at.map(|t| t.as_second()),
                        now.as_second(),
                        now.as_second(),
                        schedule::after_success(now, &r.windows).as_second(),
                        id
                    ],
                )?;
                self.replace_windows(id, &r.windows)?;
            }
            Err(e) => {
                let counted = i64::from(*e != FetchError::Offline);
                let failures: i64 = tx.query_row("SELECT failures + ? FROM plans WHERE id = ?", [counted, id], |r| r.get(0))?;
                let detail = if let FetchError::Unexpected(text) = e { Some(text) } else { None };
                tx.execute(
                    "UPDATE plans SET error = ?, error_detail = ?, failures = ?, last_try_at = ?, next_try_at = ? WHERE id = ?",
                    params![e.code(), detail, failures, now.as_second(), schedule::after_failure(now, failures, e).as_second(), id],
                )?;
            }
        }
        tx.commit()
    }

    pub fn delete(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM plans WHERE id = ?", [id])?;
        Ok(())
    }

    /// True exactly once in the lifetime of the database file.
    pub fn take_first_run(&self) -> Result<bool> {
        Ok(self.conn.execute("INSERT OR IGNORE INTO settings VALUES ('started', '1')", [])? == 1)
    }

    pub fn add_speed(&self, s: &SpeedResult) -> Result<()> {
        self.conn.execute(
            "INSERT INTO speedtests (taken_at, down_mbps, up_mbps, ping_ms, jitter_ms, adapter, link_mbps, line, ai_down_mbps, ai_up_mbps)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![s.taken_at.as_second(), s.down_mbps, s.up_mbps, s.ping_ms, s.jitter_ms, s.adapter, s.link_mbps, s.line, s.ai_down_mbps, s.ai_up_mbps],
        )?;
        Ok(())
    }

    pub fn recent_speeds(&self, limit: u32) -> Result<Vec<SpeedResult>> {
        self.conn
            .prepare_cached("SELECT * FROM speedtests ORDER BY taken_at DESC, id DESC LIMIT ?")?
            .query_map([limit], speed_from_row)?
            .collect()
    }

    /// Oldest first.
    pub fn speeds_since(&self, since: Timestamp) -> Result<Vec<SpeedResult>> {
        self.conn
            .prepare_cached("SELECT * FROM speedtests WHERE taken_at >= ? ORDER BY taken_at, id")?
            .query_map([since.as_second()], speed_from_row)?
            .collect()
    }
}

fn speed_from_row(row: &Row) -> Result<SpeedResult> {
    Ok(SpeedResult {
        taken_at: time(row, "taken_at")?.unwrap_or(Timestamp::UNIX_EPOCH),
        down_mbps: row.get("down_mbps")?,
        up_mbps: row.get("up_mbps")?,
        ping_ms: row.get("ping_ms")?,
        jitter_ms: row.get("jitter_ms")?,
        adapter: row.get("adapter")?,
        link_mbps: row.get("link_mbps")?,
        line: row.get("line")?,
        ai_down_mbps: row.get("ai_down_mbps")?,
        ai_up_mbps: row.get("ai_up_mbps")?,
    })
}

fn time(row: &Row, column: &str) -> Result<Option<Timestamp>> {
    Ok(row.get::<_, Option<i64>>(column)?.and_then(|s| Timestamp::from_second(s).ok()))
}

fn plan_from_row(row: &Row) -> Result<Plan> {
    let text = |column: &str| row.get::<_, Option<String>>(column);
    let detail = text("error_detail")?.unwrap_or_default();
    Ok(Plan {
        id: row.get("id")?,
        provider: Provider::parse(&row.get::<_, String>("provider")?).unwrap_or(Provider::Manual),
        name: row.get("name")?,
        tier: text("tier")?,
        renewal: text("renewal")?.and_then(|d| d.parse().ok()),
        cycle: Cycle::parse(&row.get::<_, String>("cycle")?).unwrap_or(Cycle::Monthly),
        price: row.get("price")?,
        profile: text("profile")?,
        email: text("email")?,
        label: text("label")?,
        detected_renewal: time(row, "detected_renewal")?,
        renewal_checked_at: time(row, "renewal_checked_at")?,
        windows: Vec::new(),
        error: text("error")?.map(|code| FetchError::from_code(&code, detail)),
        last_ok_at: time(row, "last_ok_at")?,
        last_try_at: time(row, "last_try_at")?,
        next_try_at: time(row, "next_try_at")?,
    })
}
