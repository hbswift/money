//! The large-window tiers, and the two places they were tuned by hand.

use rune::{Env, Runtime};

use super::{CONTENT_MAX, LIST_MAX, Layout};
use crate::app::{App, Route};
use crate::model::demo;
use crate::testutil::frames;
use crate::ui::theme::TextSize;

/// A large window whose work area is `width` wide.
fn at(width: f32, height: f32) -> Layout {
    Layout { window: 2316.0, width, height }
}

#[test]
fn the_tiers_begin_where_they_say_and_smaller_windows_keep_every_size() {
    let of = |window: f32, width: f32| Layout { window, width, height: 1047.0 };
    assert!(!of(1849.9, 1789.0).wide() && of(1850.0, 1470.0).wide());
    assert!(!at(1759.9, 900.0).expansive() && at(1760.0, 900.0).expansive());
    // Never the third column without the second: a window under 1850 with its sidebar hidden.
    assert!(!of(1849.9, 1789.0).expansive());
    for (window, w, h) in [(860.0, 593.0, 560.0), (1180.0, 911.0, 760.0), (1800.0, 1380.0, 1400.0)] {
        let small = Layout { window, width: w, height: h };
        assert_eq!((small.size(28.0, 44.0), small.gap()), (28.0, 24.0), "{w}x{h}");
    }
    // It grows with the window, both ways, and no further than its large size.
    let sizes: Vec<f32> = [(1470.0, 900.0), (1600.0, 1100.0), (2047.0, 1417.0), (2200.0, 3000.0)].iter().map(|(w, h)| at(*w, *h).size(100.0, 200.0)).collect();
    assert!(sizes.is_sorted() && sizes[0] > 100.0 && sizes[3] == 200.0, "{sizes:?}");
    assert_eq!(at(2200.0, 700.0).size(100.0, 200.0), 100.0, "a short window keeps compact charts");
}

/// The sidebar as wide as it goes where the large layout begins, and its columns narrowest.
fn narrowest(app: &mut App, size: (f32, f32)) {
    if size.0 == 1850.0 { app.sidebar.set_width(320.0); }
}

fn window(name: &str, size: (f32, f32), text: TextSize) -> Runtime<App> {
    let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("{name}"));
    let mut app = App::scene(demo::data(), Route::Overview);
    setup(&mut app);
    app.text_size = text;
    narrowest(&mut app, size);
    let mut rt = crate::rune_app().init(move || app).headless_runtime(size, Env::new(true, 1.0));
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt
}

fn rect(rt: &Runtime<App>, key: &str) -> [f32; 4] {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("{key}")).rect
}

/// The window's own width chooses the layout, in the points text zoom leaves, so the sidebar
/// never does: an 1800-point window keeps the original one with it shown or hidden.
#[test]
fn the_first_large_window_is_1850_points_whatever_the_sidebar() {
    let beside = |width: f32, text: TextSize, sidebar: Option<f32>| {
        let mut rt = window("projections", (width, 1047.0), text);
        rt.update(move |s, _| match sidebar {
            Some(w) => s.sidebar.set_width(w),
            None => s.sidebar.set_open(false),
        });
        frames(&mut rt, 3);
        let chart = rect(&rt, "projections/net-worth");
        rect(&rt, "projections/assumptions")[1] < chart[1] + chart[3] - 1.0
    };
    for sidebar in [Some(207.0), Some(180.0), Some(320.0), None] {
        assert!(!beside(1800.0, TextSize::Default, sidebar) && !beside(1849.0, TextSize::Default, sidebar), "{sidebar:?}");
        assert!(beside(1850.0, TextSize::Default, sidebar) && beside(1920.0, TextSize::Default, sidebar), "{sidebar:?}");
    }
    assert!(!beside(1850.0 * TextSize::Largest.zoom() - 2.0, TextSize::Largest, None));
    assert!(beside(1850.0 * TextSize::Largest.zoom() + 2.0, TextSize::Largest, None));
}

