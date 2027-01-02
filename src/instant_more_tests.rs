//! Instant-switch tests for Spending Flow (Bars/Flow, Utilities drill, More categories, and
//! tag / period picks that leave More categories). Plain Month picks keep normal period motion.

use rune::{Mods, PhysicalInput};

use super::tests::{assert_lands, click_once, click_then_release, start_with};
use crate::app::{App, Route};
use crate::model::expenses::{BillInput, Scope};
use crate::model::periods::{Choice, whole_month};
use crate::model::{Date, Money, demo};
use crate::testutil::{DT, frames};

#[test]
fn spending_flow_switches_land_at_once_and_month_keeps_period_motion() {
    let mut d = demo::data();
    for i in 1..=12 {
        let id = d.add_category(&format!("Extra {i:02}"), false);
        d.add_bill(BillInput {
            date: Date::new(2026, 11, 5).unwrap(),
            category: id,
            amount: Money::from_cents(500 + i * 50),
            payee: "Shop".into(),
            note: String::new(),
            tags: Vec::new(),
            debt: None, splits: Vec::new()
        });
    }
    let mut rt = start_with(App::scene(d, Route::Expenses));

    // Bars -> Flow (real click, then move pointer off the spot where the Utilities row mounts
    // so settling doesn't fire a fresh hover on it).
    let (x, y) = rt.find("expenses/by-category-mode/segment1").expect("Flow segment");
    rt.pointer_move(x, y);
    frames(&mut rt, 30);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.pointer_move(0.0, 0.0);
    rt.physical_input(PhysicalInput::Modifiers(Mods::NONE));
    rt.frame(DT);
    assert!(rt.state.expenses.flow.on);
    assert_lands(&mut rt, "Bars to Flow");

    // Utilities drill inside Flow, then back to All spending.
    click_then_release(&mut rt, "expenses/flow/utilities");
    assert_eq!(rt.state.expenses.scope, Scope::Utilities);
    assert_lands(&mut rt, "Flow Utilities drill");
    click_then_release(&mut rt, "expenses/scope/segment0");
    assert_eq!(rt.state.expenses.scope, Scope::All);
    assert_lands(&mut rt, "Flow back to All spending");

    // Overflow ("More categories") open and back.
    click_then_release(&mut rt, "expenses/flow/more");
    assert!(rt.state.expenses.flow.overflow);
    assert_lands(&mut rt, "Flow More categories");
    click_then_release(&mut rt, "expenses/flow/back");
    assert!(!rt.state.expenses.flow.overflow);
    assert_lands(&mut rt, "Flow back from More categories");

    // Plain Month pick from the period menu's Month submenu does NOT switch Shown (like other periods).
    click_once(&mut rt, "expenses/period-button");
    frames(&mut rt, 25);
    click_once(&mut rt, "expenses/period-month");
    frames(&mut rt, 25);
    let shown_before = rt.state.shown.clone();
    rt.state.unlanded = 0;
    click_then_release(&mut rt, "expenses/period-month-2026-11");
    let nov = whole_month(Date::new(2026, 11, 1).unwrap());
    assert_eq!(rt.state.expenses.period, Some(Choice::Dates(nov)));
    assert_eq!(rt.state.shown, shown_before, "plain Month pick keeps period motion (no Shown change)");
    assert_eq!(rt.state.unlanded, 0);
    frames(&mut rt, 30);

    // Month pick while "More categories" is open closes overflow, which DOES switch Shown and lands at once.
    click_then_release(&mut rt, "expenses/flow/more");
    assert!(rt.state.expenses.flow.overflow);
    assert_lands(&mut rt, "Flow More categories in Nov");
    click_once(&mut rt, "expenses/period-button");
    frames(&mut rt, 25);
    rt.state.unlanded = 0;
    click_then_release(&mut rt, "expenses/period-2026");
    assert_eq!(rt.state.expenses.period, Some(Choice::Year(2026)));
    assert!(!rt.state.expenses.flow.overflow);
    assert_lands(&mut rt, "Year pick closing More categories");

    // Flow -> Bars.
    click_then_release(&mut rt, "expenses/by-category-mode/segment0");
    assert!(!rt.state.expenses.flow.on);
    assert_lands(&mut rt, "Flow to Bars");
}

