//! Keyboard and accessibility across screens: Tab follows the visual order, dialogs keep focus
//! inside and give it back to what opened them, and controls have names a screen reader can
//! read.

use rune::{Key, Runtime};

use crate::app::{App, Route};
use crate::model::demo;
use crate::testutil::{boxed_runtime, find, focused_key, frames, press};

fn open(route: Route) -> Box<Runtime<App>> {
    let mut rt = boxed_runtime(App::scene(demo::data(), route));
    rt.frame(0.0);
    frames(&mut rt, 1);
    rt
}

fn space(rt: &mut Runtime<App>) {
    press(rt, Key::Text(" ".into()));
    frames(rt, 2);
}

/// Focuses `key`, opens its dialog with Space, closes it with Esc: focus comes back to `key`.
fn returns_focus(route: Route, key: &str, is_open: impl Fn(&App) -> bool) {
    let mut rt = open(route);
    let k = key.to_owned();
    rt.update(move |_, tx| tx.focus(&k, true));
    frames(&mut rt, 1);
    space(&mut rt);
    frames(&mut rt, 2);
    assert!(is_open(&rt.state), "{key} opened its dialog");
    // Tab stays inside the dialog: never back to the opener, the sidebar or the page header.
    for _ in 0..12 {
        press(&mut rt, Key::Tab);
        let f = focused_key(&rt).unwrap_or_default();
        assert!(f != key && !f.starts_with("nav/"), "Tab left the dialog: {f}");
    }
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert!(!is_open(&rt.state), "Esc closed it");
    assert_eq!(focused_key(&rt).as_deref(), Some(key), "focus went back to {key}");
}

#[test]
fn dialogs_give_focus_back_to_what_opened_them() {
    returns_focus(Route::NetWorth, "networth/add-account", |s| s.networth.add.is_some());
    returns_focus(Route::NetWorth, "networth/update-balances", |s| s.networth.update.is_some());
    returns_focus(Route::Expenses, "expenses/manage-categories", |s| s.expenses.categories.is_some());
    returns_focus(Route::Projections, "projections/new-scenario", |s| s.projections.name_form.is_some());
}

/// The paths Tab visits from the top of the page, in order (the first `n`).
fn tab_order(route: Route, n: usize) -> Vec<String> {
    let mut rt = open(route);
    (0..n)
        .map(|_| {
            press(&mut rt, Key::Tab);
            rt.elements().into_iter().find(|e| e.focused).map(|e| e.path).unwrap_or_default()
        })
        .collect()
}

#[test]
fn tab_follows_the_visual_order() {
    // Sidebar first (top to bottom), then the page header's actions left to right, then the fixed row.
    let nw = tab_order(Route::NetWorth, 12);
    assert!(nw[0].ends_with("/sidebar-toggle-button"), "{nw:?}");
    let at = |paths: &[String], k: &str| {
        let suffix = format!("/{k}");
        paths.iter().position(|x| x.replace("%2F", "/").replace("#!", "").ends_with(&suffix)).unwrap_or_else(|| panic!("{k} not in {paths:?}"))
    };
    assert!(at(&nw, "networth/add-account") < at(&nw, "networth/update-balances"), "{nw:?}");
    assert!(at(&nw, "networth/update-balances") < at(&nw, "networth/tabs/segment0"), "{nw:?}");
    let ex = tab_order(Route::Expenses, 12);
    assert!(at(&ex, "expenses/manage-categories") < at(&ex, "expenses/add-bill"), "{ex:?}");
    assert!(at(&ex, "expenses/add-bill") < at(&ex, "expenses/view/segment0"), "{ex:?}");
    assert!(at(&ex, "expenses/view/segment0") < at(&ex, "expenses/scope/segment0"), "{ex:?}");
    let cf = tab_order(Route::CashFlow, 12);
    assert!(at(&cf, "cashflow/add-bill") < at(&cf, "cashflow/view/segment0"), "{cf:?}");
    let pr = tab_order(Route::Projections, 12);
    assert!(at(&pr, "projections/new-scenario") < at(&pr, "projections/view/segment0"), "{pr:?}");
    assert!(at(&pr, "projections/view/segment0") < at(&pr, "projections/horizon-presets/segment2"), "{pr:?}");
    let life = {
        let mut app = App::scene(crate::model::household::with_life_events(demo::data()), Route::Projections);
        app.projections.view = crate::projections::View::Life;
        let ids: Vec<String> = app.data.life_events.iter().map(|e| e.id.to_string()).collect();
        let mut rt = boxed_runtime(app);
        rt.frame(0.0);
        let paths: Vec<String> = (0..26).map(|_| {
            press(&mut rt, Key::Tab);
            rt.elements().into_iter().find(|e| e.focused).map(|e| e.path).unwrap_or_default()
        }).collect();
        let keys = ["projections/life/add-top".to_owned(), "projections/view/segment1".to_owned(), "projections/horizon-presets/segment2".to_owned(), "projections/life/milestone".to_owned(), "projections/life/shows/segment0".to_owned(), "projections/life/todays-money".to_owned()]
            .into_iter().chain(ids.iter().flat_map(|id| [format!("projections/life/event-{id}"), format!("projections/life/switch-{id}")]));
        keys.map(|k| at(&paths, &k)).collect::<Vec<_>>()
    };
    assert!(life.is_sorted(), "Life events' toolbar, tabs, figures, chart and rows come in the order they are seen: {life:?}");
    let saved = {
        let mut app = App::scene(crate::model::household::with_saved_forecast(demo::data()), Route::Projections);
        app.projections.view = crate::projections::View::Saved;
        let mut rt = boxed_runtime(app);
        rt.frame(0.0);
        let paths: Vec<String> = (0..26).map(|_| {
            press(&mut rt, Key::Tab);
            rt.elements().into_iter().find(|e| e.focused).map(|e| e.path).unwrap_or_default()
        }).collect();
        ["add-top", "view/segment4", "picker-trigger", "menu-trigger/#0", "date-trigger", "shows/segment0", "todays-money", "assumptions", "group-cash", "group-liabilities"]
            .map(|k| at(&paths, &if k.starts_with("view") { format!("projections/{k}") } else { format!("projections/saved/{k}") }))
    };
    assert!(saved.is_sorted(), "Saved forecasts' toolbar, tabs, picker, date, chart and groups come in the order they are seen: {saved:?}");
    let mut rt = open(Route::Projections);
    rt.click("projections/horizon-presets/segment6"); // Custom reveals the stepper.
    frames(&mut rt, 3);
    assert_eq!(focused_key(&rt).as_deref(), Some("projections/horizon-less"));
    press(&mut rt, Key::Tab);
    assert_eq!(focused_key(&rt).as_deref(), Some("projections/horizon-more"));
}

