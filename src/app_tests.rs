use super::*;
use crate::books::folder::{book_path, books_dir};
use crate::model::AccountCategory;
use crate::testutil::{TempDir, frames, runtime_with, saved, start, store, trash_of};

#[test]
fn edits_reach_the_store_through_poll() {
    let dir = TempDir::new("app-poll");
    let mut app = App::new(Data::new_file(), Some(store(&dir.0)), demo::today());
    assert!(!app.poll(), "nothing to do");
    app.edit(|d| d.add_account("Checking", AccountCategory::Cash));
    assert!(app.is_dirty());
    app.poll();
    assert!(!app.is_dirty(), "handed to the store");
    app.flush();
    assert_eq!(saved(&dir.0, "Home").accounts.len(), 1);
}

#[test]
fn scenes_never_save() {
    let mut app = App::scene(demo::data(), Route::NetWorth);
    assert!(!app.saves() && app.book_path().is_none());
    app.edit(|d| d.add_account("X", AccountCategory::Cash));
    app.poll();
    app.flush();
}

#[test]
fn a_corrupt_book_is_reported_on_screen() {
    let dir = TempDir::new("app-corrupt");
    std::fs::create_dir_all(books_dir(&dir.0)).ok();
    std::fs::write(book_path(&dir.0, "Home"), "garbage").ok();
    let app = start(&dir.0, None);
    assert!(app.notice.as_deref().is_some_and(|n| n.contains("kept, unchanged")), "{:?}", app.notice);
    assert!(app.book.is_none(), "no book left: the first-launch screen");
    let mut rt = runtime_with(app, false);
    rt.frame(0.0);
    assert!(crate::testutil::node(&rt.accessibility_json(), "notice").is_some());
    rt.click("notice/dismiss");
    frames(&mut rt, 1);
    assert!(rt.state.notice.is_none());
}

#[test]
fn save_failures_show_a_notice() {
    let dir = TempDir::new("app-save-error");
    let blocker = dir.0.join("file");
    std::fs::write(&blocker, "x").ok();
    let mut app = App::new(Data::new_file(), Some(Store::open(blocker, trash_of(&dir.0))), demo::today());
    app.edit(|d| d.settings.currency_symbol = "€".into());
    // `flush` waits for the write and then picks up what came of it.
    app.flush();
    assert!(app.notice.as_deref().is_some_and(|n| n.starts_with("Couldn't save")));
}

#[test]
fn quitting_flushes_pending_edits() {
    let dir = TempDir::new("app-quit");
    let slow = Store::with_timing(dir.0.clone(), trash_of(&dir.0), Duration::from_secs(60), Duration::from_secs(60));
    let mut rt = runtime_with(App::new(Data::new_file(), Some(slow), demo::today()), false);
    rt.frame(0.0);
    rt.update(|s, _| {
        s.edit(|d| d.add_account("Savings", AccountCategory::Cash));
    });
    frames(&mut rt, 1);
    assert!(!book_path(&dir.0, "Home").exists(), "not written yet (60 s debounce)");
    rt.request_quit(rune::QuitReason::User);
    frames(&mut rt, 1);
    assert_eq!(saved(&dir.0, "Home").accounts.len(), 1, "on_quit wrote it");
}

#[test]
fn every_scene_renders_in_both_themes() {
    let mut seen = Vec::new();
    ellipses(&rune::rune_json::json!({ "children": [{ "role": "button", "name": "Edit\u{2026}" }, { "role": "button", "name": "Importing\u{2026}" }] }), "a check of the check", &mut seen);
    assert_eq!(seen.len(), 1, "{seen:?}");
    // The scenes don't depend on each other: shared out, one thread to a core.
    let scenes = crate::scenes();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let found = std::sync::Mutex::new((Vec::new(), Vec::new()));
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(scene) = scenes.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let (missed, dotted) = check_scene(scene);
                    let mut found = found.lock().unwrap_or_else(|e| e.into_inner());
                    found.0.extend(missed);
                    found.1.extend(dotted);
                }
            });
        }
    });
    let (missed, dotted) = found.into_inner().unwrap_or_else(|e| e.into_inner());
    assert!(missed.is_empty(), "a dialog is open but menu commands would run: {missed:?}");
    assert!(dotted.is_empty(), "buttons ending in an ellipsis: {dotted:?}");
}

