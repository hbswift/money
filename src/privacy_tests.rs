//! Click-through acceptance tests and edge-case checks for privacy mode.

use rune::{Key, KeyEvent, Mods, Runtime};

use super::leak_tests::{CANARY_TOKENS, assert_no_leaks, canary_book, collect_frame_strings};
use crate::app::{App, Route};
use crate::books::folder::{self, book_path};
use crate::model::{Data, MASK, Money, demo};
use crate::testutil::{DT, TempDir, boxed_runtime, boxed_runtime_at, focused_key, frames, node, press, settle, shows_text, start, type_text};
use crate::view_prefs::ViewPrefs;

fn shift_cmd_h() -> KeyEvent {
    KeyEvent { key: Key::Command('h'), mods: Mods::CMD | Mods::SHIFT }
}

fn cmd(c: char) -> KeyEvent {
    KeyEvent { key: Key::Command(c), mods: Mods::CMD }
}

/// Acceptance check: move through the book, open a chart detail, open and close dialogs, and
/// switch books with the mask on — asserting on EVERY single frame that no amount reappears.
#[test]
fn acceptance_walkthrough_and_book_switch_never_leak_for_a_single_frame() {
    let dir = TempDir::new("privacy-accept");
    let home = canary_book();
    let mut nora = crate::books::scenes::nora();
    // Give Nora a recognizable canary balance too so a leak from either book is caught.
    if let Some(snap) = nora.snapshots.last_mut()
        && let Some(first) = snap.balances.first_mut()
    {
        first.amount = Money::from_cents(55_443_322);
    }
    folder::write(&book_path(&dir.0, "Home"), &home).unwrap();
    folder::write(&book_path(&dir.0, "Nora"), &nora).unwrap();

    let mut tokens: Vec<&str> = CANARY_TOKENS.to_vec();
    tokens.extend(["554,433", "554433", "554.4"]);

    let mut app = start(&dir.0, Some("Home"));
    app.hide_amounts = true;
    let mut rt = boxed_runtime(app);

    let step = |rt: &mut Runtime<App>, label: &str, count: usize| {
        for f in 0..count {
            rt.frame(DT);
            assert_no_leaks(&format!("{label}#frame{f}"), rt, &tokens);
        }
    };

    step(&mut rt, "initial-overview", 3);

    // Move across screens via real sidebar clicks.
    for nav in ["nav/networth", "nav/expenses", "nav/cashflow", "nav/projections", "nav/pay", "nav/retirement", "nav/settings", "nav/overview"] {
        rt.click(nav);
        step(&mut rt, nav, 4);
    }

    // Hover a chart on Net worth and Expenses (must stay hidden and never show a hover readout).
    rt.click("nav/networth");
    step(&mut rt, "hover-nw-open", 3);
    if let Some(chart) = rt.elements().into_iter().find(|e| e.key.as_deref().is_some_and(|k| k.contains("chart"))) {
        let [x, y, w, h] = chart.rect;
        rt.pointer_move(x + w * 0.5, y + h * 0.5);
        step(&mut rt, "hover-nw-chart", 3);
    }

    // Open and close Add bill dialog (including exit animation frames).
    rt.click("nav/expenses");
    step(&mut rt, "open-expenses", 2);
    rt.click("expenses/add-bill");
    step(&mut rt, "add-bill-open", 4);
    press(&mut rt, Key::Escape);
    step(&mut rt, "add-bill-close", 12);

    // Open Export CSV dialog, check preview is masked and warns about full figures, then close.
    rt.click("nav/settings");
    step(&mut rt, "open-settings", 2);
    rt.update(|s, _| s.open_csv_export(None));
    step(&mut rt, "csv-dialog", 3);
    let csv_tree = rt.accessibility_json();
    assert!(shows_text(&csv_tree, "full figures"), "CSV dialog should warn about full figures");
    press(&mut rt, Key::Escape);
    step(&mut rt, "csv-close", 12);

    // Switch books (Home -> Nora -> Home) and check EVERY frame while loading and settled!
    rt.click("books/switcher-trigger");
    step(&mut rt, "switcher-open", 3);
    rt.click("books/menu/book-Nora");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut frame_i = 0usize;
    loop {
        rt.frame(DT);
        assert_no_leaks(&format!("switch-to-nora#frame{frame_i}"), &rt, &tokens);
        frame_i += 1;
        let done = rt.state.book.as_deref() == Some("Nora")
            && !rt.state.store.as_ref().is_some_and(crate::store::Store::busy);
        if done || std::time::Instant::now() > until {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(rt.state.book.as_deref(), Some("Nora"));
    assert!(rt.state.hide_amounts, "mask must remain on after switching books");
    step(&mut rt, "nora-settled", 4);

    // Switch back to Home and verify mask stays on and zero frames leak.
    rt.click("books/switcher-trigger");
    step(&mut rt, "switcher-back", 3);
    rt.click("books/menu/book-Home");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Home"));
    assert!(rt.state.hide_amounts);
    assert_no_leaks("back-to-home", &rt, &tokens);
}

#[test]
fn shortcut_toolbar_focus_and_instant_switch() {
    let mut rt = boxed_runtime(App::scene(demo::data(), Route::Overview));
    rt.frame(0.0);
    frames(&mut rt, 2);
    assert!(!rt.state.hide_amounts);

    // Mouse click on privacy/toggle: instant flip, unlanded == 0, NO focus ring.
    rt.click("privacy/toggle");
    rt.frame(DT);
    assert!(rt.state.hide_amounts);
    assert_eq!(rt.state.unlanded, 0, "privacy toggle must land its own instant switch");
    let el = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("privacy/toggle")).expect("toggle mounted");
    assert!(!el.focus_visible, "mouse click must not leave a focus ring on privacy/toggle");
    assert!(node(&rt.accessibility_json(), "privacy/banner").is_some(), "banner visible when on");

    // Keyboard activation keeps focus and focus ring on the same stable key.
    rt.update(|_, tx| tx.focus("privacy/toggle", true));
    frames(&mut rt, 2);
    press(&mut rt, Key::Text(" ".into()));
    frames(&mut rt, 2);
    assert!(!rt.state.hide_amounts);
    assert_eq!(focused_key(&rt).as_deref(), Some("privacy/toggle"), "focus stays on privacy/toggle");
    let el = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("privacy/toggle")).expect("toggle mounted");
    assert!(el.focus_visible, "keyboard toggle keeps its focus ring");

    // Escape never turns privacy mode off.
    rt.key(shift_cmd_h());
    rt.frame(DT);
    assert!(rt.state.hide_amounts);
    assert_eq!(rt.state.unlanded, 0);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert!(rt.state.hide_amounts, "Escape must not disable privacy mode");

    // Shortcut works while a dialog is open and an amount field is focused; in-dialog Show
    // amounts also reveals without closing the dialog.
    rt.click("nav/expenses");
    frames(&mut rt, 2);
    rt.click("expenses/add-bill");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.form.is_some());
    assert!(node(&rt.accessibility_json(), "expenses/bill/show-amounts").is_some());

    // Shift+Cmd+H toggles OFF inside open dialog.
    rt.key(shift_cmd_h());
    rt.frame(DT);
    assert!(!rt.state.hide_amounts);
    assert!(rt.state.expenses.form.is_some(), "dialog stays open");

    // Shift+Cmd+H toggles back ON, then clicking in-dialog Show amounts turns it OFF.
    rt.key(shift_cmd_h());
    rt.frame(DT);
    assert!(rt.state.hide_amounts);
    rt.click("expenses/bill/show-amounts");
    rt.frame(DT);
    assert!(!rt.state.hide_amounts);
    assert!(rt.state.expenses.form.is_some(), "dialog stays open after in-dialog reveal");
}

