use crate::db::Plan;
use crate::model::{FetchError, LimitWindow, Provider, WindowKind};
use crate::renewal::Cycle;
use crate::view::{Level, Renewal, account, dial_end, plan_view, renewals, same_account, split_name, summary, title};
use jiff::{Timestamp, civil::date, tz::{Offset, TimeZone}};

const NOW: &str = "2026-12-17T16:30:00Z"; // 10:30 pm in Dhaka

fn ts(s: &str) -> Timestamp {
    s.parse().unwrap()
}

fn dhaka() -> TimeZone {
    TimeZone::fixed(Offset::constant(6))
}

fn plan(provider: Provider, windows: Vec<LimitWindow>) -> Plan {
    Plan {
        id: 1,
        provider,
        name: provider.default_name().into(),
        tier: None,
        renewal: None,
        cycle: Cycle::Monthly,
        price: None,
        profile: None,
        email: None,
        label: None,
        detected_renewal: None,
        renewal_checked_at: None,
        windows,
        error: None,
        last_ok_at: Some(ts("2026-12-17T16:28:00Z")),
        last_try_at: Some(ts("2026-12-17T16:28:00Z")),
        next_try_at: None,
    }
}

#[test]
fn one_account_is_just_the_service() {
    let only = Plan { email: Some("me@example.com".into()), ..codex() };
    let plans = [claude(), Plan { id: 2, ..only.clone() }];
    assert_eq!(title(&plans[0], &plans), "Claude");
    assert_eq!(title(&plans[1], &plans), "ChatGPT");
    assert_eq!(account(&plans[0], &plans), None, "nothing to tell it by");
    assert_eq!(account(&plans[1], &plans).as_deref(), Some("me@example.com"), "but its email still shows on the card");
    let typed = Plan { id: 3, provider: Provider::Manual, name: "Perplexity (Pro)".into(), ..claude() };
    let alone = std::slice::from_ref(&typed);
    assert_eq!((title(&typed, alone), account(&typed, alone)), ("Perplexity".into(), None));
}

#[test]
fn two_accounts_are_named_by_label_then_email_then_number() {
    let plans = [
        Plan { id: 4, label: Some("অফিস".into()), email: Some("work@example.com".into()), ..codex() },
        Plan { id: 9, email: Some("me@example.com".into()), ..codex() },
        Plan { id: 12, ..codex() },
        Plan { id: 2, ..claude() },
    ];
    let titles: Vec<_> = plans.iter().map(|p| title(p, &plans)).collect();
    assert_eq!(titles, ["ChatGPT (অফিস)", "ChatGPT (me)", "ChatGPT ৩", "Claude"]);
    let accounts: Vec<_> = plans.iter().map(|p| account(p, &plans)).collect();
    assert_eq!(accounts, [Some("অফিস".into()), Some("me@example.com".into()), Some("অ্যাকাউন্ট ৩".into()), None]);
}

#[test]
fn the_headline_names_the_account() {
    let mut home = Plan { id: 1, label: Some("বাসা".into()), ..codex() };
    home.windows[1].remaining = 60.0;
    let office = Plan { id: 2, label: Some("অফিস".into()), ..codex() };
    let s = summary(&[office, home], ts(NOW), &dhaka());
    assert_eq!(s.best, Some(("ChatGPT (বাসা)".into(), "60%".into())));
}

#[test]
fn same_account_finds_the_card_with_that_email() {
    let home = Plan { id: 1, email: Some("Me@Example.com".into()), ..plan(Provider::Codex, vec![]) };
    let office = Plan { id: 2, email: Some("work@example.com".into()), ..plan(Provider::Codex, vec![]) };
    let claude = Plan { id: 3, email: Some("me@example.com".into()), ..plan(Provider::Claude, vec![]) };
    let plans = [home, office, claude];
    assert_eq!(same_account(&plans, Provider::Codex, "me@example.com", None).map(|p| p.id), Some(1), "case does not matter");
    assert_eq!(same_account(&plans, Provider::Codex, "me@example.com", Some(1)).map(|p| p.id), None, "signing in again is not a clash");
    assert_eq!(same_account(&plans, Provider::Antigravity, "me@example.com", None).map(|p| p.id), None, "other services do not count");
    assert_eq!(same_account(&plans, Provider::Codex, "new@example.com", None).map(|p| p.id), None);
}