#[test]
fn tag_menu_picks_and_empty_clear_land_when_closing_flow_overflow() {
    let mut d = crate::model::demo_more::tagged();
    let day = Date::new(2026, 11, 5).unwrap();
    for i in 1..=12 {
        let id = d.add_category(&format!("TagCat {i:02}"), false);
        d.add_bill(BillInput {
            date: day,
            category: id,
            amount: Money::from_cents(1_000 + i * 50),
            payee: "Shop".into(),
            note: String::new(),
            tags: vec!["reimbursable".into()],
            debt: None, splits: Vec::new()
        });
    }
    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_flow(true);
    let mut rt = start_with(app);

    // Ticking a tag while More categories is open closes overflow and lands with unlanded == 0.
    click_then_release(&mut rt, "expenses/flow/more");
    assert!(rt.state.expenses.flow.overflow);
    click_once(&mut rt, "expenses/tags-menu-trigger");
    frames(&mut rt, 25);
    rt.state.unlanded = 0;
    click_then_release(&mut rt, "expenses/tag-pick-reimbursable");
    assert!(!rt.state.expenses.flow.overflow);
    assert_lands(&mut rt, "tag pick closing More categories");

    // Reopen More categories (still 12+ reimbursable categories), then switch to All of them -> closes overflow and lands.
    click_once(&mut rt, "expenses/tags-menu-trigger");
    frames(&mut rt, 25);
    click_then_release(&mut rt, "expenses/flow/more");
    assert!(rt.state.expenses.flow.overflow);
    click_once(&mut rt, "expenses/tags-menu-trigger");
    frames(&mut rt, 25);
    rt.state.unlanded = 0;
    click_then_release(&mut rt, "expenses/tags-all");
    assert!(!rt.state.expenses.flow.overflow);
    assert_lands(&mut rt, "tags-all closing More categories");

    // Reopen More categories, switch back to Any of them -> closes overflow and lands.
    click_once(&mut rt, "expenses/tags-menu-trigger");
    frames(&mut rt, 25);
    click_then_release(&mut rt, "expenses/flow/more");
    assert!(rt.state.expenses.flow.overflow);
    click_once(&mut rt, "expenses/tags-menu-trigger");
    frames(&mut rt, 25);
    rt.state.unlanded = 0;
    click_then_release(&mut rt, "expenses/tags-any");
    assert!(!rt.state.expenses.flow.overflow);
    assert_lands(&mut rt, "tags-any closing More categories");

    // Reopen More categories, click Show all bills in Tags menu -> closes overflow and lands.
    click_once(&mut rt, "expenses/tags-menu-trigger");
    frames(&mut rt, 25);
    click_then_release(&mut rt, "expenses/flow/more");
    assert!(rt.state.expenses.flow.overflow);
    click_once(&mut rt, "expenses/tags-menu-trigger");
    frames(&mut rt, 25);
    rt.state.unlanded = 0;
    click_then_release(&mut rt, "expenses/tags-clear");
    assert!(!rt.state.expenses.flow.overflow);
    assert_lands(&mut rt, "tags-clear closing More categories");

    // Empty tag filter -> expenses/tags-empty-clear lands with unlanded == 0.
    rt.update(|s, _| {
        s.toggle_tag_filter("conference");
        s.toggle_tag_filter("vacation 2027");
        s.set_tags_all(true);
    });
    frames(&mut rt, 30);
    rt.state.unlanded = 0;
    click_then_release(&mut rt, "expenses/tags-empty-clear");
    assert!(!rt.state.expenses.tags.is_active());
    assert_eq!(rt.state.unlanded, 0);
}

