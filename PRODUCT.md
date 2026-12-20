# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack
User chose Rust for the backend and left the frontend open. Approved plan: Rust throughout (axum, server-rendered HTML with maud, one CSS file, one small JS file), shipped as a single Windows program.

## Users
One person, the owner, on their own Windows PC. They use several AI services side by side, paid and free, and open this page in the middle of work to decide which one to use next and which one needs renewing soon.

## Product Purpose
Shows in one place how much is left of each AI plan (5-hour, daily, weekly, monthly), when each limit resets, and when each plan renews. Also measures the home internet connection. Success: within a few seconds of opening it, the owner knows which AI to use now and what renews next.

## Positioning
Readings come from each vendor's own program or documented API. The owner logs in from the page itself: the page starts the vendor's own login, and downloads the vendor's program when the PC has none. Passwords are typed only on the vendor's page; this program never reads a Claude or Google token.

## Operating Context
Runs only on 127.0.0.1. Opened many times a day for a few seconds, day and night. PC is on a LAN cable; link speed currently 100 Mbps.

## Capabilities and Constraints
- Automatic: Claude, ChatGPT (Codex usage), Gemini (Antigravity quota), DeepSeek balance. Everything else is typed by hand.
- Login works without Claude, ChatGPT or Antigravity on the PC. A login made here is kept in `data/profiles`, apart from the PC's own, except Antigravity, whose login is shared with the PC.
- A full 5-hour limit can still be unusable because the weekly limit is empty. The page must say so in words.
- A failed update keeps the last known value and shows its age. Never show an invented number.
- ChatGPT and Gemini chat limits cannot be read; only Codex and Antigravity can.
- Windows notifications (limit under 25%, empty, open again, renew in 3 days and on the day), each once, chosen on the settings page. They come from the running program, with or without a page open.
- Prices per plan give a monthly total, what is still to pay this month, and a renew calendar. Currency is taka or dollar.
- Usage history is kept 35 days: it draws the week chart and the "at this rate" line. The forecast speaks only when the rate is known well enough.
- The owner arranges the AI cards; the first is the big one. Cards never move by themselves; the headline names the plan to use.
- Optional automatic speed test every 3, 6 or 12 hours; the speed page shows 14 days and the time of day that is slowest.
- Out of scope: phone access, multiple users.

## Brand Commitments
Interface language is Bangla. Product names and commands stay in English. The owner rejected the first look (woven jamdani strips in a list) and chose the modern dashboard from three samples on 2026-12-18: night-blue panels, ring gauges in each service's colour, speed dials.

## Evidence on Hand
Live readings from the owner's own accounts. No sample or invented figures may appear in the shipped page.

## Product Principles
1. Show what is left, not what was spent.
2. Say plainly when something cannot be used, and until when.
3. Old or missing data looks old or missing.
4. Comparing services is the main task; details come second.

## Accessibility & Inclusion
Colour never carries a state alone. Full keyboard use. One dark theme, as the owner chose.