/// Renders one scene in both themes with strict keys. Returns its name if a dialog is open in
/// it that doesn't hold the menu's commands (`menu::dialog_open`): with a modal up only the
/// modal is in the accessibility tree, so the sidebar's rows are gone. And the buttons and
/// links in it whose name ends in "…" (the owner's call, 21 December 2026: that is for menus,
/// and for words about work under way).
fn check_scene((name, setup): &crate::app::Scene) -> (Option<&'static str>, Vec<String>) {
    // Scenes with only a menu or a list open, or the sidebar hidden, are the exceptions.
    const NOT_DIALOGS: &[&str] = &[
        "expenses-period-menu", "expenses-period-month-menu", "expenses-tags-menu", "settings-currency", "books-switcher", "books-switcher-locked",
        "books-switcher-protected", "books-hidden-sidebar", "privacy-switcher", "projections-saved-many",
    ];
    let (mut missed, mut found) = (None, Vec::new());
    for dark in [false, true] {
        let mut app = App::scene(Data::new_file(), crate::shell::first_route());
        setup(&mut app);
        assert!(!app.saves(), "{name} must not save");
        let mut rt = runtime_with(app, dark);
        rt.frame(0.0);
        frames(&mut rt, 2);
        assert!(rt.duplicate_keys().is_empty(), "{name}: duplicate keys {:?}", rt.duplicate_keys());
        if dark {
            continue;
        }
        let tree = rt.accessibility_json();
        ellipses(&tree, name, &mut found);
        let s = &rt.state;
        if s.book.is_some() && s.books.locked.is_none() && s.books.newer.is_none() {
            let modal = crate::testutil::node(&tree, "nav/overview").is_none() && crate::testutil::node(&tree, "nav/settings").is_none();
            if modal && !NOT_DIALOGS.contains(name) && !crate::menu::dialog_open(s) {
                missed = Some(*name);
            }
        }
    }
    (missed, found)
}

/// A Select's placeholder keeps its "…" (Add bill's category reads "Choose…"): it stands where
/// the choice will be. The control is named for its label, which is what [`ellipses`] reads.
#[test]
fn a_selects_placeholder_keeps_its_ellipsis() {
    let mut rt = runtime_with(App::scene(crate::model::demo::data(), Route::Expenses), false);
    rt.frame(0.0);
    rt.click("expenses/add-bill");
    frames(&mut rt, 5);
    assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("Choose\u{2026}")));
    let mut found = Vec::new();
    ellipses(&rt.accessibility_json(), "expenses-add", &mut found);
    assert!(found.is_empty(), "{found:?}");
}

/// Names ending in "…" of what is pressed. Not a Select's placeholder, which isn't its name.
fn ellipses(n: &rune::rune_json::Value, scene: &str, found: &mut Vec<String>) {
    const UNDER_WAY: &[&str] = &["Creating", "Importing", "Unlocking", "Working", "Renaming", "Removing", "Refreshing", "Moving to the Trash", "Checking for updates", "Verifying Money 0.2.0"];
    if matches!(n["role"].as_str(), Some("button" | "link" | "switch" | "tab"))
        && let Some(words) = n["name"].as_str().and_then(|name| name.strip_suffix('\u{2026}'))
        && !UNDER_WAY.contains(&words)
    {
        found.push(format!("{scene}: {words}\u{2026}"));
    }
    for c in n["children"].as_array().into_iter().flatten() {
        ellipses(c, scene, found);
    }
}

#[test]
fn the_real_app_follows_the_calendar_from_poll() {
    // Only the real app (`remember_view`) reads the clock; a scene or a test keeps its date.
    let mut app = App::scene(crate::model::demo::data(), Route::Overview);
    let opened = app.today;
    assert_ne!(opened, Date::today(), "the demo's date is in the past");
    assert!(!app.poll());
    assert_eq!(app.today, opened);
    app.remember_view = true;
    assert!(app.poll(), "the date moved on");
    assert_eq!(app.today, Date::today());
    assert!(!app.poll());
    app.remember_view = false;
}

