//! Switching is instant: after the one frame a click or a shortcut runs, the window already
//! looks as it does once everything has settled (no fade, slide or easing left to play). Every
//! switch is made by real input (clicks and keys: `Runtime::update` commits are unprompted and
//! already instant in Rune), often with a key let go in the same frame, which Rune routes
//! after committing the handler's change and before the poll; and no switch is left by its
//! handler for the poll to land (`App::unlanded` stays 0).

use rune::{Key, KeyEvent, Mods, Runtime};

use crate::app::{App, Route};
use crate::model::{demo, household};
use crate::testutil::{DT, frames, runtime};

/// Every element drawn in the window: where, how opaque, its colours, whether leaving. (The
/// rows a list's viewport cuts off whole are mounted over the next frames: not drawn, not motion.)
fn picture(rt: &Runtime<App>) -> Vec<String> {
    let round = |r: [f32; 4]| r.map(|v| (v * 4.0).round() as i32);
    let (w, h) = crate::shell::WINDOW_SIZE;
    rt.elements()
        .into_iter()
        .filter(|e| e.rect[0] < w && e.rect[1] < h && e.rect[0] + e.rect[2] > 0.0 && e.rect[1] + e.rect[3] > 0.0)
        .filter(|e| (2..4).all(|i| e.visible[i] > 0.0 || e.rect[i] == 0.0))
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

pub(super) fn assert_lands(rt: &mut Runtime<App>, what: &str) {
    assert_eq!(rt.state.unlanded, 0, "{what}: its handler left the switch for the poll to land");
    let moving = still_moving(rt);
    assert!(moving.is_empty(), "{what} still moving after one frame:\n{}", moving.join("\n"));
}

fn start(route: Route) -> Runtime<App> {
    start_with(App::scene(household::household(), route))
}

pub(super) fn start_with(app: App) -> Runtime<App> {
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 30);
    assert_eq!(rt.state.unlanded, 0, "the first frame switches nothing");
    rt
}

/// Sets the test up as `f` says (not what is tested: an update's commit is already instant),
/// lets it settle, and forgets the switch it made.
fn arrange(rt: &mut Runtime<App>, f: impl FnOnce(&mut App, &mut rune::Tx) + 'static) {
    rt.update(f);
    frames(rt, 30);
    rt.state.unlanded = 0;
}

/// Clicks `key` (pointer down and up in one frame) and runs just that frame: what is checked
/// is the very next frame. The pointer is brought over the control first and left to settle,
/// so its hover has nothing left to play.
pub(super) fn click_once(rt: &mut Runtime<App>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key} is on screen"));
    rt.pointer_move(x, y);
    frames(rt, 30);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(DT);
}

/// [`click_once`] with a modifier key let go in the same frame: Rune commits the click's
/// change before it routes that event, ahead of the poll.
pub(super) fn click_then_release(rt: &mut Runtime<App>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key} is on screen"));
    rt.pointer_move(x, y);
    frames(rt, 30);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.physical_input(rune::PhysicalInput::Modifiers(Mods::NONE));
    rt.frame(DT);
}

/// Opens the menu of the Select whose trigger is `trigger`, puts the focus on its row
/// `option` and chooses it with Return (and a modifier let go in the same frame), running
/// just the frame the choice lands in.
fn choose(rt: &mut Runtime<App>, trigger: &str, option: &str) {
    click_once(rt, trigger);
    rt.pointer_move(1.0, 700.0);
    frames(rt, 30);
    let option = option.to_owned();
    rt.update(move |_, tx| tx.focus(option, true));
    frames(rt, 30);
    rt.state.unlanded = 0;
    rt.key(KeyEvent::from(Key::Enter));
    rt.physical_input(rune::PhysicalInput::Modifiers(Mods::NONE));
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
    arrange(&mut rt, |s, _| s.navigate(Route::NetWorth));
    for (key, tab) in [
        ("networth/tabs/segment1", Tab::Accounts),
        ("networth/tabs/segment2", Tab::Snapshots),
        ("networth/tabs/segment3", Tab::Saved),
        ("networth/tabs/segment4", Tab::Holdings),
        ("networth/tabs/segment0", Tab::Overview),
    ] {
        click_once(&mut rt, key);
        assert_eq!(rt.state.networth.tab, tab, "{key} opened");
        assert_lands(&mut rt, key);
    }
    arrange(&mut rt, |s, _| s.navigate(Route::Projections));
    for (key, view) in [("projections/view/segment1", Projections::Life), ("projections/view/segment2", Projections::Invest), ("projections/view/segment3", Projections::Goals), ("projections/view/segment0", Projections::Scenarios)] {
        click_once(&mut rt, key);
        assert_eq!(rt.state.projections.view, view, "{key} opened");
        assert_lands(&mut rt, key);
    }
    arrange(&mut rt, |s, _| s.navigate(Route::CashFlow));
    for (key, view) in [
        ("cashflow/view/segment1", crate::cashflow::View::Income),
        ("cashflow/view/segment2", crate::cashflow::View::Schedules),
        ("cashflow/view/segment4", crate::cashflow::View::Next12Months),
        ("cashflow/view/segment0", crate::cashflow::View::Months),
    ] {
        click_once(&mut rt, key);
        assert_eq!(rt.state.cashflow.view, view, "{key} opened");
        assert_lands(&mut rt, key);
    }
}