#[test]
fn masked_amount_field_hides_digits_blocks_copy_and_saves_real_value() {
    let mut app = App::scene(demo::data(), Route::Expenses);
    app.hide_amounts = true;
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);

    rt.click("expenses/add-bill");
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("expenses/bill/amount", true));
    frames(&mut rt, 2);

    type_text(&mut rt, "4321.50");
    frames(&mut rt, 2);
    // Stored text has real digits, but neither drawn text nor a11y leaks them, and Cmd+C/X copy nothing.
    assert_eq!(rt.state.expenses.form.as_ref().unwrap().amount.edit.text, "4321.50");
    assert_no_leaks("masked-bill-input", &rt, &["4321", "4,321"]);
    // Single-char Backspace while typing deletes one character and keeps undo working.
    press(&mut rt, Key::Backspace);
    frames(&mut rt, 1);
    assert_eq!(rt.state.expenses.form.as_ref().unwrap().amount.edit.text, "4321.5");
    rt.key(cmd('z'));
    frames(&mut rt, 1);
    assert_eq!(rt.state.expenses.form.as_ref().unwrap().amount.edit.text, "4321.50");
    rt.key(cmd('a'));
    rt.frame(DT);
    rt.key(cmd('c'));
    rt.frame(DT);
    assert!(rt.take_copy_request().is_none(), "copying from a masked amount field must copy nothing");
    rt.key(cmd('x'));
    rt.frame(DT);
    assert!(rt.take_copy_request().is_none(), "cutting from a masked amount field must copy nothing");
    assert_eq!(rt.state.expenses.form.as_ref().unwrap().amount.edit.text, "4321.50", "cut must not remove masked digits");

    // Unmasking immediately reveals the grouped amount without stuck secure mode.
    rt.key(shift_cmd_h());
    frames(&mut rt, 2);
    assert!(!rt.state.hide_amounts);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "4,321.50"), "unmasked field must immediately show grouped digits");

    // Re-mask, pick a category, and submit: the real cents are saved cleanly to App::data.
    rt.key(shift_cmd_h());
    rt.update(|s, _| {
        let cat = s.data.categories.first().map(|c| c.id);
        if let Some(f) = &mut s.expenses.form {
            f.category = cat;
        }
    });
    frames(&mut rt, 2);
    let before = rt.state.data.bills.len();
    rt.click("expenses/bill/submit");
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.bills.len(), before + 1);
    assert_eq!(rt.state.data.bills.last().unwrap().amount, Money::from_cents(432_150));

    // Invalid input error message must not repeat what was typed.
    rt.click("expenses/add-bill");
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("expenses/bill/amount", true));
    frames(&mut rt, 2);
    type_text(&mut rt, "9876xyz");
    rt.click("expenses/bill/submit");
    frames(&mut rt, 2);
    assert_no_leaks("masked-bill-invalid", &rt, &["9876", "9876xyz"]);
}

