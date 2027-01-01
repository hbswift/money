//! Trying to break it: extreme amounts, long names, many accounts, emoji, far dates, files from
//! the future, a folder that can't be written. Nothing may panic, and nothing typed may be lost.

use rune::{Key, Runtime};

use crate::app::{App, Route};
use crate::model::{Data, MAX_CENTS, demo};
use crate::books::folder::{self, book_path, books_dir};
use crate::store::Store;
use crate::testutil::{TempDir, frames, press, runtime_with, saved, shows_text, start, trash_of, type_text};

/// Builds every screen (and its busiest states) over `data`, in both themes, with strict keys.
fn every_screen(data: &Data) {
    for dark in [false, true] {
        let mut rt = runtime_with(App::scene(data.clone(), Route::NetWorth), dark);
        rt.frame(0.0);
        let routes = [Route::NetWorth, Route::Expenses, Route::Projections, Route::Settings];
        for route in routes {
            rt.update(move |s, _| s.navigate(route));
            frames(&mut rt, 2);
        }
        for tab in [crate::networth::Tab::Overview, crate::networth::Tab::Accounts, crate::networth::Tab::Snapshots] {
            rt.update(move |s, _| {
                s.navigate(Route::NetWorth);
                s.networth.tab = tab;
                s.networth.breakdown = true;
                s.networth.hover = Some(0);
            });
            frames(&mut rt, 2);
        }
        rt.update(|s, _| s.open_update_balances(None));
        frames(&mut rt, 2);
        rt.update(|s, _| {
            s.networth.update = None;
            s.navigate(Route::Projections);
            s.set_projection_horizon(40);
            s.projections.hover = Some(40);
        });
        frames(&mut rt, 2);
        for year in data.bill_years(demo::today()) {
            rt.update(move |s, _| {
                s.navigate(Route::Expenses);
                s.set_expense_year(year);
                s.expenses.hover = Some(11);
            });
            frames(&mut rt, 2);
        }
        assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
    }
}

#[test]
fn extreme_documents_render_on_every_screen_without_panicking() {
    every_screen(&demo::extreme());
    every_screen(&demo::data());
    every_screen(&Data::new_file());
}

#[test]
fn a_trillion_dollar_balance_is_abbreviated_and_keeps_its_full_label() {
    let d = demo::extreme();
    let full = d.current_totals().net_worth.format_whole(crate::model::MoneyFmt::visible(d.symbol()));
    for dark in [false, true] {
        let mut rt = runtime_with(App::scene(d.clone(), Route::NetWorth), dark);
        rt.frame(0.0);
        frames(&mut rt, 2);
        let value = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("networth/headline")).unwrap();
        assert_eq!(value.text.as_deref(), Some("$1T"));
        assert_eq!(value.accessible_name.as_deref(), Some(full.as_str()));
    }
}

#[test]
fn letter_currency_symbols_leave_room_for_the_amount() {
    let currency = crate::model::currency::Currency::by_code("CHF").unwrap();
    for (name, setup) in crate::scenes() {
        if !matches!(name, "networth" | "networth-extreme" | "expenses-hover") { continue; }
        for size in [(860.0, 560.0), (1180.0, 760.0)] {
            let mut app = App::scene(Data::new_file(), Route::Overview);
            setup(&mut app);
            app.data.set_currency(currency);
            let mut rt = crate::rune_app().init(move || app).headless_runtime(size, rune::Env::new(false, 1.0));
            rt.frame(0.0);
            frames(&mut rt, 1);
            let amounts: Vec<_> = rt.elements().into_iter()
                .filter(|e| e.text.as_deref().is_some_and(|t| t.contains("CHF"))).collect();
            assert!(!amounts.is_empty(), "{name}");
            for e in amounts {
                assert!(!e.text_cut, "{name} {size:?}: {:?} in {}", e.text, e.path);
                if let Some([width, _]) = e.text_size {
                    assert!(width <= e.rect[2] + 1.0, "{name} {size:?}: {:?} too wide", e.text);
                }
            }
        }
    }
}

