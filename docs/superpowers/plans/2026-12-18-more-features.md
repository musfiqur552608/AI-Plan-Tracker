# More features and a fuller look: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add notifications, usage history with a forecast and chart, countdowns, prices with a calendar, speed history with an automatic test, start-with-Windows and a settings page to the plan tracker.

**Architecture:** Pure decision modules (forecast, alerts, calendar, stats, settings) with unit tests; thin Windows modules (toast, autostart) checked by hand; the existing `App` background loop wires them; maud pages render SVG charts on the server and `app.js` adds only a hover readout.

**Tech Stack:** Rust 2024, axum 0.8, maud 0.28, rusqlite 0.44, jiff 1.1; new: `windows` (features `UI_Notifications`, `Data_Xml_Dom`, `Win32_System_Console`), `winreg`.

**Spec:** `docs/superpowers/specs/2026-12-18-more-features-design.md`

## Global Constraints

- No git repository: there are no commit steps. Each task ends with `cargo test` green.
- Every cargo call in Bash starts with `export RUSTUP_HOME='D:\dev\rustup' CARGO_HOME='D:\dev\cargo' PATH="/d/dev/cargo/bin:/d/dev/winlibs/mingw64/bin:$PATH"`.
- CSP is `'self'` only: no inline script, no `style` attribute; SVG presentation attributes are allowed.
- Bangla interface, তুমি; dates and durations through `fmt::bn`, measured values (%, Mbps, clock, money) in Latin digits.
- New columns only via `ALTER TABLE ... ADD COLUMN` when `pragma table_info` lacks them; existing rows survive.
- Only HKCU registry; never admin.
- Low threshold for alerts = `view::LOW_PCT` (25.0). Renew alert days: 3 and 0. History kept 35 days. Speed slots: সকাল 6–12, দুপুর 12–17, সন্ধ্যা 17–21, রাত 21–6.
- Visual rules from DESIGN.md: existing tokens, cards, brand ring colours; charts follow the dataviz skill (2px lines, ≥8px markers, recessive grid, legend for ≥2 series, hover readout, palette validated on the dark surface).
- Tests live in `src/tests/<module>.rs` and are listed in `src/tests/mod.rs`.

## Review Focus

1. An old `tracker.db` (no `price`, no new tables) opens with all plans and speed results intact. → test `an_old_database_gains_the_new_parts_and_keeps_its_rows` (Task 1).
2. The PC slept through a reset, so a limit jumps from 0 straight to 100: exactly one "open again" alert, no "low". → test `a_jump_from_empty_to_full_is_only_open_again` (Task 3).
3. A window that appears or disappears between readings (a new model group) raises nothing. → test `windows_without_a_partner_raise_nothing` (Task 3).
4. Prices typed as "1,999", "৳ 2000" or "২০০০" are read; "-5" and "abc" are refused. → test `prices_accept_commas_signs_and_bangla_digits` (Task 6).
5. A forecast for a window already past its reset, at 100%, or of kind Other says nothing and never panics. → test `no_forecast_without_a_known_live_window` (Task 2).

---

### Task 1: Storage for history, prices, alerts and settings

**Files:**
- Modify: `src/db.rs`
- Test: `src/tests/db.rs`

**Interfaces:**
- Produces:
  - `Plan.price: Option<f64>`; `ManualPlan.price: Option<f64>`
  - `Db::set_price(&self, id: i64, price: Option<f64>) -> Result<()>`
  - `Db::setting(&self, key: &str) -> Result<Option<String>>`, `Db::set_setting(&self, key: &str, value: &str) -> Result<()>`
  - `pub struct HistoryPoint { pub plan_id: i64, pub group: String, pub kind: WindowKind, pub at: Timestamp, pub pct: f64, pub resets_at: Option<Timestamp> }`
  - `Db::add_history(&self, plan_id: i64, at: Timestamp, windows: &[LimitWindow]) -> Result<()>`
  - `Db::history_since(&self, since: Timestamp) -> Result<Vec<HistoryPoint>>` (oldest first)
  - `Db::prune_history(&self, before: Timestamp) -> Result<usize>`
  - `Db::mark_notified(&self, key: &str, at: Timestamp) -> Result<bool>` (true only the first time)
  - `Db::speeds_since(&self, since: Timestamp) -> Result<Vec<SpeedResult>>` (oldest first)