/// Where the work area stops widening the toolbar, the tabs, a notice and the page stop
/// together, centred: at 1378 in the original layout, at 2200 in the large one.
#[test]
fn toolbar_tabs_and_page_stop_widening_together() {
    let screens = [
        ("projections", "projections/view-row", "projections/lower"),
        ("expenses", "expenses/view-row", "expenses/lower"),
        ("cashflow-income", "cashflow/view-row", "cashflow/receipts"),
        ("networth-snapshots", "networth/view-row", "networth/history"),
    ];
    for (size, sidebar, most, screens) in [((1800.0, 1047.0), true, LIST_MAX, &screens[..]), ((1800.0, 1047.0), false, LIST_MAX, &screens[..]), ((3440.0, 1400.0), true, CONTENT_MAX, &screens[..1])] {
        for (scene, tabs, body) in screens {
            let what = format!("{scene} at {size:?}, sidebar {sidebar}");
            let mut rt = window(scene, size, TextSize::Default);
            rt.update(move |s, _| {
                s.sidebar.set_open(sidebar);
                s.notice = Some("A notice.".into());
            });
            frames(&mut rt, 3);
            let pane = if sidebar { rt.state.sidebar.width() } else { 0.0 };
            let left = pane + (size.0 - pane - most) / 2.0;
            for key in [tabs, body, "notice"] {
                let r = rect(&rt, key);
                assert!((r[0] - left).abs() < 1.0 && (r[2] - most).abs() < 1.0, "{what}: {key} is {r:?}, from {left}");
            }
            let last = ["projections/new-scenario", "expenses/add-bill", "cashflow/add-income", "networth/update-balances"].into_iter()
                .find_map(|key| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key))).unwrap_or_else(|| panic!("{what}: the main action"));
            assert!((last.rect[0] + last.rect[2] - left - most).abs() < 1.5, "{what}: the action ends at {:?}", last.rect);
            if sidebar {
                assert!((rect(&rt, "toolbar-heading")[0] - left).abs() < 1.5, "{what}: the title");
            }
        }
    }
}

/// Cash flow's Income and Net worth's Snapshots take a tall window's height in whole rows,
/// with what is under them, and whatever notices are above, still on the page.
#[test]
fn income_and_snapshots_fill_a_tall_window_and_no_more() {
    const NOTE: &str = "cashflow/income-note";
    // Rows shown, and how far the end of the page is above the window's.
    let shown = |scene: &str, size: (f32, f32), setup: fn(&mut App)| {
        let mut rt = window(scene, size, TextSize::Default);
        rt.update(move |s, _| setup(s));
        frames(&mut rt, 3);
        let (rows, under) = if scene == "cashflow-income" {
            let all = rt.elements();
            let last = all.iter().find(|e| e.key.as_deref() == Some(NOTE)).map_or_else(|| rect(&rt, "cashflow/receipts"), |e| e.rect);
            (rect(&rt, "cashflow/receipts-scroll")[3] / if size.0 < 900.0 { 48.0 } else { 43.0 }, last)
        } else {
            let k = crate::ui::theme::kit(true);
            let style = crate::ui::theme::table_style(&k);
            ((rect(&rt, "networth/snapshots")[3] - style.header_height - 2.0) / style.row_height, rect(&rt, "networth/history"))
        };
        assert!((rows - rows.round()).abs() < 0.01, "{scene} at {size:?}: {rows} rows");
        (rows.round() as usize, size.1 - under[1] - under[3])
    };
    let many = |s: &mut App| {
        let snap = s.data.snapshots[0].clone();
        for i in 0..60 {
            s.data.upsert_snapshot(snap.date.add_months(-i - 1), "", snap.balances.clone());
        }
    };
    let as_is = |_: &mut App| {};
    // The default and the smallest window as ever.
    assert_eq!(shown("cashflow-income", crate::shell::WINDOW_SIZE, as_is).0, 9);
    assert_eq!(shown("cashflow-income", crate::shell::MIN_WINDOW_SIZE, as_is).0, 5);
    assert_eq!(shown("networth-snapshots", crate::shell::WINDOW_SIZE, many).0, 10);
    assert_eq!(shown("networth-snapshots", crate::shell::MIN_WINDOW_SIZE, many).0, 10);
    // A taller one: the footer is in view over the page's own margin, with less than a row spare.
    for size in [(1800.0, 1047.0), (1180.0, 1000.0), (1920.0, 1080.0), (2316.0, 1417.0)] {
        for (scene, row, least, setup) in [("cashflow-income", 43.0, 9, as_is as fn(&mut App)), ("networth-snapshots", 28.0, 10, many)] {
            let (rows, left) = shown(scene, size, setup);
            assert!(rows > least && (30.0..30.0 + row + 1.0).contains(&left), "{scene} at {size:?}: {rows} rows, {left} left");
        }
    }
    let (plain, _) = shown("cashflow-income", (1800.0, 1047.0), as_is);
    let (rows, left) = shown("cashflow-income", (1800.0, 1047.0), |s| {
        s.notice = Some("A notice.".into());
        s.cashflow.outside = s.data.receipts.first().map(|r| r.id);
    });
    assert!(rows < plain && (30.0..74.0).contains(&left), "a notice and a banner take their room from the list: {rows} rows, {left} left");
    // Just recorded, which has no note under it.
    let (rows, left) = shown("cashflow-income", (1800.0, 1047.0), |s| s.cashflow.review_batch = Some(s.data.receipts.iter().map(|r| r.id).collect()));
    assert!(rows > plain && (30.0..74.0).contains(&left), "{rows} rows, {left} left");
    // Never taller than its rows.
    let (rows, _) = shown("cashflow-income", (1800.0, 1047.0), |s| s.data.receipts.truncate(11));
    assert!(rows <= 11, "{rows}");
    assert_eq!(shown("networth-snapshots", (2316.0, 1417.0), as_is).0, 18);
}