#[test]
fn view_prefs_persists_privacy_mode_before_first_frame() {
    let mut app = App::scene(demo::data(), Route::Overview);
    app.hide_amounts = true;
    let prefs = ViewPrefs::capture(&app);
    assert!(prefs.hide_amounts());
    let json = serde_json::to_string(&prefs).unwrap();
    let loaded: ViewPrefs = serde_json::from_str(&json).unwrap();
    assert!(loaded.hide_amounts());

    let mut fresh = App::scene(canary_book(), Route::Overview);
    loaded.apply(&mut fresh);
    assert!(fresh.hide_amounts, "applied before first frame");
    let mut rt = boxed_runtime(fresh);
    rt.frame(0.0);
    assert_no_leaks("first-frame-from-prefs", &rt, CANARY_TOKENS);
    assert!(collect_frame_strings(&rt).iter().any(|(_, t)| t.contains(MASK)));
}

#[test]
fn special_states_read_only_locked_and_first_launch() {
    // 1. Read-only newer book: privacy control stays usable and banner shows.
    let mut data = canary_book();
    data.level = crate::model::LEVEL + 1;
    let mut app = App::scene(data, Route::Overview);
    app.hide_amounts = true;
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    assert!(rt.state.read_only());
    assert_no_leaks("readonly-newer-book", &rt, CANARY_TOKENS);
    rt.click("privacy/toggle");
    rt.frame(DT);
    assert!(!rt.state.hide_amounts, "privacy toggle works in a read-only newer book");

    // 2. Locked book screen: privacy banner and toggle work, switcher masks other books.
    let mut app = App::scene(canary_book(), Route::Overview);
    app.hide_amounts = true;
    app.show_locked("Home".into(), crate::model::BookColor::Blue, crate::model::BookIcon::House, false);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    assert!(node(&rt.accessibility_json(), "privacy/banner").is_some());
    assert!(node(&rt.accessibility_json(), "privacy/toggle").is_some());
    rt.click("books/switcher-trigger");
    frames(&mut rt, 2);
    assert_no_leaks("locked-book-switcher", &rt, CANARY_TOKENS);

    // 3. First launch (no book): banner + Show amounts button work when privacy mode is on.
    let mut app = App::new(Data::new_file(), None, demo::today());
    app.book = None;
    app.hide_amounts = true;
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    assert!(node(&rt.accessibility_json(), "privacy/banner").is_some());
    rt.click("privacy/toggle");
    rt.frame(DT);
    assert!(!rt.state.hide_amounts);
}