#[test]
fn an_account_page_opens_and_closes_at_once() {
    let mut app = App::scene(crate::model::demo_more::held(), Route::NetWorth);
    app.networth.tab = crate::networth::Tab::Accounts;
    let mut rt = start_with(app);
    let id = rt.state.data.accounts.iter().find(|a| !a.is_liability() && !a.archived).map(|a| a.id).expect("an asset");
    click_once(&mut rt, &format!("networth/account-{id}"));
    assert_eq!(rt.state.networth.account, Some(id));
    assert_lands(&mut rt, "the account's page");
    click_once(&mut rt, "nav/networth");
    assert_eq!(rt.state.networth.account, None);
    assert_eq!(rt.state.networth.tab, crate::networth::Tab::Overview);
    assert_lands(&mut rt, "back to Net worth");
    // Return to Accounts, then open and close with a modifier let go in the same frame.
    click_then_release(&mut rt, "networth/tabs/segment1");
    assert_lands(&mut rt, "Accounts tab");
    click_then_release(&mut rt, &format!("networth/account-{id}"));
    assert_eq!(rt.state.networth.account, Some(id));
    assert_lands(&mut rt, "the account's page, then a key event");
    click_then_release(&mut rt, "networth/account/back");
    assert_eq!(rt.state.networth.account, None);
    assert_lands(&mut rt, "\u{2039} Accounts, then a key event");
}

#[test]
fn detail_pages_switch_views_from_the_fixed_row_at_once() {
    use crate::networth::Tab;
    use crate::projections::View as Projections;
    // Account detail page: clicking another tab (or its own tab) closes the page and lands at once.
    let mut rt = start_with(App::scene(crate::model::demo_more::held(), Route::NetWorth));
    let id = rt.state.data.accounts.iter().find(|a| !a.is_liability() && !a.archived).map(|a| a.id).expect("an asset");
    arrange(&mut rt, move |s, _| { s.networth.tab = Tab::Accounts; s.open_account(id); });
    click_then_release(&mut rt, "networth/tabs/segment2");
    assert_eq!((rt.state.networth.account, rt.state.networth.tab), (None, Tab::Snapshots));
    assert_lands(&mut rt, "Snapshots tab from an account's page");
    arrange(&mut rt, move |s, _| { s.networth.tab = Tab::Accounts; s.open_account(id); });
    click_then_release(&mut rt, "networth/tabs/segment1");
    assert_eq!((rt.state.networth.account, rt.state.networth.tab), (None, Tab::Accounts));
    assert_lands(&mut rt, "Accounts tab from an account's page");

    // Holding detail page: clicking another tab closes the holding page and lands at once;
    // opening an account from a holding keeps Holdings selected and returns there.
    arrange(&mut rt, |s, _| {
        s.networth.tab = Tab::Holdings;
        s.networth.portfolio.group = Some("ticker:VTI".into());
    });
    click_then_release(&mut rt, "networth/tabs/segment1");
    assert_eq!((rt.state.networth.portfolio.group.as_deref(), rt.state.networth.tab), (None, Tab::Accounts));
    assert_lands(&mut rt, "Accounts tab from a holding's page");
    arrange(&mut rt, |s, _| {
        s.networth.tab = Tab::Holdings;
        s.networth.portfolio.group = Some("ticker:VTI".into());
    });
    click_then_release(&mut rt, "networth/tabs/segment4");
    assert_eq!((rt.state.networth.portfolio.group.as_deref(), rt.state.networth.tab), (None, Tab::Holdings));
    assert_lands(&mut rt, "Holdings tab from a holding's page");
    arrange(&mut rt, |s, _| {
        s.networth.tab = Tab::Holdings;
        s.networth.portfolio.group = Some("ticker:VTI".into());
    });
    let brok = rt.state.data.accounts.iter().find(|a| a.name == "Brokerage").map(|a| a.id).expect("Brokerage");
    click_then_release(&mut rt, &format!("networth/portfolio/position-{brok}"));
    assert_eq!((rt.state.networth.account, rt.state.networth.tab), (Some(brok), Tab::Holdings));
    assert_lands(&mut rt, "an account opened from a holding's page");
    click_then_release(&mut rt, "networth/account/back");
    assert_eq!((rt.state.networth.account, rt.state.networth.tab), (None, Tab::Holdings));
    assert_lands(&mut rt, "\u{2039} Holdings back to Holdings");

    // Goal detail page: clicking another tab (or Goals) closes the goal page and lands at once.
    let mut rt = start_with(App::scene(crate::overview::scenes::month_all(), Route::Projections));
    let goal = rt.state.data.goals.first().map(|g| g.id).expect("a goal");
    arrange(&mut rt, move |s, _| {
        s.projections.view = Projections::Goals;
        s.projections.goals.open = Some(goal);
    });
    click_then_release(&mut rt, "projections/view/segment0");
    assert_eq!((rt.state.projections.goals.open, rt.state.projections.view), (None, Projections::Scenarios));
    assert_lands(&mut rt, "Scenarios tab from a goal's page");
    arrange(&mut rt, move |s, _| {
        s.projections.view = Projections::Goals;
        s.projections.goals.open = Some(goal);
    });
    click_then_release(&mut rt, "projections/view/segment3");
    assert_eq!((rt.state.projections.goals.open, rt.state.projections.view), (None, Projections::Goals));
    assert_lands(&mut rt, "Goals tab from a goal's page");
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
    assert!(rt.state.expenses.lower == crate::expenses::Lower::Payees);
    assert_lands(&mut rt, "Payees");
    // A row opens on Return (or a double click), after a click puts the cursor on it.
    click_once(&mut rt, "payee-cedar mortgage");
    rt.key(KeyEvent::from(Key::Enter));
    rt.physical_input(rune::PhysicalInput::Modifiers(Mods::NONE));
    rt.frame(DT);
    assert_eq!(rt.state.expenses.payee.as_deref(), Some("cedar mortgage"), "the payee's bills");
    assert!(rt.state.expenses.lower != crate::expenses::Lower::Payees);
    assert_lands(&mut rt, "a payee's row");
    click_then_release(&mut rt, "expenses/payees/back");
    assert!(rt.state.expenses.lower == crate::expenses::Lower::Payees && rt.state.expenses.payee.is_none());
    assert_lands(&mut rt, "All payees");
    click_once(&mut rt, "payee-metro auto finance");
    rt.key(KeyEvent::from(Key::Enter));
    rt.frame(DT);
    assert_eq!(rt.state.expenses.payee.as_deref(), Some("metro auto finance"));
    assert_lands(&mut rt, "another payee's row");
    click_then_release(&mut rt, "expenses/payee-chip/remove");
    assert!(rt.state.expenses.payee.is_none());
    assert_lands(&mut rt, "the payee's chip removed");
}