/// With one asset class both rings are the same whole circle: they stay well below the size
/// they have with several, and side by side in the card.
#[test]
fn one_asset_class_keeps_its_rings_small() {
    for (size, text) in [((1850.0, 900.0), TextSize::Default), ((2316.0, 1417.0), TextSize::Default), ((2316.0, 1417.0), TextSize::Largest)] {
        let (one, many) = (window("networth-overview-one-cash", size, text), window("networth-overview", size, text));
        let (all, liquid, full) = (rect(&one, "networth/overview/ring-all"), rect(&one, "networth/overview/ring-liquid"), rect(&many, "networth/overview/ring-all"));
        assert!(all[2] <= full[2] * 0.85, "{size:?}: {all:?} beside {full:?}");
        assert_eq!((all[1], all[2]), (liquid[1], liquid[2]));
        let card = rect(&one, "networth/overview/breakdown");
        let (before, after) = (all[0] - card[0], card[0] + card[2] - liquid[0] - liquid[2]);
        assert!((before - after).abs() < 2.0, "{size:?}: balanced in the card, {before} and {after}");
    }
}

/// "Paid off Feb 2051" stays on one line beside the chart, clear of the rule under its row.
#[test]
fn a_payoff_note_fits_its_column_in_a_large_window() {
    for (size, text) in [((1850.0, 900.0), TextSize::Default), ((2316.0, 1417.0), TextSize::Default), ((2316.0, 1417.0), TextSize::Largest)] {
        let rt = window("projections", size, text);
        let mortgage = rt.state.data.accounts.iter().find(|a| a.name == "Mortgage").map(|a| a.id).unwrap_or_else(|| panic!("mortgage"));
        let row = rect(&rt, &format!("projections/account-{mortgage}"));
        let within = |r: [f32; 4]| r[1] >= row[1] && r[1] < row[1] + row[3];
        let notes: Vec<[f32; 4]> = rt.elements().into_iter().filter(|e| e.key.as_deref() == Some("payoff") && within(e.rect)).map(|e| e.rect).collect();
        assert_eq!(notes.len(), 1, "{size:?}");
        let line = crate::ui::theme::kit(true).ty.caption();
        let zoom = text.zoom();
        assert!(notes[0][3] < rune::text::measure("Paid", &[], line, None).1 * 1.5 * zoom, "{size:?}: one line, {:?}", notes[0]);
        assert!(row[1] + row[3] - notes[0][1] - notes[0][3] >= 3.0 * zoom, "{size:?}: clear of the rule, {:?} in {row:?}", notes[0]);
    }
}

