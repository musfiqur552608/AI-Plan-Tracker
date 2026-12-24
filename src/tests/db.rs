use crate::db::{Db, HistoryPoint, ManualPlan, SpeedResult};
use crate::model::{FetchError, LimitWindow, Provider, Reading, WindowKind};
use crate::renewal::Cycle;
use jiff::{Timestamp, civil::date};

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap()
}

fn reading(week_left: f64) -> Reading {
    Reading {
        tier: Some("Pro".into()),
        windows: vec![
            LimitWindow::percent("", WindowKind::FiveHour, 87.0, Some(at(9_000))),
            LimitWindow::percent("Opus", WindowKind::Weekly, week_left, None),
        ],
        account: None,
        renews_at: Some(at(50_000)),
        renew_checked_at: Some(at(40_000)),
    }
}

#[test]
fn a_reading_comes_back_exactly_as_saved() {
    let db = Db::in_memory();
    let id = db.add_account(Provider::Claude, None).unwrap();
    db.record(id, at(1_000), &Ok(reading(60.0))).unwrap();
    let p = db.plan(id).unwrap().unwrap();
    let want = reading(60.0);
    assert_eq!((p.tier, p.windows), (want.tier, want.windows));
    assert_eq!((p.detected_renewal, p.renewal_checked_at), (want.renews_at, want.renew_checked_at));
    assert_eq!((p.error, p.last_ok_at), (None, Some(at(1_000))));
}

#[test]
fn a_new_reading_replaces_limits_the_provider_no_longer_sends() {
    let db = Db::in_memory();
    let id = db.add_account(Provider::Claude, None).unwrap();
    db.record(id, at(1_000), &Ok(reading(60.0))).unwrap();
    let only_week = Reading { windows: vec![LimitWindow::percent("", WindowKind::Weekly, 50.0, None)], ..Reading::default() };
    db.record(id, at(2_000), &Ok(only_week.clone())).unwrap();
    assert_eq!(db.plan(id).unwrap().unwrap().windows, only_week.windows);
}

#[test]
fn a_failed_fetch_keeps_the_last_known_numbers_and_their_age() {
    let db = Db::in_memory();
    let id = db.add_account(Provider::Claude, None).unwrap();
    db.record(id, at(1_000), &Ok(reading(60.0))).unwrap();
    db.record(id, at(5_000), &Err(FetchError::Throttled)).unwrap();
    let p = db.plan(id).unwrap().unwrap();
    assert_eq!(p.windows, reading(60.0).windows);
    assert_eq!((p.last_ok_at, p.last_try_at), (Some(at(1_000)), Some(at(5_000))));
    assert_eq!(p.error, Some(FetchError::Throttled));
}

#[test]
fn an_unexpected_error_keeps_its_explanation() {
    let db = Db::in_memory();
    let id = db.add_account(Provider::Codex, None).unwrap();
    let error = FetchError::Unexpected("গঠন বদলে গেছে".into());
    db.record(id, at(1_000), &Err(error.clone())).unwrap();
    assert_eq!(db.plan(id).unwrap().unwrap().error, Some(error));
}

#[test]
fn being_offline_does_not_count_against_the_service() {
    let db = Db::in_memory();
    let id = db.add_account(Provider::Claude, None).unwrap();
    for _ in 0..5 {
        db.record(id, at(0), &Err(FetchError::Offline)).unwrap();
    }
    db.record(id, at(0), &Err(FetchError::Throttled)).unwrap();
    assert_eq!(db.plan(id).unwrap().unwrap().next_try_at, Some(at(300)), "the first real failure waits 5 minutes");
}

#[test]
fn success_after_failures_clears_the_error_and_the_backoff() {
    let db = Db::in_memory();
    let id = db.add_account(Provider::Claude, None).unwrap();
    for t in [1_000, 2_000, 3_000] {
        db.record(id, at(t), &Err(FetchError::Offline)).unwrap();
    }
    db.record(id, at(4_000), &Ok(reading(60.0))).unwrap();
    db.record(id, at(5_000), &Err(FetchError::Offline)).unwrap();
    let p = db.plan(id).unwrap().unwrap();
    assert_eq!(p.next_try_at, Some(at(5_000 + 5 * 60)), "first failure again, so the shortest wait");
}

