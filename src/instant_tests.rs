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

/// Clicks `key` (pointer down and up in one frame) and runs just that frame: what is checked
/// is the very next frame. The pointer is brought over the control first and left to settle,
/// so its hover has nothing left to play.
fn click_once(rt: &mut Runtime<App>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key} is on screen"));
    rt.pointer_move(x, y);
    frames(rt, 30);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(DT);
}

/// Opens the menu of the Select whose trigger is `trigger`, moves to its second row and
/// chooses it with Return, running just the frame the choice lands in.
fn choose_next(rt: &mut Runtime<App>, trigger: &str) {
    click_once(rt, trigger);
    rt.pointer_move(1.0, 700.0);
    frames(rt, 30);
    rt.update(|_, tx| tx.focus("option1", true));
    frames(rt, 30);
    rt.key(KeyEvent::from(Key::Enter));
    rt.frame(DT);
}

/// Runs `f` as a handler would and just the frame it lands in.
fn handle_once(rt: &mut Runtime<App>, f: impl FnOnce(&mut App, &mut rune::Tx) + 'static) {
    rt.update(f);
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
    for (c, route) in [('2', Route::NetWorth), ('3', Route::Expenses), ('4', Route::CashFlow), ('5', Route::Projections), ('6', Route::Pay), ('7', Route::Retirement), ('1', Route::Overview)] {
        rt.key(KeyEvent { key: Key::Command(c), mods: Mods::CMD });
        rt.frame(DT);
        assert_eq!(rt.state.route, route);
        assert_lands(&mut rt, &format!("\u{2318}{c}"));
    }
}

