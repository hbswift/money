//! The large-window tiers, and the two places they were tuned by hand.

use rune::{Env, Runtime};

use super::{CONTENT_MAX, Layout};
use crate::app::{App, Route};
use crate::model::demo;
use crate::testutil::frames;
use crate::ui::theme::TextSize;

fn at(width: f32, height: f32) -> Layout {
    Layout { width, height }
}

#[test]
fn the_tiers_begin_where_they_say_and_small_windows_keep_every_size() {
    assert!(!at(1279.9, 900.0).wide() && at(1280.0, 900.0).wide());
    assert!(!at(1759.9, 900.0).expansive() && at(1760.0, 900.0).expansive());
    for (w, h) in [(560.0, 560.0), (911.0, 760.0), (1279.0, 1400.0)] {
        assert_eq!(at(w, h).size(28.0, 44.0), 28.0, "{w}x{h}");
        assert_eq!(at(w, h).gap(), 20.0, "{w}x{h}");
    }
    // It grows with the window, both ways, and no further than its large size.
    let sizes: Vec<f32> = [(1280.0, 900.0), (1600.0, 1100.0), (2047.0, 1417.0), (2200.0, 3000.0)].iter().map(|(w, h)| at(*w, *h).size(100.0, 200.0)).collect();
    assert!(sizes.is_sorted() && sizes[0] > 100.0 && sizes[3] == 200.0, "{sizes:?}");
    assert_eq!(at(2200.0, 700.0).size(100.0, 200.0), 100.0, "a short window keeps compact charts");
}

fn window(name: &str, size: (f32, f32), text: TextSize) -> Runtime<App> {
    let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("{name}"));
    let mut app = App::scene(demo::data(), Route::Overview);
    setup(&mut app);
    app.text_size = text;
    let mut rt = crate::rune_app().init(move || app).headless_runtime(size, Env::new(true, 1.0));
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt
}

fn rect(rt: &Runtime<App>, key: &str) -> [f32; 4] {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("{key}")).rect
}

/// The page's measure is what is left after the sidebar and its padding, in the points text
/// zoom leaves: 1549 points of window is the first wide one at the default text size.
#[test]
fn the_first_wide_window_is_1549_points() {
    let beside = |width: f32, text: TextSize| {
        let rt = window("projections", (width, 900.0), text);
        {
            let chart = rect(&rt, "projections/net-worth");
            rect(&rt, "projections/assumptions")[1] < chart[1] + chart[3] - 1.0
        }
    };
    assert!(!beside(1548.0, TextSize::Default));
    assert!(beside(1549.0, TextSize::Default));
    assert!(!beside(1549.0 * TextSize::Largest.zoom() - 2.0, TextSize::Largest));
    assert!(beside(1549.0 * TextSize::Largest.zoom() + 2.0, TextSize::Largest));
    // And the work area stops growing.
    let rt = window("projections", (3440.0, 1400.0), TextSize::Default);
    let (left, right) = (rect(&rt, "projections/view-row"), rect(&rt, "projections/lower"));
    assert!(right[2] <= CONTENT_MAX + 0.5 && (left[0] - right[0]).abs() < 1.0);
}

/// With one asset class both rings are the same whole circle: they stay well below the size
/// they have with several, and side by side in the card.
#[test]
fn one_asset_class_keeps_its_rings_small() {
    for (size, text) in [((1549.0, 900.0), TextSize::Default), ((2316.0, 1417.0), TextSize::Default), ((2316.0, 1417.0), TextSize::Largest)] {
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
    for (size, text) in [((1549.0, 900.0), TextSize::Default), ((2316.0, 1417.0), TextSize::Default), ((2316.0, 1417.0), TextSize::Largest)] {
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
    for size in [(1549.0, 1600.0), (2316.0, 1417.0)] {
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
    for size in [(1549.0, 900.0), (2030.0, 1100.0)] {
        for long in [false, true] {
            let mut app = App::scene(crate::model::demo_more::retiring(), Route::Retirement);
            let id = app.data.accounts.iter().find(|a| a.name == "Brokerage").map(|a| a.id).unwrap_or_else(|| panic!("Brokerage"));
            if long {
                app.data.accounts.iter_mut().filter(|a| a.id == id).for_each(|a| a.name = "Brokerage with a name that is as long as an account name can".into());
            }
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

/// Holdings, beside the summary: a long quantity keeps clear of the Accounts count, and the
/// heading stays over its column.
#[test]
fn a_long_quantity_keeps_clear_of_the_accounts_count() {
    for (size, text) in [((1549.0, 900.0), TextSize::Default), ((2029.0, 1100.0), TextSize::Default), ((2316.0, 1417.0), TextSize::Largest)] {
        let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == "networth-holdings-metals").unwrap_or_else(|| panic!("scene"));
        let mut app = App::scene(demo::data(), Route::Overview);
        setup(&mut app);
        let gold = app.data.holdings.iter_mut().find(|h| h.metal.is_some()).unwrap_or_else(|| panic!("gold"));
        gold.unit = crate::model::holdings::WeightUnit::Gram;
        gold.quantity = crate::model::holdings::Quantity::parse("5000").unwrap_or_else(|e| panic!("{e}"));
        app.text_size = text;
        let mut rt = crate::rune_app().init(move || app).headless_runtime(size, Env::new(true, 1.0));
        rt.frame(0.0);
        frames(&mut rt, 3);
        let all = rt.elements();
        // The table's headings ("Accounts" is a tab too, further up).
        let of = |words: &str| all.iter().rfind(|e| e.text.as_deref() == Some(words)).unwrap_or_else(|| panic!("{words} at {size:?}"));
        let quantity = all.iter().find(|e| e.text.as_deref().is_some_and(|t| t.ends_with(".75373284"))).unwrap_or_else(|| panic!("quantity"));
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
    for (size, text) in [((1549.0, 900.0), TextSize::Default), ((1700.0, 900.0), TextSize::Default), ((2030.0, 1100.0), TextSize::Default), ((2316.0, 1417.0), TextSize::Largest)] {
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
    app.data.pay.people[0].bonuses.iter_mut().for_each(|b| b.name = "A bonus with a name as long as any".into());
    let mut rt = crate::rune_app().init(move || app).headless_runtime((1549.0, 900.0), Env::new(false, 1.0));
    rt.frame(0.0);
    frames(&mut rt, 3);
    let all = rt.elements();
    for words in ["10% of salary \u{b7} every year", "Bonuses, after"] {
        assert!(all.iter().any(|e| e.text.as_deref() == Some(words) && !e.text_cut), "{words}");
    }
}