/// Beside the summary or another list a table is narrower than the page: a long name is cut
/// at its own column and never runs into what is beside it.
#[test]
fn long_names_stay_in_their_columns_in_a_large_window() {
    const LONG: &str = "with a name that is quite exceptionally long";
    let check = |scene: &str, lengthen: fn(&mut App), row: &str, size: (f32, f32)| {
        let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("{scene}"));
        let mut app = App::scene(demo::data(), Route::Overview);
        setup(&mut app);
        lengthen(&mut app);
        narrowest(&mut app, size);
        let mut rt = crate::rune_app().init(move || app).headless_runtime(size, Env::new(false, 1.0));
        rt.frame(0.0);
        frames(&mut rt, 3);
        let all = rt.elements();
        let mut rows = 0;
        for r in all.iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with(row) && !k[row.len()..].contains('/'))).map(|e| e.rect) {
            let within = |e: [f32; 4]| e[1] >= r[1] - 0.5 && e[1] + e[3] <= r[1] + r[3] + 0.5 && e[0] >= r[0] - 0.5;
            let texts: Vec<_> = all.iter().filter(|e| within(e.rect) && e.text.as_deref().is_some_and(|t| !t.is_empty())).collect();
            let Some(name) = texts.iter().find(|e| e.text.as_deref().is_some_and(|t| t.contains(LONG))) else { continue };
            rows += 1;
            let line = |e: [f32; 4]| e[1] < name.rect[1] + name.rect[3] && e[1] + e[3] > name.rect[1];
            for t in &texts {
                if t.rect[0] > name.rect[0] && line(t.rect) {
                    assert!(name.rect[0] + name.rect[2] <= t.rect[0] + 0.5, "{scene} at {size:?}: {:?} runs into {:?} ({:?}, {:?})", name.text, t.text, name.rect, t.rect);
                }
            }
        }
        assert!(rows > 0, "{scene} at {size:?}: no long name found");
    };
    let accounts = |s: &mut App| s.data.accounts.iter_mut().for_each(|a| a.name = format!("{} {LONG}", a.name));
    for size in [(1850.0, 1600.0), (2316.0, 1417.0)] {
        check("networth-holdings", |s| s.data.holdings.iter_mut().for_each(|h| h.name = format!("{} {LONG}", h.name)), "networth/portfolio/group-", size);
        check("networth-saved", accounts, "networth/saved/row-", size);
        check("networth-places", accounts, "networth/account-", size);
        check("projections", accounts, "projections/account-", size);
    }
}

/// Retirement's list has its tax choices beside the accounts while every name fits there; one
/// that doesn't sends them below, as a small window has them, rather than under a choice.
#[test]
fn a_long_account_name_sends_retirements_tax_choices_below() {
    // Where each tier begins, and the list is at its narrowest.
    for size in [(1850.0, 900.0), (2030.0, 1100.0)] {
        for long in [false, true] {
            let mut app = App::scene(crate::model::demo_more::retiring(), Route::Retirement);
            let id = app.data.accounts.iter().find(|a| a.name == "Brokerage").map(|a| a.id).unwrap_or_else(|| panic!("Brokerage"));
            if long {
                app.data.accounts.iter_mut().filter(|a| a.id == id).for_each(|a| a.name = "Brokerage with a name that is quite as long as the longest an account name can ever be".into());
            }
            narrowest(&mut app, size);
            let mut rt = crate::rune_app().init(move || app).headless_runtime(size, Env::new(false, 1.0));
            rt.frame(0.0);
            frames(&mut rt, 3);
            let (tick, tax) = (rect(&rt, &format!("retirement/account-{id}/counts")), rect(&rt, &format!("retirement/account-{id}/tax")));
            assert_eq!(tax[1] >= tick[1] + tick[3], long, "{size:?}, a long name {long}: {tax:?} by {tick:?}");
        }
    }
}