#[test]
fn two_accounts_of_one_service_live_side_by_side() {
    let db = Db::in_memory();
    let home = db.add_account(Provider::Codex, None).unwrap();
    let office = db.add_account(Provider::Codex, Some("codex-1")).unwrap();
    assert_ne!(home, office);
    let plans = db.plans().unwrap();
    let folders: Vec<_> = plans.iter().map(|p| (p.provider, p.name.as_str(), p.profile.as_deref())).collect();
    assert_eq!(folders, [(Provider::Codex, "ChatGPT (Codex)", None), (Provider::Codex, "ChatGPT (Codex)", Some("codex-1"))]);
    db.set_profile(home, Some("codex-2")).unwrap();
    assert_eq!(db.plan(home).unwrap().unwrap().profile.as_deref(), Some("codex-2"));
}

#[test]
fn an_old_file_with_one_card_per_service_takes_a_second() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE plans (id INTEGER PRIMARY KEY, provider TEXT NOT NULL, name TEXT NOT NULL, tier TEXT, renewal TEXT,
            cycle TEXT NOT NULL DEFAULT 'monthly', detected_renewal INTEGER, renewal_checked_at INTEGER, balance_amount REAL,
            balance_currency TEXT, error TEXT, error_detail TEXT, failures INTEGER NOT NULL DEFAULT 0, last_ok_at INTEGER,
            last_try_at INTEGER, next_try_at INTEGER, price REAL);
         CREATE UNIQUE INDEX one_per_service ON plans(provider) WHERE provider <> 'manual';
         INSERT INTO plans (provider, name) VALUES ('claude', 'Claude');",
    )
    .unwrap();
    let db = Db::from_connection(conn).unwrap();
    db.add_account(Provider::Claude, Some("claude-1")).unwrap();
    let plans = db.plans().unwrap();
    assert_eq!(plans.iter().map(|p| p.profile.as_deref()).collect::<Vec<_>>(), [None, Some("claude-1")]);
}

#[test]
fn a_reading_keeps_the_email_and_a_failure_keeps_it_too() {
    let db = Db::in_memory();
    let id = db.add_account(Provider::Claude, None).unwrap();
    let signed = Reading { account: Some("me@example.com".into()), ..reading(60.0) };
    db.record(id, at(1_000), &Ok(signed)).unwrap();
    db.record(id, at(2_000), &Ok(reading(50.0))).unwrap();
    db.record(id, at(3_000), &Err(FetchError::SignInNeeded)).unwrap();
    assert_eq!(db.plan(id).unwrap().unwrap().email.as_deref(), Some("me@example.com"));
}

#[test]
fn the_label_is_the_owners_own() {
    let db = Db::in_memory();
    let id = db.add_account(Provider::Codex, None).unwrap();
    db.set_label(id, Some("অফিস")).unwrap();
    db.record(id, at(1_000), &Ok(Reading { account: Some("me@example.com".into()), ..reading(60.0) })).unwrap();
    let p = db.plan(id).unwrap().unwrap();
    assert_eq!((p.label.as_deref(), p.email.as_deref()), (Some("অফিস"), Some("me@example.com")));
    db.set_label(id, None).unwrap();
    assert_eq!(db.plan(id).unwrap().unwrap().label, None);
}

fn manual() -> ManualPlan {
    ManualPlan {
        name: "Perplexity".into(),
        tier: "Free".into(),
        renewal: Some(date(2027, 1, 4)),
        cycle: Cycle::Monthly,
        price: None,
        windows: vec![LimitWindow { group: String::new(), kind: WindowKind::Daily, remaining: 3.0, total: 5.0, resets_at: Some(at(9_000)) }],
    }
}

#[test]
fn a_manual_plan_can_be_saved_edited_and_deleted() {
    let db = Db::in_memory();
    let id = db.save_manual(None, &manual()).unwrap();
    let p = db.plan(id).unwrap().unwrap();
    assert_eq!((p.provider, p.name.as_str(), p.renewal, p.cycle), (Provider::Manual, "Perplexity", Some(date(2027, 1, 4)), Cycle::Monthly));
    assert_eq!(p.windows, manual().windows);

    let edited = ManualPlan { name: "Perplexity Pro".into(), windows: vec![], ..manual() };
    assert_eq!(db.save_manual(Some(id), &edited).unwrap(), id);
    let p = db.plan(id).unwrap().unwrap();
    assert_eq!((p.name.as_str(), p.windows.len()), ("Perplexity Pro", 0));

    db.delete(id).unwrap();
    assert!(db.plan(id).unwrap().is_none());
}