#[test]
fn editing_bills_and_categories_across_overflow_cap_is_not_a_switch() {
    // 11 positive categories at 1180 wide (cap 9): deleting a bill drops to 10 (still overflow),
    // then marking two categories as utilities folds them into Utilities (9 rows <= cap) so the
    // diagram comes back while `flow.overflow` stays true; neither data edit is a switch.
    let mut d = crate::model::Data::new_file();
    let day = Date::new(2026, 11, 5).unwrap();
    let mut cats = Vec::new();
    let mut last_bill = None;
    for i in 1..=11 {
        let id = d.add_category(&format!("CapCat {i:02}"), false);
        cats.push(id);
        last_bill = Some(d.add_bill(BillInput {
            date: day,
            category: id,
            amount: Money::from_cents(2_000 + i * 100),
            payee: "Shop".into(),
            note: String::new(),
            tags: Vec::new(),
            debt: None, splits: Vec::new()
        }));
    }
    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_flow(true);
    let mut rt = start_with(app);

    click_then_release(&mut rt, "expenses/flow/more");
    assert!(rt.state.expenses.flow.overflow);
    assert!(rt.state.flow_overflow_shown());
    assert_lands(&mut rt, "open More categories");

    let shown_before = rt.state.shown.clone();
    rt.update(move |s, _| s.ask_delete_bill(last_bill.unwrap()));
    frames(&mut rt, 25);
    rt.state.unlanded = 0;
    click_then_release(&mut rt, "expenses/delete-bill/confirm");
    assert!(rt.state.flow_overflow_shown(), "10 categories still overflow");
    assert_eq!(rt.state.shown, shown_before);
    assert_eq!(rt.state.unlanded, 0);

    // Edit two categories to utility -> 8 non-utility + Utilities = 9 rows (fits in diagram).
    for id in [cats[0], cats[1]] {
        rt.update(move |s, _| s.open_edit_category(id));
        frames(&mut rt, 25);
        click_once(&mut rt, "expenses/category/utility");
        frames(&mut rt, 5);
        rt.state.unlanded = 0;
        click_then_release(&mut rt, "expenses/category/submit");
        assert_eq!(rt.state.shown, shown_before, "category edit does not change Shown");
        assert_eq!(rt.state.unlanded, 0, "category edit never counts as an unlanded switch");
    }
    assert!(!rt.state.flow_overflow_shown(), "9 rows fit in the diagram");
    assert!(rt.state.expenses.flow.overflow, "person's overflow flag stays set");
}

#[test]
fn csv_import_review_and_view_switches_land_at_once() {
    let (app, _) = crate::import::scene_data::worked_app(false);
    let mut rt = start_with(app);
    rt.update(|_, tx| tx.scroll_center_in_instant("expenses/page", "import/draft-strip/resume"));
    frames(&mut rt, 30);
    rt.state.unlanded = 0;

    // Spending -> Import transactions via Resume review.
    click_then_release(&mut rt, "import/draft-strip/resume");
    assert!(rt.state.import.open);
    assert_lands(&mut rt, "Resume review into Import transactions");

    // Transactions -> Merchants -> Transactions.
    click_then_release(&mut rt, "import/view-tabs/segment1");
    assert_eq!(rt.state.import.view, crate::import::ImportView::Merchants);
    assert_lands(&mut rt, "Import Transactions to Merchants");

    click_then_release(&mut rt, "import/view-tabs/segment0");
    assert_eq!(rt.state.import.view, crate::import::ImportView::Transactions);
    assert_lands(&mut rt, "Import Merchants to Transactions");

    // Import transactions -> Expenses via back link.
    click_then_release(&mut rt, "import/back");
    assert!(!rt.state.import.open);
    assert_lands(&mut rt, "Import transactions back to Expenses");
}

#[test]
fn net_worth_compare_and_balance_dates_switch_lands_at_once() {
    let mut app = App::scene(demo::data(), Route::NetWorth);
    app.networth.tab = crate::networth::Tab::Accounts;
    let mut rt = start_with(app);

    click_then_release(&mut rt, "networth/accounts-mode/segment1");
    assert_eq!(rt.state.networth.accounts_view, crate::networth::AccountsView::Freshness);
    assert_lands(&mut rt, "Accounts Compare to Balance dates");

    click_then_release(&mut rt, "networth/accounts-mode/segment0");
    assert_eq!(rt.state.networth.accounts_view, crate::networth::AccountsView::Compare);
    assert_lands(&mut rt, "Accounts Balance dates to Compare");
}

