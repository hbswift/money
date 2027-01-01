//! Headless tests for renaming, merging and deleting tags while Spending is showing a drill
//! (a budget's bills or a Cash flow month's bills), verifying Spending restores the updated
//! tag filter and shows the matching bills on screen.

use rune::{Key, Runtime};

use super::View;
use crate::app::{App, Route};
use crate::model::expenses::{Period, Scope};
use crate::model::household::household;
use crate::model::tags::TagFilter;
use crate::model::{Data, Date, MoneyFmt};
use crate::testutil::{frames, node, press, runtime, shows_text};

const TAGS_TRIGGER: &str = "expenses/tags-menu-trigger";

/// Household book (has 2026 budgets, 2026 bills, and Cash flow receipts) with deterministic
/// tags on 2026 bills:
/// - "trip" on 2 bills (1 also carries "reimbursable", 1 also carries "work")
/// - "reimbursable" on 2 bills (1 also carries "trip" + "work")
/// - "work" on 2 bills (1 also carries "trip" + "reimbursable", 1 carries only "work")
fn tagged_household() -> Data {
    let mut d = household();
    let mut tagged = 0usize;
    for b in &mut d.bills {
        if b.date.year() != 2026 || b.date.month() == 11 {
            continue;
        }
        match tagged {
            0 => b.tags = vec!["trip".into(), "reimbursable".into(), "work".into()],
            1 => b.tags = vec!["trip".into()],
            2 => b.tags = vec!["reimbursable".into()],
            3 => b.tags = vec!["work".into()],
            _ => break,
        }
        tagged += 1;
    }
    assert_eq!(tagged, 4);
    d
}

fn scroll_click(rt: &mut Runtime<App>, key: &str) {
    let owned = key.to_owned();
    rt.update(move |_, tx| tx.scroll_center_in_instant("expenses/page", owned));
    frames(rt, 3);
    rt.click(key);
    frames(rt, 3);
}

fn trigger_name(rt: &Runtime<App>) -> String {
    let tree = rt.accessibility_json();
    let menu = node(&tree, TAGS_TRIGGER).unwrap_or_else(|| panic!("Tags trigger missing")).clone();
    crate::testutil::find(&menu, &|n| n["role"] == "button")
        .and_then(|n| n["name"].as_str())
        .unwrap_or_default()
        .to_owned()
}

fn name_of(rt: &Runtime<App>, key: &str) -> String {
    let tree = rt.accessibility_json();
    node(&tree, key).and_then(|n| n["name"].as_str()).unwrap_or_else(|| panic!("{key} isn't shown")).to_owned()
}

fn open_manage_tags(rt: &mut Runtime<App>) {
    scroll_click(rt, TAGS_TRIGGER);
    assert!(rt.state.expenses.tags_menu, "Tags menu should open");
    rt.click("expenses/tags-manage");
    frames(rt, 3);
    assert!(matches!(rt.state.expenses.tags_dialog, Some(super::TagsDialog::List)));
}

fn rename_tag_in_dialog(rt: &mut Runtime<App>, from_key: &str, to: &str, expect_merge: bool) {
    rt.click(&format!("expenses/tag-{from_key}/rename"));
    frames(rt, 3);
    let to_owned = to.to_owned();
    rt.update(move |s, _| {
        if let Some(super::TagsDialog::Rename { name, .. }) = &mut s.expenses.tags_dialog {
            name.set_text(to_owned);
        }
    });
    frames(rt, 2);
    if expect_merge {
        let tree = rt.accessibility_json();
        assert!(node(&tree, "expenses/tag-rename/submit").is_some_and(|n| n["name"] == "Merge tags"));
    }
    rt.click("expenses/tag-rename/submit");
    frames(rt, 3);
    assert!(matches!(rt.state.expenses.tags_dialog, Some(super::TagsDialog::List)));
    rt.click("expenses/tags/done");
    frames(rt, 3);
    assert!(rt.state.expenses.tags_dialog.is_none());
}

fn delete_tag_in_dialog(rt: &mut Runtime<App>, tag_key: &str) {
    rt.click(&format!("expenses/tag-{tag_key}/delete"));
    frames(rt, 3);
    press(rt, Key::Enter);
    frames(rt, 3);
    assert!(matches!(rt.state.expenses.tags_dialog, Some(super::TagsDialog::List)));
    rt.click("expenses/tags/done");
    frames(rt, 3);
    assert!(rt.state.expenses.tags_dialog.is_none());
}

