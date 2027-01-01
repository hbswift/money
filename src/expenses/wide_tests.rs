//! The bill list beside the charts, in a large window: choosing a bill moves nothing, so a
//! double-click stays on the row it was made on.

use rune::{Env, Runtime};

use crate::app::{App, Route};
use crate::model::household::household;
use crate::model::{BillId, Date, Money, demo, demo_more};
use crate::model::expenses::Period;
use crate::model::periods::Choice;
use crate::testutil::frames;
use crate::ui::theme::TextSize;

/// With the sidebar as wide as it goes, so that the page is at its narrowest.
fn wide(mut app: App, size: (f32, f32)) -> Runtime<App> {
    app.sidebar.set_width(320.0);
    let mut rt = crate::rune_app().init(move || app).headless_runtime(size, Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt
}

/// Where everything of Spending's is in the window: the list's header, rows and hint, and the
/// figures and charts around it. (Rows below the table's edge are mounted as they are needed,
/// and the marker Show bill scrolls to has no width and follows the selected bill.)
fn places(rt: &Runtime<App>) -> Vec<(String, [f32; 4])> {
    let table = rect(rt, "expenses/bills/table");
    let row = |k: &str| k.starts_with("bill-") || k.starts_with("expenses/bills/open-");
    rt.elements().into_iter().filter(|e| !e.exiting)
        .filter_map(|e| Some((e.key?, e.rect)))
        .filter(|(k, _)| k != "expenses/bills/selected")
        .filter(|(k, r)| if row(k) { r[1] < table[1] + table[3] } else { k.starts_with("expenses/") })
        .collect()
}

fn rect(rt: &Runtime<App>, key: &str) -> [f32; 4] {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("{key}")).rect
}

/// The `n`th bill in view, from the top.
fn nth(rt: &Runtime<App>, n: usize) -> BillId {
    let mut rows: Vec<(i32, BillId)> = rt.elements().into_iter()
        .filter_map(|e| Some((e.rect[1] as i32, super::bills::parse_row_id(e.key.as_deref()?)?))).collect();
    rows.sort();
    rows.get(n).map(|r| r.1).unwrap_or_else(|| panic!("row {n} of {}", rows.len()))
}

fn press_at(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_down(x, y);
    frames(rt, 4);
    rt.pointer_up(x, y);
    frames(rt, 4);
}