#[test]
fn a_person_switches_at_once() {
    let mut rt = start(Route::Pay);
    let second = rt.state.data.pay.people[1].id;
    click_once(&mut rt, &format!("pay/household-{second}"));
    assert_eq!(rt.state.pay.person, Some(second));
    assert_lands(&mut rt, "a person's row in Household take-home");
    let first = rt.state.data.pay.people[0].id;
    click_then_release(&mut rt, &format!("pay/household-{first}"));
    assert_eq!(rt.state.pay.person, Some(first));
    assert_lands(&mut rt, "a Household take-home row, then a key event");
    // The menu used for many or long names: the same switch, chosen with the keyboard.
    let mut rt = start(Route::Pay);
    arrange(&mut rt, |s, _| {
        for name in ["A person with a long name", "Another person with a long name", "A third"] {
            s.edit(|d| { d.add_person(name, crate::model::pay::Frequency::Monthly, crate::model::Money::from_cents(10_000_000), crate::model::demo::today()); });
        }
        s.show_person_at(0);
    });
    assert!(rt.find("pay/people-trigger").is_some(), "the menu, not the segments");
    choose(&mut rt, "pay/people-trigger", "pay/people-option-1");
    assert_eq!(rt.state.pay.person, Some(rt.state.data.pay.people[1].id));
    assert_lands(&mut rt, "a person chosen from the menu");
}

#[test]
fn holdings_groupings_and_the_cost_view_switch_at_once() {
    let mut rt = start_with(App::scene(crate::model::demo_more::held(), Route::NetWorth));
    arrange(&mut rt, |s, _| s.networth.tab = crate::networth::Tab::Holdings);
    // A holding's row, its page's back button.
    let row = rt.elements().into_iter().filter_map(|e| e.key).find(|k| k.starts_with("networth/portfolio/group-")).expect("a holding's row");
    click_then_release(&mut rt, &row);
    assert!(rt.state.networth.portfolio.group.is_some());
    assert_lands(&mut rt, "a holding's page");
    click_then_release(&mut rt, "networth/portfolio/back");
    assert!(rt.state.networth.portfolio.group.is_none());
    assert_lands(&mut rt, "back to Holdings");
    // By kind, then a kind's row and its chip.
    choose(&mut rt, "networth/portfolio/by-trigger", "option1");
    assert_eq!(rt.state.networth.portfolio.by, crate::model::portfolio::By::Kind);
    assert_lands(&mut rt, "By kind");
    let row = rt.elements().into_iter().filter_map(|e| e.key).find(|k| k.starts_with("networth/portfolio/group-")).expect("a kind's row");
    click_then_release(&mut rt, &row);
    assert!(rt.state.networth.portfolio.kind.is_some());
    assert_lands(&mut rt, "a kind's holdings");
    click_then_release(&mut rt, "networth/portfolio/all-kinds");
    assert!(rt.state.networth.portfolio.kind.is_none());
    assert_lands(&mut rt, "All kinds");

    let id = rt.state.data.accounts.iter().find(|a| !a.is_liability() && !a.archived && rt.state.data.holdings_of(a.id).next().is_some()).map(|a| a.id).expect("an account with holdings");
    arrange(&mut rt, move |s, _| s.open_account(id));
    choose(&mut rt, "networth/holdings/view-trigger", "option1");
    assert!(rt.state.networth.cost_view);
    assert_lands(&mut rt, "Cost and gain");
}

