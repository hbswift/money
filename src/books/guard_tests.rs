//! A newer Money's book on screen: nothing in it can appear to change (`ui::edits`).

use rune::{Key, KeyEvent, Mods};

use crate::app::{App, Route};
use crate::model::{AccountCategory, BookColor, LEVEL, demo_more};
use crate::testutil::{frames, has_state, node, runtime, shows_text};

/// The demo couple's Pay page (a section's "Add bonus" on the page itself), saved by a newer
/// Money.
fn newer(route: Route) -> App {
    let mut d = demo_more::paid();
    d.level = LEVEL + 1;
    App::scene(d, route)
}

#[test]
fn page_buttons_and_dialogs_are_off_and_say_why() {
    let mut rt = runtime(newer(Route::Pay));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let add = node(&tree, "pay/bonuses/add").unwrap_or_else(|| panic!("no Add bonus: {tree}"));
    assert!(has_state(add, "disabled"), "{add}");
    // The toolbar's actions are gone.
    assert!(node(&tree, "pay/add-line").is_none());
    // A dialog reached anyway (a row's edit) can't be submitted, and says why.
    rt.update(|s, _| s.open_add_bonus());
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, crate::ui::edits::WHY), "{tree}");
    let submit = node(&tree, "pay/bonus-form/submit").unwrap_or_else(|| panic!("no submit: {tree}"));
    assert!(has_state(submit, "disabled"), "{submit}");
}

#[test]
fn settings_choices_that_change_the_book_are_off() {
    let mut rt = runtime(newer(Route::Settings));
    frames(&mut rt, 2);
    let colour = rt.state.data.settings.color;
    rt.click("settings/color/violet");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.settings.color, colour);
    let tree = rt.accessibility_json();
    let violet = node(&tree, "settings/color/violet").unwrap_or_else(|| panic!("no swatch: {tree}"));
    assert!(has_state(violet, "disabled"), "{violet}");
    assert!(rt.state.data.settings.color != BookColor::Violet || colour == BookColor::Violet);
}

#[test]
fn menu_commands_and_shortcuts_open_no_form_and_edits_change_nothing() {
    let mut rt = runtime(newer(Route::Overview));
    frames(&mut rt, 2);
    let bills = rt.state.data.bills.len();
    // ⌘N (Add Bill…) and ⇧⌘N (Add Account…): the screen, no form.
    rt.key(KeyEvent { key: Key::Command('n'), mods: Mods::CMD });
    frames(&mut rt, 2);
    assert_eq!(rt.state.route, Route::Expenses);
    assert!(rt.state.expenses.form.is_none());
    rt.update(crate::menu::add_account);
    frames(&mut rt, 2);
    assert!(rt.state.networth.add.is_none());
    // The backstop: an edit made anyway changes nothing that is shown.
    let accounts = rt.state.data.accounts.len();
    rt.update(|s, _| {
        s.edit(|d| d.add_account("Nope", AccountCategory::Cash));
    });
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.accounts.len(), accounts);
    assert_eq!(rt.state.data.bills.len(), bills);
    assert!(!rt.state.is_dirty());
}

/// The designed household (reminders due, linked loans, receipts), saved by a newer Money.
fn newer_home(route: Route) -> App {
    let mut d = crate::model::household::household();
    d.level = LEVEL + 1;
    App::scene(d, route)
}

/// A window tall enough to show a whole page.
fn tall(app: App) -> rune::Runtime<App> {
    let mut rt = crate::rune_app().init(move || app).headless_runtime((1180.0, 2600.0), rune::Env::new(false, 1.0));
    rt.set_strict_keys(true);
    frames(&mut rt, 3);
    rt
}

fn off(tree: &rune::rune_json::Value, key: &str) -> bool {
    let n = node(tree, key).unwrap_or_else(|| panic!("no {key}: {tree}"));
    has_state(n, "disabled")
}

/// The input inside a field (the kit keys every editor `input`).
fn input_off(tree: &rune::rune_json::Value, key: &str) -> bool {
    let n = node(tree, key).unwrap_or_else(|| panic!("no {key}: {tree}"));
    has_state(node(n, "input").unwrap_or(n), "disabled")
}

