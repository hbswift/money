//! The columns a large window puts side by side are narrower than the page a smaller window
//! gives the same list. With long names, amounts of seven to nine digits in francs and long
//! quantities, no text there runs into what is beside it, out of its cell or past its table.

use rune::{Env, Runtime};

use crate::app::App;
use crate::model::holdings::Quantity;
use crate::model::pay::Value;
use crate::model::{Data, Money, currency::CURRENCIES};
use crate::testutil::frames;
use crate::ui::theme::TextSize;

const LONG: &str = "of the long and winding kind";

/// Every view with a list beside something else.
const SCENES: &[&str] = &[
    "overview-month", "overview-review", "overview-review-unfinished", "overview-review-current", "networth-overview", "networth-cards-partial", "networth-compare-year", "networth-balance-dates", "networth-balance-dates-mixed", "networth-places", "networth-snapshots", "networth-milestones", "networth-saved", "networth-change", "networth-change-open", "networth-change-partial",
    "networth-holdings", "networth-holdings-kind", "networth-holdings-metals", "expenses-spending", "expenses-flow", "expenses-payees",
    "expenses-what-changed", "expenses-what-changed-percent", "expenses-what-changed-utilities",
    "expenses-trends", "expenses-trends-payee", "expenses-trends-utilities",
    "expenses-subscriptions", "expenses-subscriptions-mixed", "expenses-subscriptions-archived",
    "expenses-grid-cents", "expenses-grid-rolling", "cashflow", "cashflow-ahead", "projections-places", "projections-life", "projections-life-not-counted", "projections-saved", "projections-saved-one-sided", "projections-saved-assumptions", "pay", "retirement-couple",
];

/// The original layout where it is `roomy`, at its narrowest and its widest; where each tier
/// of the large one begins (the first with the sidebar as wide as it goes: the list at its
/// narrowest); and the owner's window at the largest text.
const SIZES: [((f32, f32), TextSize); 5] = [
    ((1549.0, 1700.0), TextSize::Default), ((1800.0, 1700.0), TextSize::Default),
    ((1850.0, 1700.0), TextSize::Default), ((2029.0, 1700.0), TextSize::Default), ((2316.0, 1417.0), TextSize::Largest),
];

fn long_names(d: &mut Data) {
    let longer = |s: &mut String| *s = format!("{s} {LONG}");
    d.accounts.iter_mut().for_each(|a| {
        longer(&mut a.name);
        if !a.place.is_empty() { longer(&mut a.place); }
    });
    d.bills.iter_mut().for_each(|b| longer(&mut b.payee));
    d.subscriptions.iter_mut().for_each(|s| longer(&mut s.payee));
    d.categories.iter_mut().for_each(|c| longer(&mut c.name));
    d.scenarios.iter_mut().for_each(|c| longer(&mut c.name));
    d.holdings.iter_mut().for_each(|c| longer(&mut c.name));
    d.income_schedules.iter_mut().for_each(|c| longer(&mut c.source));
    d.snapshots.iter_mut().for_each(|c| longer(&mut c.note));
    d.milestones.iter_mut().for_each(|m| longer(&mut m.name));
    d.retire.incomes.iter_mut().for_each(|c| longer(&mut c.name));
    for p in &mut d.pay.people {
        p.lines.iter_mut().for_each(|l| longer(&mut l.name));
        p.bonuses.iter_mut().for_each(|l| longer(&mut l.name));
    }
}