#[test]
fn net_worth_explain_change_and_saved_mode_switch_land_at_once() {
    let app = App::scene(crate::model::household::with_paid_in(crate::model::household::household()), Route::NetWorth);
    let mut rt = start_with(app);

    click_then_release(&mut rt, "networth/explain-change");
    assert_eq!(rt.state.networth.tab, crate::networth::Tab::Saved);
    assert_eq!(rt.state.networth.saved_view, crate::networth::SavedView::Breakdown);
    assert_lands(&mut rt, "Headline change to Breakdown");

    click_then_release(&mut rt, "networth/saved-mode/segment1");
    assert_eq!(rt.state.networth.saved_view, crate::networth::SavedView::ByAccount);
    assert_lands(&mut rt, "Saved Breakdown to By account");

    click_then_release(&mut rt, "networth/saved-mode/segment0");
    assert_eq!(rt.state.networth.saved_view, crate::networth::SavedView::Breakdown);
    assert_lands(&mut rt, "Saved By account to Breakdown");
}

#[test]
fn expenses_what_changed_and_unit_switches_land_at_once() {
    let app = App::scene(crate::model::household::household(), Route::Expenses);
    let mut rt = start_with(app);

    click_then_release(&mut rt, "expenses/view/segment3");
    assert_eq!(rt.state.expenses.view, crate::expenses::View::WhatChanged);
    assert_lands(&mut rt, "Spending to What changed?");

    click_then_release(&mut rt, "expenses/change/unit/segment1");
    assert_eq!(rt.state.expenses.what_changed.unit, crate::model::spending_change::ChangeUnit::Percent);
    assert_lands(&mut rt, "What changed? Amount to Percent");

    click_then_release(&mut rt, "expenses/change/unit/segment0");
    assert_eq!(rt.state.expenses.what_changed.unit, crate::model::spending_change::ChangeUnit::Amount);
    assert_lands(&mut rt, "What changed? Percent to Amount");

    click_then_release(&mut rt, "expenses/view/segment0");
    assert_eq!(rt.state.expenses.view, crate::expenses::View::Spending);
    assert_lands(&mut rt, "What changed? back to Spending");

    click_then_release(&mut rt, "expenses/view/segment4");
    assert_eq!(rt.state.expenses.view, crate::expenses::View::Trends);
    assert_lands(&mut rt, "Spending to Trends");

    click_then_release(&mut rt, "expenses/trends/mode/segment1");
    assert_eq!(rt.state.expenses.trends.mode, crate::model::spending_trend::TrendMode::Payee);
    assert_lands(&mut rt, "Trends By category to By payee");

    click_then_release(&mut rt, "expenses/trends/mode/segment0");
    assert_eq!(rt.state.expenses.trends.mode, crate::model::spending_trend::TrendMode::Category);
    assert_lands(&mut rt, "Trends By payee to By category");

    click_then_release(&mut rt, "expenses/view/segment0");
    assert_eq!(rt.state.expenses.view, crate::expenses::View::Spending);
    assert_lands(&mut rt, "Trends back to Spending");
}

#[test]
fn recurring_bills_reminders_and_subscriptions_switch_at_once() {
    use crate::expenses::RecurringPage;
    let mut rt = start_with(App::scene(crate::model::household::household(), Route::Expenses));
    click_then_release(&mut rt, "expenses/view/segment2");
    assert_eq!(rt.state.expenses.subscriptions.page, RecurringPage::Reminders);
    assert_lands(&mut rt, "Spending to Recurring bills");
    click_then_release(&mut rt, "expenses/recurring-page/segment1");
    assert_eq!(rt.state.expenses.subscriptions.page, RecurringPage::Subscriptions);
    assert_lands(&mut rt, "Reminders to Subscriptions");
    click_then_release(&mut rt, "expenses/recurring-page/segment0");
    assert_eq!(rt.state.expenses.subscriptions.page, RecurringPage::Reminders);
    assert_lands(&mut rt, "Subscriptions to Reminders");
}