#[test]
fn year_by_year_and_another_scenario_switch_at_once() {
    let mut rt = start(Route::Projections);
    click_once(&mut rt, "projections/by-year");
    assert!(rt.state.projections.by_year);
    assert_lands(&mut rt, "Year by year");
    click_then_release(&mut rt, "projections/by-year");
    assert!(!rt.state.projections.by_year);
    assert_lands(&mut rt, "Milestones, then a key event");
    let other = rt.state.data.scenarios.iter().map(|c| c.id).find(|id| rt.state.edited_scenario().map(|e| e.id) != Some(*id)).expect("another scenario");
    click_then_release(&mut rt, &format!("projections/scenario-{other}"));
    assert_eq!(rt.state.edited_scenario().map(|e| e.id), Some(other));
    assert_lands(&mut rt, "another scenario's row");
    // The assumptions' scenario menu: a third scenario, chosen with the keyboard.
    let third = rt.state.data.scenarios.iter().map(|c| c.id).find(|id| *id != other).expect("a third scenario");
    choose(&mut rt, "projections/scenarios-trigger", &format!("projections/scenarios-option-{third}"));
    assert_eq!(rt.state.edited_scenario().map(|e| e.id), Some(third));
    assert_lands(&mut rt, "a scenario chosen from the menu");
}

#[test]
fn a_goal_and_its_back_button_switch_at_once() {
    let mut rt = start_with(App::scene(crate::overview::scenes::month_all(), Route::Projections));
    arrange(&mut rt, |s, _| s.projections.view = crate::projections::View::Goals);
    let id = rt.state.data.goals.first().map(|g| g.id).expect("a goal");
    click_then_release(&mut rt, &format!("projections/goals/goal-{id}"));
    assert_eq!(rt.state.projections.goals.open, Some(id));
    assert_lands(&mut rt, "a goal's page");
    click_then_release(&mut rt, "projections/goal-page/back");
    assert_eq!(rt.state.projections.goals.open, None);
    assert_lands(&mut rt, "back to Goals");
}

#[test]
fn the_backups_page_opens_and_closes_at_once() {
    let mut rt = start(Route::Settings);
    rt.update(|_, tx| tx.scroll_center_in_instant("settings/page", "settings/backups/manage"));
    frames(&mut rt, 30);
    click_then_release(&mut rt, "settings/backups/manage");
    assert!(rt.state.backups.page);
    assert_lands(&mut rt, "the Backups page");
    click_then_release(&mut rt, "backups/back");
    assert!(!rt.state.backups.page);
    assert_lands(&mut rt, "back to Settings");
}

#[test]
fn the_overviews_links_switch_at_once() {
    for key in ["overview/net-worth", "overview/month/goal", "overview/month/budget", "overview/month/cash"] {
        let mut rt = start_with(App::scene(crate::overview::scenes::month_all(), Route::Overview));
        rt.update(move |_, tx| tx.scroll_center_in_instant("overview/page", key));
        frames(&mut rt, 30);
        click_then_release(&mut rt, key);
        assert_ne!(rt.state.route, Route::Overview, "{key} opened its screen");
        assert_lands(&mut rt, key);
    }
}