fn big_amounts(d: &mut Data) {
    let up = |m: &mut Money, by: i64| if !m.is_zero() { *m = Money::from_cents(m.cents() * by + 78) };
    if let Some(c) = CURRENCIES.iter().find(|c| c.code == "CHF") { d.set_currency(c); }
    d.accounts.iter_mut().filter_map(|a| a.credit_limit.as_mut()).for_each(|l| up(l, 311));
    for s in &mut d.snapshots { s.balances.iter_mut().for_each(|b| up(&mut b.amount, 311)); }
    d.bills.iter_mut().for_each(|b| up(&mut b.amount, 5013));
    d.receipts.iter_mut().for_each(|r| up(&mut r.amount, 2311));
    d.income_schedules.iter_mut().for_each(|s| up(&mut s.amount, 311));
    for p in &mut d.paid_in { p.amount.iter_mut().chain(&mut p.adjustment).for_each(|a| up(a, 311)); }
    for (i, h) in d.holdings.iter_mut().enumerate() {
        up(&mut h.value, 311);
        if !h.quantity.is_zero() && let Ok(q) = Quantity::parse(["12345.67812345", "5000", "0.12345678"][i % 3]) { h.quantity = q; }
    }
    d.retire.incomes.iter_mut().for_each(|i| up(&mut i.monthly, 311));
    up(&mut d.retire.monthly_spend, 311);
    for p in &mut d.pay.people {
        p.salaries.iter_mut().for_each(|s| up(&mut s.annual, 311));
        p.lines.iter_mut().for_each(|l| if let Value::Amount(a) = &mut l.value { up(a, 311) });
        p.bonuses.iter_mut().for_each(|b| if let Value::Amount(a) = &mut b.value { up(a, 311) });
    }
}

fn window(scene: &str, hard: bool, (size, text): ((f32, f32), TextSize)) -> Runtime<App> {
    let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("{scene}"));
    let mut app = App::scene(Data::new_file(), crate::shell::first_route());
    setup(&mut app);
    if hard {
        long_names(&mut app.data);
        big_amounts(&mut app.data);
    }
    app.text_size = text;
    if size.0 == 1850.0 { app.sidebar.set_width(320.0); }
    let mut rt = crate::rune_app().init(move || app).headless_runtime(size, Env::new(false, 1.0));
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt
}

/// What is wrong with the page's text: drawn over other text (out of its own box too), cut
/// (unless it is a name), or cut off sideways by its table.
fn faults(rt: &Runtime<App>, zoom: f32) -> Vec<String> {
    faults_in("main", rt, zoom)
}

/// [`faults`] in one part of the page, by its key.
fn faults_in(part: &str, rt: &Runtime<App>, zoom: f32) -> Vec<String> {
    let all = rt.elements();
    let up = |i: usize| std::iter::successors(Some(i), |i| all[*i].parent);
    let page = all.iter().position(|e| e.key.as_deref() == Some(part));
    assert!(page.is_some(), "{part} is not on screen");
    // A grid that scrolls sideways hides its last columns, and a field its text's start.
    let scrolls = |i: usize| up(i).any(|j| all[j].scroll_axes[0]);
    let names: Vec<&String> = rt.state.data.accounts.iter().map(|a| &a.name).collect();
    let mut found = Vec::new();
    let mut inks: Vec<(&str, [f32; 4], bool)> = Vec::new();
    for (i, e) in all.iter().enumerate() {
        let (Some(t), Some(size)) = (e.text.as_deref().filter(|t| !t.trim().is_empty()), e.text_size) else { continue };
        if e.exiting || e.opacity < 0.05 || e.role == "textbox" || e.visible[3] < 3.0 || !up(i).any(|j| Some(j) == page) { continue; }
        let sideways = scrolls(i);
        let room = e.rect[2] - e.inset[0] - e.inset[2];
        // Words wider than their box are drawn past it.
        let past = if e.truncate || sideways { 0.0 } else { (size[0] - room).max(0.0) };
        if e.text_cut && !t.contains(LONG) && !names.iter().any(|n| n.as_str() == t) { found.push(format!("{t:?} is cut")); }
        if !sideways && e.visible[2] < e.rect[2] - 1.5 * zoom { found.push(format!("{t:?} shows {:.0} of {:.0}", e.visible[2], e.rect[2])); }
        if e.visible[2] >= 1.0 {
            let floats = up(i).any(|j| all[j].raised || all[j].stuck_xy != [0.0; 2]);
            inks.push((t, [e.visible[0] - past, e.visible[1], e.visible[2] + 2.0 * past, e.visible[3]], floats));
        }
    }
    for (n, (t, a, floats)) in inks.iter().enumerate() {
        for (u, b, too) in &inks[n + 1..] {
            let over = |i: usize| (a[i] + a[i + 2]).min(b[i] + b[i + 2]) - a[i].max(b[i]);
            // (A link inside a wrapped line is an element of its own over the line's box.)
            let within = b[0] >= a[0] && b[0] + b[2] <= a[0] + a[2] && a[3] > 1.5 * b[3];
            if over(0) > zoom && over(1) > 3.0 * zoom && !floats && !too && !within { found.push(format!("{t:?} runs into {u:?}")); }
        }
    }
    found
}

