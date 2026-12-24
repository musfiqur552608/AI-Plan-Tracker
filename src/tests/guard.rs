use crate::web::guard::allowed;

const PORT: u16 = 4780;

#[test]
fn own_pages_are_allowed() {
    assert!(allowed(true, Some("127.0.0.1:4780"), None, PORT));
    assert!(allowed(true, Some("localhost:4780"), None, PORT));
    assert!(allowed(false, Some("localhost:4780"), Some("http://localhost:4780"), PORT));
}

#[test]
fn a_foreign_host_name_pointing_here_is_refused() {
    assert!(!allowed(true, Some("evil.example:4780"), None, PORT));
    assert!(!allowed(true, Some("127.0.0.1.evil.example:4780"), None, PORT));
    assert!(!allowed(true, Some("127.0.0.1:9999"), None, PORT));
    assert!(!allowed(true, None, None, PORT));
}

#[test]
fn changes_need_an_origin_that_matches_this_site() {
    assert!(!allowed(false, Some("127.0.0.1:4780"), None, PORT));
    assert!(!allowed(false, Some("127.0.0.1:4780"), Some("https://evil.example"), PORT));
    assert!(!allowed(false, Some("127.0.0.1:4780"), Some("null"), PORT));
    assert!(!allowed(false, Some("127.0.0.1:4780"), Some("http://127.0.0.1:3000"), PORT));
}

mod through_the_router {
    use crate::{app::App, db::Db, settings::{Currency, Settings}, web::router};
    use axum::{body::Body, http::{Request, StatusCode, header}};
    use tower::ServiceExt;