#[test]
fn centered_pickers_keep_clear_of_the_title_and_actions() {
    // Exercise the cutover from a separate row to the drag band, including
    // a long subtitle and the extra book picker when the sidebar is hidden.
    for (scene, control) in [
        ("projections-invest", "projections/view"), ("projections-empty", "projections/view"),
        ("expenses", "expenses/scope"), ("pay-what-if", "pay/people"),
    ] {
        let (_, setup) = crate::scenes().into_iter().find(|(name, _)| *name == scene).unwrap();
        for (sidebar, width) in [(true, 1012.0), (true, 1180.0), (false, 1040.0), (false, 1180.0), (false, 1320.0)] {
            let mut app = App::scene(Data::new_file(), crate::shell::first_route());
            setup(&mut app);
            app.book = Some("Retirement savings and home improvements".to_owned());
            app.sidebar.set_open(sidebar);
            let mut rt = crate::rune_app().init(move || app)
                .headless_runtime((width, 760.0), rune::Env::new(false, 1.0));
            rt.frame(0.0);
            let elements = rt.elements();
            let bounds = |key: &str| elements.iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("{scene}: missing {key}")).rect;
            let title = bounds("toolbar-title");
            if scene.starts_with("projections-") {
                let needed = rune::text::measure("Projections", &[], crate::ui::theme::TOOLBAR_TITLE, None).0;
                assert!(bounds("toolbar-heading")[2] >= needed - 1.0, "title cut short at {width}");
            }
            if scene == "projections-invest" && sidebar && width == 1180.0 {
                let subtitle = "What a regular investment grows to";
                assert!(elements.iter().any(|e| e.help.as_deref() == Some(subtitle)
                    || (e.text.as_deref() == Some(subtitle) && !e.text_cut)));
            }
            let picker = bounds(control);
            let trailing = bounds("trailing");
            if picker[1] < title[1] + title[3] {
                assert!(title[0] + title[2] + 6.0 <= picker[0], "{scene} at {width}: {title:?} and {picker:?}");
                assert!(picker[0] + picker[2] <= trailing[0], "{scene} at {width}: {picker:?} and {trailing:?}");
            }
        }
    }
}


/// The sidebar, the menu and the shortcuts enter a screen at its start, not a sub-page left
/// open there (Budgets, Income, a holding's page, a goal's page).
#[test]
fn entering_a_screen_starts_on_its_first_view() {
    let mut app = App::scene(crate::model::household::household(), Route::Expenses);
    app.set_expenses_view(crate::expenses::View::Budgets);
    app.cashflow.view = crate::cashflow::View::Income;
    app.networth.portfolio.group = Some("VTI".into());
    app.projections.goals.open = Some(crate::model::GoalId(1));
    app.navigate(Route::Overview);
    for route in [Route::Expenses, Route::CashFlow, Route::NetWorth, Route::Projections] {
        app.navigate(route);
    }
    assert_eq!(app.expenses.view, crate::expenses::View::Spending);
    assert_eq!(app.cashflow.view, crate::cashflow::View::Months);
    assert!(app.networth.portfolio.group.is_none());
    assert!(app.projections.goals.open.is_none());
}