- [ ] **Step 1: Write the failing tests** `an_old_database_gains_the_new_parts_and_keeps_its_rows` (build a connection with the old `plans` table only, insert one row, `Db::prepare`, assert the plan is there with `price == None`), `history_comes_back_oldest_first_and_prunes`, `a_notification_key_is_new_only_once`, `settings_round_trip`, `a_price_is_kept_per_plan`, `speeds_since_skips_older_results`.
- [ ] **Step 2: Run** `cargo test tests::db` — expect compile errors for the missing items.
- [ ] **Step 3: Implement.** Schema adds `usage_history(plan_id REFERENCES plans ON DELETE CASCADE, grouping, kind, at, pct, resets_at)` with an index on `at`, and `notified(key TEXT PRIMARY KEY, at INTEGER)`; `prepare` adds `plans.price REAL` when missing. Expose a `#[cfg(test)] Db::from_connection(Connection) -> Result<Db>` for the old-schema test.
- [ ] **Step 4: Run** `cargo test` — all pass.

### Task 2: Forecast and countdown in the view

**Files:**
- Create: `src/forecast.rs`
- Modify: `src/view.rs`, `src/main.rs` (mod), `src/web/pages/home.rs`
- Test: `src/tests/forecast.rs`, `src/tests/view.rs`

**Interfaces:**
- Produces:
  - `pub enum Forecast { EmptiesAt(Timestamp), Lasts }`
  - `pub fn length(kind: WindowKind) -> Option<SignedDuration>` (5 h, 24 h, 7 d, 30 d, None for Other)
  - `pub fn forecast(w: &LimitWindow, now: Timestamp) -> Option<Forecast>` — rule from the spec §2 (silent under a tenth of the window elapsed or under 2% used).
  - `PlanView.forecast: Option<(String, bool)>` — text and whether it warns, for the lead row's tightest window: "এই হারে চললে {moment} শেষ হবে" (warn) or "এই হারে চললে reset পর্যন্ত টিকবে".
  - `Row.blocked` text becomes "{moment} পর্যন্ত বন্ধ, আর {duration}" with `fmt::left(at, now) -> String` ("২ ঘণ্টা ১০ মিনিট", "৩ দিন", "৫ মিনিট").
  - Every reset `small` on every card shows ", আর {duration}".
- [ ] **Step 1: Write the failing tests** `a_steady_week_runs_out_before_its_reset` (weekly, reset in 3 d, 40% left → EmptiesAt ≈ now + 2 d), `a_light_week_lasts_until_reset`, `no_forecast_without_a_known_live_window` (reset in the past; pct 100; kind Other; under 2% used → None), `a_closed_limit_counts_down`, `fmt_left_reads_hours_and_minutes`.
- [ ] **Step 2: Run** `cargo test forecast view fmt` — fails to compile.
- [ ] **Step 3: Implement** the functions above; render `p.forecast` under the limits in `plan_card` (class `warn` when warning).
- [ ] **Step 4: Run** `cargo test` — all pass.

### Task 3: Which alerts to send

**Files:**
- Create: `src/alerts.rs`
- Modify: `src/main.rs` (mod)
- Test: `src/tests/alerts.rs`

**Interfaces:**
- Consumes: `Settings` (Task 4) — to keep Task 3 independent it takes `Wanted { low: bool, open: bool, renew: bool }` defined here and re-exported by settings.
- Produces:
  - `pub struct Alert { pub title: String, pub body: String }`
  - `pub fn limit_alerts(name: &str, before: &[LimitWindow], after: &[LimitWindow], now: Timestamp, tz: &TimeZone, wanted: Wanted) -> Vec<Alert>` — windows matched by (group, kind); Low when before > 25 ≥ after > 0, Empty when before > 0 ≥ after, Open when before ≤ 0 < after (and only Open).
  - `pub fn renew_alerts(plans: &[Plan], now: Timestamp, tz: &TimeZone) -> Vec<(String, Alert)>` — key `"renew:{plan_id}:{date}:{days}"` for days 3 and 0, using `view::renewal_date`, which becomes `pub`.
