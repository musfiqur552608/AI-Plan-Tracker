# More Than One Account per AI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Any number of Claude, ChatGPT and Gemini accounts, each with its own login folder and card; DeepSeek becomes a hand-written plan.

**Architecture:** Every automatic plan row is one account. `plans.profile` names its login folder under `data/profiles` (NULL = the PC's own program login), `plans.email` comes from the provider and `plans.label` from the owner. Providers take the folder as an argument; logins are keyed by `Who` (a new account of a provider, or an existing plan).

**Tech Stack:** Rust 2024, axum 0.8, maud 0.28, rusqlite 0.44, tokio, jiff.

**Spec:** `docs/superpowers/specs/2026-12-23-multi-account-design.md`

## Global Constraints

- Every cargo call: `export RUSTUP_HOME='D:\dev\rustup' CARGO_HOME='D:\dev\cargo' PATH="/d/dev/cargo/bin:/d/dev/winlibs/mingw64/bin:$PATH"`.
- Tests live in `src/tests/<module>.rs`; source files are CRLF, edit them with the Edit tool.
- CSP is `'self'` only: no inline script or style. Copy is Bangla, plain, sentence case.
- Never sign the owner's own programs in or out. A PC-own account (`profile` NULL) is only removed from the list.
- Antigravity in a folder runs with `USERPROFILE=<folder>` and `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=true`.
- No commits unless the owner asks (their standing rule); work stays on `main`.

## Review Focus

1. The same account logged in twice (the browser was still signed in): refused with a reason, its folder removed, no second card. Test in Task 5 (`same_account_finds_the_card_with_that_email`).
2. An existing install: the Codex card read from `data/profiles/codex` must keep reading from it after the update. Test in Task 3 (`an_old_shared_folder_stays_with_its_card`).
3. A cancelled or failed new login leaves no card and no folder behind. Test in Task 3 (`folders_no_card_uses_are_removed`), plus the cancel path in Task 5.
4. Two accounts and the headline: it must name which one ("ChatGPT (অফিস)"), never just "ChatGPT". Test in Task 6.
5. An old database with the `one_per_service` index must accept a second account. Test in Task 2.

---

### Task 1: DeepSeek becomes hand-written

**Files:** Delete `src/providers/deepseek.rs`, `tests/fixtures/deepseek_balance.json`. Modify `src/model.rs`, `src/providers/mod.rs`, `src/providers/profile.rs`, `src/brand.rs`, `src/tools.rs`, `src/view.rs`, `src/db.rs`, `src/main.rs`, `src/web/mod.rs`, `src/web/pages/{connect,home,mod}.rs`, `Cargo.toml` (drop `keyring`), tests that name `Provider::DeepSeek` or `balance`.

**Interfaces:** Produces `Provider::AUTOMATIC: [Provider; 3]` (Claude, Codex, Antigravity). `Reading`, `Plan` and `PlanView` lose `balance`.

- [ ] Test `a_deepseek_row_from_before_becomes_hand_written` (db): a file whose `plans` has a `provider='deepseek'` row opens with that plan's provider `Provider::Manual`.
- [ ] Run it, see it fail (DeepSeek still parses).
- [ ] Remove the variant and everything that only served the API key; `prepare` runs `UPDATE plans SET provider = 'manual' WHERE provider = 'deepseek'`. DeepSeek goes first in the connect page's hand-written list (`TYPED`), logo `deepseek`. `brand::of(Manual, "DeepSeek")` already finds the logo.
- [ ] `cargo test` green, no warnings.

### Task 2: Accounts in the database

**Files:** `src/db.rs`, `src/model.rs`, `src/tests/db.rs`.

**Interfaces:** Produces
- `Plan { profile: Option<String>, email: Option<String>, label: Option<String>, .. }`
- `Reading { account: Option<String>, .. }` (the login's email)
- `Db::add_account(&self, provider: Provider, profile: Option<&str>) -> Result<i64>` (always a new row, name `provider.default_name()`); replaces `add_automatic`.
- `Db::set_profile(&self, id: i64, profile: Option<&str>) -> Result<()>`, `Db::set_label(&self, id: i64, label: Option<&str>) -> Result<()>`
- `record` writes `email = COALESCE(?, email)` on success.

- [ ] Tests: `two_accounts_of_one_service_live_side_by_side` (two `add_account(Codex, ..)` give two ids, folders kept); `an_old_file_with_one_card_per_service_takes_a_second` (old schema with the unique index, then `add_account` twice succeeds); `a_reading_keeps_the_email_and_a_failure_keeps_it_too`; `the_label_is_the_owners_own`.
- [ ] Run, see them fail to compile.
- [ ] Schema: drop the `CREATE UNIQUE INDEX one_per_service` line, `prepare` runs `DROP INDEX IF EXISTS one_per_service`; `ADDED_COLUMNS` gains `plans.profile TEXT`, `plans.email TEXT`, `plans.label TEXT`.
- [ ] Green.

### Task 3: Login folders

**Files:** `src/providers/profile.rs`, `src/tests/login.rs` (folder tests).

**Interfaces:** Produces, with `root()` = `data/profiles` and `*_in` versions taking a root for tests:
- `dir(folder: &str) -> PathBuf`
- `claim(provider: Provider) -> io::Result<String>`: creates and returns the first free `<provider>-<n>`, n from 1.
- `legacy(provider: Provider) -> Option<String>`: `Some(provider.as_str())` when `data/profiles/<provider>` holds the program's proof file (`.credentials.json` for Claude, `auth.json` for Codex; never for Antigravity).
- `tidy(used: &[&str])`: removes folders named `claude|codex|antigravity` optionally followed by `-<digits>` that no plan uses; anything else is left alone.
- `settle(db: &Db)` (startup): a PC-own plan of a provider whose `legacy` folder exists and no other plan uses it takes it; then `tidy` with every plan's folder.

- [ ] Tests: `claimed_folders_never_collide` (claim twice → `codex-1`, `codex-2`, both exist); `an_old_shared_folder_stays_with_its_card` (root with `codex/auth.json`, a PC-own Codex plan → its profile becomes `codex`); `folders_no_card_uses_are_removed` (`codex-1` unused goes, `codex-2` used stays, `notes` stays).
- [ ] Fail, implement, green.

### Task 4: Providers read one account

**Files:** `src/providers/{mod,claude,codex,antigravity}.rs`, `src/main.rs` (`check` reads the PC-own accounts), `src/tests/providers.rs`, `src/tests/login.rs`.

**Interfaces:** Produces
- `providers::fetch(provider, folder: Option<&Path>) -> Result<Reading, FetchError>`
- `providers::login(provider, folder: &Path, session: Session) -> Result<(), String>`
- `providers::logout(provider, folder: &Path)` (signs that folder out; the caller deletes it)
- `providers::on_this_pc(provider) -> bool` (async; a program not from `data/tools`)
- `claude::parse_auth(json) -> Result<Signed, FetchError>` with `pub struct Signed { pub tier: Option<String>, pub email: Option<String> }`
- `codex::account_email(read: &Value) -> Option<String>` (`account.email`)
- `antigravity::env(folder: Option<&Path>) -> Vec<(&'static str, OsString)>`

- [ ] Tests: `claude_auth_gives_the_email`; `codex_account_gives_the_email` (and `None` without an account); `antigravity_in_a_folder_keeps_its_own_login` (USERPROFILE is the folder, the force flag is `true`; no folder → only the no-update flag).
- [ ] Fail, implement, green.

### Task 5: Signing in and out, one account at a time

**Files:** `src/login.rs`, `src/app.rs`, `src/view.rs` (`same_account`), `src/main.rs` (`profile::settle` before the updater), `src/tests/login.rs`, `src/tests/view.rs`.

**Interfaces:** Produces
- `login::Who { New(Provider), Plan(i64) }` (Copy, Eq, Hash) with `Who::parse(&str) -> Option<Who>` and `Who::key(self) -> String` ("claude" / "7")
- `Logins` keyed by `Who`; `begin(who, fresh: Option<String>)`; `stop(who) -> Option<Option<String>>` returns the claimed folder to remove.
- `Step::Reading` ("login হয়েছে, সংখ্যা আনা হচ্ছে").
- `view::same_account<'a>(plans: &'a [Plan], provider, email: &str, except: Option<i64>) -> Option<&'a Plan>` (email compared case-insensitively)
- `App::start_login(who)`, `App::cancel_login(who)`, `App::send_code(who, code)`, `App::login_step(who)`, `App::add_pc(provider) -> Option<String>` (the clash, when the PC's account is already a card), `App::disconnect(id)`, `App::update(id)`.
- A new account: claim a folder, log in, fetch with it; a clash fails the step with "এই অ্যাকাউন্ট (email) আগে থেকেই আছে। ব্রাউজারে অন্য অ্যাকাউন্টে ঢুকে আবার চেষ্টা করো।" and removes the folder; otherwise `add_account` with the folder and record. An existing card: log into its folder (or a claimed one when it had none, then `set_profile`).

- [ ] Tests: `same_account_finds_the_card_with_that_email`; `who_reads_back_from_its_key`; the existing Logins test rewritten for `Who`, including that stopping returns the claimed folder.
- [ ] Fail, implement, green.

### Task 6: Names that tell accounts apart

**Files:** `src/view.rs`, `src/alerts.rs`, `src/app.rs`, `src/web/pages/{home,renewals}.rs`, `src/tests/view.rs`, `src/tests/alerts.rs`.

**Interfaces:** Produces
- `view::account(plan, plans) -> Option<String>`: the label, else the email, else "অ্যাকাউন্ট N" when the provider has more than one card (N = place by id, Bangla digits); `None` for hand-written plans.
- `view::title(plan, plans) -> String`: the service name alone when it is the provider's only card; else "ChatGPT (অফিস)" with the account's short form (an email up to "@"), or "Gemini ২" when there is no label or email.
- `Summary.best` / `opens_next` carry titles; `renew_alerts` and `limit_alerts` callers use titles.

- [ ] Tests: `one_account_is_just_the_service`; `two_accounts_are_named_by_label_then_email_then_number`; `the_headline_names_the_account`.
- [ ] Fail, implement, green.

### Task 7: Pages and routes

**Files:** `src/web/mod.rs`, `src/web/forms.rs`, `src/web/pages/{connect,home,form,mod}.rs`, `static/app.css`, `src/tests/guard.rs`, `src/tests/forms.rs`.

Routes: `POST /connect/{provider}/login` (new account), `POST /connect/{provider}/pc`, `POST /plans/{id}/login`, `POST /plans/{id}/check`, `POST /plans/{id}/disconnect`, `POST /logins/{who}/cancel`, `POST /logins/{who}/code`. Gone: `/connect/{provider}`, `/connect/{provider}/cancel|code|disconnect`, `/connect/deepseek/key`. `/connect?same=<provider>` shows the clash from `add_pc`.

- [ ] Tests (through the router): `account_changes_refuse_foreign_forms` (every new POST route, 403); `the_connect_page_lists_each_account` (two Codex rows, both emails and both remove buttons); `an_account_name_is_saved_from_the_form` (`label=অফিস` on an automatic plan sets the label; empty clears it).
- [ ] Fail, implement: the connect page per AI lists its accounts, then "আরেকটা অ্যাকাউন্ট যোগ করো" (or "<AI> দিয়ে login" when none), then "এই PC-র ... login ব্যবহার করো" when no card uses it, with the note that the browser adds whichever account it is signed into. The home card shows the account in its soft line; its "আবার login" posts to `/plans/{id}/login`. The form shows "অ্যাকাউন্টের নাম" for automatic plans.
- [ ] Green; clippy clean.

### Task 8: Docs, run and ship

- [ ] README: accounts, the Gemini folder note, DeepSeek hand-written, the keyring line gone.
- [ ] Release build; a trial copy of the owner's data on port 4791; screenshots of home and connect; the Codex card still reads from `data/profiles/codex`.
- [ ] Stop the live site (only the pid this session started), copy the exe, start it with `--autostart` from `C:\`.