#[test]
fn whatever_would_change_the_book_is_off_wherever_it_is_built() {
    let mut app = newer_home(Route::Expenses);
    app.set_expenses_view(crate::expenses::View::Recurring);
    let mut rt = tall(app);
    let tree = rt.accessibility_json();
    // A reminder's actions (Skip once, Use existing or Review, Log bill).
    assert!(off(&tree, "expenses/due/skip"));
    assert!(off(&tree, "expenses/due/log"));
    assert!(node(&tree, "expenses/due/review").or_else(|| node(&tree, "expenses/due/existing")).is_some_and(|n| has_state(n, "disabled")), "{tree}");
    // A selected bill's Edit and Delete, which used to come back on with the selection.
    rt.update(|s, _| s.set_expenses_view(crate::expenses::View::Spending));
    frames(&mut rt, 3);
    let newest = rt.state.data.bills.iter().max_by_key(|b| (b.date, b.id)).map(|b| b.id).unwrap_or_else(|| panic!("no bills"));
    rt.click(&format!("bill-{newest}"));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(off(&tree, "expenses/bills/edit"));
    assert!(off(&tree, "expenses/bills/delete"));
    // Export CSV says why it's off (B7).
    assert!(off(&tree, "expenses/export-csv"));
    assert!(shows_text(&tree, crate::csv::NEWER), "{tree}");
    // The dialogs the screens share (the bill form from Net worth, Link a bill from Saved vs
    // grew): built off like the screens' own.
    rt.update(|s, _| {
        s.navigate(Route::NetWorth);
        s.open_edit_bill(newest);
    });
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(off(&tree, "expenses/bill/submit"));
    assert!(shows_text(&tree, crate::ui::edits::WHY), "{tree}");
    rt.update(|s, _| s.expenses.form = None);
    frames(&mut rt, 2);
    let debt = rt.state.data.accounts.iter().find(|a| a.is_liability() && !a.archived).map(|a| a.id).unwrap_or_else(|| panic!("no debt"));
    rt.update(|s, _| s.open_link_bill(debt, s.today.first_of_month()));
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(off(&tree, "cashflow/link/submit"), "{tree}");
    assert!(!rt.state.is_dirty());
}

#[test]
fn what_only_looks_filters_or_goes_elsewhere_stays_on() {
    let mut rt = tall(newer_home(Route::Expenses));
    // Choose dates: both fields and Show spending.
    rt.update(|s, _| s.open_choose_dates());
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(!off(&tree, "expenses/dates/submit"), "{tree}");
    assert!(!shows_text(&tree, crate::ui::edits::WHY), "{tree}");
    rt.click("expenses/dates/submit");
    frames(&mut rt, 2);
    assert!(rt.state.expenses.dates.is_none());
    // A month's detail on Cash flow: Done closes it; Add income isn't offered.
    rt.update(|s, _| {
        s.navigate(Route::CashFlow);
        s.cashflow.month = Some(s.today.first_of_month());
    });
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(!off(&tree, "cashflow/month/submit"), "{tree}");
    assert!(!shows_text(&tree, "Add income"), "{tree}");
    rt.click("cashflow/month/submit");
    frames(&mut rt, 2);
    assert!(rt.state.cashflow.month.is_none());
    // Goals' what-if target can be typed in.
    rt.update(|s, _| {
        s.navigate(Route::Projections);
        s.projections.view = crate::projections::View::Goals;
    });
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(!input_off(&tree, "projections/goals/target"), "{tree}");
    // New book makes another book.
    rt.update(|s, _| s.navigate(Route::Settings));
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(!off(&tree, "settings/new-book"), "{tree}");
    assert!(!rt.state.is_dirty());
}

/// Gemini round 2, 6: Cash flow's empty "Add bill" is off in a newer Money's book, and the
/// Overview's "Review {month}…" (which only looks) is on.
#[test]
fn cash_flows_empty_add_bill_is_off_and_the_overviews_review_is_on() {
    let mut d = crate::model::Data::new_file();
    d.level = LEVEL + 1;
    let mut rt = runtime(App::scene(d, Route::CashFlow));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let add = node(&tree, "cashflow/blank-bill").unwrap_or_else(|| panic!("no Add bill: {tree}"));
    assert!(has_state(add, "disabled"), "{add}");
    let mut d = crate::model::household::missing_november_loans();
    d.level = LEVEL + 1;
    let mut rt = runtime(App::scene(d, Route::Overview));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let review = node(&tree, "overview/month/gaps-action").unwrap_or_else(|| panic!("no Review: {tree}"));
    assert!(!has_state(review, "disabled"), "{review}");
}

