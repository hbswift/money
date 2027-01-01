//! The year beside "Expenses" stays put when the view changes (the owner's report after the
//! first Mac run: Budgets drew its year closer to the divider, its chevron closer to the year).

use rune::{Env, Runtime};

use super::View;
use crate::app::{App, Route};
use crate::model::household;
use crate::testutil::frames;
use crate::ui::theme::TextSize;

/// The toolbar's title row as drawn: each element's place and size and what it says, in tree
/// order (the keys differ between the two menus; what is drawn must not).
fn title_row(rt: &Runtime<App>) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter(|e| e.path.contains("/toolbar-title") && !e.exiting)
        .map(|e| format!("{:?} {:?} {:?}", e.rect.map(|v| (v * 4.0).round() as i32), e.text, e.text_style.map(|t| (t.size, t.weight))))
        .collect()
}

fn shown(rt: &mut Runtime<App>, view: View) -> Vec<String> {
    rt.update(move |s, _| s.set_expenses_view(view));
    rt.settle_all();
    frames(rt, 3);
    title_row(rt)
}

fn runtime(size: (f32, f32), text: TextSize, sidebar: bool) -> Runtime<App> {
    let mut app = App::scene(household::household(), Route::Expenses);
    app.text_size = text;
    if !sidebar {
        app.sidebar.toggle();
    }
    let mut rt = crate::rune_app().init(move || app).headless_runtime(size, Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt
}

#[test]
fn the_year_sits_in_the_same_place_on_spending_and_budgets() {
    for (size, text, sidebar) in [
        ((1180.0, 760.0), TextSize::Default, true),
        ((860.0, 560.0), TextSize::Default, true),
        ((1180.0, 760.0), TextSize::Default, false),
        ((860.0, 560.0), TextSize::Default, false),
        ((1075.0, 700.0), TextSize::Largest, true),
        ((1475.0, 950.0), TextSize::Largest, false),
    ] {
        let mut rt = runtime(size, text, sidebar);
        let spending = shown(&mut rt, View::Spending);
        let budgets = shown(&mut rt, View::Budgets);
        let changed = shown(&mut rt, View::WhatChanged);
        let trends = shown(&mut rt, View::Trends);
        let what = format!("{size:?} at {text:?}, sidebar {}", if sidebar { "shown" } else { "hidden" });
        assert!(spending.iter().any(|l| l.contains("\"2026\"")), "{what}: Spending shows its year: {spending:#?}");
        assert_eq!(spending, budgets, "{what}: the title, the divider and the year are drawn alike");
        assert_eq!(spending, changed, "{what}: What changed? shares the exact toolbar period control");
        assert_eq!(spending, trends, "{what}: Trends shares the exact toolbar period control");
        // Recurring bills has no year; the title stays where it was.
        let recurring = shown(&mut rt, View::Recurring);
        let heading = |rows: &[String]| rows.iter().find(|l| l.contains("\"Expenses\"")).cloned();
        assert_eq!(heading(&recurring), heading(&spending), "{what}: the title stays put");
        assert!(rt.find("expenses/budget-year-button").is_none());
    }
}

#[test]
fn the_budget_year_is_a_menu_like_the_spending_period() {
    let mut rt = runtime((1180.0, 760.0), TextSize::Default, true);
    shown(&mut rt, View::Budgets);
    rt.click("expenses/budget-year-button");
    frames(&mut rt, 10);
    assert!(rt.state.expenses.budget_year_menu);
    rt.click("expenses/budget-year-2025");
    frames(&mut rt, 30);
    assert!(!rt.state.expenses.budget_year_menu);
    assert_eq!(rt.state.budget_place().year, 2025);
    let tree = rt.accessibility_json();
    assert!(crate::testutil::shows_text(&tree, "Budget year, 2025"));
}

#[test]
fn choose_dates_error_uses_the_compact_error_banner() {
    let mut app = App::scene(household::household(), Route::Expenses);
    app.open_choose_dates();
    if let Some(f) = &mut app.expenses.dates {
        f.from = crate::ui::DateDraft::new(crate::model::Date::new(2026, 11, 20).unwrap());
        f.to = crate::ui::DateDraft::new(crate::model::Date::new(2026, 11, 1).unwrap());
    }
    let mut rt = crate::rune_app().init(move || app).headless_runtime((860.0, 560.0), Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    let alert = crate::testutil::node(&tree, "expenses/dates/error").expect("dates error banner");
    assert_eq!(alert["role"].as_str(), Some("alert"));
    assert!(crate::testutil::shows_text(alert, "Choose an end date on or after Nov 20, 2026."));
    let all = rt.elements();
    let idx = all.iter().position(|e| e.key.as_deref() == Some("expenses/dates/error")).unwrap();
    let banner = all[idx].rect;
    let children: Vec<_> = all.iter().filter(|e| e.parent == Some(idx)).collect();
    assert_eq!(children.len(), 2);
    let (icon, words) = (children[0].rect, children[1].rect);
    assert!((icon[0] - banner[0] - 12.0).abs() < 0.5, "compact px(12): icon={icon:?} in {banner:?}");
    assert!((words[1] - banner[1] - 8.0).abs() < 0.5, "compact py(8): words={words:?} in {banner:?}");
    assert!((words[0] - (icon[0] + icon[2]) - 8.0).abs() < 0.5, "compact gap(8): icon={icon:?} words={words:?}");
}