#[test]
fn the_lock_screen_replaces_the_window_at_once() {
    use crate::books::lock_tests::{launch, with_private};
    use crate::books::vault::{LockAfter, Vault};
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    frames(&mut rt, 30);
    assert!(rt.state.books.locked.is_none());
    assert_eq!(rt.state.unlanded, 0, "opening the book at launch was the store's answer, in the poll");
    // The set time runs out: the poll asks the store to lock the book, and the store's answer
    // shows the lock screen in a later poll, each frame with a key event (a modifier let go)
    // routed before it. The poll lands the switch it applied; no handler made it, so it isn't
    // counted as left unlanded.
    let at = rt.state.security().and_then(|s| s.locks_at(LockAfter::Hours12)).unwrap_or_else(|| panic!("on a timer"));
    vault.set_now(at);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while rt.state.books.locked.is_none() && std::time::Instant::now() < until {
        rt.physical_input(rune::PhysicalInput::Modifiers(Mods::NONE));
        rt.frame(DT);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(rt.state.books.locked.is_some());
    assert_lands(&mut rt, "the lock screen");
}

/// Choosing a period from the menu while a budget's bills are shown ends that drill, which
/// puts back Spending's own lower tab (Payees here): a switch, landed by the menu's handler.
#[test]
fn a_period_chosen_during_a_drill_puts_the_tab_back_at_once() {
    use crate::model::periods::Choice;
    for (how, item) in [("a year", "expenses/period-2025"), ("the last 12 months", "expenses/period-last-12"), ("Choose dates", "expenses/dates/submit")] {
        let mut rt = start(Route::Expenses);
        arrange(&mut rt, |s, _| {
            let gas = s.data.categories.iter().find(|c| c.name == "Gas").map(|c| c.id);
            let today = s.today;
            s.expenses.lower = crate::expenses::Lower::Payees;
            s.start_drill(gas, crate::model::expenses::Period { from: today, to: today });
        });
        assert!(rt.state.expenses.lower != crate::expenses::Lower::Payees && rt.state.expenses.drill.is_some(), "the drill set Payees aside");
        if item == "expenses/dates/submit" {
            arrange(&mut rt, |s, _| s.open_choose_dates());
        } else {
            click_once(&mut rt, "expenses/period-button");
            rt.pointer_move(1.0, 700.0);
            frames(&mut rt, 30);
            rt.state.unlanded = 0;
        }
        click_then_release(&mut rt, item);
        assert!(rt.state.expenses.lower == crate::expenses::Lower::Payees && rt.state.expenses.drill.is_none(), "{how}: Payees is back");
        if item == "expenses/period-2025" {
            assert_eq!(rt.state.expenses.period, Some(Choice::Year(2025)));
        }
        assert_lands(&mut rt, &format!("{how} chosen during a drill"));
    }
}

/// An account deleted from its own page: the page goes with it (the id it was opened with
/// left as it was), and Net worth shows at once.
#[test]
fn deleting_the_account_shown_goes_back_to_net_worth_at_once() {
    let mut rt = start(Route::NetWorth);
    arrange(&mut rt, |s, _| {
        let mut made = None;
        s.edit(|d| made = Some(d.add_account("Never recorded", crate::model::AccountCategory::Cash)));
        if let Some(id) = made {
            s.open_account(id);
            s.networth.delete_account = Some(id);
        }
    });
    assert!(rt.state.networth.account.is_some_and(|id| rt.state.data.account(id).is_some()), "its page is shown");
    click_then_release(&mut rt, "networth/delete-account/confirm");
    assert!(rt.state.networth.account.is_none_or(|id| rt.state.data.account(id).is_none()), "deleted");
    assert_lands(&mut rt, "the account's page gone");
}

/// Deleting an unrecorded account opened from Holdings leaves its stale account id in state;
/// clearing a kind filter afterwards still lands at once, and reclassifying the last holding's
/// account off Holdings (when no snapshots exist) does not count as an unlanded switch.
#[test]
fn holding_kind_switches_land_after_unrecorded_account_delete_and_ignore_off_screen_clears() {
    use crate::model::holdings::{HoldingInput, Quantity};
    use crate::model::portfolio::KindKey;
    use crate::model::{AccountCategory, Money};

    // Path A: delete an unrecorded asset account opened from Holdings, then click All kinds.
    let mut rt = start_with(App::scene(crate::model::demo_more::held(), Route::NetWorth));
    arrange(&mut rt, |s, _| {
        let mut temp = None;
        s.edit(|d| {
            let id = d.add_account("Temp account", AccountCategory::Investment);
            d.add_holding(id, HoldingInput { ticker: "QQQ".into(), quantity: Quantity::parse("1").unwrap(), value: Money::from_units(500), ..Default::default() });
            temp = Some(id);
        });
        s.networth.tab = crate::networth::Tab::Holdings;
        s.networth.portfolio.kind = Some(KindKey::Ticker);
        if let Some(id) = temp {
            s.open_account(id);
            s.networth.delete_account = Some(id);
        }
    });
    click_then_release(&mut rt, "networth/delete-account/confirm");
    assert_lands(&mut rt, "deleting an unrecorded account from Holdings");
    assert!(rt.state.networth.account.is_some(), "stale account id stays in state");
    click_then_release(&mut rt, "networth/portfolio/all-kinds");
    assert_eq!(rt.state.networth.portfolio.kind, None);
    assert_lands(&mut rt, "All kinds after deleting an unrecorded account");

    // Path B: no snapshots (Holdings hidden), reclassify the last holding's account to a debt.
    let mut d = crate::model::Data::new_file();
    let acc = d.add_account("Brokerage", AccountCategory::Investment);
    d.add_holding(acc, HoldingInput { ticker: "VTI".into(), quantity: Quantity::parse("10").unwrap(), value: Money::from_units(3_000), ..Default::default() });
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = crate::networth::Tab::Holdings;
    app.networth.portfolio.kind = Some(KindKey::Ticker);
    let mut rt = start_with(app);
    arrange(&mut rt, move |s, _| {
        s.open_edit_account(acc);
        if let Some(f) = &mut s.networth.edit {
            f.category = AccountCategory::Loan;
        }
    });
    click_then_release(&mut rt, "networth/edit/submit");
    assert_eq!(rt.state.networth.portfolio.kind, None);
    assert_eq!(rt.state.unlanded, 0, "off-screen kind clear must not trigger an unlanded switch");
    assert!(!still_moving(&mut rt).is_empty(), "the edit dialog keeps its normal closing motion");
}

/// Undoing a price refresh that removes the last snapshot, or adding an account with a starting
/// balance that creates the first snapshot while Holdings has an active kind filter, lands at once.
#[test]
fn undo_refresh_and_add_account_land_when_toggling_filtered_holdings_snapshot_visibility() {
    use crate::model::portfolio::KindKey;
    let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == "networth-refreshed").expect("networth-refreshed scene");
    let mut app = App::scene(crate::model::Data::new_file(), Route::NetWorth);
    setup(&mut app);
    // Keep only the refreshed snapshot (and make undo remove it cleanly).
    let refreshed = app.data.snapshots.last().cloned().expect("refreshed snapshot");
    let undo_ids: Vec<_> = app.data.snapshots.iter().filter(|s| s.id != refreshed.id).map(|s| s.id).collect();
    for id in undo_ids {
        app.data.delete_snapshot(id);
    }
    app.networth.tab = crate::networth::Tab::Holdings;
    app.networth.portfolio.kind = Some(KindKey::Ticker);
    let mut rt = start_with(app);
    // Step 1: Undo removes the last snapshot while filtered Holdings is shown.
    click_then_release(&mut rt, "prices/banner/undo");
    assert!(rt.state.data.snapshots.is_empty(), "undo removed the last snapshot");
    assert_lands(&mut rt, "Undo removing the last snapshot on filtered Holdings");

    // Step 2: Add account with an opening balance restores the first snapshot.
    arrange(&mut rt, |s, _| {
        s.open_add_account();
        if let Some(f) = &mut s.networth.add {
            f.name.set_text("Reserve Cash");
            f.balance.set_text("1000");
        }
    });
    click_then_release(&mut rt, "networth/add/submit");
    assert_eq!(rt.state.data.snapshots.len(), 1);
    assert_lands(&mut rt, "Add account restoring the first snapshot on filtered Holdings");

    // Step 3: Add another with an opening balance from a zero-snapshot state also lands.
    arrange(&mut rt, |s, _| {
        s.data.snapshots.clear();
        s.open_add_account();
        if let Some(f) = &mut s.networth.add {
            f.name.set_text("Second Cash");
            f.balance.set_text("500");
        }
    });
    click_then_release(&mut rt, "networth/add/secondary");
    assert_eq!(rt.state.data.snapshots.len(), 1);
    assert_lands(&mut rt, "Add another restoring the first snapshot on filtered Holdings");
}

