# More features and a fuller look: design

Date: 18 Dec 2026. Approved by the owner in chat ("ha koro koro") as proposed.

## Intent

The tracker answers "which AI do I use now, and what renews next" well, but only while the page is open and only for this moment. The owner asked for a nicer design and more features. The agreed answer: tell them things without opening the page, show where usage is heading, show money and dates at a glance, and fill the pages that are now mostly empty with those things, not with decoration.

## Goals

1. Windows notifications for limit events and renewals.
2. Usage history, a week chart and a "at this rate" forecast.
3. A live countdown wherever a limit is closed or about to reset.
4. Plan prices, a monthly total and a calendar of renew days.
5. Speed history, a chart, a time-of-day summary and an optional automatic test.
6. Start with Windows.
7. A settings page holding the switches for 1, 5 and 6.

## Non-goals

Phone or LAN access, other users, cloud sync, chat-message limits the vendors do not expose, history older than 35 days, currency conversion.

## Anti-goals (failure even if it works)

- A notification that repeats for the same event, or arrives for something the owner switched off.
- An automatic speed test that uses data the owner did not agree to: it is off until turned on, and the settings say how much data it uses.
- Anything leaving the PC except the vendor calls that already exist and the speed test.
- New parts that look bolted on: they use the existing tokens, cards, type and brand colours (DESIGN.md).

## Constraints

- Rust (axum, maud, rusqlite), one small script, no framework. CSP is `'self'` only: no inline scripts and no `style` attributes; SVG presentation attributes are fine.
- Windows only. Writes only to the current user's registry (HKCU), never needs admin.
- Bangla interface, তুমি. Dates and durations in Bangla digits, measured values (%, Mbps, clock, money) in Latin digits, as `fmt.rs` already does.
- Existing data in `data\tracker.db` must survive: new columns are added with `ALTER TABLE` only when missing.
- Test first for every rule that decides something (alerts, forecast, totals, calendar, slots, settings parsing).

## Approaches

| Question | Chosen | Rejected, and why |
|---|---|---|
| How notifications appear | Windows toast sent by the Rust program, through WinRT (`windows` crate), under its own app id registered in HKCU | Browser notifications: only work while a tab is open and ask for permission |
| How charts are drawn | SVG built on the server in maud, plus a few lines in `app.js` for the hover readout | A chart library: weight, and the CSP forbids most of them |
| How it starts with Windows | A value under `HKCU\...\CurrentVersion\Run` running the exe with `--autostart` | Task Scheduler: more moving parts; a tray app: a second program to build |
| Forecast | Average use since the window started (start = reset minus window length) | Recent-rate from history: needs days of samples before it says anything |

## The parts

### 1. Notifications

Events, each sent once:

| Event | When | Text (example) |
|---|---|---|
| Low | a limit goes from above 25% to 25% or below (the point where the card already turns amber) | "Claude-এর ৫ ঘণ্টার limit 18%-এ নেমেছে। reset 3:39 pm" |
| Empty | a limit goes from above 0 to 0 | "ChatGPT-র ৫ ঘণ্টার limit শেষ। খুলবে 3:39 pm" |
| Open again | a limit at 0 shows more than 0 | "ChatGPT আবার খুলেছে" |
| Renew soon | 3 days before a renew date, and on the day | "Claude renew ২৭ ডিসে, ৩ দিন পরে" / "আজ Claude renew" |

- Limit events compare the stored windows with the new reading (same group and kind) inside `App::update`, before the reading is saved. A restart cannot repeat them because the comparison is against saved data.
- Renew events are checked by the background loop once an hour; each (plan, date, kind) is remembered in a `notified` table.
- Three switches in settings: low/empty, open again, renew. All on by default. A "send a sample" button.
- Clicking a toast opens the home page.
- Limit events come only from automatic services (hand-entered plans get no new readings to compare); a failed reading sends nothing. A limit of a model group names the group ("Claude Opus-এর সপ্তাহের limit…"). Renew events cover every plan with a date.
- The app id is registered at start-up (DisplayName "আমার AI প্ল্যান").

### 2. History, chart, forecast

- Table `usage_history(plan_id, grouping, kind, at, pct, resets_at)`, one row per window per successful reading; rows older than 35 days are deleted once a day.
- Forecast, for a window whose length is known (5 hours, day, week, month) and whose reset is ahead: used = 100 − pct, elapsed = now − (reset − length). Nothing is said when elapsed is under a tenth of the window or used is under 2%. Otherwise empty-at = now + pct × elapsed / used. Before the reset: "এই হারে চললে {moment} শেষ হবে" (amber). After: "এই হারে চললে reset পর্যন্ত টিকবে" (soft).
- Every plan card shows the forecast for its tightest limit, under the limits.
- Home gets a "এই সপ্তাহ" card under the service cards: one line per service's weekly limit (main group) over the last 7 days, y = percent left 0–100 with gridlines at 0, 50 and 100, x = days, a dashed segment from now to where the forecast says it will be at reset, brand colours, a legend and end labels, a hover readout. With no history yet it draws today's points and the forecast and says new points come every 15 minutes.

### 3. Countdown

The closed line reads "3:39 pm পর্যন্ত বন্ধ, আর ২ ঘণ্টা ১০ মিনিট"; every reset line also gets "আর …" (not only the main card's). The page already redraws every minute, so the server renders the text and no new script is needed.

### 4. Prices, total, calendar

- New column `plans.price` (amount per cycle). Currency is one setting, default "৳" (others: "$").
- The plan form gets "দাম" next to the renew date and cycle.
- "কবে renew" page, top: "মাসে মোট" (monthly + yearly ÷ 12; one-time excluded) and "এই মাসে আর কাটবে" (renewals from today to month end). Then a calendar: 5 weeks from this week's Sunday, each renew day shows the logo and price, today is marked. Then the existing list, with price.
- The home "কবে renew" strip ends with the monthly total when there is one.
- Fix while here: the "check the date" hint names the right service instead of always ChatGPT.

### 5. Speed history and automatic test

- Speed page: a chart of download and upload (one Mbps axis) for the last 14 days with a dot per test and a hover readout; then "দিনের কোন সময়": average download in four slots (সকাল 6–12, দুপুর 12–17, সন্ধ্যা 17–21, রাত 21–6) as bars, the slowest named in text; shown once two slots have results. The table stays.
- Setting: automatic test off / every 3 / 6 / 12 hours, with the data cost written beside it. The background loop starts a test when the last one is older than the interval and none is running.

### 6. Start with Windows

- Setting switch writes or removes `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\PlanTracker` = `"<exe>" --autostart`.
- `--autostart`: work folder = the exe's folder, no browser tab, console window released (it may flash once at sign-in).
- Settings also get "সাইট বন্ধ করো", since there may be no window to close.

### 7. Settings page

New nav item "সেটিংস" (gear icon). Sections: নোটিফিকেশন, স্পিড টেস্ট, Windows, টাকা. Stored in the existing `settings` table as key/value.

## Left to the builder

Exact spacing and sizes inside the new cards, the chart's tick density, the toast XML, table and column names beyond those named here, and how the hover readout positions itself, all within DESIGN.md.

## Review note

The builder read of this document was done by Claude itself in the same session, not by a separate reviewer. Settled there as Claude's calls: the low threshold is 25% to match the amber card; limit events only from automatic services; repeating renew dates on the calendar; prices must be a number of 0 or more.