#[test]
fn view_switches_and_tabs_land_at_once() {
    use crate::expenses::View as Expenses;
    use crate::networth::Tab;
    use crate::projections::View as Projections;
    let mut rt = start(Route::Expenses);
    for (key, view) in [("expenses/view/segment1", Expenses::Budgets), ("expenses/view/segment2", Expenses::Recurring), ("expenses/view/segment0", Expenses::Spending)] {
        click_once(&mut rt, key);
        assert_eq!(rt.state.expenses.view, view, "{key} opened");
        assert_lands(&mut rt, key);
    }
    rt.update(|s, _| s.navigate(Route::NetWorth));
    frames(&mut rt, 30);
    for (key, tab) in [("networth/tabs/segment1", Tab::Snapshots), ("networth/tabs/segment2", Tab::Saved), ("networth/tabs/segment3", Tab::Holdings), ("networth/tabs/segment0", Tab::Accounts)] {
        click_once(&mut rt, key);
        assert_eq!(rt.state.networth.tab, tab, "{key} opened");
        assert_lands(&mut rt, key);
    }
    rt.update(|s, _| s.navigate(Route::Projections));
    frames(&mut rt, 30);
    for (key, view) in [("projections/view/segment1", Projections::Invest), ("projections/view/segment2", Projections::Goals), ("projections/view/segment0", Projections::Scenarios)] {
        click_once(&mut rt, key);
        assert_eq!(rt.state.projections.view, view, "{key} opened");
        assert_lands(&mut rt, key);
    }
    rt.update(|s, _| s.navigate(Route::CashFlow));
    frames(&mut rt, 30);
    for (key, income) in [("cashflow/view/segment1", true), ("cashflow/view/segment0", false)] {
        click_once(&mut rt, key);
        assert_eq!(rt.state.cashflow.income, income, "{key} opened");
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

#[test]
fn a_payee_and_the_lower_tabs_switch_at_once() {
    let mut rt = start(Route::Expenses);
    click_once(&mut rt, "expenses/lower-tabs/segment2");
    assert!(rt.state.expenses.payees_tab);
    assert_lands(&mut rt, "Payees");
    // The pointer away from the tabs, so the segment it was over has no hover to ease.
    rt.pointer_move(1.0, 700.0);
    frames(&mut rt, 30);
    let payee = crate::model::payees::key(&rt.state.data.bills.iter().find(|b| !b.payee.trim().is_empty()).expect("a payee").payee);
    handle_once(&mut rt, move |s, tx| s.show_payee(payee, tx));
    assert!(rt.state.expenses.payee.is_some() && !rt.state.expenses.payees_tab, "the payee's bills");
    assert_lands(&mut rt, "a payee's bills");
    click_once(&mut rt, "expenses/payees/back");
    assert!(rt.state.expenses.payees_tab && rt.state.expenses.payee.is_none());
    assert_lands(&mut rt, "All payees");
}

#[test]
fn a_person_switches_at_once() {
    let mut rt = start(Route::Pay);
    let second = rt.state.data.pay.people[1].id;
    click_once(&mut rt, &format!("pay/household-{second}"));
    assert_eq!(rt.state.pay.person, Some(second));
    assert_lands(&mut rt, "a person's row in Household take-home");
    // The menu used for many or long names: the same switch.
    let first = rt.state.data.pay.people[0].id;
    handle_once(&mut rt, |s, _| s.show_person_at(0));
    assert_eq!(rt.state.pay.person, Some(first));
    assert_lands(&mut rt, "a person chosen from the menu");
}

#[test]
fn holdings_groupings_and_the_cost_view_switch_at_once() {
    let mut rt = runtime(App::scene(crate::model::demo_more::held(), Route::NetWorth));
    rt.frame(0.0);
    rt.update(|s, _| s.networth.tab = crate::networth::Tab::Holdings);
    frames(&mut rt, 30);
    choose_next(&mut rt, "networth/portfolio/by-trigger");
    assert_eq!(rt.state.networth.portfolio.by, crate::model::portfolio::By::Kind);
    assert_lands(&mut rt, "By kind");

    let id = rt.state.data.accounts.iter().find(|a| !a.is_liability() && !a.archived && rt.state.data.holdings_of(a.id).next().is_some()).map(|a| a.id).expect("an account with holdings");
    rt.update(move |s, _| s.open_account(id));
    frames(&mut rt, 30);
    choose_next(&mut rt, "networth/holdings/view-trigger");
    assert!(rt.state.networth.cost_view);
    assert_lands(&mut rt, "Cost and gain");
}

#[test]
fn year_by_year_and_another_scenario_switch_at_once() {
    let mut rt = start(Route::Projections);
    click_once(&mut rt, "projections/by-year");
    assert!(rt.state.projections.by_year);
    assert_lands(&mut rt, "Year by year");
    let other = rt.state.data.scenarios.iter().map(|c| c.id).find(|id| rt.state.edited_scenario().map(|e| e.id) != Some(*id)).expect("another scenario");
    handle_once(&mut rt, move |s, _| s.select_scenario(other));
    assert_eq!(rt.state.edited_scenario().map(|e| e.id), Some(other));
    assert_lands(&mut rt, "another scenario's assumptions");
}

#[test]
fn the_lock_screen_replaces_the_window_at_once() {
    let mut rt = start(Route::Overview);
    // The store's answer lands in the same frame as a key: the poll that follows makes it
    // instant all the same.
    rt.key(KeyEvent::from(Key::Tab));
    handle_once(&mut rt, |s, _| {
        let book = s.book_name().to_owned();
        s.show_locked(book, s.book_color(), crate::model::BookIcon::default(), false);
    });
    assert!(rt.state.books.locked.is_some());
    assert_lands(&mut rt, "the lock screen");
}

/// A shortcut whose key event is followed, in the same frame, by another routed key event (the
/// ⌘ key let go): Rune commits the shortcut's change before routing that event, ahead of the
/// poll. The shortcut's own handler makes that commit instant.
#[test]
fn a_shortcut_followed_by_a_key_release_in_the_same_frame_lands_at_once() {
    let mut rt = start(Route::Overview);
    for (c, route) in [('2', Route::NetWorth), ('3', Route::Expenses), ('1', Route::Overview)] {
        rt.key(KeyEvent { key: Key::Command(c), mods: Mods::CMD });
        rt.physical_input(rune::PhysicalInput::Modifiers(Mods::NONE));
        rt.frame(DT);
        assert_eq!(rt.state.route, route);
        assert_lands(&mut rt, &format!("\u{2318}{c}, then \u{2318} let go"));
    }
    // A sidebar row clicked with a key event in the same frame.
    let (x, y) = rt.find("nav/cashflow").expect("the sidebar");
    rt.pointer_move(x, y);
    frames(&mut rt, 30);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.physical_input(rune::PhysicalInput::Modifiers(Mods::NONE));
    rt.frame(DT);
    assert_eq!(rt.state.route, Route::CashFlow);
    assert_lands(&mut rt, "a sidebar row, then a key event");
}