#[test]
fn cashflow_calendar_switches_land_at_once() {
    let app = App::scene(crate::model::household::household(), Route::CashFlow);
    let mut rt = start_with(app);

    click_then_release(&mut rt, "cashflow/view/segment3");
    assert_eq!(rt.state.cashflow.view, crate::cashflow::View::Calendar);
    assert_lands(&mut rt, "By month to Calendar");

    click_then_release(&mut rt, "cashflow/calendar/filter/segment1");
    assert_eq!(rt.state.cashflow.calendar.filter, crate::model::cashflow_calendar::CalendarFilter::Income);
    assert_lands(&mut rt, "Calendar All to Income");

    click_then_release(&mut rt, "cashflow/calendar/filter/segment2");
    assert_eq!(rt.state.cashflow.calendar.filter, crate::model::cashflow_calendar::CalendarFilter::Bills);
    assert_lands(&mut rt, "Calendar Income to Bills");

    click_then_release(&mut rt, "cashflow/calendar/filter/segment0");
    assert_eq!(rt.state.cashflow.calendar.filter, crate::model::cashflow_calendar::CalendarFilter::All);
    assert_lands(&mut rt, "Calendar Bills to All");

    click_then_release(&mut rt, "cashflow/view/segment4");
    assert_eq!(rt.state.cashflow.view, crate::cashflow::View::Next12Months);
    assert_lands(&mut rt, "Calendar to Next 12 months");

    click_then_release(&mut rt, "cashflow/view/segment0");
    assert_eq!(rt.state.cashflow.view, crate::cashflow::View::Months);
    assert_lands(&mut rt, "Next 12 months to By month");
}

#[test]
fn privacy_toggle_lands_at_once() {
    let app = App::scene(crate::model::demo::data(), Route::Overview);
    let mut rt = start_with(app);

    click_then_release(&mut rt, "privacy/toggle");
    assert!(rt.state.hide_amounts);
    assert_lands(&mut rt, "Hide amounts");

    click_then_release(&mut rt, "privacy/toggle");
    assert!(!rt.state.hide_amounts);
    assert_lands(&mut rt, "Show amounts");
}

#[test]
fn life_events_switch_at_once() {
    use crate::projections::{View, life::Shows};
    let mut app = App::scene(crate::model::household::with_life_events(crate::model::household::household()), Route::Projections);
    app.projections.view = View::Life;
    let id = app.data.life_events[0].id;
    let mut rt = start_with(app);
    for (segment, shows) in [(1, Shows::NetWorth), (0, Shows::Difference)] {
        let key = format!("projections/life/shows/segment{segment}");
        click_then_release(&mut rt, &key);
        assert_eq!(rt.state.projections.life.shows, shows);
        assert_lands(&mut rt, &key);
    }
    for on in [false, true] {
        click_then_release(&mut rt, &format!("projections/life/switch-{id}"));
        assert_eq!(rt.state.data.life_event(id).map(|e| e.on), Some(on));
        assert_lands(&mut rt, if on { "an event switched on" } else { "an event switched off" });
    }
    // The milestone card goes to Goals, with its amount.
    click_then_release(&mut rt, "projections/life/milestone");
    assert_eq!(rt.state.projections.view, View::Goals);
    assert_lands(&mut rt, "the milestone card");
}

