//! Escape goes back: one thing a press, narrowest first, through real keys and clicks; a menu,
//! a popover, a dialog or a field being edited keeps its own Escape.

use rune::{Key, KeyEvent, Mods, PhysicalInput, Runtime, TextEdit};

use super::Step;
use crate::app::{App, Route};
use crate::expenses::View as Expenses;
use crate::model::expenses::{Period, Scope};
use crate::model::household::{household, with_goals};
use crate::model::{Data, Date, demo, demo_more, payees};
use crate::networth::{OverviewPage, Tab};
use crate::testutil::{DT, boxed_runtime, focused_key, frames, press, type_text};

fn start(app: App) -> Box<Runtime<App>> {
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 10);
    rt
}

/// One press, with a modifier let go in the same frame (Rune commits the handler's change
/// before the poll could land it).
fn esc(rt: &mut Runtime<App>) {
    // (Setting a test up may have left a switch to the poll.)
    let before = rt.state.unlanded;
    rt.key(KeyEvent::from(Key::Escape));
    rt.physical_input(PhysicalInput::Modifiers(Mods::NONE));
    rt.frame(DT);
    assert_eq!(rt.state.unlanded, before, "Escape lands its own switch");
}

/// Presses Escape once for each of `steps`, each undoing that one thing and nothing after it,
/// then once more for nothing.
fn undoes(rt: &mut Runtime<App>, steps: &[Step]) {
    for (i, step) in steps.iter().enumerate() {
        assert_eq!(rt.state.back_step(), Some(*step), "press {}", i + 1);
        esc(rt);
        frames(rt, 3);
    }
    let shown = (rt.state.route, rt.state.expenses.view, rt.state.networth.tab, rt.state.cashflow.view);
    assert_eq!(rt.state.back_step(), None);
    esc(rt);
    assert_eq!(shown, (rt.state.route, rt.state.expenses.view, rt.state.networth.tab, rt.state.cashflow.view), "nothing left to undo");
}

fn day(m: u32, d: u32) -> Date {
    Date::new(2026, m, d).unwrap_or_else(|| panic!("date"))
}

fn category(d: &Data, name: &str) -> crate::model::CategoryId {
    d.categories.iter().find(|c| c.name == name).map(|c| c.id).unwrap_or_else(|| panic!("{name}"))
}

fn account(d: &Data, name: &str) -> crate::model::AccountId {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("{name}"))
}

/// Spending with every filter of the bill list on.
fn narrowed() -> App {
    let mut s = App::scene(demo_more::tagged(), Route::Expenses);
    let bill = s.data.bills.iter().rfind(|b| !b.tags.is_empty() && b.date <= s.today && !b.payee.is_empty()).cloned().unwrap_or_else(|| panic!("a tagged bill"));
    s.expenses.tags.toggle(&bill.tags[0]);
    s.expenses.category = Some(bill.category);
    s.expenses.payee = Some(payees::key(&bill.payee));
    s.expenses.search = TextEdit::new(&bill.payee);
    s
}

#[test]
fn spendings_filters_go_one_a_press_narrowest_first() {
    let mut app = narrowed();
    app.expenses.period = Some(crate::model::periods::Choice::Last12);
    app.expenses.scope = Scope::All;
    let mut rt = start(app);
    undoes(&mut rt, &[Step::BillSearch, Step::Payee, Step::Category, Step::Tags]);
    let ui = &rt.state.expenses;
    assert!(ui.search.text.is_empty() && ui.payee.is_none() && ui.category.is_none() && !ui.tags.is_active());
    assert_eq!(ui.period, Some(crate::model::periods::Choice::Last12), "the period is not a filter Escape undoes");
}

#[test]
fn only_the_filters_the_tab_shows_are_undone() {
    // Payees shows its own search and the category; the bill search and the payee wait.
    let mut app = narrowed();
    app.expenses.payee_search = TextEdit::new("a");
    app.set_lower_tab(2);
    let mut rt = start(app);
    undoes(&mut rt, &[Step::PayeeSearch, Step::Category, Step::Tags]);
    assert!(rt.state.expenses.lower == crate::expenses::Lower::Payees, "still on Payees");
    assert!(!rt.state.expenses.search.text.is_empty() && rt.state.expenses.payee.is_some());
    // Month by category has the tags alone.
    let mut app = narrowed();
    app.set_lower_tab(1);
    let mut rt = start(app);
    undoes(&mut rt, &[Step::Tags]);
    assert!(rt.state.expenses.lower == crate::expenses::Lower::Grid);
}