    fn form(path: &str, origin: &str, body: &str) -> Request<Body> {
        Request::post(path)
            .header(header::HOST, "127.0.0.1:4780")
            .header(header::ORIGIN, origin)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    #[tokio::test]
    async fn settings_and_quit_refuse_foreign_forms() {
        let app = App::new(Db::in_memory(), 4780);
        for path in ["/settings", "/settings/sample", "/quit", "/order"] {
            let response = router(app.clone()).oneshot(form(path, "https://evil.example", "speed_every=3")).await.unwrap();
            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{path}");
        }
        assert_eq!(Settings::load(&app.db()), Settings::default());
    }

    #[tokio::test]
    async fn the_settings_form_saves_and_comes_back() {
        let app = App::new(Db::in_memory(), 4780);
        let response = router(app.clone()).oneshot(form("/settings", "http://127.0.0.1:4780", "alert_renew=on&speed_every=6&currency=dollar")).await.unwrap();
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert_eq!(response.headers()[header::LOCATION], "/settings?saved");
        let s = Settings::load(&app.db());
        assert_eq!((s.wanted.low, s.wanted.open, s.wanted.renew, s.speed_every_hours, s.currency), (false, false, true, Some(6), Currency::Dollar));
    }

    fn speed(at: &str, down: f64) -> crate::db::SpeedResult {
        crate::db::SpeedResult { taken_at: at.parse().unwrap(), down_mbps: down, up_mbps: 90.0, ping_ms: 4.3, jitter_ms: 0.6, adapter: "Ethernet".into(), link_mbps: Some(100.0), line: false, ai_down_mbps: None, ai_up_mbps: None }
    }

    async fn page(app: &std::sync::Arc<App>, path: &str) -> String {
        let request = Request::get(path).header(header::HOST, "127.0.0.1:4780").body(Body::empty()).unwrap();
        let response = router(app.clone()).oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[tokio::test]
    async fn the_speed_page_charts_results_once_there_are_two() {
        let app = App::new(Db::in_memory(), 4780);
        let now = jiff::Timestamp::now();
        let ago = |hours: i64| (now - jiff::SignedDuration::from_hours(hours)).to_string();
        app.db().add_speed(&speed(&ago(30), 55.0)).unwrap();
        let one = page(&app, "/speed").await;
        assert!(!one.contains("সময়ের সাথে স্পিড"), "one result is not a trend");
        assert!(!one.contains("দিনের কোন সময়"));
        app.db().add_speed(&speed(&ago(2), 41.0)).unwrap();
        let two = page(&app, "/speed").await;
        assert!(two.contains("সময়ের সাথে স্পিড"));
        assert!(two.contains("polyline class=\"line down\""));
        assert!(two.contains("polyline class=\"line up\""));
        assert!(two.contains("সেটিংসে"), "points to the automatic test");
    }

    #[tokio::test]
    async fn the_speed_page_names_the_slowest_part_of_the_day() {
        let app = App::new(Db::in_memory(), 4780);
        let today = jiff::Timestamp::now().to_zoned_datetime(app.tz.clone()).date();
        let at = |days: i64, hour: i8| {
            let date = today.checked_sub(jiff::Span::new().days(days)).unwrap();
            app.tz.to_timestamp(date.at(hour, 10, 0, 0)).unwrap().to_string()
        };
        for (days, hour, down) in [(2, 8, 58.0), (2, 22, 40.0), (1, 9, 56.0), (1, 23, 42.0)] {
            app.db().add_speed(&speed(&at(days, hour), down)).unwrap();
        }
        let body = page(&app, "/speed").await;
        assert!(body.contains("দিনের কোন সময়"));
        assert!(body.contains("সবচেয়ে ধীর রাতে, গড়ে ডাউনলোড 41.0 Mbps।"), "{body}");
    }
    #[tokio::test]
    async fn the_speed_table_keeps_the_last_ten() {
        let app = App::new(Db::in_memory(), 4780);
        let now = jiff::Timestamp::now();
        for hours in 1..=12 {
            app.db().add_speed(&speed(&(now - jiff::SignedDuration::from_hours(hours * 5)).to_string(), 50.0)).unwrap();
        }
        let body = page(&app, "/speed").await;
        assert_eq!(body.matches("<th scope=\"row\">").count(), 10);
    }

    /// What a reader sees: the page without its tags.
    fn text(html: &str) -> String {
        let mut inside = false;
        html.chars().filter(|&c| { let keep = !inside && c != '<'; inside = (inside || c == '<') && c != '>'; keep }).collect()
    }

    #[tokio::test]
    async fn the_speed_card_also_shows_the_way_claude_comes() {
        let app = App::new(Db::in_memory(), 4780);
        let hour_ago = (jiff::Timestamp::now() - jiff::SignedDuration::from_hours(1)).to_string();
        let both = crate::db::SpeedResult { up_mbps: 80.0, line: true, ai_down_mbps: Some(58.4), ai_up_mbps: Some(94.2), ..speed(&hour_ago, 92.0) };
        app.db().add_speed(&both).unwrap();
        for path in ["/", "/speed"] {
            let body = page(&app, path).await;
            assert!(text(&body).contains("Claude আর ChatGPT-এর পথে: ডাউনলোড 58.4, আপলোড 94.2 Mbps"), "{path}");
        }
        let full = page(&app, "/speed").await;
        assert!(full.contains("OVH-এর সবচেয়ে কাছের সার্ভারে মাপা"));
        assert!(full.contains("<th scope=\"col\">AI-এর পথে ডাউনলোড</th>"));
        assert!(full.contains("<td>58.4 Mbps</td>"));
    }

    #[tokio::test]
    async fn a_result_from_cloudflare_alone_says_where_it_was_measured() {
        let app = App::new(Db::in_memory(), 4780);
        app.db().add_speed(&speed(&(jiff::Timestamp::now() - jiff::SignedDuration::from_hours(1)).to_string(), 58.9)).unwrap();
        let body = page(&app, "/speed").await;
        assert!(body.contains("Cloudflare-এর পথে মাপা, Claude আর ChatGPT এই পথেই আসে।"));
        assert!(!body.contains("OVH-এর সবচেয়ে কাছের সার্ভারে মাপা"));
        assert!(body.contains("<td>58.9 Mbps</td><td>90.0 Mbps</td><td>58.9 Mbps</td>"), "the way Claude comes is the big number itself");
    }

    #[test]
    fn a_running_test_has_room_for_the_way_claude_comes() {
        let running = crate::app::Measuring { running: true, ..Default::default() };
        let card = crate::web::pages::speed::card(&running, None, jiff::Timestamp::now(), true, None).into_string();
        assert!(card.contains("data-live=\"ai_download\""), "{card}");
        assert!(card.contains("data-live=\"ai_upload\""));
    }

    #[tokio::test]
    async fn the_settings_page_counts_the_data_both_tests_use() {
        let app = App::new(Db::in_memory(), 4780);
        let body = page(&app, "/settings").await;
        assert!(body.contains("প্রতিবার প্রায় 500 MB ডেটা লাগে"));
        assert!(body.contains("দিনে প্রায় 4 GB"));
        assert!(body.contains("দিনে প্রায় 1 GB"));
    }
    fn two_plans(app: &App) {
        use crate::{db::ManualPlan, model::{LimitWindow, WindowKind}, renewal::Cycle};
        let resets = Some(jiff::Timestamp::now() + jiff::SignedDuration::from_hours(10));
        for (name, left) in [("Alpha", 20.0), ("Beta", 90.0)] {
            let plan = ManualPlan { name: name.into(), tier: String::new(), renewal: None, cycle: Cycle::Monthly, price: None, windows: vec![LimitWindow::percent("", WindowKind::Daily, left, resets)] };
            app.db().save_manual(None, &plan).unwrap();
        }
    }

    /// The name on the big card.
    fn big_card(body: &str) -> &str {
        let start = body.find("card plan hero").expect("a big card");
        let end = start + body[start..].find("</article>").unwrap();
        if body[start..end].contains("Alpha") { "Alpha" } else if body[start..end].contains("Beta") { "Beta" } else { "?" }
    }

    #[tokio::test]
    async fn cards_keep_their_place_and_the_headline_names_the_pick() {
        let app = App::new(Db::in_memory(), 4780);
        two_plans(&app);
        let body = page(&app, "/board").await;
        assert!(body.contains("এখন Beta ব্যবহার করো"));
        assert_eq!(big_card(&body), "Alpha", "the first plan stays first even though Beta has more left");
    }

    #[tokio::test]
    async fn a_new_order_is_saved_and_the_first_card_is_big() {
        let app = App::new(Db::in_memory(), 4780);
        two_plans(&app);
        let response = router(app.clone()).oneshot(form("/order", "http://127.0.0.1:4780", "ids=2%2C1")).await.unwrap();
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert_eq!(response.headers()[header::LOCATION], "/?arrange");
        assert_eq!(big_card(&page(&app, "/board").await), "Beta");
        // The buttons send the order they saw and which card moves where.
        router(app.clone()).oneshot(form("/order", "http://127.0.0.1:4780", "ids=2%2C1&id=1&to=earlier")).await.unwrap();
        assert_eq!(big_card(&page(&app, "/board").await), "Alpha");
        assert_eq!(crate::order::load(&app.db()), [1, 2]);
    }

    /// Two ChatGPT accounts, the owner calling one "অফিস" and the other "বাড়ি".
    fn two_accounts(app: &App) {
        use crate::model::Provider;
        for label in ["অফিস", "বাড়ি"] {
            let id = app.db().add_account(Provider::Codex, None).unwrap();
            app.db().set_label(id, Some(label)).unwrap();
        }
    }

    #[tokio::test]
    async fn account_changes_refuse_foreign_forms() {
        let app = App::new(Db::in_memory(), 4780);
        two_accounts(&app);
        let paths = ["/connect/codex/login", "/connect/codex/pc", "/plans/1/login", "/plans/1/check", "/plans/1/disconnect", "/logins/codex/cancel", "/logins/1/code", "/plans/1"];
        for path in paths {
            let response = router(app.clone()).oneshot(form(path, "https://evil.example", "code=abc&label=x")).await.unwrap();
            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{path}");
        }
        assert_eq!(app.db().plans().unwrap().len(), 2);
        assert_eq!(app.db().plan(1).unwrap().unwrap().label.as_deref(), Some("অফিস"));
    }

    #[tokio::test]
    async fn the_connect_page_lists_each_account() {
        let app = App::new(Db::in_memory(), 4780);
        two_accounts(&app);
        let body = page(&app, "/connect").await;
        for id in [1, 2] {
            assert!(body.contains(&format!("id=\"plan-{id}\"")), "account {id} has its own place");
            assert!(body.contains(&format!("action=\"/plans/{id}/disconnect\"")), "account {id} can be removed");
        }
        assert!(body.contains("অফিস") && body.contains("বাড়ি"));
        assert!(body.contains("action=\"/connect/codex/login\""));
        assert!(body.contains("আরেকটা অ্যাকাউন্ট যোগ করো"));
        assert!(body.contains("action=\"/connect/claude/login\""), "a service with no account offers its first");
    }

    #[tokio::test]
    async fn the_connect_page_says_why_the_pcs_login_was_not_added() {
        let app = App::new(Db::in_memory(), 4780);
        assert!(page(&app, "/connect?same=codex").await.contains("আগে থেকেই তালিকায় আছে"));
        let out = page(&app, "/connect?out=claude").await;
        assert!(out.contains("Claude Code-এর login কাজ করছে না"));
        assert!(!out.contains("আগে থেকেই তালিকায় আছে"));
        assert!(out.contains("data-src=\"/connect?out=claude\""), "the page redrawing itself keeps the message");
        assert!(!page(&app, "/connect").await.contains("login কাজ করছে না"));
    }

    #[tokio::test]
    async fn an_account_name_is_saved_from_the_form() {
        let app = App::new(Db::in_memory(), 4780);
        two_accounts(&app);
        let save = |label: &str| form("/plans/2", "http://127.0.0.1:4780", &format!("name=ChatGPT&label={label}&renewal=&cycle=monthly&price="));
        let response = router(app.clone()).oneshot(save("%E0%A6%B6%E0%A6%96")).await.unwrap();
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert_eq!(app.db().plan(2).unwrap().unwrap().label.as_deref(), Some("শখ"));
        assert!(page(&app, "/plans/2").await.contains("value=\"শখ\""), "the form shows it back");
        router(app.clone()).oneshot(save("")).await.unwrap();
        assert_eq!(app.db().plan(2).unwrap().unwrap().label, None, "a blank name goes back to the email");
    }

    #[tokio::test]
    async fn arranging_shows_the_move_buttons_only_when_asked() {
        let app = App::new(Db::in_memory(), 4780);
        two_plans(&app);
        let plain = page(&app, "/").await;
        assert!(plain.contains("href=\"/?arrange\""));
        assert!(!plain.contains("action=\"/order\""));
        let arranging = page(&app, "/?arrange").await;
        assert!(arranging.contains("action=\"/order\""));
        assert!(arranging.contains("data-src=\"/board?arrange\""));
        assert!(arranging.contains("সাজানো শেষ"));
        assert!(page(&app, "/board?arrange").await.contains("action=\"/order\""), "the redrawn board keeps the buttons");
    }
}