- [ ] **Step 1: Write the failing tests** `a_limit_dropping_under_a_quarter_warns_once`, `an_empty_limit_says_when_it_opens`, `a_jump_from_empty_to_full_is_only_open_again`, `windows_without_a_partner_raise_nothing`, `switched_off_alerts_are_not_made`, `a_model_group_is_named`, `renewals_alert_three_days_before_and_on_the_day`.
- [ ] **Step 2: Run** `cargo test alerts` — fails to compile.
- [ ] **Step 3: Implement.** Texts exactly as in the spec table; kind names via the existing `kind_name` wording ("৫ ঘণ্টার", "সপ্তাহের", "দিনের", "মাসের").
- [ ] **Step 4: Run** `cargo test` — all pass.

### Task 4: Settings

**Files:**
- Create: `src/settings.rs`
- Modify: `src/main.rs` (mod)
- Test: `src/tests/settings.rs`

**Interfaces:**
- Consumes: `Db::setting`, `Db::set_setting` (Task 1), `alerts::Wanted` (Task 3), `web::forms::Fields`.
- Produces:
  - `pub enum Currency { Taka, Dollar }` with `symbol() -> &'static str` ("৳", "$")
  - `pub struct Settings { pub wanted: Wanted, pub speed_every_hours: Option<u32>, pub currency: Currency }`, `Default` = all alerts on, no automatic test, Taka.
  - `Settings::load(db: &Db) -> Settings`, `Settings::save(&self, db: &Db) -> Result<()>`
  - `pub fn parse(fields: &Fields) -> Settings` (unchecked boxes mean off; hours only 3, 6 or 12, else off).
- [ ] **Step 1: Write the failing tests** `defaults_before_anything_is_saved`, `saved_settings_come_back`, `a_form_without_boxes_turns_alerts_off`, `only_known_intervals_are_taken`.
- [ ] **Step 2: Run** `cargo test settings` — fails.
- [ ] **Step 3: Implement**, keys `alert_low`, `alert_open`, `alert_renew`, `speed_every`, `currency`.
- [ ] **Step 4: Run** `cargo test` — all pass.

### Task 5: Toasts and start-with-Windows (Windows only, checked by hand)

**Files:**
- Create: `src/toast.rs`, `src/autostart.rs`
- Modify: `Cargo.toml`, `src/main.rs`