fn claude() -> Plan {
    plan(Provider::Claude, vec![
        LimitWindow::percent("", WindowKind::FiveHour, 87.0, Some(ts("2026-12-17T19:40:00Z"))),
        LimitWindow::percent("", WindowKind::Weekly, 97.0, Some(ts("2026-12-24T02:00:00Z"))),
    ])
}

fn codex() -> Plan {
    plan(Provider::Codex, vec![
        LimitWindow::percent("", WindowKind::FiveHour, 100.0, Some(ts("2026-12-17T21:30:00Z"))),
        LimitWindow::percent("", WindowKind::Weekly, 0.0, Some(ts("2026-12-19T07:56:00Z"))),
    ])
}

#[test]
fn a_cell_says_what_is_left_and_when_it_resets() {
    let v = plan_view(&claude(), ts(NOW), &dhaka());
    let five = &v.rows[0].cells[&WindowKind::FiveHour];
    assert_eq!((five.text.as_str(), five.level), ("87%", Level::Plenty));
    assert_eq!(five.reset, Some(("1:40\u{a0}am".into(), "৩ ঘণ্টা ১০ মিনিট পরে".into())));
    let week = &v.rows[0].cells[&WindowKind::Weekly];
    assert_eq!(week.reset, Some(("২৪ ডিসে".into(), "৬ দিন পরে".into())));
}

#[test]
fn an_empty_week_blocks_the_row_even_with_a_full_five_hours() {
    let v = plan_view(&codex(), ts(NOW), &dhaka());
    assert_eq!(v.rows[0].blocked.as_deref(), Some("১৯ ডিসে, 1:56\u{a0}pm পর্যন্ত বন্ধ"));
    assert!(plan_view(&claude(), ts(NOW), &dhaka()).rows[0].blocked.is_none());
}

#[test]
fn a_closed_limit_counts_down() {
    let v = plan_view(&codex(), ts(NOW), &dhaka());
    assert_eq!(v.rows[0].opens_in.as_deref(), Some("আর ১ দিন ১৫ ঘণ্টা"));
    assert!(plan_view(&claude(), ts(NOW), &dhaka()).rows[0].opens_in.is_none());
}

#[test]
fn a_plan_card_says_whether_its_tightest_limit_lasts() {
    // Claude's five hours: 13% used in 110 minutes, so the 87% left outlasts the reset at 1:40 am.
    let v = plan_view(&claude(), ts(NOW), &dhaka());
    assert_eq!(v.forecast, Some(("এই হারে চললে reset পর্যন্ত টিকবে".into(), false)));

    // Four days into the week with 80% used: the last 20% lasts one more day.
    let fast = plan(Provider::Claude, vec![LimitWindow::percent("", WindowKind::Weekly, 20.0, Some(ts("2026-12-20T16:30:00Z")))]);
    let v = plan_view(&fast, ts(NOW), &dhaka());
    assert_eq!(v.forecast, Some(("এই হারে চললে ১৮ ডিসে, 10:30\u{a0}pm নাগাদ শেষ হবে".into(), true)));

    // A closed limit already says when it opens.
    assert_eq!(plan_view(&codex(), ts(NOW), &dhaka()).forecast, None);
}

#[test]
fn a_week_running_out_outranks_five_hours_that_last() {
    // Five hours: 41% used in 3 hours, the 59% left outlasts the reset 2 hours away.
    // Week: 20% used in its first day, so the 80% left is gone 4 days from now, before the reset in 6.
    let both = plan(Provider::Claude, vec![
        LimitWindow::percent("", WindowKind::FiveHour, 59.0, Some(ts("2026-12-17T18:30:00Z"))),
        LimitWindow::percent("", WindowKind::Weekly, 80.0, Some(ts("2026-12-23T16:30:00Z"))),
    ]);
    let v = plan_view(&both, ts(NOW), &dhaka());
    assert_eq!(v.forecast, Some(("এই হারে চললে ২১ ডিসে, 10:30\u{a0}pm নাগাদ শেষ হবে".into(), true)));
}