#[test]
fn utilities_only_and_the_tab_are_left_alone() {
    let mut app = App::scene(household(), Route::Expenses);
    app.set_expense_scope(Scope::Utilities);
    app.set_lower_tab(1);
    let mut rt = start(app);
    undoes(&mut rt, &[]);
    assert_eq!(rt.state.expenses.scope, Scope::Utilities);
    assert!(rt.state.expenses.lower == crate::expenses::Lower::Grid);
}

#[test]
fn a_budgets_bills_go_back_to_budgets_and_put_spending_back() {
    let mut app = App::scene(household(), Route::Expenses);
    let gas = category(&app.data, "Gas");
    app.expenses.search = TextEdit::new("Costco");
    app.set_expense_scope(Scope::Utilities);
    app.start_drill(Some(gas), Period { from: day(11, 1), to: day(11, 20) });
    let mut rt = start(app);
    // Something searched for in the drill goes first; the budget's own category is the drill's.
    rt.update(|s, _| s.expenses.search = TextEdit::new("Northern"));
    frames(&mut rt, 2);
    assert_eq!(rt.state.back_step(), Some(Step::BillSearch));
    esc(&mut rt);
    assert_eq!(rt.state.expenses.category, Some(gas));
    assert_eq!(rt.state.back_step(), Some(Step::SpendingDrill));
    esc(&mut rt);
    let ui = &rt.state.expenses;
    assert_eq!(ui.view, Expenses::Budgets, "as Back to budgets does");
    assert!(ui.drill.is_none() && ui.category.is_none());
    assert_eq!((ui.search.text.as_str(), ui.scope), ("Costco", Scope::Utilities), "what the drill set aside is back");
    undoes(&mut rt, &[]);
}

#[test]
fn a_cash_flow_months_bills_put_spending_back_and_stay_on_it() {
    let mut app = App::scene(household(), Route::CashFlow);
    let mut tx = rune::Tx::default();
    app.show_bills_for(Period { from: day(11, 1), to: day(11, 20) }, true, &mut tx);
    let mut rt = start(app);
    assert!(rt.state.expenses.linked_only);
    undoes(&mut rt, &[Step::SpendingDrill]);
    let ui = &rt.state.expenses;
    assert_eq!((rt.state.route, ui.view), (Route::Expenses, Expenses::Spending));
    assert!(ui.drill.is_none() && !ui.linked_only, "the drill's own chip went with it");
}

#[test]
fn cash_flows_income_source_then_its_dates() {
    let mut app = App::scene(household(), Route::CashFlow);
    app.cashflow.source = Some(payees::key("Sam"));
    app.show_receipts_for(Period { from: day(11, 1), to: day(11, 20) });
    let source = app.data.receipts.iter().rfind(|r| r.date >= day(11, 1)).map(|r| payees::key(r.source_label()));
    app.cashflow.source = source;
    let mut rt = start(app);
    assert_eq!(rt.state.back_step(), Some(Step::IncomeSource));
    esc(&mut rt);
    assert!(rt.state.cashflow.source.is_none());
    assert_eq!(rt.state.back_step(), Some(Step::IncomeDrill));
    esc(&mut rt);
    assert!(rt.state.cashflow.drill.is_none());
    assert_eq!(rt.state.cashflow.source, Some(payees::key("Sam")), "the source set aside is back");
    undoes(&mut rt, &[Step::IncomeSource]);
    assert_eq!(rt.state.cashflow.view, crate::cashflow::View::Income);
}

#[test]
fn a_month_from_next_12_months_goes_back_there() {
    let scene = |name: &str| {
        let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("{name}"));
        let mut app = App::scene(Data::new_file(), Route::Overview);
        setup(&mut app);
        app
    };
    let mut rt = start(scene("cashflow-schedules-december"));
    undoes(&mut rt, &[Step::ScheduleDrill]);
    assert_eq!(rt.state.cashflow.view, crate::cashflow::View::Next12Months);
    // Chosen on Schedules itself: the source, then the month, and it stays there.
    let mut rt = start(scene("cashflow-schedules"));
    rt.update(|s, _| {
        s.cashflow.schedules_month = Some(day(12, 1));
        s.cashflow.schedules_source = Some("sam".into());
    });
    frames(&mut rt, 2);
    undoes(&mut rt, &[Step::ScheduleSource, Step::ScheduleMonth]);
    assert_eq!(rt.state.cashflow.view, crate::cashflow::View::Schedules);
    // The just recorded payments.
    let mut rt = start(scene("cashflow-income-review"));
    undoes(&mut rt, &[Step::RecordedReview]);
}

