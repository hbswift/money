//! Switching is instant: after the one frame a click or a shortcut runs, the window already
//! looks as it does once everything has settled (no fade, slide or easing left to play).

use rune::{Key, KeyEvent, Mods, Runtime};

use crate::app::{App, Route};
use crate::model::{demo, household};
use crate::testutil::{DT, frames, runtime};

/// Every element in the window as it is drawn: where, how opaque, its colours, whether
/// leaving. (A table's rows below the window are mounted over the next frames as its virtual
/// list fills in: not drawn, and not motion.)
fn picture(rt: &Runtime<App>) -> Vec<String> {
    let round = |r: [f32; 4]| r.map(|v| (v * 4.0).round() as i32);
    let (w, h) = crate::shell::WINDOW_SIZE;
    rt.elements()
        .into_iter()
        .filter(|e| e.rect[0] < w && e.rect[1] < h && e.rect[0] + e.rect[2] > 0.0 && e.rect[1] + e.rect[3] > 0.0)
        .map(|e| {
            format!(
                "{} {:?} target {:?} opacity {:.3} scale {:.3} fill {:?} text {:?} exiting {}",
                e.path,
                round(e.rect),
                round(e.target),
                e.opacity,
                e.scale,
                e.fill,
                e.text_color,
                e.exiting
            )
        })
        .collect()
}

/// What changes between the frame after a switch and the same window settled.
fn still_moving(rt: &mut Runtime<App>) -> Vec<String> {
    let now = picture(rt);
    rt.settle_all();
    rt.frame(DT);
    let settled = picture(rt);
    let mut diff: Vec<String> = now.iter().filter(|l| !settled.contains(l)).cloned().collect();
    diff.extend(settled.iter().filter(|l| !now.contains(l)).map(|l| format!("settled: {l}")));
    diff
}

fn assert_lands(rt: &mut Runtime<App>, what: &str) {
    let moving = still_moving(rt);
    assert!(moving.is_empty(), "{what} still moving after one frame:\n{}", moving.join("\n"));
}

fn start(route: Route) -> Runtime<App> {
    let mut rt = runtime(App::scene(household::household(), route));
    rt.frame(0.0);
    frames(&mut rt, 30);
    rt
}

/// Clicks `key` (pointer down and up in one frame) and runs just that frame.
fn click_once(rt: &mut Runtime<App>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key} is on screen"));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(DT);
    // Away from the control, so no hover track is left to compare.
    rt.pointer_move(1.0, 700.0);
    rt.frame(DT);
}

#[test]
fn the_sidebar_switches_screens_at_once() {
    let mut rt = start(Route::Overview);
    for (key, route) in [("nav/networth", Route::NetWorth), ("nav/expenses", Route::Expenses), ("nav/cashflow", Route::CashFlow), ("nav/projections", Route::Projections), ("nav/settings", Route::Settings), ("nav/overview", Route::Overview)] {
        click_once(&mut rt, key);
        assert_eq!(rt.state.route, route);
        assert_lands(&mut rt, key);
    }
}

#[test]
fn the_shortcuts_switch_screens_at_once() {
    let mut rt = start(Route::Overview);
    for (c, route) in [('2', Route::NetWorth), ('3', Route::Expenses), ('5', Route::Projections), ('6', Route::Pay), ('7', Route::Retirement), ('1', Route::Overview)] {
        rt.key(KeyEvent { key: Key::Command(c), mods: Mods::CMD });
        rt.frame(DT);
        assert_eq!(rt.state.route, route);
        assert_lands(&mut rt, &format!("\u{2318}{c}"));
    }
}

#[test]
fn view_switches_and_tabs_land_at_once() {
    let mut rt = start(Route::Expenses);
    for (key, what) in [("expenses/view/segment1", "Budgets"), ("expenses/view/segment2", "Recurring bills"), ("expenses/view/segment0", "Spending")] {
        click_once(&mut rt, key);
        assert_lands(&mut rt, what);
    }
    rt.update(|s, _| s.navigate(Route::NetWorth));
    frames(&mut rt, 30);
    for key in ["networth/tabs/segment1", "networth/tabs/segment2", "networth/tabs/segment3", "networth/tabs/segment0"] {
        click_once(&mut rt, key);
        assert_lands(&mut rt, key);
    }
    rt.update(|s, _| s.navigate(Route::Projections));
    frames(&mut rt, 30);
    for key in ["projections/view/segment1", "projections/view/segment2", "projections/view/segment0"] {
        click_once(&mut rt, key);
        assert_lands(&mut rt, key);
    }
    rt.update(|s, _| s.navigate(Route::CashFlow));
    frames(&mut rt, 30);
    for key in ["cashflow/view/segment1", "cashflow/view/segment0"] {
        click_once(&mut rt, key);
        assert_lands(&mut rt, key);
    }
}

#[test]
fn an_account_page_opens_and_closes_at_once() {
    let mut rt = runtime(App::scene(crate::model::demo_more::held(), Route::NetWorth));
    rt.frame(0.0);
    frames(&mut rt, 30);
    let id = rt.state.data.accounts.iter().find(|a| !a.is_liability() && !a.archived).map(|a| a.id).expect("an asset");
    click_once(&mut rt, &format!("networth/account-{id}"));
    assert_eq!(rt.state.networth.account, Some(id));
    assert_lands(&mut rt, "the account's page");
    click_once(&mut rt, "nav/networth");
    assert_eq!(rt.state.networth.account, None);
    assert_lands(&mut rt, "back to Net worth");
}

/// The test itself sees motion: a dialog opening still fades in (dialogs keep their motion).
#[test]
fn a_dialog_still_fades_in() {
    let mut rt = runtime(App::scene(demo::data(), Route::NetWorth));
    rt.frame(0.0);
    frames(&mut rt, 30);
    click_once(&mut rt, "networth/add-account");
    assert!(rt.state.networth.add.is_some());
    assert!(!still_moving(&mut rt).is_empty(), "the dialog's entrance is still playing");
}