#[test]
fn narrow_window_fits_controls_and_keeps_view_row_stable() {
    for sidebar_open in [true, false] {
        let mut app = App::scene(demo::data(), Route::Overview);
        app.hide_amounts = true;
        if !sidebar_open {
            app.sidebar.toggle();
        }
        let mut rt = boxed_runtime_at(app, (860.0, 560.0));
        rt.frame(0.0);
        frames(&mut rt, 30);

        for route in [Route::Overview, Route::NetWorth, Route::Expenses, Route::CashFlow, Route::Projections, Route::Pay, Route::Retirement, Route::Settings] {
            rt.update(move |s, tx| { s.navigate(route); s.land_switch(tx); });
            frames(&mut rt, 2);
            let els = rt.elements();
            let toggle = els.iter().find(|e| e.key.as_deref() == Some("privacy/toggle") && !e.exiting).unwrap_or_else(|| panic!("no toggle on {route:?}"));
            let banner = els.iter().find(|e| e.key.as_deref() == Some("privacy/banner") && !e.exiting).unwrap_or_else(|| panic!("no banner on {route:?}"));
            assert!(toggle.rect[0] >= 0.0 && toggle.rect[0] + toggle.rect[2] <= 860.5 && toggle.rect[2] > 20.0,
                "{route:?} (sidebar={sidebar_open}): toggle out of bounds {:?}", toggle.rect);
            assert!(banner.rect[0] >= 0.0 && banner.rect[0] + banner.rect[2] <= 860.5 && banner.rect[3] > 20.0,
                "{route:?} (sidebar={sidebar_open}): banner out of bounds {:?}", banner.rect);
            assert!(banner.rect[3] <= 50.0,
                "{route:?} (sidebar={sidebar_open}): banner wrapped to two lines: h={}", banner.rect[3]);
        }
        let tree = rt.accessibility_json();
        assert!(shows_text(&tree, "notes"), "banner must state that notes stay visible");

        // View row y-position stays fixed across tabs on Expenses and Net worth.
        rt.update(|s, tx| { s.navigate(Route::Expenses); s.land_switch(tx); });
        frames(&mut rt, 2);
        let y_of = |rt: &Runtime<App>| {
            rt.elements().into_iter().find(|e| e.key.as_deref() == Some("view-row") && !e.exiting).expect("view-row").rect[1]
        };
        let base_y = y_of(&rt);
        for view in [crate::expenses::View::Budgets, crate::expenses::View::Recurring, crate::expenses::View::WhatChanged, crate::expenses::View::Trends] {
            rt.update(move |s, tx| { s.set_expenses_view(view); s.land_switch(tx); });
            frames(&mut rt, 2);
            assert!((y_of(&rt) - base_y).abs() < 0.5, "sidebar={sidebar_open}, view={view:?}: view-row shifted from {base_y} to {}", y_of(&rt));
        }
    }
}