#[test]
fn levels_have_thresholds() {
    let level = |left| {
        let p = plan(Provider::Claude, vec![LimitWindow::percent("", WindowKind::Weekly, left, None)]);
        plan_view(&p, ts(NOW), &dhaka()).rows[0].cells[&WindowKind::Weekly].level
    };
    assert_eq!([level(26.0), level(25.0), level(0.5), level(0.0)], [Level::Plenty, Level::Low, Level::Low, Level::Empty]);
}

#[test]
fn counted_limits_show_the_count() {
    let w = LimitWindow { group: String::new(), kind: WindowKind::Daily, remaining: 3.0, total: 5.0, resets_at: None };
    let v = plan_view(&plan(Provider::Manual, vec![w]), ts(NOW), &dhaka());
    assert_eq!(v.rows[0].cells[&WindowKind::Daily].text, "3 / 5");
}

#[test]
fn an_automatic_number_is_withheld_once_its_window_has_reset() {
    let p = plan(Provider::Claude, vec![LimitWindow::percent("", WindowKind::FiveHour, 5.0, Some(ts("2026-12-17T16:29:00Z")))]);
    let cell = &plan_view(&p, ts(NOW), &dhaka()).rows[0].cells[&WindowKind::FiveHour];
    assert!(cell.waiting);
    assert_eq!(cell.text, "reset হয়েছে");
}

#[test]
fn a_manual_number_refills_by_itself() {
    let p = plan(Provider::Manual, vec![LimitWindow::percent("", WindowKind::Daily, 5.0, Some(ts("2026-12-17T16:29:00Z")))]);
    let cell = &plan_view(&p, ts(NOW), &dhaka()).rows[0].cells[&WindowKind::Daily];
    assert_eq!((cell.text.as_str(), cell.waiting), ("100%", false));
}

#[test]
fn model_families_become_separate_rows_in_order() {
    let p = plan(Provider::Antigravity, vec![
        LimitWindow::percent("Gemini Models", WindowKind::Weekly, 86.0, None),
        LimitWindow::percent("Gemini Models", WindowKind::FiveHour, 100.0, None),
        LimitWindow::percent("Claude and GPT models", WindowKind::Weekly, 95.0, None),
    ]);
    let v = plan_view(&p, ts(NOW), &dhaka());
    let got: Vec<_> = v.rows.iter().map(|r| (r.group.as_str(), r.cells.len())).collect();
    assert_eq!(got, [("Gemini Models", 2), ("Claude and GPT models", 1)]);
}

#[test]
fn fresh_data_has_no_note() {
    assert_eq!(plan_view(&claude(), ts(NOW), &dhaka()).note, None);
}

#[test]
fn a_failed_update_explains_itself_and_gives_the_age() {
    let mut p = claude();
    p.last_ok_at = Some(ts("2026-12-17T15:50:00Z"));
    p.error = Some(FetchError::Offline);
    let note = plan_view(&p, ts(NOW), &dhaka()).note.unwrap();
    assert!(note.text.contains("৪০ মিনিট আগের"), "{}", note.text);
    assert!(note.text.contains("ইন্টারনেট"), "{}", note.text);
    assert!(!note.needs_setup);
}

#[test]
fn old_data_is_marked_even_without_an_error() {
    let mut p = claude();
    p.last_ok_at = Some(ts("2026-12-17T14:30:00Z"));
    assert!(plan_view(&p, ts(NOW), &dhaka()).note.unwrap().text.contains("২ ঘণ্টা আগের"));
}

#[test]
fn a_signed_out_service_points_to_setup() {
    let mut p = plan(Provider::Antigravity, vec![]);
    p.last_ok_at = None;
    p.error = Some(FetchError::SignInNeeded);
    let note = plan_view(&p, ts(NOW), &dhaka()).note.unwrap();
    assert!(note.needs_setup);
    assert!(note.text.contains("Login"), "{}", note.text);
}