#[test]
fn view_tabs_share_one_fixed_row_and_horizon_stays_put() {
    use crate::ui::theme::TextSize;
    let rect_of = |rt: &rune::Runtime<App>, key: &str| {
        rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting)
            .unwrap_or_else(|| panic!("missing {key}")).rect
    };
    let round = |v: f32| (v * 4.0).round() as i32;
    let pos = |r: [f32; 4]| (round(r[0]), round(r[1]));
    let start = |size: (f32, f32), text: TextSize, sidebar: bool, app: App| {
        let mut app = app;
        app.text_size = text;
        app.sidebar.set_open(sidebar);
        let mut rt = crate::rune_app().init(move || app).headless_runtime(size, rune::Env::new(false, 1.0));
        rt.set_strict_keys(true);
        rt.frame(0.0);
        frames(&mut rt, 3);
        rt
    };

    for (size, text, sidebar) in [
        ((1180.0, 760.0), TextSize::Default, true),
        ((860.0, 560.0), TextSize::Default, true),
        ((1180.0, 760.0), TextSize::Default, false),
        ((860.0, 560.0), TextSize::Default, false),
        ((1075.0, 700.0), TextSize::Largest, true),
        ((1800.0, 1047.0), TextSize::Default, true),
        ((1920.0, 1080.0), TextSize::Default, true),
        ((2316.0, 1417.0), TextSize::Default, true),
        ((2316.0, 1417.0), TextSize::Largest, true),
        ((3440.0, 1400.0), TextSize::Default, true),
        ((3440.0, 1400.0), TextSize::Default, false),
    ] {
        let what = format!("{size:?} at {text:?}, sidebar {}", if sidebar { "shown" } else { "hidden" });
        let data = crate::model::household::with_goals(crate::model::demo_more::held());
        let brok = data.accounts.iter().find(|a| a.name == "Brokerage").map(|a| a.id).expect("Brokerage");
        let goal = data.goals.first().map(|g| g.id).expect("goal");

        // Every screen with views puts its tab group at the exact same (x, y) in the fixed row.
        let mut rt = start(size, text, sidebar, App::scene(data.clone(), Route::Expenses));
        let anchor = pos(rect_of(&rt, "expenses/view"));
        if sidebar || size.0 == 3440.0 {
            let title = rect_of(&rt, "toolbar-heading");
            assert!((round(title[0]) - anchor.0).abs() <= 4, "{what}: toolbar and tabs start together");
        }
        for (label, setup, key) in [
            ("Expenses/Budgets", Box::new(|s: &mut App| s.set_expenses_view(crate::expenses::View::Budgets)) as Box<dyn Fn(&mut App)>, "expenses/view"),
            ("Expenses/Recurring", Box::new(|s: &mut App| s.set_expenses_view(crate::expenses::View::Recurring)), "expenses/view"),
            ("Expenses/WhatChanged", Box::new(|s: &mut App| s.set_expenses_view(crate::expenses::View::WhatChanged)), "expenses/view"),
            ("Expenses/Trends", Box::new(|s: &mut App| s.set_expenses_view(crate::expenses::View::Trends)), "expenses/view"),
            ("CashFlow/ByMonth", Box::new(|s: &mut App| s.navigate(Route::CashFlow)), "cashflow/view"),
            ("CashFlow/Income", Box::new(|s: &mut App| { s.navigate(Route::CashFlow); s.cashflow.view = crate::cashflow::View::Income; }), "cashflow/view"),
            ("CashFlow/Schedules", Box::new(|s: &mut App| { s.navigate(Route::CashFlow); s.cashflow.view = crate::cashflow::View::Schedules; }), "cashflow/view"),
            ("CashFlow/Calendar", Box::new(|s: &mut App| { s.navigate(Route::CashFlow); s.cashflow.view = crate::cashflow::View::Calendar; }), "cashflow/view"),
            ("CashFlow/Next12Months", Box::new(|s: &mut App| { s.navigate(Route::CashFlow); s.cashflow.view = crate::cashflow::View::Next12Months; }), "cashflow/view"),
            ("NetWorth/Accounts", Box::new(|s: &mut App| { s.navigate(Route::NetWorth); s.networth.tab = crate::networth::Tab::Accounts; }), "networth/tabs"),
            ("NetWorth/AccountDetail", Box::new(move |s: &mut App| { s.navigate(Route::NetWorth); s.networth.tab = crate::networth::Tab::Accounts; s.open_account(brok); }), "networth/tabs"),
            ("NetWorth/Holdings", Box::new(|s: &mut App| { s.navigate(Route::NetWorth); s.networth.tab = crate::networth::Tab::Holdings; }), "networth/tabs"),
            ("NetWorth/HoldingDetail", Box::new(|s: &mut App| { s.navigate(Route::NetWorth); s.networth.tab = crate::networth::Tab::Holdings; s.networth.portfolio.group = Some("ticker:VTI".into()); }), "networth/tabs"),
            ("Projections/Scenarios", Box::new(|s: &mut App| { s.navigate(Route::Projections); s.projections.view = crate::projections::View::Scenarios; }), "projections/view"),
            ("Projections/Invest", Box::new(|s: &mut App| { s.navigate(Route::Projections); s.projections.view = crate::projections::View::Invest; }), "projections/view"),
            ("Projections/LifeEvents", Box::new(|s: &mut App| { s.navigate(Route::Projections); s.projections.view = crate::projections::View::Life; }), "projections/view"),
            ("Projections/Saved", Box::new(|s: &mut App| { s.navigate(Route::Projections); s.projections.view = crate::projections::View::Saved; }), "projections/view"),
            ("Projections/Goals", Box::new(|s: &mut App| { s.navigate(Route::Projections); s.projections.view = crate::projections::View::Goals; }), "projections/view"),
            ("Projections/GoalDetail", Box::new(move |s: &mut App| { s.navigate(Route::Projections); s.projections.view = crate::projections::View::Goals; s.projections.goals.open = Some(goal); }), "projections/view"),
        ] {
            rt.update(move |s, _| setup(s));
            frames(&mut rt, 2);
            let got = pos(rect_of(&rt, key));
            assert_eq!(got, anchor, "{what} ({label}): tab group moved from {anchor:?} to {got:?}");
        }

        // Projections' horizon sits on the same line as the tabs, stays put across Scenarios and
        // Goals, and opening Custom keeps both in place while the stepper drops below.
        rt.update(|s, _| { s.navigate(Route::Projections); s.projections.view = crate::projections::View::Scenarios; s.projections.custom_horizon = false; s.set_projection_horizon(10); });
        frames(&mut rt, 2);
        // A narrow page has the same horizons in a list.
        let horizon = if rt.elements().iter().any(|e| e.key.as_deref() == Some("projections/horizon-presets")) { "projections/horizon-presets" } else { "projections/horizon-list-trigger" };
        let tabs_r = rect_of(&rt, "projections/view");
        let horiz_scen = rect_of(&rt, horizon);
        assert_eq!(round(tabs_r[1]), round(horiz_scen[1]), "{what}: horizon shares the line with tabs");
        assert!(tabs_r[0] + tabs_r[2] < horiz_scen[0], "{what}: tabs and horizon don't overlap: {tabs_r:?} vs {horiz_scen:?}");

        rt.update(|s, _| s.projections.view = crate::projections::View::Goals);
        frames(&mut rt, 2);
        let horiz_goals = rect_of(&rt, horizon);
        assert_eq!(horiz_goals.map(round), horiz_scen.map(round), "{what}: horizon stays put across Scenarios and Goals");

        rt.update(|s, _| { s.projections.view = crate::projections::View::Scenarios; s.projections.custom_horizon = true; s.set_projection_horizon(7); });
        frames(&mut rt, 2);
        assert_eq!(rect_of(&rt, "projections/view").map(round), tabs_r.map(round), "{what}: Custom keeps tabs in place");
        assert_eq!(rect_of(&rt, horizon).map(round), horiz_scen.map(round), "{what}: Custom keeps presets in place");
        let stepper = rect_of(&rt, "projections/horizon");
        assert!(stepper[1] >= horiz_scen[1] + horiz_scen[3], "{what}: stepper sits below presets: {stepper:?} vs {horiz_scen:?}");

        // Screens without views get no view-row.
        for route in [Route::Overview, Route::Pay, Route::Retirement, Route::Settings] {
            rt.update(move |s, _| s.navigate(route));
            frames(&mut rt, 2);
            assert!(rt.elements().iter().all(|e| e.key.as_deref() != Some("view-row") || e.exiting), "{what}: {route:?} has no view-row");
        }
    }
}