#[test]
fn extreme_documents_survive_a_save_and_reload() {
    let dir = TempDir::new("extreme");
    let d = demo::extreme();
    folder::write(&book_path(&dir.0, "Home"), &d).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(saved(&dir.0, "Home"), d);
}

#[test]
fn sums_at_the_limit_saturate_instead_of_wrapping() {
    let d = demo::extreme();
    let t = d.current_totals();
    // Three accounts at the maximum: the sums saturate rather than wrap to a negative.
    assert!(t.assets.is_positive() && t.net_worth.is_positive(), "{t:?}");
    for p in d.project_all(40) {
        let end = p.end();
        // Each side is clamped at the largest amount (a $1T debt at 7% hits it too).
        assert!(end.assets.cents() <= MAX_CENTS && end.liabilities.cents() <= MAX_CENTS, "{end:?}");
        assert_eq!(end.net_worth, end.assets - end.liabilities);
    }
}

#[test]
fn an_emoji_scenario_name_is_accepted_and_shown() {
    let mut rt = runtime_with(App::scene(demo::data(), Route::Projections), false);
    rt.frame(0.0);
    rt.update(|s, _| s.open_new_scenario());
    frames(&mut rt, 3);
    type_text(&mut rt, "🏖️ Sea 🌴");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.data.scenarios.iter().any(|s| s.name == "🏖️ Sea 🌴"));
    assert!(shows_text(&rt.accessibility_json(), "Editing 🏖️ Sea 🌴"));
}

#[test]
fn duplicating_a_long_scenario_name_stays_within_the_limit() {
    let mut d = Data::new_file();
    let long = "x".repeat(crate::model::projection::MAX_SCENARIO_NAME);
    let id = d.add_scenario(&long, None);
    for _ in 0..3 {
        let copy = d.duplicate_scenario(id).unwrap_or_else(|| panic!("duplicated"));
        let name = d.scenario(copy).map(|s| s.name.clone()).unwrap_or_default();
        assert!(name.chars().count() <= crate::model::projection::MAX_SCENARIO_NAME, "{name}");
        assert!(!d.scenario_name_taken(&name, Some(copy)), "unique: {name}");
    }
}

#[test]
fn a_file_from_a_newer_version_is_left_as_it_is_and_the_app_says_so() {
    let dir = TempDir::new("future");
    std::fs::create_dir_all(books_dir(&dir.0)).ok();
    folder::write(&book_path(&dir.0, "Home"), &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    let theo = br#"{"version": 99, "accounts": [], "whatever": 1, "settings": {"color": "amber", "icon": "sprout"}}"#;
    std::fs::write(book_path(&dir.0, "Theo"), theo).ok();
    // Theo was open last; it's from a newer Money: it opens to its own page, never set aside.
    let app = start(&dir.0, Some("Theo"));
    assert_eq!(app.book.as_deref(), Some("Theo"));
    assert_eq!(app.books.newer.as_ref().map(|n| (n.color, n.icon)), Some((crate::model::BookColor::Amber, crate::model::BookIcon::Sprout)));
    assert!(!app.saves());
    let aside = std::fs::read_dir(books_dir(&dir.0)).map(|r| r.filter_map(Result::ok).any(|e| e.file_name().to_string_lossy().contains(".corrupt-"))).unwrap_or(true);
    assert!(!aside);
    let mut rt = runtime_with(app, false);
    rt.frame(0.0);
    assert!(shows_text(&rt.accessibility_json(), "Open this book in a newer Money to see all its data."));
    rt.state.flush();
    assert_eq!(std::fs::read(book_path(&dir.0, "Theo")).unwrap_or_default(), theo, "nothing was written to it");
}

#[test]
fn a_folder_that_cant_be_written_keeps_the_edits_and_says_so() {
    let dir = TempDir::new("blocked");
    // The data "folder" is a file, so nothing can be written under it.
    let blocker = dir.0.join("blocker");
    std::fs::write(&blocker, b"x").ok();
    let mut app = App::new(demo::data(), Some(Store::open(blocker.join("inner"), trash_of(&dir.0))), demo::today());
    app.route = Route::Expenses;
    let mut rt: Runtime<App> = runtime_with(app, false);
    rt.frame(0.0);
    let before = rt.state.data.bills.len();
    rt.update(|s, tx| s.open_add_bill_focused(tx));
    frames(&mut rt, 3);
    rt.update(|s, _| {
        if let Some(f) = &mut s.expenses.form {
            f.category = s.data.categories.first().map(|c| c.id);
            f.amount.set_text("12.34");
        }
    });
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    rt.update(|s, _| s.flush());
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.bills.len(), before + 1, "the bill is kept in the app");
    assert!(rt.state.notice.as_deref().is_some_and(|n| n.starts_with("Couldn't save")), "{:?}", rt.state.notice);
    // The banner sits above every screen (here behind the still-open Add bill dialog).
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Couldn't save"));
}