#[test]
fn the_sidebar_toggle_is_first_in_the_accessibility_tree_and_clickable_in_both_positions() {
    let mut rt = open(Route::Overview);
    for open in [true, false] {
        let tree = rt.accessibility_json();
        let first = find(&tree, &|n| n["role"] == "button").unwrap_or_else(|| panic!("no buttons"));
        assert_eq!(first["name"], if open { "Hide sidebar" } else { "Show sidebar" }, "{first}");
        rt.click("sidebar-toggle-button");
        frames(&mut rt, 35);
        assert_eq!(rt.state.sidebar.is_open(), !open);
    }
}

#[test]
fn every_control_has_a_name() {
    for route in [Route::NetWorth, Route::Expenses, Route::CashFlow, Route::Projections, Route::Settings] {
        let rt = open(route);
        let tree = rt.accessibility_json();
        let unnamed = find(&tree, &|n| {
            let role = n.get("role").and_then(|r| r.as_str()).unwrap_or("");
            let named = n.get("name").and_then(|r| r.as_str()).is_some_and(|s| !s.trim().is_empty());
            ["button", "textbox", "checkbox", "tab", "combobox", "switch", "radio"].contains(&role) && !named
        });
        assert!(unnamed.is_none(), "{route:?}: {unnamed:?}");
        // Symbols alone aren't names.
        let symbol = find(&tree, &|n| {
            n.get("role").and_then(|r| r.as_str()) == Some("button")
                && n.get("name").and_then(|r| r.as_str()).is_some_and(|s| s.chars().all(|c| !c.is_alphanumeric()))
        });
        assert!(symbol.is_none(), "{route:?}: {symbol:?}");
    }
}

/// Return on a focused row does what a click does (Gemini 13): a reminder, a month, an account,
/// a holding group.
#[test]
fn return_on_a_focused_row_opens_it() {
    fn enter_on(app: App, key: String) -> Box<Runtime<App>> {
        let mut rt = boxed_runtime(app);
        rt.frame(0.0);
        frames(&mut rt, 2);
        rt.update(move |_, tx| tx.focus(&key, true));
        frames(&mut rt, 1);
        press(&mut rt, Key::Enter);
        frames(&mut rt, 2);
        rt
    }
    let home = crate::model::household::household;
    // A reminder's row opens Edit reminder.
    let mut app = App::scene(home(), Route::Expenses);
    app.set_expenses_view(crate::expenses::View::Recurring);
    let water = app.data.reminders[0].id;
    let rt = enter_on(app, format!("expenses/reminder-{water}"));
    assert_eq!(rt.state.expenses.reminder_form.as_ref().and_then(|f| f.editing), Some(water));
    // A month's row on Cash flow opens its detail.
    let app = App::scene(home(), Route::CashFlow);
    let month = app.today.first_of_month();
    let rt = enter_on(app, format!("cashflow/month-{}", month.iso()));
    assert_eq!(rt.state.cashflow.month, Some(month));
    // An account's row on Net worth opens its page.
    let mut app = App::scene(demo::data(), Route::NetWorth);
    app.networth.tab = crate::networth::Tab::Accounts;
    let id = app.data.accounts[0].id;
    let rt = enter_on(app, format!("networth/account-{id}"));
    assert_eq!(rt.state.networth.account, Some(id));
    // A holding's group on Holdings opens its page.
    let mut app = App::scene(crate::model::demo_more::held(), Route::NetWorth);
    app.networth.tab = crate::networth::Tab::Holdings;
    let group = app.data.portfolio(crate::model::portfolio::By::Holding, None).groups.first().map(|g| g.key.clone()).unwrap_or_else(|| panic!("no holdings"));
    let rt = enter_on(app, format!("networth/portfolio/group-{group}"));
    assert_eq!(rt.state.networth.portfolio.group.as_deref(), Some(group.as_str()));
}