#[test]
fn saved_forecasts_switch_at_once() {
    use crate::projections::View;
    let mut d = crate::model::household::with_saved_forecast(crate::model::household::household());
    let scenario = d.scenarios[0].id;
    let second = d.save_forecast(scenario, 5, "Another", Date::new(2025, 10, 1).unwrap()).unwrap();
    if let Some(f) = d.forecasts.last_mut() { f.from = Date::new(2026, 1, 1).unwrap(); }
    let first = d.forecasts[0].id;
    let mut rt = start_with(App::scene(d, Route::Projections));
    click_then_release(&mut rt, "projections/view/segment4");
    assert_eq!(rt.state.projections.view, View::Saved);
    assert_lands(&mut rt, "the Saved forecasts tab");
    for (segment, difference) in [(1, true), (0, false)] {
        let key = format!("projections/saved/shows/segment{segment}");
        click_then_release(&mut rt, &key);
        assert_eq!(rt.state.projections.saved.difference, difference);
        assert_lands(&mut rt, &key);
    }
    click_then_release(&mut rt, "projections/saved/chart-band-4");
    assert_eq!(rt.state.projections.saved.picked, rt.state.data.snapshot_on(Date::new(2026, 3, 1).unwrap()).map(|s| s.id));
    assert_lands(&mut rt, "a date pressed on the chart");
    click_then_release(&mut rt, "projections/saved/picker-trigger");
    frames(&mut rt, 30);
    click_then_release(&mut rt, &format!("projections/saved/picker-option-{second}"));
    assert_eq!(rt.state.shown_forecast().map(|f| f.id), Some(second), "was {first}");
    assert_lands(&mut rt, "another forecast");
    click_then_release(&mut rt, "projections/saved/date-trigger");
    frames(&mut rt, 30);
    let day = rt.state.data.snapshot_on(Date::new(2026, 9, 1).unwrap()).map(|s| s.id).unwrap();
    click_then_release(&mut rt, &format!("projections/saved/date-option-{day}"));
    assert_eq!(rt.state.projections.saved.picked, Some(day));
    assert_lands(&mut rt, "another date");
    rt.update(|_, tx| tx.scroll_center_in_instant("projections-saved/page", "projections/saved/assumptions"));
    frames(&mut rt, 3);
    click_then_release(&mut rt, "projections/saved/assumptions");
    assert!(rt.state.projections.saved.assumptions);
    assert_lands(&mut rt, "Saved assumptions");
    click_then_release(&mut rt, "projections/saved/back");
    assert!(!rt.state.projections.saved.assumptions);
    assert_lands(&mut rt, "back to Saved forecasts");
}

#[test]
fn milestones_switch_at_once() {
    use crate::networth::{HistoryView, Tab};
    let mut rt = start_with(App::scene(crate::model::household::with_milestones(crate::model::household::household()), Route::NetWorth));
    click_then_release(&mut rt, "networth/chart-event-3");
    assert_eq!((rt.state.networth.tab, rt.state.networth.history_view), (Tab::Snapshots, HistoryView::Milestones));
    assert_lands(&mut rt, "a milestone pressed on the chart");
    for (segment, view) in [(0, HistoryView::Snapshots), (1, HistoryView::Milestones)] {
        let key = format!("networth/history-mode/segment{segment}");
        click_then_release(&mut rt, &key);
        assert_eq!(rt.state.networth.history_view, view);
        assert_lands(&mut rt, &key);
    }
    for hidden in [true, false] {
        click_then_release(&mut rt, "networth/milestones/show");
        assert_eq!(rt.state.networth.milestones.hidden, hidden);
        assert_lands(&mut rt, "Show on chart");
    }
}

#[test]
fn the_monthly_review_and_its_months_switch_at_once() {
    use crate::model::Date;
    let mut rt = start_with(App::scene(crate::overview::scenes_review::full(), Route::Overview));
    rt.update(|_, tx| tx.scroll_center_in_instant("overview/page", "overview/review-link"));
    frames(&mut rt, 3);
    click_then_release(&mut rt, "overview/review-link");
    assert_eq!(rt.state.review_shown(), Date::new(2026, 10, 1));
    assert_lands(&mut rt, "Monthly review");
    click_then_release(&mut rt, "overview/review/month-button");
    frames(&mut rt, 30);
    click_then_release(&mut rt, "overview/review/month-2026-08");
    assert_eq!(rt.state.review_shown(), Date::new(2026, 8, 1));
    assert_lands(&mut rt, "another month");
    for key in ["overview/review/cashflow", "review/return", "overview/review/back"] {
        frames(&mut rt, 30);
        click_then_release(&mut rt, key);
        assert_lands(&mut rt, key);
    }
    assert!(rt.state.review_shown().is_none() && rt.state.unlanded == 0);
}