#[cfg(unix)]
#[test]
fn a_read_only_books_folder_loads_but_never_loses_edits() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("read-only");
    folder::write(&book_path(&dir.0, "Home"), &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    let books = books_dir(&dir.0);
    std::fs::set_permissions(&books, std::fs::Permissions::from_mode(0o555)).ok();
    let mut app = start(&dir.0, None);
    assert!(app.notice.is_none() && app.book.as_deref() == Some("Home"), "a readable book opens");
    app.edit(|d| d.add_category("Pets", false));
    app.flush();
    app.poll();
    assert!(app.notice.as_deref().is_some_and(|n| n.starts_with("Couldn't save")), "{:?}", app.notice);
    assert!(app.data.categories.iter().any(|c| c.name == "Pets"), "kept in the app");
    // Once the folder is writable again, the next save goes through and the notice clears.
    std::fs::set_permissions(&books, std::fs::Permissions::from_mode(0o755)).ok();
    app.edit(|d| d.add_category("Garden", false));
    app.flush();
    app.poll();
    assert!(app.notice.is_none(), "{:?}", app.notice);
    let back = saved(&dir.0, "Home");
    assert!(back.categories.iter().any(|c| c.name == "Pets") && back.categories.iter().any(|c| c.name == "Garden"));
    drop(app);

    // A book that can't be parsed in a folder that can't be written: kept untouched, not opened.
    std::fs::write(book_path(&dir.0, "Home"), b"{ not json").ok();
    std::fs::set_permissions(&books, std::fs::Permissions::from_mode(0o555)).ok();
    let app = start(&dir.0, None);
    std::fs::set_permissions(&books, std::fs::Permissions::from_mode(0o755)).ok();
    assert!(app.book.is_none(), "not opened");
    assert!(app.notice.as_deref().is_some_and(|n| n.contains("hasn't been changed")), "{:?}", app.notice);
    assert_eq!(std::fs::read(book_path(&dir.0, "Home")).ok().as_deref(), Some(&b"{ not json"[..]));
    let _ = Store::busy;
}

#[test]
fn a_resized_bill_column_keeps_the_exact_amount_on_hover() {
    let mut data = demo::data();
    data.set_currency(crate::model::currency::Currency::by_code("CHF").unwrap());
    let amount = crate::model::Money::from_cents(12_345_678_989);
    data.bills.iter_mut().max_by_key(|b| b.date).unwrap().amount = amount;
    let mut rt = runtime_with(App::scene(data, Route::Expenses), false);
    rt.frame(0.0);
    frames(&mut rt, 2);
    let drag = |rt: &mut Runtime<App>, dx: f32| {
        let grip = rt.elements().into_iter().find(|e| e.accessible_name.as_deref() == Some("Resize Amount")).unwrap();
        let [x, y, w, h] = grip.rect;
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        frames(rt, 1);
        rt.pointer_move(x + dx, y);
        frames(rt, 2);
        rt.pointer_up(x + dx, y);
        frames(rt, 2);
    };
    drag(&mut rt, -70.0);
    assert_eq!(rt.state.expenses.bills.column_width("amount"), Some(84.0));
    let full = amount.format(crate::model::MoneyFmt::visible("CHF"));
    assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("CHF123M")
        && e.help.as_deref() == Some(&full) && !e.text_cut));
    drag(&mut rt, 110.0);
    assert!(rt.state.expenses.bills.column_width("amount").unwrap() >= 180.0);
    assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some(&full) && !e.text_cut));
}