#[test]
fn recurring_bills_status_and_payee_search() {
    let mut app = App::scene(household(), Route::Expenses);
    app.set_expenses_view(Expenses::Recurring);
    app.expenses.reminder_filter = crate::expenses::recurring::Filter::Paused;
    undoes(&mut start(app), &[Step::ReminderStatus]);
    let mut d = household();
    d.reminders.clear();
    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_view(Expenses::Recurring);
    app.expenses.suggest_search = TextEdit::new("water");
    let mut rt = start(app);
    undoes(&mut rt, &[Step::ReminderSearch]);
    assert!(rt.state.expenses.suggest_search.text.is_empty());
}

/// A filter that isn't on screen isn't undone: Schedules with every schedule ended has none, and
/// Recurring bills has no payee search in a book with no bills.
#[test]
fn a_filter_the_page_does_not_show_is_left_alone() {
    let scene = |name: &str| {
        let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("{name}"));
        let mut app = App::scene(Data::new_file(), Route::Overview);
        setup(&mut app);
        app
    };
    let mut app = scene("cashflow-schedules-ended");
    app.cashflow.schedules_month = Some(day(12, 1));
    app.cashflow.schedules_source = Some("alex".into());
    let mut rt = start(app);
    assert!(rt.find("cashflow/schedules/ended").is_some() && rt.find("cashflow/upcoming/source-trigger").is_none());
    undoes(&mut rt, &[]);
    assert!(rt.state.cashflow.schedules_month.is_some() && rt.state.cashflow.schedules_source.is_some());
    // A month opened from Next 12 months, its schedules then ended: the page's own link and
    // Escape both go back there.
    for by_key in [true, false] {
        let mut app = scene("cashflow-schedules-december");
        app.cashflow.schedules_source = Some("sam".into());
        let today = app.today;
        for sc in &mut app.data.income_schedules {
            sc.end_date = Some(today);
        }
        let mut rt = start(app);
        assert!(rt.find("cashflow/schedules/ended").is_some());
        if by_key {
            undoes(&mut rt, &[Step::ScheduleDrill]);
        } else {
            rt.click("cashflow/upcoming/back-ahead");
            frames(&mut rt, 3);
        }
        let ui = &rt.state.cashflow;
        assert_eq!((ui.view, ui.schedules_drill.is_some()), (crate::cashflow::View::Next12Months, false));
        assert_eq!(rt.state.unlanded, 0);
    }
    // Its last schedule deleted instead: the same, over the empty page.
    for by_key in [true, false] {
        let mut app = scene("cashflow-schedules-december");
        app.data.income_schedules.truncate(1);
        let mut rt = start(app);
        rt.update(|s, _| {
            s.cashflow.schedule_delete = s.data.income_schedules.first().map(|sc| sc.id);
            s.confirm_delete_schedule();
        });
        frames(&mut rt, 3);
        assert!(rt.state.data.income_schedules.is_empty() && rt.find("cashflow/schedules/empty").is_some());
        if by_key {
            undoes(&mut rt, &[Step::ScheduleDrill]);
        } else {
            rt.click("cashflow/upcoming/back-ahead");
            frames(&mut rt, 3);
        }
        let ui = &rt.state.cashflow;
        assert_eq!((ui.view, ui.schedules_drill.is_some()), (crate::cashflow::View::Next12Months, false));
        assert_eq!(rt.state.unlanded, 0);
    }
    // Without a drill the empty page has nowhere to go back to.
    let mut app = scene("cashflow-schedules-empty");
    app.cashflow.schedules_month = Some(day(12, 1));
    let mut rt = start(app);
    assert!(rt.find("cashflow/schedules/empty").is_some() && rt.find("cashflow/upcoming/back-ahead").is_none());
    undoes(&mut rt, &[]);
    let mut app = App::scene(Data::new_file(), Route::Expenses);
    app.set_expenses_view(Expenses::Recurring);
    app.expenses.suggest_search = TextEdit::new("water");
    let mut rt = start(app);
    assert!(rt.find("expenses/suggest-search").is_none());
    undoes(&mut rt, &[]);
}