#[test]
fn account_detail_back_button_names_the_return_tab() {
    let data = crate::model::household::with_goals(crate::model::demo_more::held());
    let brok = data.accounts.iter().find(|a| a.name == "Brokerage").map(|a| a.id).expect("Brokerage");
    let goal = data.goals.first().map(|g| g.id).expect("goal");
    let mut rt = crate::testutil::runtime(App::scene(data, Route::NetWorth));
    rt.frame(0.0);

    // Opened from Accounts: ‹ Accounts.
    rt.click("networth/tabs/segment1");
    frames(&mut rt, 2);
    rt.click(&format!("networth/account-{brok}"));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let back = crate::testutil::node(&tree, "networth/account/back").expect("back button");
    assert_eq!(back["name"], "Accounts");
    rt.click("networth/account/back");
    frames(&mut rt, 2);
    assert_eq!((rt.state.networth.account, rt.state.networth.tab), (None, crate::networth::Tab::Accounts));

    // Opened from Holdings (via Review balances): ‹ Holdings, and returns to Holdings.
    rt.click("networth/tabs/segment4");
    frames(&mut rt, 2);
    rt.click("networth/portfolio/review");
    frames(&mut rt, 2);
    rt.click(&format!("networth/portfolio/review-{brok}"));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let back = crate::testutil::node(&tree, "networth/account/back").expect("back button");
    assert_eq!(back["name"], "Holdings");
    rt.click("networth/account/back");
    frames(&mut rt, 2);
    assert_eq!((rt.state.networth.account, rt.state.networth.tab), (None, crate::networth::Tab::Holdings));

    // Opened from a Goal's page (even if Net worth was last on Holdings): ‹ Accounts.
    rt.update(move |s, _| {
        s.navigate(Route::Projections);
        s.projections.view = crate::projections::View::Goals;
        s.projections.goals.open = Some(goal);
    });
    frames(&mut rt, 2);
    let acct = rt.state.data.goal(goal).and_then(|g| g.accounts.first().copied()).expect("goal account");
    rt.click(&format!("projections/goal-page/account-{acct}"));
    frames(&mut rt, 2);
    assert_eq!((rt.state.route, rt.state.networth.tab, rt.state.networth.account), (Route::NetWorth, crate::networth::Tab::Accounts, Some(acct)));
    let tree = rt.accessibility_json();
    let back = crate::testutil::node(&tree, "networth/account/back").expect("back button");
    assert_eq!(back["name"], "Accounts");
}