#[test]
fn columns_take_what_they_need_from_the_first() {
    use super::tracks;
    // Room for every need: the shares stand.
    assert_eq!(tracks(100.0, &[2.0, 1.0, 1.0], &[10.0, 10.0, 10.0]), [50.0, 25.0, 25.0]);
    // One needs more: the first gives it up, the others stay.
    assert_eq!(tracks(100.0, &[2.0, 1.0, 1.0], &[10.0, 40.0, 10.0]), [35.0, 40.0, 25.0]);
    // Down to its own need, and then the others give what they can spare.
    assert_eq!(tracks(100.0, &[2.0, 1.0, 1.0], &[30.0, 55.0, 5.0]), [30.0, 55.0, 15.0]);
    // Always the whole room, and never a width below nothing.
    assert_eq!(tracks(50.0, &[1.0, 1.0], &[20.0, 60.0]), [0.0, 60.0]);
}

/// Names as long as anyone could type, on the widest pages of the original layout: what an
/// account, an income or a bonus is stays readable, as it does in the large one.
#[test]
fn very_long_names_leave_the_words_beside_them_whole() {
    let long = |s: &mut String| *s = format!("{s} {}", "with a name that goes on and on and on ".repeat(5).trim_end());
    let check = |scene: &str, route: Route, words: &[&str]| {
        for size in [(1549.0, 1700.0), (1800.0, 1700.0), (1850.0, 1700.0)] {
            let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("{scene}"));
            let mut app = App::scene(demo::data(), route);
            setup(&mut app);
            for a in &mut app.data.accounts {
                if a.name == "Roth IRA" { a.archived = true; }
                long(&mut a.name);
            }
            app.data.retire.incomes.iter_mut().for_each(|i| long(&mut i.name));
            app.data.pay.people.iter_mut().flat_map(|p| &mut p.bonuses).for_each(|b| long(&mut b.name));
            narrowest(&mut app, size);
            let mut rt = crate::rune_app().init(move || app).headless_runtime(size, Env::new(false, 1.0));
            rt.frame(0.0);
            frames(&mut rt, 3);
            let all = rt.elements();
            for word in words {
                let found: Vec<_> = all.iter().filter(|e| e.text.as_deref().is_some_and(|t| t.trim_start_matches("\u{b7} ").contains(word))).collect();
                assert!(!found.is_empty() && found.iter().all(|e| !e.text_cut && e.rect[2] > 1.0), "{scene} at {size:?}: {word:?} {found:?}");
            }
            if scene == "retirement" {
                for a in rt.state.data.retirement_accounts().into_iter().filter(|a| rt.state.data.counts_toward_retirement(a)) {
                    let (tick, tax) = (rect(&rt, &format!("retirement/account-{}/counts", a.id)), rect(&rt, &format!("retirement/account-{}/tax", a.id)));
                    assert!(tax[1] >= tick[1] + tick[3], "{size:?}: {tax:?} below {tick:?}");
                }
            }
        }
    };
    check("networth-compare-year", Route::NetWorth, &["Retirement \u{b7} archived"]);
    check("retirement", Route::Retirement, &["taxed as income", "a guess"]);
    check("pay", Route::Pay, &["10% of salary \u{b7} every year"]);
}