type Setup = (&'static str, fn() -> App);

const LISTS: &[Setup] = &[
    ("a plain list", || App::scene(demo::data(), Route::Expenses)),
    ("a tagged book", || App::scene(demo_more::tagged(), Route::Expenses)),
    ("a tag chosen", || {
        let mut s = App::scene(demo_more::tagged(), Route::Expenses);
        s.toggle_tag_filter("reimbursable");
        s
    }),
    ("a payee's bills", || {
        let mut s = App::scene(household(), Route::Expenses);
        s.expenses.payee = Some(crate::model::payees::key("Costco"));
        s
    }),
    ("a Cash flow month's bills", || {
        let day = |d| Date::new(2026, 10, d).unwrap_or_else(|| panic!("date"));
        let mut s = App::scene(household(), Route::Expenses);
        s.start_drill(None, Period { from: day(1), to: day(31) });
        s
    }),
];

#[test]
fn a_double_click_opens_the_bill_it_was_made_on() {
    std::thread::scope(|scope| {
        for (what, app) in LISTS {
            scope.spawn(move || [(1850.0, 900.0), (1920.0, 1080.0)].map(|size| double_click(&format!("{what} at {size:?}"), app(), size)));
        }
    });
}

fn double_click(what: &str, app: App, size: (f32, f32)) {
    let mut rt = wide(app, size);
    assert!(rect(&rt, "expenses/lower")[0] > rect(&rt, "expenses/charts")[0] + 100.0, "{what}: beside the charts");
    let before = places(&rt);
    let id = nth(&rt, 2);
    let r = rect(&rt, &super::bills::row_id(id));
    let at = (r[0] + r[2] * 0.4, r[1] + r[3] * 0.5);
    rt.pointer_move(at.0, at.1);
    press_at(&mut rt, at);
    assert_eq!(super::bills::selected(&rt.state, &[id]), Some(id), "{what}: chosen");
    let after = places(&rt);
    let moved: Vec<_> = before.iter().zip(&after).filter(|(a, b)| a != b).collect();
    assert!(moved.is_empty() && after.len() == before.len(), "{what}: choosing a bill moves {moved:?}");
    press_at(&mut rt, at);
    assert_eq!(rt.state.expenses.form.as_ref().and_then(|f| f.editing), Some(id), "{what}: the second press opens it");
}

/// The list's controls are on one line, or when they don't fit there on two (Export CSV across
/// from the tabs, the count and the filters under them): never Export CSV alone on a second.
/// Typing a search that finds less moves nothing.
#[test]
fn export_csv_is_never_left_alone_on_a_second_line() {
    let payees: [Setup; 2] = [
        ("payees", || payees_of(household())),
        ("payees of a tagged book", || payees_of(demo_more::tagged())),
    ];
    std::thread::scope(|scope| {
        for (what, app) in LISTS.iter().copied().chain(payees) {
            scope.spawn(move || {
                let mut lines = Vec::new();
                for width in (1850..2260).step_by(25) {
                    let mut rt = wide(app(), (width as f32, 900.0));
                    let list = rect(&rt, "expenses/lower");
                    let middle = |r: [f32; 4]| r[1] + r[3] / 2.0;
                    let head = |rt: &Runtime<App>| {
                        let search = if rt.state.expenses.lower == super::Lower::Payees { "expenses/payees/search" } else { "expenses/bills/search" };
                        ["expenses/lower-tabs", "expenses/export-csv", "expenses/bills/filter-trigger", search].map(|key| rect(rt, key))
                    };
                    let [tabs, export, filter, search] = head(&rt);
                    let what = format!("{what} at {width}");
                    assert!((middle(tabs) - middle(export)).abs() < 1.5, "{what}: {export:?} beside {tabs:?}");
                    assert!((export[0] + export[2] - list[0] - list[2]).abs() < 1.5, "{what}: {export:?} ends the line");
                    assert!((middle(filter) - middle(search)).abs() < 1.5, "{what}: the filters together");
                    lines.push(middle(search) > tabs[1] + tabs[3]);
                    let before = head(&rt);
                    rt.update(|s, _| {
                        s.expenses.search = rune::TextEdit::new("zz");
                        s.expenses.payee_search = rune::TextEdit::new("zz");
                    });
                    frames(&mut rt, 20);
                    let none = if rt.state.expenses.lower == super::Lower::Payees { "expenses/payees/none" } else { "expenses/bills/none" };
                    assert!(rt.find(none).is_some(), "{what}: the search finds nothing");
                    assert_eq!(before, head(&rt), "{what}: a search");
                }
                // One line as soon as there is room for it.
                assert!(lines.is_sorted_by(|a, b| a >= b) && !lines[lines.len() - 1], "{what}: {lines:?}");
            });
        }
    });
}

fn payees_of(d: crate::model::Data) -> App {
    let mut s = App::scene(d, Route::Expenses);
    s.set_lower_tab(2);
    s
}

/// Payees draws no Tags control, so a book's tags don't take its header to two lines.
#[test]
fn a_tagged_books_payees_keep_one_line_as_long_as_any_books() {
    let lines = |d: fn() -> crate::model::Data| -> Vec<bool> {
        (1850..2260).step_by(50).map(|width| {
            let rt = wide(payees_of(d()), (width as f32, 900.0));
            rect(&rt, "expenses/payees/search")[1] > rect(&rt, "expenses/lower-tabs")[1] + 20.0
        }).collect()
    };
    let [tagged, plain] = std::thread::scope(|scope| [demo_more::tagged as fn() -> _, demo::data].map(|d| scope.spawn(move || lines(d))).map(|t| t.join().unwrap_or_else(|_| panic!("a width"))));
    assert_eq!(tagged, plain);
}

/// A refund can make a share far below nothing, and the ones above it far over 100%: each is
/// whole in its cell, its minus too.
#[test]
fn a_share_far_below_zero_keeps_its_minus() {
    for (size, zoom) in [((1850.0, 1100.0), TextSize::Default), ((2316.0, 1417.0), TextSize::Largest)] {
        let mut d = household();
        let (bills, today) = (d.bills.clone(), demo::today());
        d.bills = bills.into_iter().filter(|b| b.date.year() == today.year() && b.date <= today).take(2).collect();
        for (b, (payee, amount)) in d.bills.iter_mut().zip([("Costco", 40_000), ("Hardware refund", -39_900)]) {
            b.payee = payee.into();
            b.amount = Money::from_units(amount);
        }
        let mut s = payees_of(d);
        s.text_size = zoom;
        let rt = wide(s, size);
        for share in ["40000.0%", "\u{2212}39900.0%"] {
            let e = rt.elements().into_iter().find(|e| e.text.as_deref() == Some(share)).unwrap_or_else(|| panic!("{share}"));
            let drawn = e.text_size.map_or(0.0, |s| s[0]);
            assert!(drawn <= e.rect[2] + 0.5 && e.visible[2] >= e.rect[2] - 0.5, "{share} at {size:?}: {drawn} in {}", e.rect[2]);
        }
    }
}

/// Off the calendar a month's heading carries its year, which tells Nov ’25 from Nov ’26: no
/// heading is cut, and the note says the grid scrolls exactly when it does.
#[test]
fn a_grid_off_the_calendar_names_every_month_in_full() {
    let sizes = [
        (crate::shell::MIN_WINDOW_SIZE, TextSize::Default), (crate::shell::WINDOW_SIZE, TextSize::Default),
        ((1075.0, 700.0), TextSize::Largest), ((1850.0, 1100.0), TextSize::Default),
        ((1950.0, 1100.0), TextSize::Default), ((2316.0, 1417.0), TextSize::Largest),
    ];
    for (choice, months) in [(Choice::Last12, 13), (Choice::Last12Full, 12)] {
        for (size, text) in sizes {
            let mut s = App::scene(household(), Route::Expenses);
            s.text_size = text;
            s.set_spending_period(choice);
            s.set_lower_tab(1);
            let rt = wide(s, size);
            let what = format!("{choice:?} at {size:?}");
            let all = rt.elements();
            let grid = all.iter().position(|e| e.key.as_deref() == Some("expenses/grid"));
            let inside = |i: usize| std::iter::successors(Some(i), |i| all[*i].parent).any(|j| Some(j) == grid);
            let heads: Vec<_> = all.iter().enumerate().filter(|(i, e)| e.key.as_deref() == Some("title") && inside(*i)).map(|(_, e)| e).collect();
            assert_eq!(heads.len(), months + 2, "{what}");
            let cut: Vec<_> = heads.iter().filter(|e| e.text_cut).map(|e| e.text.clone()).collect();
            assert!(cut.is_empty(), "{what}: {cut:?} cut");
            for title in if months == 13 { ["Nov \u{2019}25", "Nov \u{2019}26"] } else { ["Nov \u{2019}25", "Oct \u{2019}26"] } {
                assert!(heads.iter().any(|e| e.text.as_deref() == Some(title)), "{what}: {title}");
            }
            let list = rect(&rt, "expenses/grid");
            let last = heads.iter().map(|e| e.rect[0] + e.rect[2]).fold(0.0, f32::max);
            let note = all.iter().any(|e| e.text.as_deref().is_some_and(|t| t.contains("Scroll sideways")));
            assert_eq!(note, last > list[0] + list[2] + 0.5, "{what}: the note, with Total ending at {last} of {list:?}");
        }
    }
}

/// The largest refund keeps its minus and every digit, on its own page or beside the charts.
#[test]
fn a_huge_refund_is_whole_in_the_grid() {
    for size in [(1665.0, 1700.0), (1800.0, 1700.0), (1850.0, 1700.0)] {
        let mut d = household();
        let last = d.bills.iter().filter(|b| b.date <= demo::today()).max_by_key(|b| b.date).map(|b| b.id);
        d.bills.iter_mut().filter(|b| Some(b.id) == last).for_each(|b| b.amount = Money::from_units(-987_654_321));
        let mut s = App::scene(d, Route::Expenses);
        s.set_lower_tab(1);
        let rt = wide(s, size);
        let all = rt.elements();
        let refunds: Vec<_> = all.iter().filter(|e| e.text.as_deref().is_some_and(|t| t.starts_with("\u{2212}987,"))).collect();
        assert!(refunds.len() >= 3, "{size:?}: the bill's month, its total and the grid's: {}", refunds.len());
        for e in refunds {
            assert!(e.text_size.is_some_and(|t| t[0] <= e.rect[2] + 0.5), "{size:?}: {:?} takes {:?} in {:?}", e.text, e.text_size, e.rect);
        }
    }
}

/// Beside the charts a year's grid shows every month and the total, without scrolling.
#[test]
fn a_whole_year_shows_in_the_grid_beside_the_charts() {
    let mut s = App::scene(household(), Route::Expenses);
    s.set_lower_tab(1);
    let rt = wide(s, (1850.0, 1100.0));
    let list = rect(&rt, "expenses/lower");
    for title in ["Jan", "Dec", "Total"] {
        assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some(title) && e.visible[0] > list[0] && e.visible[2] > 10.0 && e.visible[2] >= e.rect[2] - 0.5), "{title}");
    }
    assert!(!rt.elements().iter().any(|e| e.text.as_deref().is_some_and(|t| t.contains("Scroll sideways"))));
}