#[test]
fn masked_fields_of_different_lengths_draw_identical_six_dots_at_rest_and_focused() {
    let mut app = App::scene(demo::data(), Route::NetWorth);
    app.hide_amounts = true;
    app.open_update_balances(None);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    // Pick two prefilled accounts in Update balances with different text lengths
    // (e.g. Everyday Checking "8420.50" (7 chars) vs Home "485000.00" (9 chars)).
    let (short_acc, short_key, long_key) = {
        let lines = &rt.state.networth.update.as_ref().unwrap().lines;
        let short_line = lines.iter().filter(|l| !l.amount.edit.text.is_empty()).min_by_key(|l| l.amount.edit.text.len()).unwrap();
        let long_line = lines.iter().filter(|l| !l.amount.edit.text.is_empty()).max_by_key(|l| l.amount.edit.text.len()).unwrap();
        assert_ne!(short_line.amount.edit.text.len(), long_line.amount.edit.text.len(), "expected different prefilled lengths");
        (short_line.account, format!("networth/update/amount-{}", short_line.account), format!("networth/update/amount-{}", long_line.account))
    };

    let field_info = |rt: &Runtime<App>, key: &str| {
        let tree = rt.accessibility_json();
        let val = node(&tree, key)
            .and_then(|n| node(n, "input"))
            .and_then(|n| n.get("value"))
            .and_then(rune::rune_json::Value::as_str)
            .map(str::to_owned);
        let encoded = key.replace('/', "%2F");
        let els = rt.elements();
        let leading_w = els.iter()
            .find(|e| e.path.contains(&encoded) && e.key.as_deref() == Some("leading"))
            .map(|e| e.rect[2]);
        let drawn = els.iter()
            .find(|e| e.path.contains(&encoded) && e.key.as_deref() == Some("input"))
            .and_then(|e| e.text.clone());
        (val, leading_w, drawn)
    };

    // At rest (and with first field autofocused & selected): both show exact MASK and identical leading width.
    let (sv, sw, sd) = field_info(&rt, &short_key);
    let (lv, lw, ld) = field_info(&rt, &long_key);
    assert_eq!(sv.as_deref(), Some(MASK), "short field a11y value must be MASK");
    assert_eq!(lv.as_deref(), Some(MASK), "long field a11y value must be MASK");
    assert_eq!(sd.as_deref(), Some(MASK), "short field drawn text must be MASK");
    assert_eq!(ld.as_deref(), Some(MASK), "long field drawn text must be MASK");
    assert!((sw.unwrap() - lw.unwrap()).abs() < 0.5, "leading spacer widths must match: short={sw:?} long={lw:?}");

    // Focus the long field (select_all_on_focus): still exact MASK and identical width.
    rt.update(|_, tx| tx.focus(long_key.clone(), true));
    frames(&mut rt, 2);
    let (lv2, lw2, ld2) = field_info(&rt, &long_key);
    assert_eq!(lv2.as_deref(), Some(MASK));
    assert_eq!(ld2.as_deref(), Some(MASK));
    assert!((sw.unwrap() - lw2.unwrap()).abs() < 0.5, "focused leading width must match: {sw:?} vs {lw2:?}");

    // Focus short field with collapsed caret (simulating a click on pristine prefilled value):
    // typing replaces the unseen prefilled value rather than appending to it.
    let short_focus = short_key.clone();
    rt.update(move |s, tx| {
        if let Some(u) = &mut s.networth.update
            && let Some(l) = u.lines.iter_mut().find(|l| l.account == short_acc)
        {
            let end = l.amount.edit.text.len();
            l.amount.edit.set_caret(end);
        }
        tx.focus(short_focus.clone(), false);
    });
    frames(&mut rt, 2);
    type_text(&mut rt, "99");
    frames(&mut rt, 2);
    let text_now = &rt.state.networth.update.as_ref().unwrap().lines.iter().find(|l| l.account == short_acc).unwrap().amount.edit.text;
    assert_eq!(text_now, "99", "typing into untouched prefilled masked field must replace it");
    let (sv3, sw3, sd3) = field_info(&rt, &short_key);
    assert_eq!(sv3.as_deref(), Some(MASK));
    assert_eq!(sd3.as_deref(), Some(MASK));
    // Typing many more digits keeps the exact same six dots and leading width as two digits.
    type_text(&mut rt, "123456.78");
    frames(&mut rt, 2);
    let text_long = &rt.state.networth.update.as_ref().unwrap().lines.iter().find(|l| l.account == short_acc).unwrap().amount.edit.text;
    assert_eq!(text_long, "99123456.78");
    let (sv4, sw4, sd4) = field_info(&rt, &short_key);
    assert_eq!(sv4.as_deref(), Some(MASK));
    assert_eq!(sd4.as_deref(), Some(MASK));
    assert!((sw3.unwrap() - sw4.unwrap()).abs() < 0.5, "edited leading width must not grow with length: 2 chars={sw3:?} vs 11 chars={sw4:?}");
}