/// Holdings, beside the summary or on its own: a long quantity keeps clear of the Accounts count, and the
/// heading stays over its column.
#[test]
fn a_long_quantity_keeps_clear_of_the_accounts_count() {
    let sizes = [((1549.0, 900.0), TextSize::Default), ((1800.0, 1047.0), TextSize::Default), ((1850.0, 900.0), TextSize::Default), ((2029.0, 1100.0), TextSize::Default), ((2316.0, 1417.0), TextSize::Largest)];
    for ((size, text), (typed, ending)) in sizes.into_iter().flat_map(|at| [("5000", ".75373284"), ("38400000", ".66823531")].map(|q| (at, q))) {
        let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == "networth-holdings-metals").unwrap_or_else(|| panic!("scene"));
        let mut app = App::scene(demo::data(), Route::Overview);
        setup(&mut app);
        let gold = app.data.holdings.iter_mut().find(|h| h.metal.is_some()).unwrap_or_else(|| panic!("gold"));
        gold.unit = crate::model::holdings::WeightUnit::Gram;
        gold.quantity = crate::model::holdings::Quantity::parse(typed).unwrap_or_else(|e| panic!("{e}"));
        app.text_size = text;
        narrowest(&mut app, size);
        let mut rt = crate::rune_app().init(move || app).headless_runtime(size, Env::new(true, 1.0));
        rt.frame(0.0);
        frames(&mut rt, 3);
        let all = rt.elements();
        // The table's headings ("Accounts" is a tab too, further up).
        let of = |words: &str| all.iter().rfind(|e| e.text.as_deref() == Some(words)).unwrap_or_else(|| panic!("{words} at {size:?}"));
        let quantity = all.iter().find(|e| e.text.as_deref().is_some_and(|t| t.ends_with(ending))).unwrap_or_else(|| panic!("quantity"));
        let drawn = quantity.text_size.map_or(0.0, |s| s[0]);
        let end = quantity.rect[0] + quantity.rect[2];
        let line = |r: [f32; 4]| r[1] < quantity.rect[1] + quantity.rect[3] && r[1] + r[3] > quantity.rect[1];
        let count = all.iter().find(|e| e.text.as_deref() == Some("1") && line(e.rect) && e.rect[0] < quantity.rect[0]).unwrap_or_else(|| panic!("count"));
        assert!(count.rect[0] + count.rect[2] + 6.0 <= end - drawn, "{size:?}: {:?} by {:?}", count.rect, quantity.rect);
        let ends = |e: &rune::ElementInfo| e.rect[0] + e.rect[2];
        assert!((ends(of("Quantity")) - end).abs() < 1.0 && (ends(of("Accounts")) - ends(count)).abs() < 1.0, "{size:?}: headings over their columns");
    }
}

/// Retirement's other income beside the tick-list: when a line starts and how it is taxed is
/// there in full, under the name when it doesn't fit beside it.
#[test]
fn a_couples_other_income_reads_in_full() {
    let words = "from when you are 67, for life \u{b7} taxed as income";
    for (size, text) in [((1850.0, 900.0), TextSize::Default), ((1920.0, 900.0), TextSize::Default), ((2030.0, 1100.0), TextSize::Default), ((2316.0, 1417.0), TextSize::Largest)] {
        let rt = window("retirement-couple", size, text);
        let id = rt.state.data.retire.incomes[0].id;
        let row = rect(&rt, &format!("retirement/income-{id}"));
        let all = rt.elements();
        let line = all.iter().find(|e| e.text.as_deref().is_some_and(|t| t.ends_with(words))).unwrap_or_else(|| panic!("{size:?}"));
        assert!(!line.text_cut, "{size:?}: cut");
        assert!(line.rect[1] >= row[1] && line.rect[1] + line.rect[3] <= row[1] + row[3], "{size:?}: {:?} in {row:?}", line.rect);
    }
}