#[test]
fn each_page_over_net_worth_does_what_its_back_button_does() {
    let start_on = |f: fn(&mut App)| {
        let mut app = App::scene(demo_more::held(), Route::NetWorth);
        f(&mut app);
        start(app)
    };
    // An account opened from a holding's own page, from Holdings of one kind.
    let mut rt = start_on(|s| {
        s.networth.tab = Tab::Holdings;
        s.networth.portfolio.kind = Some(crate::model::portfolio::KindKey::Ticker);
        let group = s.data.portfolio(crate::model::portfolio::By::Holding, None).groups[0].key.clone();
        s.networth.portfolio.group = Some(group);
        let id = account(&s.data, "Brokerage");
        s.open_account(id);
    });
    undoes(&mut rt, &[Step::Account, Step::Holding, Step::HoldingKind]);
    assert_eq!(rt.state.networth.tab, Tab::Holdings);
    for page in [
        OverviewPage::Tier(crate::model::tiers::Tier::Liquid),
        OverviewPage::Class(crate::model::tiers::AssetClass::Cash),
        OverviewPage::Review,
    ] {
        let mut rt = start_on(|_| {});
        rt.update(move |s, _| s.networth.overview_page = Some(page));
        frames(&mut rt, 3);
        assert!(rt.find("networth/overview/back").is_some(), "{page:?}");
        undoes(&mut rt, &[Step::OverviewPage]);
        assert_eq!((rt.state.networth.tab, rt.state.networth.overview_page), (Tab::Overview, None));
    }
}

#[test]
fn a_goal_and_backups_go_back() {
    let mut app = App::scene(with_goals(demo::data()), Route::Projections);
    app.set_projections_view(crate::projections::View::Goals);
    app.projections.goals.open = app.data.goals.first().map(|g| g.id);
    let mut rt = start(app);
    undoes(&mut rt, &[Step::Goal]);
    assert_eq!(rt.state.projections.view, crate::projections::View::Goals);
    let mut rt = start(App::scene(demo::data(), Route::Settings));
    rt.update(|s, tx| s.open_backups(false, tx));
    frames(&mut rt, 5);
    undoes(&mut rt, &[Step::Backups]);
    assert_eq!(rt.state.route, Route::Settings);
}

#[test]
fn a_plain_screen_ignores_escape() {
    for route in crate::shell::routes() {
        let mut rt = start(App::scene(with_goals(demo_more::held()), route));
        undoes(&mut rt, &[]);
    }
    // With a book that isn't there: the first-launch screen, an empty book.
    let mut rt = start(App::scene(Data::new_file(), Route::Expenses));
    undoes(&mut rt, &[]);
    rt.update(|s, _| s.book = None);
    frames(&mut rt, 2);
    esc(&mut rt);
    assert!(rt.state.book.is_none());
}

#[test]
fn a_held_escape_goes_back_once() {
    let mut rt = start(narrowed());
    esc(&mut rt);
    for _ in 0..3 {
        rt.repeat_key(KeyEvent::from(Key::Escape));
        rt.frame(DT);
    }
    assert_eq!(rt.state.back_step(), Some(Step::Payee));
    // With a modifier it is some other key.
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::SHIFT });
    rt.frame(DT);
    assert_eq!(rt.state.back_step(), Some(Step::Payee));
}

#[test]
fn a_dialog_a_menu_and_a_popover_keep_their_own_escape() {
    // A dialog over a filtered list, with nothing focused in it: Rune asks the window first.
    let mut rt = start(narrowed());
    rt.click("expenses/add-bill");
    frames(&mut rt, 5);
    rt.update(|_, tx| tx.blur());
    frames(&mut rt, 2);
    esc(&mut rt);
    frames(&mut rt, 30);
    assert!(rt.state.expenses.form.is_none(), "the dialog closed");
    assert_eq!(rt.state.back_step(), Some(Step::BillSearch), "and nothing else happened");
    // Menus and lists, opened with the pointer.
    for (open, shut) in [
        ("expenses/tags-menu-trigger", (|s: &App| !s.expenses.tags_menu) as fn(&App) -> bool),
        ("expenses/period-button", |s: &App| !s.expenses.period_menu),
        ("books/switcher-trigger", |s: &App| !s.books.switcher_open),
    ] {
        rt.click(open);
        frames(&mut rt, 20);
        assert!(!shut(&rt.state), "{open} opened");
        esc(&mut rt);
        frames(&mut rt, 30);
        assert!(shut(&rt.state), "{open} closed");
        assert_eq!(rt.state.back_step(), Some(Step::BillSearch), "{open}");
    }
    rt.click("expenses/bills/filter-trigger");
    frames(&mut rt, 20);
    esc(&mut rt);
    frames(&mut rt, 30);
    assert_eq!(rt.state.back_step(), Some(Step::BillSearch), "the category list");
    // An "i" on a page that has a back button.
    let mut app = App::scene(demo::data(), Route::NetWorth);
    app.networth.overview_page = Some(OverviewPage::Review);
    let mut rt = start(app);
    rt.click("networth/overview/info-review");
    frames(&mut rt, 20);
    assert!(rt.state.networth.overview_tip.is_some());
    esc(&mut rt);
    frames(&mut rt, 30);
    assert!(rt.state.networth.overview_tip.is_none());
    undoes(&mut rt, &[Step::OverviewPage]);
}