**Interfaces:**
- Produces:
  - `toast::register()` — writes `HKCU\Software\Classes\AppUserModelId\PlanTracker.AIPlans\DisplayName = "আমার AI প্ল্যান"`.
  - `toast::show(alert: &Alert, open: &str) -> Result<(), String>` — toast XML with `launch="{open}" activationType="protocol"`, title and body escaped.
  - `autostart::enabled() -> bool`, `autostart::set(on: bool) -> Result<(), String>` — value `PlanTracker` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` = `"<current_exe>" --autostart`.
  - `main`: `--autostart` sets the work folder to the exe's folder, calls `FreeConsole`, and does not open a page; `USAGE` lists it.
- [ ] **Step 1: Add dependencies** and implement; `cargo build`.
- [ ] **Step 2: Check by hand** with a throwaway `plan-tracker toast-test` call made from a scratch script (not shipped): one toast appears titled "আমার AI প্ল্যান"; `autostart::set(true)` then `reg query` shows the value; `set(false)` removes it.

### Task 6: Prices, totals and the calendar

**Files:**
- Create: `src/calendar.rs`
- Modify: `src/web/forms.rs`, `src/web/pages/form.rs`, `src/web/mod.rs` (save price), `src/view.rs` (hint names the service), `src/main.rs` (mod)
- Test: `src/tests/calendar.rs`, `src/tests/forms.rs`, `src/tests/view.rs`

**Interfaces:**
- Consumes: `Plan.price`, `Db::set_price` (Task 1), `view::renewal_date` (Task 3).
- Produces:
  - `pub fn parse_price(text: &str) -> Result<Option<f64>, ()>` in forms (empty → None).
  - `pub fn weeks(today: Date) -> Vec<[Date; 7]>` — 5 rows from the Sunday on or before today.
  - `pub fn dates_in(plan: &Plan, from: Date, to: Date, tz: &TimeZone) -> Vec<Date>` — every occurrence by the plan's cycle (detected dates repeat monthly unless the cycle says otherwise).
  - `pub fn monthly_total(plans: &[Plan]) -> Option<f64>` — monthly + yearly ÷ 12, Once excluded, None when no plan has a price.
  - `pub fn left_this_month(plans: &[Plan], today: Date, tz: &TimeZone) -> f64` — prices of dates from today to the month's last day.
- [ ] **Step 1: Write the failing tests** `prices_accept_commas_signs_and_bangla_digits`, `five_weeks_start_on_sunday`, `a_monthly_plan_shows_twice_in_five_weeks_when_it_falls_so`, `a_yearly_plan_counts_a_twelfth`, `a_one_time_plan_is_not_monthly`, `what_is_left_this_month`, `the_check_hint_names_the_service`.
- [ ] **Step 2: Run** `cargo test calendar forms view` — fails.
- [ ] **Step 3: Implement**; the plan form shows "দাম" (number, `inputmode="decimal"`) beside the cycle for automatic and manual plans; `save_plan` and `create` store it.
- [ ] **Step 4: Run** `cargo test` — all pass.

### Task 7: Speed statistics

**Files:**
- Create: `src/stats.rs`
- Modify: `src/schedule.rs`, `src/main.rs` (mod)
- Test: `src/tests/stats.rs`, `src/tests/schedule.rs`

**Interfaces:**
- Produces:
  - `pub enum Slot { Morning, Noon, Evening, Night }` with `name() -> &'static str` ("সকাল", "দুপুর", "সন্ধ্যা", "রাত") and `of(hour: i8) -> Slot`.
  - `pub fn slots(results: &[SpeedResult], tz: &TimeZone) -> Vec<(Slot, f64, usize)>` — average download and count, only slots with results, in day order.
  - `schedule::speed_due(last: Option<Timestamp>, every_hours: Option<u32>, now: Timestamp) -> bool`.