#[test]
fn a_renewal_date_typed_for_an_automatic_plan_survives_the_next_fetch() {
    let db = Db::in_memory();
    let id = db.add_account(Provider::Claude, None).unwrap();
    db.set_renewal(id, "Claude", Some(date(2027, 1, 4)), Cycle::Monthly).unwrap();
    db.record(id, at(1_000), &Ok(reading(60.0))).unwrap();
    let p = db.plan(id).unwrap().unwrap();
    assert_eq!((p.renewal, p.cycle), (Some(date(2027, 1, 4)), Cycle::Monthly));
}

#[test]
fn first_run_is_reported_only_once() {
    let db = Db::in_memory();
    assert!(db.take_first_run().unwrap());
    assert!(!db.take_first_run().unwrap());
}

#[test]
fn speed_results_are_listed_newest_first() {
    let db = Db::in_memory();
    let result = |t, down| SpeedResult { taken_at: at(t), down_mbps: down, up_mbps: 40.0, ping_ms: 14.0, jitter_ms: 1.5, adapter: "Ethernet".into(), link_mbps: Some(100.0), line: false, ai_down_mbps: None, ai_up_mbps: None };
    db.add_speed(&result(1_000, 90.0)).unwrap();
    db.add_speed(&result(2_000, 92.0)).unwrap();
    assert_eq!(db.recent_speeds(10).unwrap(), [result(2_000, 92.0), result(1_000, 90.0)]);
    assert_eq!(db.recent_speeds(1).unwrap().len(), 1);
}

#[test]
fn a_speed_result_keeps_the_way_claude_comes() {
    let db = Db::in_memory();
    let both = SpeedResult { line: true, ai_down_mbps: Some(58.4), ai_up_mbps: None, ..speed(1_000, 92.0) };
    db.add_speed(&both).unwrap();
    assert_eq!(db.recent_speeds(1).unwrap(), [both]);
}

fn speed(t: i64, down: f64) -> SpeedResult {
    SpeedResult { taken_at: at(t), down_mbps: down, up_mbps: 40.0, ping_ms: 14.0, jitter_ms: 1.5, adapter: "Ethernet".into(), link_mbps: Some(100.0), line: false, ai_down_mbps: None, ai_up_mbps: None }
}

#[test]
fn an_old_database_gains_the_new_parts_and_keeps_its_rows() {
    // The tables exactly as the first version of the site made them.
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE plans (id INTEGER PRIMARY KEY, provider TEXT NOT NULL, name TEXT NOT NULL, tier TEXT, renewal TEXT,
            cycle TEXT NOT NULL DEFAULT 'monthly', detected_renewal INTEGER, renewal_checked_at INTEGER, balance_amount REAL,
            balance_currency TEXT, error TEXT, error_detail TEXT, failures INTEGER NOT NULL DEFAULT 0, last_ok_at INTEGER,
            last_try_at INTEGER, next_try_at INTEGER);
         INSERT INTO plans (provider, name, renewal) VALUES ('claude', 'Claude', '2027-01-04');
         CREATE TABLE speedtests (id INTEGER PRIMARY KEY, taken_at INTEGER NOT NULL, down_mbps REAL NOT NULL, up_mbps REAL NOT NULL,
            ping_ms REAL NOT NULL, jitter_ms REAL NOT NULL, adapter TEXT NOT NULL, link_mbps REAL);
         INSERT INTO speedtests (taken_at, down_mbps, up_mbps, ping_ms, jitter_ms, adapter) VALUES (1000, 58.9, 93.4, 4.3, 0.6, 'Ethernet');",
    )
    .unwrap();
    let db = Db::from_connection(conn).unwrap();
    let plans = db.plans().unwrap();
    assert_eq!(plans.len(), 1);
    assert_eq!((plans[0].name.as_str(), plans[0].renewal, plans[0].price), ("Claude", Some(date(2027, 1, 4)), None));
    let old = &db.recent_speeds(5).unwrap()[0];
    assert_eq!((old.down_mbps, old.line, old.ai_down_mbps, old.ai_down()), (58.9, false, None, Some(58.9)), "measured on Cloudflare alone");
    db.set_price(plans[0].id, Some(20.0)).unwrap();
    assert_eq!(db.plan(plans[0].id).unwrap().unwrap().price, Some(20.0));
    assert!(db.history_since(at(0)).unwrap().is_empty());
    // The new tables are there too.
    assert!(db.mark_notified("x", at(1)).unwrap());
}