/// Edit and Delete are under the list whether or not a bill is chosen, and work once one is.
#[test]
fn edit_and_delete_wait_under_the_list() {
    let mut rt = wide(App::scene(demo::data(), Route::Expenses), (1920.0, 1080.0));
    let table = rect(&rt, "expenses/bills/table");
    for key in ["expenses/bills/edit", "expenses/bills/delete"] {
        assert!(rect(&rt, key)[1] >= table[1] + table[3], "{key} is under the list");
    }
    rt.click("expenses/bills/edit");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.form.is_none(), "off with nothing chosen");
    let id = nth(&rt, 1);
    rt.click(&super::bills::row_id(id));
    frames(&mut rt, 3);
    rt.click("expenses/bills/delete");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.delete, Some(id));
}

#[test]
fn selected_bills_and_payees_use_the_same_readable_inks_as_snapshots() {
    let mut data = household();
    let refund = Money::from_cents(-5999);
    let bill = data.bills.iter_mut().max_by_key(|b| b.date).unwrap();
    bill.amount = refund;
    let key = super::bills::row_id(bill.id);
    let mut rt = wide(App::scene(data, Route::Expenses), (2316.0, 1417.0));
    let ink = |rt: &Runtime<App>, key: &str, words: &str| {
        let all = rt.elements();
        let row = all.iter().find(|e| e.key.as_deref() == Some(key)).unwrap();
        all.iter().find(|e| e.path.starts_with(&row.path) && e.text.as_deref() == Some(words)).unwrap().text_color
    };
    rt.click(&key);
    frames(&mut rt, 24);
    let k = crate::ui::theme::selected_inks(&crate::ui::theme::kit(false));
    assert_eq!(ink(&rt, &key, &refund.format(crate::model::MoneyFmt::visible("$"))), Some(k.c.danger.fg));
    rt.click("expenses/lower-tabs/segment2");
    frames(&mut rt, 3);
    let payee = "payee-cedar mortgage";
    rt.click(payee);
    frames(&mut rt, 24);
    assert_eq!(ink(&rt, payee, "$0.00"), Some(k.c.text_muted));
}

