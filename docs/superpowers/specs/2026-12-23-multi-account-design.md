# More than one account per AI, and DeepSeek as a hand-written plan

Approved by the owner on 23 Dec 2026 ("শুধু চ্যাট করি, ঠিক আছে এভাবেই বানাও").

## Why

The owner keeps several accounts of the same AI (two ChatGPT, two Claude, ...) and switches when one
runs out. The site allows one account per AI, so the other accounts are invisible. They also asked for
DeepSeek to sign in with Google instead of an API key; they only use DeepSeek's free chat.

## Goals

- Any number of accounts for Claude, ChatGPT (Codex) and Gemini (Antigravity). Each account is its own
  card with its own numbers, renew date, price and order on the home page.
- Each account's login lives in its own folder under `data/profiles`; signing one out leaves the rest.
- The account the PC's own program is signed into can still be used, as one of the accounts.
- Cards say which account they are: the login's email, or a name the owner types.
- The headline, notifications, the week chart and the renew list name the account when an AI has
  more than one: "এখন ChatGPT (অফিস) ব্যবহার করো".
- The same account added twice is refused with a plain reason (the browser was still signed into it).
- Existing Claude, ChatGPT and Gemini cards stay, with their history, renew dates and order. No new login.

## Non-goals

- DeepSeek login. DeepSeek's free chat shows no limit anywhere and the only official way for a program
  to read anything is an API key, which the owner does not use. DeepSeek becomes a hand-written plan
  with its logo, like Perplexity or Grok. The API-key code, its keyring entry and the balance display go.
- Reading the email of a Gemini account: Antigravity does not report it. Gemini cards are told apart by
  a number ("Gemini ২") until the owner names them.

## Anti-goals

- Signing the owner's own programs (Claude Code, the ChatGPT app, Antigravity) in or out. Logins made
  here never touch theirs, and removing an account that uses the PC's own login only removes the card.
- Losing an existing card, its history or its renew date in the move.

## Constraints

- Official programs only, as now: Claude Code with `CLAUDE_CONFIG_DIR`, Codex with `CODEX_HOME`.
- Antigravity keeps its login in Windows Credential Manager (`gemini:antigravity`), one per PC. Checked
  on this PC: with `USERPROFILE` set to another folder and `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=true`,
  `agy` keeps all its data in that folder, uses file token storage and asks for a new sign-in, while
  the PC's own login stays as it was. A full second Google sign-in has not been tried yet.
- Claude Code's `auth status --json` gives `email`; Codex's `account/read` gives `account.email`.

## Approaches

1. **Per-account folders, the folder stored on the plan (chosen).** `plans.profile` names the folder;
   empty means the PC's own login. Logins start either for a new account (a freshly claimed folder) or
   for an existing card (its folder). Simple, explicit, and the old implicit choice migrates in one step.
2. Folders named after the plan id. Needs the plan row before the login succeeds, which leaves empty
   cards behind on every failed or cancelled login.
3. One folder per AI with the programs switching accounts inside it. None of the three programs can
   hold two accounts in one place.

## Decided

- Columns `plans.profile` (folder name) and `plans.email` (from the provider, refreshed on every good
  reading) and `plans.label` (typed by the owner; empty shows the email). The unique index
  `one_per_service` goes.
- On start: an automatic plan without a folder whose old shared folder (`data/profiles/claude` or
  `data/profiles/codex`) holds a login takes that folder, as it was already being read from it. Folders
  that no plan uses are removed. DeepSeek rows become hand-written ones.
- Connect page: per AI, its accounts (email or name, state, "এখনই পরীক্ষা করো", "আবার login",
  "সরাও"), then "আরেকটা অ্যাকাউন্ট যোগ করো" and, when no card uses it, "এই PC-র login ব্যবহার করো".
  A note says the browser adds whichever account it is signed into.
- The plan form gets an "অ্যাকাউন্টের নাম" field for automatic plans.

## Left to the builder

Route names, the order of things on the connect page, how titles are shortened (the part of an email
before "@"), and test layout.