#[test]
fn expenses_grid_widths_do_not_leak_amount_magnitude_while_hidden() {
    let build = |big: bool| {
        let mut d = Data::new_file();
        let cat = d.categories[0].id;
        let amt = Money::from_cents(if big { 98_765_432_100 } else { 500 });
        d.add_bill(crate::model::expenses::BillInput {
            date: demo::today(), category: cat, amount: amt,
            payee: "Shop".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new()
        });
        let mut app = App::scene(d, Route::Expenses);
        app.hide_amounts = true;
        app.set_spending_period(crate::model::periods::Choice::Last12);
        app.expenses.lower = crate::expenses::Lower::Grid;
        let mut rt = boxed_runtime_at(app, (1440.0, 800.0));
        rt.frame(0.0);
        frames(&mut rt, 3);
        let scrolls = rt.elements().iter().any(|e| e.key.as_deref() == Some("expenses/grid/scrolls") && !e.exiting);
        let headers: Vec<f32> = rt.elements().into_iter()
            .filter(|e| e.path.contains("expenses/grid") && e.text.as_deref().is_some_and(|t| t == "Total" || t.contains('\u{2019}')))
            .map(|e| e.rect[2]).collect();
        (scrolls, headers)
    };
    let (scrolls_small, hdr_small) = build(false);
    let (scrolls_big, hdr_big) = build(true);
    assert_eq!(scrolls_small, scrolls_big, "grid scrolling must not depend on real amount width while hidden");
    assert_eq!(hdr_small.len(), hdr_big.len());
    for (a, b) in hdr_small.iter().zip(&hdr_big) {
        assert!((a - b).abs() < 0.5, "column widths differed while hidden: {hdr_small:?} vs {hdr_big:?}");
    }
}

#[test]
fn flow_overflow_cap_stays_fixed_when_net_refunds_are_folded() {
    let run = |total: usize, with_refund: bool| {
        let mut d = Data::new_file();
        let mut cats: Vec<_> = d.categories.iter().filter(|c| !c.utility).map(|c| c.id).collect();
        while cats.len() < total { cats.push(d.add_category(&format!("Extra {}", cats.len()), false)); }
        for (i, &cat) in cats.iter().take(total).enumerate() {
            let amt = if with_refund && i + 1 == total { -500 } else { ((total - i) as i64) * 1000 };
            d.add_bill(crate::model::expenses::BillInput {
                date: demo::today(), category: cat, amount: Money::from_cents(amt),
                payee: "Shop".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new()
            });
        }
        let mut app = App::scene(d, Route::Expenses);
        app.hide_amounts = true;
        app.set_expenses_flow(true);
        let mut rt = boxed_runtime(app);
        rt.frame(0.0);
        frames(&mut rt, 3);
        let rows = rt.elements().into_iter().filter(|e| !e.exiting && e.key.as_deref().is_some_and(|k| k.starts_with("expenses/flow/cat-") || k == "expenses/flow/more")).count();
        let has_more_3 = collect_frame_strings(&rt).iter().any(|(_, t)| t.contains("3 more"));
        (rt, rows, has_more_3)
    };
    let (_, r0, m0) = run(11, false);
    let (_, r1, m1) = run(11, true);
    assert_eq!((r0, m0, r1, m1), (9, true, 9, true));
    // 9 positive + 1 net-refund creates overflow only after folding; Escape must still close it.
    let (mut rt, r10, _) = run(10, true);
    assert_eq!(r10, 9);
    rt.update(|s, tx| { s.expenses.flow.overflow = true; s.land_switch(tx); });
    frames(&mut rt, 2);
    assert!(rt.state.flow_overflow_shown());
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert!(!rt.state.expenses.flow.overflow, "Escape must close privacy-folded Flow overflow");
}