- [ ] **Step 1: Write the failing tests** `night_runs_from_nine_to_six`, `slots_average_download_by_time_of_day`, `an_automatic_test_waits_for_its_interval`, `no_interval_means_never`.
- [ ] **Step 2: Run** `cargo test stats schedule` — fails.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test` — all pass.

### Task 8: Wiring in the background

**Files:**
- Modify: `src/app.rs`, `src/main.rs`
- Test: `src/tests/alerts.rs` (one test on the glue below)

**Interfaces:**
- Consumes: Tasks 1, 3, 4, 5, 7.
- Produces:
  - `App::update` reads the plan's stored windows before recording; on success adds history and sends `limit_alerts` with the saved `Settings`.
  - `App::hourly(self: Arc<Self>)` loop, every 10 minutes: renew alerts not yet in `notified`; prune history older than 35 days; start a speed test when `speed_due`.
  - `App::send(&self, alerts: Vec<Alert>)` — sends each through `toast::show` on a blocking thread; a failure is printed, never returned.
  - `pub fn unsent(db: &Db, alerts: Vec<(String, Alert)>, now: Timestamp) -> Vec<Alert>` in alerts — keeps those whose key `mark_notified` accepts.
- [ ] **Step 1: Write the failing test** `a_renew_alert_is_sent_once` (two calls to `unsent` with the same list return it once).
- [ ] **Step 2: Run** `cargo test alerts` — fails.
- [ ] **Step 3: Implement**; `main` calls `toast::register()` at start and spawns `hourly`.
- [ ] **Step 4: Run** `cargo test` — all pass.

### Task 9: Charts

**Files:**
- Create: `src/web/pages/chart.rs`
- Modify: `src/web/pages/mod.rs`, `static/app.js`, `static/app.css`
- Test: `src/tests/chart.rs`

**Interfaces:**
- Produces:
  - `pub struct Series { pub name: String, pub colour: &'static str, pub points: Vec<(Timestamp, f64)>, pub ahead: Vec<(Timestamp, f64)> }` (`ahead` drawn dashed)
  - `pub struct Chart { pub id: &'static str, pub label: String, pub from: Timestamp, pub to: Timestamp, pub top: f64, pub unit: &'static str, pub series: Vec<Series>, pub marks: Vec<(Timestamp, String)> }`
  - `pub fn place(chart: &Chart, at: Timestamp, value: f64) -> (f64, f64)` — viewBox 720 × 240, plot inset left 44, right 96 (end labels), top 12, bottom 28.
  - `pub fn line_chart(chart: &Chart, tz: &TimeZone) -> Html` — gridlines at 0, ½ and full `top`; day ticks; one 2px polyline per series, 8px dots on the last point, end label with name and value; a legend when ≥ 2 series; `data-points` JSON on the svg for the hover readout; an `aria-label` summary.
  - `app.js`: on `pointermove` over `svg.chart`, a vertical rule and a readout box listing each series' value at the nearest time; hidden on `pointerleave`; keyboard: the readout follows focus on the svg's `tabindex="0"` with arrow keys.
- [ ] **Step 1: Write the failing tests** `the_corners_of_the_plot`, `values_beyond_the_top_are_clipped`, `one_series_has_no_legend`.
- [ ] **Step 2: Run** `cargo test chart` — fails.
- [ ] **Step 3: Validate the palette** `node <dataviz>/scripts/validate_palette.js "#f0794a,#2fc795,#5b93ff,#7c8cff" --mode dark` against `#131c36`; replace any failing slot with that brand's second ring colour and re-run.
- [ ] **Step 4: Implement**; CSS uses tokens only.
- [ ] **Step 5: Run** `cargo test` — all pass.

### Task 10: Pages

**Files:**
- Create: `src/web/pages/settings.rs`
- Modify: `src/web/pages/{home,renewals,speed,mod}.rs`, `src/web/pages/draw.rs` (icon "gear"), `src/web/mod.rs` (routes `GET/POST /settings`, `POST /settings/sample`, `POST /quit`), `static/app.css`
- Test: `src/tests/guard.rs` (new routes refuse foreign origins)

**Interfaces:**
- Consumes: everything above.
- Produces:
  - Home: forecast line per card; "এই সপ্তাহ" chart card (weekly lead window per automatic plan, last 7 days, `ahead` from now to reset using the forecast); renew strip ends with "মাসে মোট {money}".
  - Renewals: summary row (মাসে মোট, এই মাসে আর কাটবে), the 5-week calendar (`ol.calendar`, each day a cell; renew days show logo and price; today marked), the list with price.
  - Speed: chart of the last 14 days (download, upload), the slot bars with the slowest named, the table.
  - Settings: four sections, one form, "সেভ করো"; "নমুনা নোটিফিকেশন পাঠাও"; "সাইট বন্ধ করো" (POST /quit, then the process exits after the response).
  - Nav gains (Tab::Settings, "/settings", "gear", "সেটিংস").
- [ ] **Step 1: Write the failing test** `settings_and_quit_refuse_foreign_forms` (guard `allowed(false, own host, foreign origin)` is false for the new paths, done through the router with `tower::ServiceExt::oneshot` if available, otherwise through `guard::allowed`).
- [ ] **Step 2: Run, implement, run** `cargo test` — all pass; `cargo clippy --all-targets` — 0 warnings.
- [ ] **Step 3: Look** at every page at 1440, 1000, 390 and 320 px with real data and with an empty history (screenshots), run the Impeccable detector, fix what it reports.

### Task 11: Ship

**Files:**
- Modify: `README.md`, `DESIGN.md`, `PRODUCT.md`

- [ ] **Step 1:** README: notifications, prices, calendar, automatic test, start with Windows, settings; DESIGN.md: chart, calendar, settings patterns; PRODUCT.md: move the now-built items out of "out of scope".
- [ ] **Step 2:** `cargo test`, `cargo clippy --all-targets`, `cargo build --release`.
- [ ] **Step 3:** Stop only the site process started earlier (by its id), copy the release exe to the project root, start it minimized with `--no-open`, check `/` 200, foreign Host 403, plans present, one real toast from "নমুনা পাঠাও".