fn open_groceries_budget_drill(rt: &mut Runtime<App>) {
    rt.click("expenses/view/segment1");
    frames(rt, 3);
    assert_eq!(rt.state.expenses.view, View::Budgets);
    let groc = rt.state.data.categories.iter().find(|c| c.name == "Groceries").unwrap().id;
    scroll_click(rt, &format!("expenses/budget-monthly-{groc}"));
    assert_eq!(rt.state.expenses.view, View::Spending);
    assert!(rt.state.expenses.drill.is_some());
    assert!(!rt.state.expenses.tags.is_active(), "drill sets the tag filter aside");
}

#[test]
fn renaming_a_tag_during_a_budget_drill_updates_spendings_restored_filter() {
    let mut rt = runtime(App::scene(tagged_household(), Route::Expenses));
    rt.frame(0.0);
    frames(&mut rt, 3);

    // 1. Filter Spending by "trip".
    scroll_click(&mut rt, TAGS_TRIGGER);
    rt.click("expenses/tag-pick-trip");
    frames(&mut rt, 3);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert_eq!(rt.state.expenses.tags.tags, ["trip"]);
    assert_eq!(trigger_name(&rt), "Tag: trip");

    // 2. Open a budget's bills (drill sets the tag filter aside).
    open_groceries_budget_drill(&mut rt);

    // 3. Rename "trip" -> "holiday" while viewing the budget's bills.
    open_manage_tags(&mut rt);
    rename_tag_in_dialog(&mut rt, "trip", "holiday", false);

    // 4. Go back to Budgets, then to Spending.
    rt.click("expenses/budget-back");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, View::Budgets);
    rt.click("expenses/view/segment0");
    frames(&mut rt, 3);

    // Spending should show "holiday" bills, never "Nothing tagged" with "trip".
    assert!(rt.state.expenses.drill.is_none());
    assert_eq!(rt.state.expenses.tags.tags, ["holiday"]);
    assert!(!rt.state.expenses.tags.all);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "expenses/tags-empty").is_none(), "Spending must not show Nothing tagged: {tree}");
    assert_eq!(trigger_name(&rt), "Tag: holiday");
    let expected = rt.state.data.tagged(&TagFilter { tags: vec!["holiday".into()], all: false }).total(Period::year(2026), Scope::All);
    assert!(!expected.is_zero());
    let of = rt.state.data.bills_in(Period::year(2026), Scope::All).count();
    assert!(shows_text(&tree, &format!("2 of {of} bills in 2026")));
    assert_eq!(name_of(&rt, "expenses/total"), format!("Spent in 2026: {}", expected.format(MoneyFmt::visible("$"))));
    assert_eq!(
        name_of(&rt, "expenses/tag-total"),
        format!("“holiday” in all years: {}", rt.state.data.tag_total("holiday", Scope::All).total.format(MoneyFmt::visible("$")))
    );
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn merging_a_tag_during_a_budget_drill_deduplicates_and_keeps_other_tags_and_all_mode() {
    let mut rt = runtime(App::scene(tagged_household(), Route::Expenses));
    rt.frame(0.0);
    frames(&mut rt, 3);

    // Filter Spending by "trip", "reimbursable", and "work" with "all of them".
    scroll_click(&mut rt, TAGS_TRIGGER);
    rt.click("expenses/tag-pick-trip");
    frames(&mut rt, 2);
    rt.click("expenses/tag-pick-reimbursable");
    frames(&mut rt, 2);
    rt.click("expenses/tag-pick-work");
    frames(&mut rt, 2);
    rt.click("expenses/tags-all");
    frames(&mut rt, 2);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert_eq!(rt.state.expenses.tags.tags, ["trip", "reimbursable", "work"]);
    assert!(rt.state.expenses.tags.all);

    // Open a budget's bills and merge "trip" into existing "reimbursable" (different case typed).
    open_groceries_budget_drill(&mut rt);
    open_manage_tags(&mut rt);
    rename_tag_in_dialog(&mut rt, "trip", "Reimbursable", true);

    // Leave via Escape, then return to Spending.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, View::Budgets);
    rt.click("expenses/view/segment0");
    frames(&mut rt, 3);

    assert!(rt.state.expenses.drill.is_none());
    assert!(rt.state.expenses.tags.all, "all-tags mode must be preserved");
    assert_eq!(rt.state.expenses.tags.tags, ["work", "reimbursable"], "merged tag once, no duplicate, other tag kept");
    let tree = rt.accessibility_json();
    assert!(node(&tree, "expenses/tags-empty").is_none(), "Spending must not show Nothing tagged: {tree}");
    assert_eq!(trigger_name(&rt), "2 tags");
    let expected = rt.state.data.tagged(&rt.state.expenses.tags).total(Period::year(2026), Scope::All);
    assert!(!expected.is_zero());
    let of = rt.state.data.bills_in(Period::year(2026), Scope::All).count();
    assert!(shows_text(&tree, &format!("1 of {of} bills in 2026")));
    assert_eq!(name_of(&rt, "expenses/total"), format!("Spent in 2026: {}", expected.format(MoneyFmt::visible("$"))));
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn deleting_a_tag_during_a_budget_drill_removes_it_and_preserves_other_tags_and_all_mode() {
    // Part 1: single tag deleted during a budget drill leaves Spending unfiltered (not Nothing tagged).
    let mut rt = runtime(App::scene(tagged_household(), Route::Expenses));
    rt.frame(0.0);
    frames(&mut rt, 3);
    let all_2026 = name_of(&rt, "expenses/total");

    scroll_click(&mut rt, TAGS_TRIGGER);
    rt.click("expenses/tag-pick-trip");
    frames(&mut rt, 2);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);

    open_groceries_budget_drill(&mut rt);
    open_manage_tags(&mut rt);
    delete_tag_in_dialog(&mut rt, "trip");

    rt.click("expenses/budget-back");
    frames(&mut rt, 3);
    rt.click("expenses/view/segment0");
    frames(&mut rt, 3);

    assert!(rt.state.expenses.drill.is_none());
    assert!(!rt.state.expenses.tags.is_active(), "deleted sole tag must leave filter inactive");
    let tree = rt.accessibility_json();
    assert!(node(&tree, "expenses/tags-empty").is_none(), "Spending must not show Nothing tagged: {tree}");
    assert_eq!(name_of(&rt, "expenses/total"), all_2026);

    // Part 2: one of two tags deleted with "all" mode keeps the other tag and "all" mode.
    let mut rt = runtime(App::scene(tagged_household(), Route::Expenses));
    rt.frame(0.0);
    frames(&mut rt, 3);

    scroll_click(&mut rt, TAGS_TRIGGER);
    rt.click("expenses/tag-pick-trip");
    frames(&mut rt, 2);
    rt.click("expenses/tag-pick-work");
    frames(&mut rt, 2);
    rt.click("expenses/tags-all");
    frames(&mut rt, 2);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);

    open_groceries_budget_drill(&mut rt);
    open_manage_tags(&mut rt);
    delete_tag_in_dialog(&mut rt, "trip");

    rt.click("expenses/budget-back");
    frames(&mut rt, 3);
    rt.click("expenses/view/segment0");
    frames(&mut rt, 3);

    assert!(rt.state.expenses.drill.is_none());
    assert_eq!(rt.state.expenses.tags.tags, ["work"]);
    assert!(rt.state.expenses.tags.all, "all-tags mode must be preserved");
    let tree = rt.accessibility_json();
    assert!(node(&tree, "expenses/tags-empty").is_none(), "Spending must not show Nothing tagged: {tree}");
    assert_eq!(trigger_name(&rt), "Tag: work");
    let expected = rt.state.data.tagged(&TagFilter { tags: vec!["work".into()], all: true }).total(Period::year(2026), Scope::All);
    assert!(!expected.is_zero());
    assert_eq!(name_of(&rt, "expenses/total"), format!("Spent in 2026: {}", expected.format(MoneyFmt::visible("$"))));
    assert!(shows_text(&tree, "“work” in all years:"));
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn renaming_a_tag_during_a_cashflow_month_drill_updates_spendings_restored_filter() {
    let mut rt = runtime(App::scene(tagged_household(), Route::Expenses));
    rt.frame(0.0);
    frames(&mut rt, 3);

    // 1. Filter Spending by "trip" and "work" with "all of them".
    scroll_click(&mut rt, TAGS_TRIGGER);
    rt.click("expenses/tag-pick-trip");
    frames(&mut rt, 2);
    rt.click("expenses/tag-pick-work");
    frames(&mut rt, 2);
    rt.click("expenses/tags-all");
    frames(&mut rt, 2);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);

    // 2. Navigate to Cash flow and open November's bills (start_drill(None, ..)).
    rt.update(|s, tx| {
        s.navigate(Route::CashFlow);
        s.cashflow.month = Some(Date::new(2026, 11, 1).unwrap());
        s.land_switch(tx);
    });
    frames(&mut rt, 3);
    rt.click("cashflow/month-detail/bills");
    frames(&mut rt, 3);
    assert_eq!(rt.state.route, Route::Expenses);
    assert!(rt.state.expenses.drill.as_ref().is_some_and(|d| d.category.is_none()));
    assert!(!rt.state.expenses.tags.is_active(), "Cash flow drill sets the tag filter aside");

    // 3. Rename "trip" -> "holiday" while viewing the month's bills.
    open_manage_tags(&mut rt);
    rename_tag_in_dialog(&mut rt, "trip", "holiday", false);

    // 4. Dismiss the Cash flow month's date chip to return directly to Spending.
    scroll_click(&mut rt, "expenses/drill-dates/remove");

    // Spending should restore ["work", "holiday"] with all == true and show matching bills.
    assert!(rt.state.expenses.drill.is_none());
    assert_eq!(rt.state.expenses.tags.tags, ["work", "holiday"]);
    assert!(rt.state.expenses.tags.all, "all-tags mode must be preserved");
    let tree = rt.accessibility_json();
    assert!(node(&tree, "expenses/tags-empty").is_none(), "Spending must not show Nothing tagged: {tree}");
    assert_eq!(trigger_name(&rt), "2 tags");
    let expected = rt.state.data.tagged(&rt.state.expenses.tags).total(Period::year(2026), Scope::All);
    assert!(!expected.is_zero());
    let of = rt.state.data.bills_in(Period::year(2026), Scope::All).count();
    assert!(shows_text(&tree, &format!("1 of {of} bills in 2026")));
    assert_eq!(name_of(&rt, "expenses/total"), format!("Spent in 2026: {}", expected.format(MoneyFmt::visible("$"))));
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn deleting_a_tag_during_a_cashflow_month_drill_updates_spendings_restored_filter() {
    let mut rt = runtime(App::scene(tagged_household(), Route::Expenses));
    rt.frame(0.0);
    frames(&mut rt, 3);

    scroll_click(&mut rt, TAGS_TRIGGER);
    rt.click("expenses/tag-pick-trip");
    frames(&mut rt, 2);
    rt.click("expenses/tag-pick-work");
    frames(&mut rt, 2);
    rt.click("expenses/tags-all");
    frames(&mut rt, 2);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);

    rt.update(|s, tx| {
        s.navigate(Route::CashFlow);
        s.cashflow.month = Some(Date::new(2026, 11, 1).unwrap());
        s.land_switch(tx);
    });
    frames(&mut rt, 3);
    rt.click("cashflow/month-detail/bills");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.drill.as_ref().is_some_and(|d| d.category.is_none()));

    open_manage_tags(&mut rt);
    delete_tag_in_dialog(&mut rt, "trip");

    scroll_click(&mut rt, "expenses/drill-dates/remove");

    assert!(rt.state.expenses.drill.is_none());
    assert_eq!(rt.state.expenses.tags.tags, ["work"]);
    assert!(rt.state.expenses.tags.all, "all-tags mode must be preserved");
    let tree = rt.accessibility_json();
    assert!(node(&tree, "expenses/tags-empty").is_none(), "Spending must not show Nothing tagged: {tree}");
    assert_eq!(trigger_name(&rt), "Tag: work");
    let expected = rt.state.data.tagged(&TagFilter { tags: vec!["work".into()], all: true }).total(Period::year(2026), Scope::All);
    assert!(!expected.is_zero());
    let of = rt.state.data.bills_in(Period::year(2026), Scope::All).count();
    assert!(shows_text(&tree, &format!("2 of {of} bills in 2026")));
    assert_eq!(name_of(&rt, "expenses/total"), format!("Spent in 2026: {}", expected.format(MoneyFmt::visible("$"))));
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}