/// Gemini round 3, 4: Review loans only looks, so it opens in a newer Money's book; the
/// actions in it are off.
#[test]
fn review_loans_opens_in_a_newer_book_with_its_actions_off() {
    let mut d = crate::model::household::unlinked_student_loan();
    let auto = d.accounts.iter().find(|a| a.name == "Auto Loan").map(|a| a.id).unwrap_or_else(|| panic!("auto"));
    for b in &mut d.bills { if b.debt == Some(auto) { b.debt = None; } }
    for r in &mut d.reminders { if r.debt == Some(auto) { r.debt = None; } }
    d.level = LEVEL + 1;
    let mut rt = runtime(App::scene(d, Route::CashFlow));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(!off(&tree, "cashflow/review-loans"), "{tree}");
    rt.click("cashflow/review-loans");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Loans without linked bills"), "{tree}");
    assert!(off(&tree, &format!("cashflow/review-loans/{auto}/link")), "{tree}");
    assert!(off(&tree, &format!("cashflow/review-loans/{auto}/log")), "{tree}");
    assert!(!off(&tree, "cashflow/review-loans/submit"), "Done stays on");
}

/// Round 4's follow-up: a month's detail in a newer Money's book has no Add income, so its
/// Done draws no Return hint (↩) either; in an ordinary book it has both.
#[test]
fn a_read_only_months_detail_draws_no_return_hint() {
    let width = |app: App| {
        let mut rt = tall(app);
        rt.update(|s, _| s.cashflow.month = Some(s.today.first_of_month()));
        frames(&mut rt, 3);
        rt.presented("cashflow/month/submit").map(|r| r.0[2]).unwrap_or_else(|| panic!("no Done"))
    };
    let ordinary = width(App::scene(crate::model::household::household(), Route::CashFlow));
    let newer = width(newer_home(Route::CashFlow));
    assert!(newer + 10.0 < ordinary, "Done is {newer} wide in a newer book, {ordinary} with its ↩");
}

#[test]
fn view_tabs_and_horizon_stay_usable_in_a_newer_book() {
    let mut rt = tall(newer_home(Route::NetWorth));
    rt.click("networth/tabs/segment2");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.tab, crate::networth::Tab::Snapshots);
    rt.click("networth/tabs/segment4");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.tab, crate::networth::Tab::Holdings);

    rt.update(|s, _| s.navigate(Route::Expenses));
    frames(&mut rt, 2);
    rt.click("expenses/view/segment1");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.view, crate::expenses::View::Budgets);

    rt.update(|s, _| s.navigate(Route::CashFlow));
    frames(&mut rt, 2);
    rt.click("cashflow/view/segment1");
    frames(&mut rt, 2);
    assert_eq!(rt.state.cashflow.view, crate::cashflow::View::Income);
    rt.click("cashflow/view/segment2");
    frames(&mut rt, 2);
    assert_eq!(rt.state.cashflow.view, crate::cashflow::View::Schedules);
    rt.click("cashflow/view/segment3");
    frames(&mut rt, 2);
    assert_eq!(rt.state.cashflow.view, crate::cashflow::View::Calendar);
    rt.click("cashflow/view/segment4");
    frames(&mut rt, 2);
    assert_eq!(rt.state.cashflow.view, crate::cashflow::View::Next12Months);

    rt.update(|s, _| s.navigate(Route::Projections));
    frames(&mut rt, 2);
    rt.click("projections/view/segment2");
    frames(&mut rt, 2);
    assert_eq!(rt.state.projections.view, crate::projections::View::Goals);
    rt.click("projections/horizon-presets/segment3");
    frames(&mut rt, 2);
    assert_eq!(rt.state.projections.horizon, 20);
    assert!(!rt.state.is_dirty());
}