/// Pay's half-page tables: a long bonus name leaves what the bonus is readable, and the coming
/// years keep their bonuses.
#[test]
fn half_a_page_of_pay_loses_no_words() {
    let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == "pay").unwrap_or_else(|| panic!("pay"));
    let mut app = App::scene(demo::data(), Route::Overview);
    setup(&mut app);
    app.data.pay.people[0].bonuses.iter_mut().for_each(|b| b.name = "A bonus with a name that is as long as any name for a bonus could ever be".into());
    narrowest(&mut app, (1850.0, 900.0));
    let mut rt = crate::rune_app().init(move || app).headless_runtime((1850.0, 900.0), Env::new(false, 1.0));
    rt.frame(0.0);
    frames(&mut rt, 3);
    let all = rt.elements();
    for words in ["10% of salary \u{b7} every year", "Bonuses, after"] {
        assert!(all.iter().any(|e| e.text.as_deref() == Some(words) && !e.text_cut), "{words}");
    }
}

#[test]
fn overview_month_and_lists_share_each_column_at_every_width() {
    for width in [860.0, 1180.0, 2316.0] {
        let rt = window("overview-month", (width, 1400.0), TextSize::Default);
        let [left, top, full, height] = rect(&rt, "overview/tiles");
        let cell = (full - 2.0) / 3.0;
        for (i, key) in ["spending", "utilities", "outlook"].iter().enumerate() {
            let [x, y, w, h] = rect(&rt, &format!("overview/{key}"));
            assert!((x - left - i as f32 * (cell + 1.0)).abs() < 1.0 && (w - cell).abs() < 1.0, "{key} at {width}");
            assert_eq!((y, h), (top, height), "{key} at {width}");
        }
        for (line, list) in [("reminder", "changes"), ("cash", "bills")] {
            let a = rect(&rt, &format!("overview/month/{line}"));
            let b = rect(&rt, &format!("overview/{list}"));
            assert!((a[0] - b[0]).abs() < 1.0 && (a[2] - b[2]).abs() < 1.0, "{line} at {width}: {a:?} vs {b:?}");
        }
    }
    let rt = window("overview-month", (1000.0, 1000.0), TextSize::Default);
    let (left, right) = (rect(&rt, "overview/month/reminder"), rect(&rt, "overview/month/cash"));
    assert!(right[0] > left[0] + left[2], "1000x1000 keeps two month columns: {left:?} beside {right:?}");
    let (changes, bills) = (rect(&rt, "overview/changes"), rect(&rt, "overview/bills"));
    assert!(bills[1] >= changes[1] + changes[3], "1000x1000 stacks the lists below 755 pt: {changes:?} over {bills:?}");
}

#[test]
fn back_links_keep_their_accent_chevron_and_hit_area() {
    let k = crate::ui::theme::kit(true);
    for (scene, key) in [
        ("networth-holdings-vti", "networth/portfolio/back"),
        ("networth-overview-commodities", "networth/overview/back"),
        ("networth-account", "networth/account/back"),
        ("projections-goals-behind", "projections/goal-page/back"),
        ("settings-backups-history", "backups/back"),
        ("expenses-flow-overflow", "expenses/flow/back"),
        ("expenses-budget-bills", "expenses/budget-back"),
        ("expenses-payees-costco", "expenses/payees/back"),
        ("cashflow-schedules-december", "cashflow/upcoming/back-ahead"),
    ] {
        let rt = window(scene, (860.0, 560.0), TextSize::Default);
        let all = rt.elements();
        let index = all.iter().position(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("{scene}"));
        let child = |name: &str| all.iter().find(|e| e.parent == Some(index) && e.key.as_deref() == Some(name)).unwrap_or_else(|| panic!("{scene}: {name}"));
        assert_eq!(all[index].rect[3], 32.0, "{scene}");
        assert_eq!(child("icon").rect[2..], [16.0, 16.0], "{scene}");
        let label = child("label");
        assert_eq!(label.text_color, Some(k.c.text_accent), "{scene}");
        assert!(!label.text_cut, "{scene}");
    }
}