#[test]
fn a_search_being_typed_is_left_first_then_cleared() {
    let mut rt = start(App::scene(household(), Route::Expenses));
    rt.update(|_, tx| {
        tx.scroll_center_in_instant("expenses/page", "expenses/bills/search");
        tx.focus("expenses/bills/search", false);
    });
    frames(&mut rt, 5);
    type_text(&mut rt, "Costco");
    esc(&mut rt);
    assert_eq!(rt.state.expenses.search.text, "Costco", "the first press leaves the field");
    assert_eq!(focused_key(&rt), None);
    esc(&mut rt);
    assert!(rt.state.expenses.search.text.is_empty(), "the next clears it");
    assert_eq!(focused_key(&rt), None, "and doesn't go back into it");
}

#[test]
fn a_field_being_edited_keeps_its_escape_and_what_was_typed_stays() {
    // An assumption puts its value back, as before.
    let mut rt = start(App::scene(demo::data(), Route::Projections));
    let id = account(&rt.state.data, "Brokerage");
    let was = rt.state.assumption_cell_mut(id, crate::projections::Field::Rate).edit.text.clone();
    rt.update(move |_, tx| tx.focus(format!("projections/rate-{id}"), true));
    frames(&mut rt, 2);
    type_text(&mut rt, "9");
    esc(&mut rt);
    assert_eq!(rt.state.assumption_cell_mut(id, crate::projections::Field::Rate).edit.text, was);
    assert_eq!(focused_key(&rt), None);
    // Pay's what-if keeps what was typed, however often Escape is pressed.
    let mut rt = start(App::scene(demo_more::paid(), Route::Pay));
    rt.update(|_, tx| tx.focus("pay/what-if", true));
    frames(&mut rt, 2);
    type_text(&mut rt, "150000");
    for _ in 0..3 {
        esc(&mut rt);
    }
    let tree = rt.accessibility_json();
    assert!(crate::testutil::shows_text(&tree, "150,000"), "{tree}");
}

#[test]
fn it_works_in_a_newer_moneys_book() {
    let mut d = demo_more::held();
    d.level = crate::model::LEVEL + 1;
    let mut app = App::scene(d, Route::NetWorth);
    let id = account(&app.data, "Brokerage");
    app.open_account(id);
    let mut rt = start(app);
    assert!(rt.state.read_only());
    press(&mut rt, Key::Escape);
    assert!(rt.state.networth.account.is_none());
}

#[test]
fn balance_dates_filter_clears_on_escape_without_leaving_the_view() {
    let mut d = Data::new_file();
    let a = d.add_account("Checking", crate::model::AccountCategory::Cash);
    let b = d.add_account("Savings", crate::model::AccountCategory::Cash);
    d.upsert_snapshot(day(10, 15), "", vec![
        crate::model::Balance { account: a, amount: crate::model::Money::from_units(100), by: crate::model::prices::By::Typed },
        crate::model::Balance { account: b, amount: crate::model::Money::from_units(200), by: crate::model::prices::By::Typed },
    ]);
    d.upsert_snapshot(day(11, 20), "", vec![
        crate::model::Balance { account: a, amount: crate::model::Money::from_units(100), by: crate::model::prices::By::Carried },
        crate::model::Balance { account: b, amount: crate::model::Money::from_units(220), by: crate::model::prices::By::Typed },
    ]);
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = crate::networth::AccountsView::Freshness;
    app.networth.freshness_filter = crate::networth::FreshnessFilter::Attention;
    let mut rt = start(app);
    undoes(&mut rt, &[Step::FreshnessFilter]);
    assert_eq!(rt.state.networth.freshness_filter, crate::networth::FreshnessFilter::All);
    assert_eq!(rt.state.networth.accounts_view, crate::networth::AccountsView::Freshness);
}

#[test]
fn change_breakdown_open_parts_collapse_on_escape_without_leaving_view() {
    let d = crate::model::household::with_paid_in(crate::model::household::household());
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Saved;
    app.networth.saved_view = crate::networth::SavedView::Breakdown;
    app.networth.change_open.insert(crate::model::saved_change::ChangePartKind::DebtPayments);
    let mut rt = start(app);
    undoes(&mut rt, &[Step::ChangeParts]);
    assert!(rt.state.networth.change_open.is_empty());
    assert_eq!(rt.state.networth.tab, Tab::Saved);
    assert_eq!(rt.state.networth.saved_view, crate::networth::SavedView::Breakdown);
}