#[test]
fn a_plan_never_fetched_yet_says_it_is_loading() {
    let mut p = plan(Provider::Claude, vec![]);
    (p.last_ok_at, p.last_try_at) = (None, None);
    assert!(plan_view(&p, ts(NOW), &dhaka()).loading);
}

#[test]
fn a_typed_renewal_date_wins_and_moves_forward() {
    let mut p = codex();
    p.detected_renewal = Some(ts("2026-12-30T00:00:00Z"));
    p.renewal = Some(date(2026, 12, 4));
    let want = Renewal::On { date: "৪ জানু".into(), when: "১৮ দিন পরে".into(), soon: false, past: false, hint: None };
    assert_eq!(plan_view(&p, ts(NOW), &dhaka()).renewal, want);
}

#[test]
fn a_detected_date_that_has_passed_asks_for_a_check_instead_of_guessing() {
    let mut p = codex();
    p.detected_renewal = Some(ts("2026-12-15T16:40:22Z"));
    p.renewal_checked_at = Some(ts("2026-12-07T12:51:32Z"));
    let Renewal::On { date, hint, .. } = plan_view(&p, ts(NOW), &dhaka()).renewal else { panic!() };
    assert_eq!(date, "১৫ ডিসে");
    assert_eq!(hint.as_deref(), Some("শেষ যাচাই হয়েছে ৭ ডিসে। ChatGPT-র সেটিংসে মিলিয়ে নাও।"));
}

#[test]
fn the_check_hint_names_the_service() {
    let mut p = claude();
    p.detected_renewal = Some(ts("2026-12-15T16:40:22Z"));
    let Renewal::On { hint, .. } = plan_view(&p, ts(NOW), &dhaka()).renewal else { panic!() };
    assert_eq!(hint.as_deref(), Some("Claude-এর সেটিংসে মিলিয়ে নাও।"));
}

#[test]
fn a_renewal_within_three_days_is_marked_soon() {
    let mut p = claude();
    p.renewal = Some(date(2026, 12, 20));
    assert!(matches!(plan_view(&p, ts(NOW), &dhaka()).renewal, Renewal::On { soon: true, .. }));
}

#[test]
fn a_missing_renewal_date_is_asked_for() {
    assert_eq!(plan_view(&claude(), ts(NOW), &dhaka()).renewal, Renewal::Missing);
}

#[test]
fn the_summary_names_the_usable_service_with_the_most_left() {
    let mut tired = claude();
    (tired.id, tired.provider, tired.name) = (2, Provider::Manual, "Other".into());
    tired.windows[0].remaining = 20.0;
    let s = summary(&[codex(), tired, claude()], ts(NOW), &dhaka());
    assert_eq!(s.best, Some(("Claude".into(), "87%".into())), "codex is blocked by its week");
}

#[test]
fn the_summary_judges_a_service_by_its_tightest_limit() {
    let mut week_low = claude();
    (week_low.id, week_low.provider, week_low.name) = (2, Provider::Manual, "WeekLow".into());
    week_low.windows[0].remaining = 100.0;
    week_low.windows[1].remaining = 10.0;
    let s = summary(&[week_low, claude()], ts(NOW), &dhaka());
    assert_eq!(s.best.unwrap().0, "Claude");
}

#[test]
fn a_renewal_far_away_names_its_year() {
    let far = Plan { renewal: Some(date(2028, 2, 29)), cycle: Cycle::Yearly, ..claude() };
    let Renewal::On { date: shown, .. } = plan_view(&far, ts(NOW), &dhaka()).renewal else { panic!() };
    assert_eq!(shown, "২৯ ফেব্রু ২০২৮");
    let near = Plan { renewal: Some(date(2027, 1, 4)), ..claude() };
    let Renewal::On { date: shown, .. } = plan_view(&near, ts(NOW), &dhaka()).renewal else { panic!() };
    assert_eq!(shown, "৪ জানু");
}

#[test]
fn a_model_limit_never_stands_in_for_the_plans_own() {
    let mut p = claude();
    p.windows.push(LimitWindow::percent("Opus", WindowKind::Weekly, 99.0, None));
    let v = plan_view(&p, ts(NOW), &dhaka());
    assert_eq!(v.rows[v.lead].group, "", "using Opus also uses up the plan's own limits");
    assert_eq!(summary(&[p], ts(NOW), &dhaka()).best.unwrap().1, "87%");
}