#[test]
fn last_12_months_grid_fits_the_default_window_and_scrolls_at_the_smallest() {
    let open = |size: (f32, f32)| {
        let mut s = App::scene(household(), Route::Expenses);
        s.set_spending_period(Choice::Last12);
        s.set_lower_tab(1);
        let mut rt = crate::rune_app().init(move || s).headless_runtime(size, Env::new(false, 1.0));
        rt.set_strict_keys(true);
        rt.frame(0.0);
        frames(&mut rt, 3);
        rt
    };
    let rt = open(crate::shell::WINDOW_SIZE);
    assert!(rt.find("expenses/grid/scrolls").is_none(), "Last 12 months should fit at the default window");
    let all = rt.elements();
    let grid = all.iter().position(|e| e.key.as_deref() == Some("expenses/grid")).unwrap();
    let inside = |i: usize| std::iter::successors(Some(i), |i| all[*i].parent).any(|j| j == grid);
    let heads: Vec<_> = all.iter().enumerate().filter(|(i, e)| e.key.as_deref() == Some("title") && inside(*i)).map(|(_, e)| e).collect();
    assert_eq!(heads.len(), 15);
    assert!(heads.iter().all(|e| !e.text_cut));
    let total = heads.iter().find(|e| e.text.as_deref() == Some("Total")).unwrap();
    let grid_rect = all[grid].rect;
    assert!(total.rect[0] + total.rect[2] <= grid_rect[0] + grid_rect[2] - 3.5, "Total {:?} in {grid_rect:?}", total.rect);

    let small = open(crate::shell::MIN_WINDOW_SIZE);
    assert!(small.find("expenses/grid/scrolls").is_some());
}
