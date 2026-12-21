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