#[test]
fn segmented_fields_match_the_view_tabs_without_cutting_labels() {
    let kit = crate::ui::theme::segments(&crate::ui::theme::kit(true));
    for (scene, words) in [
        ("projections-invest", "Scenarios"),
        ("projections-invest", "Monthly"),
        ("settings", "Auto"),
        ("networth-holding-metal", "Troy ounces"),
        ("pay-line", "An amount each payday"),
        ("pay-bonus", "Once"),
        ("retirement-income", "Taxed on gains"),
    ] {
        let rt = window(scene, (860.0, 560.0), TextSize::Default);
        let all = rt.elements();
        let label = all.iter().find(|e| e.key.as_deref() == Some("label") && e.text.as_deref() == Some(words)).unwrap_or_else(|| panic!("{scene}: {words}"));
        let style = label.text_style.as_ref().unwrap();
        assert_eq!((style.size, style.weight), (kit.ty.ui.size, kit.ty.ui.weight), "{scene}");
        assert!(!label.text_cut, "{scene}: {words}");
    }
}

#[test]
fn compact_dialogs_show_the_warning_above_the_submit_button() {
    for (scene, key, submit) in [
        ("expenses-recurring-duplicate", "expenses/reminder/duplicate", "expenses/reminder/submit"),
        ("expenses-csv-bills", "csv/warning", "csv/submit"),
        ("settings-csv-failed", "csv/error", "csv/submit"),
        ("networth-holding-add-over", "networth/holding/after", "networth/holding/submit"),
        ("networth-holding-coin", "networth/holding/after", "networth/holding/submit"),
    ] {
        let rt = window(scene, crate::shell::MIN_WINDOW_SIZE, TextSize::Default);
        let notice = rect(&rt, key);
        let button = rect(&rt, submit);
        assert!(notice[1] > 0.0 && notice[1] + notice[3] < button[1] - 8.0, "{scene}: {notice:?} above {button:?}");
    }
}

#[test]
fn trailing_back_links_align_with_the_table_right_edge_and_wrap_cleanly() {
    for size in [crate::shell::MIN_WINDOW_SIZE, crate::shell::WINDOW_SIZE] {
        for (scene, key) in [
            ("expenses-budget-bills", "expenses/budget-back"),
            ("expenses-payees-costco", "expenses/payees/back"),
        ] {
            let rt = window(scene, size, TextSize::Default);
            let all = rt.elements();
            let lower = rect(&rt, "expenses/lower");
            let index = all.iter().position(|e| e.key.as_deref() == Some(key)).unwrap();
            let label = all.iter().find(|e| e.parent == Some(index) && e.key.as_deref() == Some("label")).unwrap();
            assert_eq!(all[index].rect[3], 32.0, "{scene} at {size:?}");
            let label_right = label.rect[0] + label.rect[2];
            let edge = lower[0] + lower[2];
            assert!((label_right - edge).abs() < 0.6, "{scene} at {size:?}: label ends at {label_right}, edge {edge}");
        }
    }
    // With a long payee name at 860x560, the back link keeps its hit area and never overlaps the chip.
    let mut app = App::scene(crate::model::household::household(), Route::Expenses);
    let long = "Very Long Wholesale Warehouse Club With An Exceptionally Long Payee Name";
    for b in &mut app.data.bills {
        if b.payee == "Costco" { b.payee = long.into(); }
    }
    app.expenses.payee = Some(crate::model::payees::key(long));
    let mut rt = crate::rune_app().init(move || app).headless_runtime(crate::shell::MIN_WINDOW_SIZE, Env::new(false, 1.0));
    rt.frame(0.0);
    frames(&mut rt, 3);
    let all = rt.elements();
    let chip = rect(&rt, "expenses/payee-chip");
    let index = all.iter().position(|e| e.key.as_deref() == Some("expenses/payees/back")).unwrap();
    let back = all[index].rect;
    let label = all.iter().find(|e| e.parent == Some(index) && e.key.as_deref() == Some("label")).unwrap();
    assert_eq!(back[3], 32.0);
    assert!(!label.text_cut);
    let overlaps = back[0] < chip[0] + chip[2] && back[0] + back[2] > chip[0] && back[1] < chip[1] + chip[3] && back[1] + back[3] > chip[1];
    assert!(!overlaps, "back {back:?} overlaps chip {chip:?}");
}