/// The first of two people deleted while Pay shows them without one chosen: the page shows
/// the other person at once.
#[test]
fn deleting_the_person_shown_shows_the_other_at_once() {
    let mut rt = start(Route::Pay);
    assert_eq!(rt.state.pay.person, None, "the first person, shown without being chosen");
    let first = rt.state.data.pay.people[0].id;
    arrange(&mut rt, move |s, _| s.pay.delete_person = Some(first));
    click_then_release(&mut rt, "pay/delete-person/confirm");
    assert!(rt.state.data.person(first).is_none());
    assert_lands(&mut rt, "the other person shown");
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



/// Renaming the scenario shown while none has been chosen (the Expected one) switches nothing:
/// what is shown is the same scenario before and after, so the commit that closes its dialog is
/// not made instant.
#[test]
fn renaming_the_scenario_shown_by_default_is_no_switch() {
    let mut rt = start(Route::Projections);
    assert!(rt.state.projections.selected.is_none(), "no scenario chosen yet");
    let shown = rt.state.edited_scenario().map(|s| s.id).expect("the Expected scenario shows");
    arrange(&mut rt, |s, _| s.open_rename_scenario());
    let before = rt.state.shown.clone();
    crate::testutil::type_text(&mut rt, " plan");
    rt.key(KeyEvent::from(Key::Enter));
    rt.frame(DT);
    assert!(rt.state.projections.name_form.is_none(), "renamed");
    assert_eq!(rt.state.projections.selected, Some(shown), "the same scenario, now chosen by id");
    assert_eq!(rt.state.shown, before, "nothing shown changed");
    assert_eq!(rt.state.unlanded, 0);
}

/// Cash flow's new tabs (Schedules, Next 12 months), View schedules, Open Pay, Schedule in
/// Cash flow…, Review income / Done, month drill ↔ Next 12 months, and Projections > all land
/// at once with `unlanded == 0`.
#[test]
fn cash_flow_schedules_and_next_12_months_switch_at_once() {
    use crate::cashflow::View;
    use crate::model::schedules::{Cadence, ScheduleInput};

    let today = crate::model::demo::today();
    let mut d = crate::model::household::household();
    let (_, out) = d.create_income_schedule(
        ScheduleInput {
            source: "Alex".into(),
            amount: crate::model::Money::from_cents(268_667),
            cadence: Cadence::EveryTwoWeeks,
            first_date: today,
            end_date: None,
            pay_link: None,
        },
        today,
        false,
        false,
    );
    let mut app = App::scene(d, Route::CashFlow);
    app.record_due_outcome(&out.recorded, false, Vec::new());
    let mut rt = start_with(app);

    // 4-tab fixed row switches.
    for (seg, expected, label) in [
        ("cashflow/view/segment1", View::Income, "Income tab"),
        ("cashflow/view/segment2", View::Schedules, "Schedules tab"),
        ("cashflow/view/segment4", View::Next12Months, "Next 12 months tab"),
        ("cashflow/view/segment0", View::Months, "By month tab"),
    ] {
        click_then_release(&mut rt, seg);
        assert_eq!(rt.state.cashflow.view, expected);
        assert_lands(&mut rt, label);
    }

    // Quiet notice Review income -> Income review batch -> Done.
    click_then_release(&mut rt, "cashflow/recorded/review");
    assert!(rt.state.cashflow.review_batch.is_some());
    assert_eq!(rt.state.cashflow.view, View::Income);
    assert_lands(&mut rt, "Review income");
    click_then_release(&mut rt, "cashflow/review/done");
    assert!(rt.state.cashflow.review_batch.is_none());
    assert_lands(&mut rt, "Review Done");

    // Next 12 months -> View schedules -> Open Pay -> Schedule in Cash flow -> Cancel back to Pay.
    click_then_release(&mut rt, "cashflow/view/segment4");
    assert_lands(&mut rt, "Next 12 months");
    click_then_release(&mut rt, "cashflow/ahead/view-schedules");
    assert_eq!(rt.state.cashflow.view, View::Schedules);
    assert_lands(&mut rt, "View schedules");
    click_then_release(&mut rt, "cashflow/schedules/open-pay");
    assert_eq!(rt.state.route, Route::Pay);
    assert_lands(&mut rt, "Open Pay");
    let pid = rt.state.data.pay.people[0].id;
    click_then_release(&mut rt, &format!("pay/schedule-income/{pid}"));
    assert_eq!(rt.state.route, Route::CashFlow);
    assert_eq!(rt.state.cashflow.view, View::Schedules);
    assert_lands(&mut rt, "Schedule in Cash flow");
    click_then_release(&mut rt, "cashflow/schedule/cancel");
    assert_eq!(rt.state.route, Route::Pay);
    assert_lands(&mut rt, "Cancel back to Pay");

    // Next 12 months month row drill -> < Next 12 months -> Projections >.
    arrange(&mut rt, |s, _| {
        s.route = Route::CashFlow;
        s.cashflow.view = View::Next12Months;
    });
    click_then_release(&mut rt, "cashflow/ahead/month-2026-12-01");
    assert_eq!(rt.state.cashflow.view, View::Schedules);
    assert!(rt.state.cashflow.schedules_drill.is_some());
    assert_lands(&mut rt, "Month drill into Schedules");
    click_then_release(&mut rt, "cashflow/upcoming/back-ahead");
    assert_eq!(rt.state.cashflow.view, View::Next12Months);
    assert!(rt.state.cashflow.schedules_drill.is_none());
    assert_lands(&mut rt, "< Next 12 months");
    // Activate Projections > via keyboard (the pointer on the bottom-right link would land
    // directly over an account row's hover_group on Projections).
    rt.pointer_move(0.0, 0.0);
    frames(&mut rt, 30);
    rt.update(|_, tx| tx.focus("cashflow/ahead/projections", true));
    frames(&mut rt, 2);
    rt.key(KeyEvent::from(Key::Enter));
    rt.physical_input(rune::PhysicalInput::Modifiers(Mods::NONE));
    rt.frame(DT);
    assert_eq!(rt.state.route, Route::Projections);
    assert_lands(&mut rt, "Projections link from Next 12 months");
}

#[test]
fn net_worth_overview_drills_and_review_switch_at_once() {
    use crate::networth::{OverviewPage, Tab};
    use crate::model::tiers::{AssetClass, Tier};
    let mut rt = start_with(App::scene(crate::networth::scenes_overview::home_split(), Route::NetWorth));
    assert_eq!(rt.state.networth.tab, Tab::Overview);

    click_then_release(&mut rt, "networth/overview/liquid");
    assert_eq!(rt.state.networth.overview_page, Some(OverviewPage::Tier(Tier::Liquid)));
    assert_lands(&mut rt, "Liquid net worth detail");

    click_then_release(&mut rt, "networth/overview/review");
    assert_eq!(rt.state.networth.overview_page, Some(OverviewPage::Review));
    assert_lands(&mut rt, "Review accounts from Liquid detail");

    click_then_release(&mut rt, "networth/overview/back");
    assert_eq!(rt.state.networth.overview_page, None);
    assert_lands(&mut rt, "Back to Net worth overview");

    click_then_release(&mut rt, "networth/overview/total");
    assert_eq!(rt.state.networth.overview_page, Some(OverviewPage::Tier(Tier::Total)));
    assert_lands(&mut rt, "Total net worth headline button");

    click_then_release(&mut rt, "networth/tabs/segment1");
    assert_eq!((rt.state.networth.tab, rt.state.networth.overview_page), (Tab::Accounts, None));
    assert_lands(&mut rt, "Accounts tab from Total detail");

    click_then_release(&mut rt, "networth/tabs/segment0");
    assert_eq!(rt.state.networth.tab, Tab::Overview);
    assert_lands(&mut rt, "Overview tab");

    rt.update(|_, tx| tx.scroll_center_in_instant("networth/page", "networth/overview/class-commodities"));
    frames(&mut rt, 30);
    rt.state.unlanded = 0;
    click_then_release(&mut rt, "networth/overview/class-commodities");
    assert_eq!(rt.state.networth.overview_page, Some(OverviewPage::Class(AssetClass::Commodities)));
    assert_lands(&mut rt, "Commodities class detail");

    click_then_release(&mut rt, "networth/overview/back");
    assert_eq!(rt.state.networth.overview_page, None);
    assert_lands(&mut rt, "Back from Commodities class detail");
}

/// Go to: every place lands in the next frame, the palette gone with it, by Return and by a
/// click, with a key let go in the same frame.
#[test]
fn go_to_lands_at_once() {
    let mut rt = start_with(App::scene(household::with_goals(crate::model::demo_more::held()), Route::Overview));
    for (i, place) in crate::goto::PLACES.iter().enumerate() {
        arrange(&mut rt, move |s, _| {
            s.open_go_to();
            s.goto.at = i;
        });
        rt.key(KeyEvent::from(Key::Enter));
        rt.physical_input(rune::PhysicalInput::Modifiers(Mods::NONE));
        rt.frame(DT);
        assert!(!rt.state.goto.open, "{}", place.id);
        assert_lands(&mut rt, place.id);
    }
    arrange(&mut rt, |s, _| s.open_go_to());
    click_then_release(&mut rt, "goto/place-networth-holdings");
    assert_eq!((rt.state.route, rt.state.networth.tab), (Route::NetWorth, crate::networth::Tab::Holdings));
    assert_lands(&mut rt, "a click in Go to");
}

/// Escape goes back at once, from a page, a drill and a filter alike.
#[test]
fn escape_lands_at_once() {
    let held = || App::scene(household::with_goals(crate::model::demo_more::held()), Route::NetWorth);
    let mut rt = start_with(held());
    type Setup = fn(&mut App, &mut rune::Tx);
    let steps: [(&str, Setup); 6] = [
        ("an account", |s, _| s.networth.account = s.data.accounts.iter().find(|a| a.name == "Brokerage").map(|a| a.id)),
        ("a tier", |s, _| s.networth.overview_page = Some(crate::networth::OverviewPage::Tier(crate::model::tiers::Tier::Liquid))),
        ("a goal", |s, _| {
            s.navigate(Route::Projections);
            s.set_projections_view(crate::projections::View::Goals);
            s.projections.goals.open = s.data.goals.first().map(|g| g.id);
        }),
        ("Backups", |s, tx| s.open_backups(false, tx)),
        ("a budget's bills", |s, _| {
            s.navigate(Route::Expenses);
            let c = s.data.categories.first().map(|c| c.id);
            let span = s.data.window(crate::model::periods::Choice::Last12, s.today).full;
            s.start_drill(c, span);
        }),
        ("a category", |s, _| {
            s.navigate(Route::Expenses);
            s.expenses.category = s.data.bills.last().map(|b| b.category);
        }),
    ];
    for (what, setup) in steps {
        arrange(&mut rt, setup);
        assert!(rt.state.back_step().is_some(), "{what}");
        rt.key(KeyEvent::from(Key::Escape));
        rt.physical_input(rune::PhysicalInput::Modifiers(Mods::NONE));
        rt.frame(DT);
        assert!(rt.state.back_step().is_none(), "{what}");
        assert_lands(&mut rt, what);
    }
}