#[test]
fn nothing_runs_into_its_neighbour_beside_another_column() {
    let work: Vec<_> = SCENES.iter().flat_map(|s| [false, true].map(|hard| (*s, hard))).flat_map(|(s, hard)| SIZES.map(|at| (s, hard, at))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let found = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, usize::from) {
            scope.spawn(|| {
                while let Some((scene, hard, at)) = work.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let f = faults(&window(scene, *hard, *at), at.1.zoom());
                    let mut found = found.lock().unwrap_or_else(|e| e.into_inner());
                    found.extend(f.into_iter().map(|f| format!("{scene} at {:?}{}: {f}", at.0, if *hard { ", long names and amounts" } else { "" })));
                }
            });
        }
    });
    let found = found.into_inner().unwrap_or_else(|e| e.into_inner());
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn totals_align_with_the_amounts_above_them() {
    for (scene, table) in [
        ("networth-holdings", "networth/portfolio/table"),
        ("networth-holdings-vti", "networth/portfolio/group-table"),
        ("networth-overview-commodities", "networth/overview/reconcile-"),
        ("cashflow-month-detail", "cashflow/month-detail"),
    ] {
        for size in [crate::shell::MIN_WINDOW_SIZE, crate::shell::WINDOW_SIZE] {
            let rt = window(scene, false, (size, TextSize::Default));
            let all = rt.elements();
            // A holding's row also contains a price. Its value is the rightmost amount.
            let mut edges = std::collections::BTreeMap::new();
            for (i, e) in all.iter().enumerate() {
                if !e.text.as_deref().is_some_and(|t| t.contains('$')) { continue; }
                let mut row = i;
                while let Some(parent) = all[row].parent {
                    if all[parent].key.as_deref().is_some_and(|key| key.starts_with(table)) {
                        let right = e.rect[0] + e.rect[2];
                        let edge = edges.entry(row).or_insert(right);
                        *edge = edge.max(right);
                        break;
                    }
                    row = parent;
                }
            }
            assert!(edges.len() >= 3, "{scene} at {size:?} needs at least three rows, got {edges:?}");
            let first = edges.values().next().unwrap();
            assert!(edges.values().all(|x| (x - first).abs() < 1.0), "{scene} at {size:?} has uneven columns {edges:?}");
        }
    }
}

/// The one band that keeps its amounts beside a sentence in the smallest window too, with the
/// sidebar dragged out to its widest.
#[test]
fn the_credit_cards_fit_the_smallest_window() {
    let smallest = ((860.0, 1000.0), TextSize::Default);
    let mut found = Vec::new();
    let mut check = |rt: &mut Runtime<App>, what: &str, sidebar: f32| {
        rt.update(move |s, _| s.sidebar.set_width(sidebar));
        frames(rt, 3);
        assert_eq!(rt.state.sidebar.width(), sidebar);
        // At 298 the line above the band shortens two of its own labels.
        let part = if sidebar == 298.0 { "networth/overview/credit" } else { "main" };
        found.extend(faults_in(part, rt, 1.0).into_iter().map(|f| format!("{what}, sidebar {sidebar}: {f}")));
    };
    check(&mut window("networth-cards-partial", false, smallest), "dollars", 207.0);
    let mut francs = window("networth-cards-partial", true, smallest);
    for sidebar in [207.0, 298.0] { check(&mut francs, "long francs", sidebar); }
    let mut rupiah = window("networth-cards-partial", false, smallest);
    rupiah.update(|s, _| {
        s.data.set_currency(CURRENCIES.iter().find(|c| c.code == "IDR").expect("rupiah"));
        s.data.accounts.iter_mut().filter_map(|a| a.credit_limit.as_mut()).for_each(|l| *l = Money::from_cents(l.cents() * 16_111));
        s.data.snapshots.iter_mut().flat_map(|s| &mut s.balances).for_each(|b| b.amount = Money::from_cents(b.amount.cents() * 16_111));
    });
    for sidebar in [207.0, 220.0, 298.0, 320.0] { check(&mut rupiah, "rupiah", sidebar); }
    assert!(found.is_empty(), "{}", found.join("\n"));
}