#[test]
fn a_deepseek_row_from_before_becomes_hand_written() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE plans (id INTEGER PRIMARY KEY, provider TEXT NOT NULL, name TEXT NOT NULL, tier TEXT, renewal TEXT,
            cycle TEXT NOT NULL DEFAULT 'monthly', detected_renewal INTEGER, renewal_checked_at INTEGER, balance_amount REAL,
            balance_currency TEXT, error TEXT, error_detail TEXT, failures INTEGER NOT NULL DEFAULT 0, last_ok_at INTEGER,
            last_try_at INTEGER, next_try_at INTEGER);
         INSERT INTO plans (provider, name, balance_amount, balance_currency) VALUES ('deepseek', 'DeepSeek', 4.2, 'USD');",
    )
    .unwrap();
    let db = Db::from_connection(conn).unwrap();
    let plans = db.plans().unwrap();
    assert_eq!((plans[0].provider, plans[0].name.as_str()), (Provider::Manual, "DeepSeek"));
}

#[test]
fn history_comes_back_oldest_first_and_prunes() {
    let db = Db::in_memory();
    let id = db.add_account(Provider::Claude, None).unwrap();
    db.add_history(id, at(2_000), &reading(50.0).windows).unwrap();
    db.add_history(id, at(1_000), &reading(60.0).windows).unwrap();
    let points = db.history_since(at(0)).unwrap();
    assert_eq!(points.iter().map(|p| p.at).collect::<Vec<_>>(), [at(1_000), at(1_000), at(2_000), at(2_000)]);
    assert_eq!(points[0], HistoryPoint { plan_id: id, group: String::new(), kind: WindowKind::FiveHour, at: at(1_000), pct: 87.0, resets_at: Some(at(9_000)) });
    assert_eq!((points[1].group.as_str(), points[1].kind, points[1].pct), ("Opus", WindowKind::Weekly, 60.0));
    assert_eq!(db.history_since(at(1_500)).unwrap().len(), 2);
    assert_eq!(db.prune_history(at(1_500)).unwrap(), 2);
    assert_eq!(db.history_since(at(0)).unwrap().len(), 2);
}

#[test]
fn history_goes_with_its_plan() {
    let db = Db::in_memory();
    let id = db.save_manual(None, &manual()).unwrap();
    db.add_history(id, at(1_000), &manual().windows).unwrap();
    db.delete(id).unwrap();
    assert!(db.history_since(at(0)).unwrap().is_empty());
}

#[test]
fn a_notification_key_is_new_only_once() {
    let db = Db::in_memory();
    assert!(db.mark_notified("renew:1:2026-12-27:3", at(1_000)).unwrap());
    assert!(!db.mark_notified("renew:1:2026-12-27:3", at(2_000)).unwrap());
    assert!(db.mark_notified("renew:1:2026-12-27:0", at(2_000)).unwrap());
}

#[test]
fn settings_round_trip() {
    let db = Db::in_memory();
    assert_eq!(db.setting("currency").unwrap(), None);
    db.set_setting("currency", "dollar").unwrap();
    db.set_setting("currency", "taka").unwrap();
    assert_eq!(db.setting("currency").unwrap().as_deref(), Some("taka"));
}

#[test]
fn a_price_is_kept_per_plan() {
    let db = Db::in_memory();
    let claude = db.add_account(Provider::Claude, None).unwrap();
    let codex = db.add_account(Provider::Codex, None).unwrap();
    let typed = db.save_manual(None, &ManualPlan { price: Some(2_400.0), ..manual() }).unwrap();
    db.set_price(claude, Some(20.0)).unwrap();
    db.record(claude, at(1_000), &Ok(reading(60.0))).unwrap();
    let price = |id| db.plan(id).unwrap().unwrap().price;
    assert_eq!((price(claude), price(codex), price(typed)), (Some(20.0), None, Some(2_400.0)));
    db.save_manual(Some(typed), &ManualPlan { price: None, ..manual() }).unwrap();
    db.set_price(claude, None).unwrap();
    assert_eq!((price(claude), price(typed)), (None, None));
}

#[test]
fn speeds_since_skips_older_results() {
    let db = Db::in_memory();
    for (t, down) in [(3_000, 52.0), (1_000, 50.0), (2_000, 51.0)] {
        db.add_speed(&speed(t, down)).unwrap();
    }
    assert_eq!(db.speeds_since(at(2_000)).unwrap(), [speed(2_000, 51.0), speed(3_000, 52.0)]);
}