#[test]
fn separate_model_families_lead_with_the_one_that_has_most_left() {
    let p = plan(Provider::Antigravity, vec![
        LimitWindow::percent("Gemini Models", WindowKind::Weekly, 30.0, None),
        LimitWindow::percent("Claude and GPT models", WindowKind::Weekly, 95.0, None),
    ]);
    let v = plan_view(&p, ts(NOW), &dhaka());
    assert_eq!(v.rows[v.lead].group, "Claude and GPT models");
}

#[test]
fn the_tightest_limit_decides() {
    let v = plan_view(&codex(), ts(NOW), &dhaka());
    assert_eq!(v.rows[0].tightest(), Some(WindowKind::Weekly));
    let gone = plan(Provider::Claude, vec![LimitWindow::percent("", WindowKind::FiveHour, 5.0, Some(ts("2026-12-17T16:29:00Z")))]);
    assert_eq!(plan_view(&gone, ts(NOW), &dhaka()).rows[0].tightest(), None, "that number is void");
}

#[test]
fn when_nothing_is_usable_the_summary_says_what_opens_first() {
    let mut later = codex();
    later.name = "Later".into();
    later.windows[1].resets_at = Some(ts("2026-12-20T07:56:00Z"));
    let s = summary(&[later, Plan { id: 2, ..codex() }], ts(NOW), &dhaka());
    assert_eq!(s.best, None);
    assert_eq!(s.opens_next, Some(("ChatGPT ২".into(), "১৯ ডিসে, 1:56\u{a0}pm".into())), "the second ChatGPT account");
}

#[test]
fn renewals_come_soonest_first_and_unknown_last() {
    let mut a = claude();
    a.renewal = Some(date(2027, 1, 4));
    let mut b = codex();
    b.detected_renewal = Some(ts("2026-12-15T16:40:22Z"));
    let c = plan(Provider::Antigravity, vec![]);
    let plans = [a, c, b];
    let order: Vec<_> = renewals(&plans, ts(NOW), &dhaka()).into_iter().map(|(p, _)| p.provider).collect();
    assert_eq!(order, [Provider::Codex, Provider::Claude, Provider::Antigravity]);
}

#[test]
fn a_renewal_in_the_past_is_marked() {
    let mut p = codex();
    p.detected_renewal = Some(ts("2026-12-15T16:40:22Z"));
    assert!(matches!(plan_view(&p, ts(NOW), &dhaka()).renewal, Renewal::On { past: true, soon: false, .. }));
}

#[test]
fn a_name_is_split_from_what_it_covers() {
    assert_eq!(split_name("ChatGPT (Codex)"), ("ChatGPT", Some("Codex")));
    assert_eq!(split_name("Claude"), ("Claude", None));
    assert_eq!(split_name("(x)"), ("(x)", None));
}

#[test]
fn the_speed_dial_ends_at_the_link_or_the_next_round_number() {
    assert_eq!(dial_end([59.0, 95.0], Some(100.0)), 100.0);
    assert_eq!(dial_end([59.0, 180.0], None), 200.0);
    assert_eq!(dial_end([30.0, 20.0], Some(1000.0)), 50.0, "a small number on a huge dial says nothing");
    assert_eq!(dial_end([940.0, 4000.0], None), 4000.0);
}

#[test]
fn a_ring_names_only_what_is_left() {
    let counted = plan(Provider::Manual, vec![LimitWindow { total: 300.0, ..LimitWindow::percent("", WindowKind::Daily, 12.0, None) }]);
    let cell = &plan_view(&counted, ts(NOW), &dhaka()).rows[0].cells[&WindowKind::Daily];
    assert_eq!((cell.text.as_str(), cell.left()), ("12 / 300", "12"));
    assert_eq!(plan_view(&claude(), ts(NOW), &dhaka()).rows[0].cells[&WindowKind::Weekly].left(), "97%");
}
