//! Headless UI tests: the Expenses screen driven by clicks and keys, end to end.

use rune::{Key, KeyEvent, Mods, Runtime};

use super::bill_form::FIRST_FIELD;
use super::categories::CategoriesDialog;
use crate::app::{App, Route};
use crate::model::expenses::{Period, Scope};
use crate::model::{BillId, CategoryId, Data, Date, Money, demo};
use crate::testutil::{TempDir, frames, has_state, node, press, runtime, shows_text, type_text};

fn focused_key(rt: &Runtime<App>) -> Option<String> {
    rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key)
}

fn category(d: &Data, name: &str) -> CategoryId {
    d.categories.iter().find(|c| c.name == name).map(|c| c.id).unwrap_or_else(|| panic!("no category {name}"))
}

fn space(rt: &mut Runtime<App>) {
    rt.key(KeyEvent::from(Key::Text(" ".into())));
    frames(rt, 2);
}

fn demo_runtime() -> Runtime<App> {
    let mut rt = runtime(App::scene(demo::data(), Route::Expenses));
    rt.frame(0.0);
    rt
}

/// Clicks bill `id`'s row. (Tests that use it run in a window tall enough to show the list
/// without scrolling the page.)
fn select_row(rt: &mut Runtime<App>, id: BillId) {
    rt.click(&format!("bill-{id}"));
    frames(rt, 1);
}

/// The demo on a window tall enough to show the whole page.
fn tall_runtime() -> Runtime<App> {
    let app = App::scene(demo::data(), Route::Expenses);
    let mut rt = crate::rune_app().init(move || app).headless_runtime((1180.0, 2600.0), rune::Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    rt
}

/// The newest bill shown in `year` (all categories).
fn newest(rt: &Runtime<App>, year: i32) -> BillId {
    rt.state.data.bill_list(year, Scope::All, None).first().copied().unwrap_or_else(|| panic!("no bills"))
}

#[test]
fn two_bills_in_a_row_by_keyboard_alone() {
    let dir = TempDir::new("expenses-run");
    let mut app = App::new(demo::data(), Some(crate::testutil::store(&dir.0)), demo::today());
    app.route = Route::Expenses;
    let before = app.data.bills.len();
    let mut rt = runtime(app);
    rt.frame(0.0);

    // Focus "Add bill" and press Space: the dialog opens on the category.
    rt.update(|_, tx| tx.focus("expenses/add-bill", true));
    frames(&mut rt, 1);
    space(&mut rt);
    assert!(rt.state.expenses.form.is_some(), "the dialog opened");
    frames(&mut rt, 2);
    assert_eq!(focused_key(&rt).as_deref(), Some(FIRST_FIELD), "focus starts on the category");

    // Down opens the list; typing jumps; Enter chooses.
    press(&mut rt, Key::Down);
    type_text(&mut rt, "w");
    press(&mut rt, Key::Enter);
    let water = category(&rt.state.data, "Water");
    assert_eq!(rt.state.expenses.form.as_ref().and_then(|f| f.category), Some(water));
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "54.20");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "Municipal Water");
    // "Add another" (Tab to it, Space) saves and keeps the dialog open.
    rt.update(|_, tx| tx.focus("expenses/bill/secondary", true));
    frames(&mut rt, 1);
    space(&mut rt);
    frames(&mut rt, 2);

    // Saved, and the dialog is ready for the next one: date and category kept, the rest
    // cleared, focus back on the category.
    assert_eq!(rt.state.data.bills.len(), before + 1);
    let form = rt.state.expenses.form.as_ref().unwrap_or_else(|| panic!("still open"));
    assert_eq!(form.added.len(), 1);
    assert_eq!((form.date.date(), form.category), (Some(demo::today()), Some(water)));
    assert!(form.amount.edit.text.is_empty() && form.payee.edit.text.is_empty());
    assert_eq!(focused_key(&rt).as_deref(), Some(FIRST_FIELD), "focus back on the first field to fill");
    assert!(shows_text(&rt.accessibility_json(), "Added Municipal Water · Water · $54.20"));

    // The second bill: a different category, no payee. (Type-ahead joins keys typed within a
    // second into one prefix, so let a moment pass as a person would.)
    frames(&mut rt, 90);
    press(&mut rt, Key::Down);
    type_text(&mut rt, "e");
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "96.41");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    // Enter is "Add bill": it saves and closes. Both are on screen and saved.
    assert_eq!(rt.state.data.bills.len(), before + 2);
    assert!(rt.state.expenses.form.is_none(), "Enter adds the bill and closes the dialog");
    let added: Vec<_> = rt.state.data.bills[before..].to_vec();
    assert_eq!(added[0].category, water);
    assert_eq!((added[0].amount, added[0].payee.as_str()), (Money::from_cents(5_420), "Municipal Water"));
    assert_eq!(added[1].category, category(&rt.state.data, "Electricity"));
    assert_eq!((added[1].amount, added[1].payee.as_str(), added[1].date), (Money::from_cents(9_641), "", demo::today()));
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("bill-{}", added[1].id)).is_some(), "listed");
    rt.state.flush();
    let loaded = crate::testutil::saved(&dir.0, "Home");
    assert_eq!(loaded.bills.len(), before + 2);
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

/// Command-Enter saves and stays while a text field has the focus
/// (the dialog catches it in `on_key_preview`), and does what the "Add another" button does.
#[test]
fn command_enter_in_a_text_field_adds_the_bill_and_stays() {
    let mut app = App::scene(demo::data(), Route::Expenses);
    let before = app.data.bills.len();
    app.open_add_bill();
    let gas = category(&app.data, "Gas");
    if let Some(f) = &mut app.expenses.form {
        f.category = Some(gas);
    }
    let mut rt = runtime(app);
    rt.frame(0.0);
    let stay = || KeyEvent { key: Key::Enter, mods: Mods::CMD };
    rt.update(|_, tx| tx.focus("expenses/bill/amount", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "31.07");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "Northwest Gas");
    assert!(rt.elements().into_iter().any(|e| e.focused && e.key.as_deref() == Some("input")), "a text field has the focus");
    rt.key(stay());
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.bills.len(), before + 1, "saved");
    let form = rt.state.expenses.form.as_ref().unwrap_or_else(|| panic!("still open"));
    assert_eq!((form.added.len(), form.category, form.date.date()), (1, Some(gas), Some(demo::today())));
    assert!(form.amount.edit.text.is_empty() && form.payee.edit.text.is_empty(), "the rest is cleared");
    assert_eq!(focused_key(&rt).as_deref(), Some(FIRST_FIELD));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Added Northwest Gas · Gas · $31.07"));
    assert!(node(&tree, "expenses/bill/cancel").is_some_and(|n| n["name"] == "Done"), "Cancel has become Done");

    // An invalid form stays as it is, with its errors, and saves nothing.
    rt.key(stay());
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.bills.len(), before + 1);
    assert!(rt.state.expenses.form.as_ref().is_some_and(|f| f.amount.error.is_some()));

    // From a button as well (focus on Done), and plain Enter still saves and closes.
    rt.update(|_, tx| tx.focus("expenses/bill/amount", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "12");
    rt.update(|_, tx| tx.focus("expenses/bill/cancel", true));
    frames(&mut rt, 1);
    rt.key(stay());
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.bills.len(), before + 2);
    assert!(shows_text(&rt.accessibility_json(), "2 bills added"));
    rt.update(|_, tx| tx.focus("expenses/bill/amount", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "13");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.bills.len(), before + 3);
    assert!(rt.state.expenses.form.is_none(), "Enter saves and closes");
}

#[test]
fn invalid_bills_are_refused_with_inline_errors() {
    let mut rt = demo_runtime();
    let before = rt.state.data.bills.len();
    rt.click("expenses/add-bill");
    frames(&mut rt, 2);
    rt.update(|_, tx| tx.focus("expenses/bill/amount", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "12.345");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.bills.len(), before);
    assert!(!rt.state.is_dirty());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Choose a category."));
    assert!(shows_text(&tree, "Use at most two decimal places."));
    // Zero isn't a bill; a negative amount (a refund) is.
    let groceries = category(&rt.state.data, "Groceries");
    if let Some(f) = &mut rt.state.expenses.form {
        f.category = Some(groceries);
        f.amount.set_text("0");
    }
    assert!(rt.state.submit_bill_form().is_none());
    assert!(rt.state.expenses.form.as_ref().is_some_and(|f| f.amount.error.is_some()));
    if let Some(f) = &mut rt.state.expenses.form {
        f.amount.set_text("-12.50");
    }
    let id = rt.state.submit_bill_form();
    assert_eq!(id.and_then(|id| rt.state.data.bill(id)).map(|b| b.amount), Some(Money::from_cents(-1_250)));
}

#[test]
fn edit_a_bill_from_the_list() {
    let mut rt = tall_runtime();
    let id = newest(&rt, 2026);
    select_row(&mut rt, id);
    frames(&mut rt, 1);
    rt.click("expenses/bills/edit");
    frames(&mut rt, 2);
    let form = rt.state.expenses.form.as_ref().unwrap_or_else(|| panic!("the dialog opened"));
    assert_eq!(form.editing, Some(id));
    rt.update(|_, tx| tx.focus("expenses/bill/amount", false));
    frames(&mut rt, 1);
    for _ in 0..10 {
        press(&mut rt, Key::Backspace);
    }
    type_text(&mut rt, "123.45");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.expenses.form.is_none(), "editing closes on save");
    assert_eq!(rt.state.data.bill(id).map(|b| b.amount), Some(Money::from_cents(12_345)));
    assert!(shows_text(&rt.accessibility_json(), "$123.45"));

    // Return on a selected row (or a double-click) opens it too.
    select_row(&mut rt, id);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.form.as_ref().and_then(|f| f.editing), Some(id));
}

#[test]
fn thousands_of_bills_mount_only_the_visible_rows() {
    let mut data = demo::data();
    let water = category(&data, "Water");
    let start = Date::new(2026, 1, 1).unwrap_or(demo::today());
    for i in 0..20_000 {
        data.add_bill(crate::model::expenses::BillInput {
            date: start.add_days(i % 320),
            category: water,
            amount: Money::from_cents(1_000 + i),
            payee: format!("Payee {i}"),
            note: String::new(),
            tags: Vec::new(), debt: None, splits: Vec::new() });
    }
    let mut app = App::scene(data, Route::Expenses);
    app.expenses.period = Some(crate::model::periods::Choice::Year(2026));
    let mut rt = runtime(app);
    let started = std::time::Instant::now();
    rt.frame(0.0);
    frames(&mut rt, 2);
    let elapsed = started.elapsed();
    let mounted = rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("bill-"))).count();
    assert!(mounted > 0 && mounted < 200, "{mounted} rows mounted of 20,000+");
    assert!(shows_text(&rt.accessibility_json(), "bills in 2026"));
    // A loose bound (debug build, shared machine): catches accidental quadratic work.
    assert!(elapsed.as_secs_f64() < 20.0, "three frames took {elapsed:?}");
}

#[test]
fn delete_a_bill_after_confirming() {
    let mut rt = tall_runtime();
    let before = rt.state.data.bills.len();
    let id = newest(&rt, 2026);
    select_row(&mut rt, id);
    frames(&mut rt, 1);
    rt.click("expenses/bills/delete");
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Delete this bill?"));
    // Cancel keeps it.
    rt.click("expenses/delete-bill/cancel");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.bills.len(), before);
    rt.click("expenses/bills/delete");
    frames(&mut rt, 2);
    rt.click("expenses/delete-bill/confirm");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.bills.len(), before - 1);
    assert!(rt.state.data.bill(id).is_none());
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("bill-{id}")).is_none());
    let delete = node(&tree, "expenses/bills/delete");
    assert!(delete.is_some_and(|n| has_state(n, "disabled")), "nothing selected any more: {delete:?}");
}

#[test]
fn switch_year() {
    let mut rt = demo_runtime();
    assert!(shows_text(&rt.accessibility_json(), "bills in 2026"));
    rt.click("expenses/period-button");
    frames(&mut rt, 2);
    rt.click("expenses/period-2025");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.period, Some(crate::model::periods::Choice::Year(2025)));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "bills in 2025"));
    assert!(shows_text(&tree, "By category"));
    let total = rt.state.data.total(Period::year(2025), Scope::All);
    assert!(shows_text(&tree, &format!("Spent in 2025: {}", total.format(crate::model::MoneyFmt::visible("$")))));
    assert!(node(&tree, &format!("bill-{}", newest(&rt, 2025))).is_some());
    assert!(node(&tree, &format!("bill-{}", newest(&rt, 2026))).is_none());
    // 2024 has nothing before it to compare with.
    rt.update(|s, _| s.set_expense_year(2024));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert_eq!(rt.state.data.figure(2024, demo::today(), Scope::All).last, None);
    assert!(shows_text(&tree, "no bills from 2023 to compare 2024 with"));
    // 2025 against 2024, whose bills start in December: December against December.
    rt.update(|s, _| s.set_expense_year(2025));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Both years Dec 1 – Dec 31"));
    assert!(shows_text(&tree, "compared from December on"));
    // The monthly chart and its spoken comparison have the same start.
    rt.update(|s, _| s.expenses.hover = Some(0));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "January 2025"));
    assert!(!shows_text(&tree, "than January 2024"));
    assert!(!shows_text(node(&tree, "expenses/monthly-band-0").unwrap(), "last year"));
    assert!(shows_text(node(&tree, "expenses/monthly-band-11").unwrap(), "last year"));
}

#[test]
fn utilities_only_changes_every_figure_and_the_list() {
    let mut rt = demo_runtime();
    let d = &rt.state.data;
    let all = d.figure(2026, demo::today(), Scope::All).total;
    let utilities = d.figure(2026, demo::today(), Scope::Utilities).total;
    let grocery = d.bill_list(2026, Scope::All, Some(category(d, "Groceries")))[0];
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, &format!("Spent in 2026: {}", all.format(crate::model::MoneyFmt::visible("$")))));
    assert!(node(&tree, &format!("bill-{grocery}")).is_some());
    assert!(node(&tree, "expenses/yoy-total").is_some());

    rt.click("expenses/scope/segment1");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.scope, Scope::Utilities);
    let tree = rt.accessibility_json();
    assert!(!shows_text(&tree, "Spent in 2026"), "the all-spending figure is gone");
    assert!(shows_text(&tree, &format!("Utilities in 2026: {}", utilities.format(crate::model::MoneyFmt::visible("$")))));
    assert!(node(&tree, &format!("bill-{grocery}")).is_none(), "groceries left the list");
    assert!(shows_text(&tree, "Utilities by month"));
    assert!(shows_text(&tree, "utility bills in 2026"));
    let groceries = category(&rt.state.data, "Groceries");
    assert!(node(&tree, &format!("expenses/yoy-{groceries}")).is_none(), "and the year-over-year table");

    rt.click("expenses/scope/segment0");
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Spent in 2026"));
}

#[test]
fn add_and_archive_a_category() {
    let mut rt = demo_runtime();
    rt.click("expenses/manage-categories");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.categories, Some(CategoriesDialog::List));
    rt.click("expenses/categories/add");
    frames(&mut rt, 2);
    // The name field has focus: type, Tab to the utility box, Space ticks it, Enter adds.
    type_text(&mut rt, "Solar lease");
    press(&mut rt, Key::Tab);
    space(&mut rt);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    let solar = category(&rt.state.data, "Solar lease");
    assert!(rt.state.data.category(solar).is_some_and(|c| c.utility && !c.archived));
    assert_eq!(rt.state.expenses.categories, Some(CategoriesDialog::List), "back to the list");
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("expenses/category-{solar}")).is_some());

    // A duplicate name is refused.
    rt.state.open_add_category();
    rt.state.expenses.category_form.name.set_text("water");
    assert!(rt.state.submit_category_form().is_none());
    assert!(rt.state.expenses.category_form.name.error.is_some());
    rt.state.expenses.categories = Some(CategoriesDialog::List);
    frames(&mut rt, 2);

    // "Other" has bills: it can be archived but not deleted.
    let other = category(&rt.state.data, "Other");
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("expenses/category-{other}/delete")).is_none());
    let other_2025 = rt.state.data.month_grid(2025, Scope::All).rows.iter().find(|r| r.category == other).map(|r| r.total);
    rt.click(&format!("expenses/category-{other}/archive"));
    frames(&mut rt, 2);
    assert!(rt.state.data.category(other).is_some_and(|c| c.archived));
    assert!(rt.state.data.active_categories().all(|c| c.id != other), "not offered for new bills");
    let grid = rt.state.data.month_grid(2025, Scope::All);
    assert_eq!(grid.rows.iter().find(|r| r.category == other).map(|r| r.total), other_2025, "past totals keep it");
    assert!(shows_text(&rt.accessibility_json(), "Archived"));

    // The new, unused one can be deleted, after confirming.
    rt.click(&format!("expenses/category-{solar}/delete"));
    frames(&mut rt, 2);
    rt.click("expenses/category-delete/confirm");
    frames(&mut rt, 2);
    assert!(rt.state.data.category(solar).is_none());
    assert_eq!(rt.state.expenses.categories, Some(CategoriesDialog::List));

    rt.click("expenses/categories/done");
    frames(&mut rt, 2);
    assert!(rt.state.expenses.categories.is_none());

    // The add-bill picker no longer offers "Other"; its bills still show it.
    rt.click("expenses/add-bill");
    frames(&mut rt, 2);
    rt.click(FIRST_FIELD);
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("expenses/bill/category-option-{other}")).is_none());
    assert!(node(&tree, &format!("expenses/bill/category-option-{}", category(&rt.state.data, "Water"))).is_some());
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn empty_and_thin_states() {
    let mut rt = runtime(App::scene(Data::new_file(), Route::Expenses));
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No bills yet"));
    rt.click("expenses/empty-add");
    frames(&mut rt, 2);
    assert!(rt.state.expenses.form.is_some());

    // A new year before its first bill: last year still compares, to date.
    let mut app = App::scene(demo::data(), Route::Expenses);
    app.today = Date::new(2027, 1, 4).unwrap_or(app.today);
    let mut rt = runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No bills in 2027"));
    let last = rt.state.data.total(Period { from: Date::new(2026, 1, 1).unwrap_or(demo::today()), to: Date::new(2026, 1, 4).unwrap_or(demo::today()) }, Scope::All);
    assert!(shows_text(&tree, &format!("By Jan 4, 2026 you had logged {}", last.format(crate::model::MoneyFmt::visible("$")))));
    assert!(node(&tree, "expenses/total").is_some());
    assert!(!shows_text(&tree, "100%"), "an empty year isn't shown as a saving");
}

#[test]
fn search_and_date_sort_filter_only_the_bill_list_and_open_the_matching_row() {
    let mut rt = demo_runtime();
    let d = demo::data();
    let year = demo::today().year();
    let all = d.bill_list(year, Scope::All, None);
    let ids = d.matching_bills(year, Scope::All, None, " COSTCO ");
    assert!(ids.len() > 1 && ids.len() < all.len());
    assert!(ids.iter().all(|id| d.bill(*id).is_some_and(|b| b.payee == "Costco")));
    let total = d.total(Period::year(year), Scope::All).format_whole(crate::model::MoneyFmt::visible(d.symbol()));
    rt.click("expenses/bills/search");
    frames(&mut rt, 2);
    type_text(&mut rt, "Costco");
    assert!(shows_text(&rt.accessibility_json(), &total));
    assert!(rt.find(&format!("bill-{}", all[0])).is_none());
    assert!(rt.find(&format!("bill-{}", ids[0])).is_some());
    rt.click("date");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.bills.sort(), Some(("date", rune_kit::SortDir::Ascending)));
    let oldest = *ids.last().unwrap();
    rt.click(&format!("expenses/bills/open-{oldest}"));
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.form.as_ref().and_then(|f| f.editing), Some(oldest));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    rt.click("action");
    frames(&mut rt, 2);
    assert!(rt.state.expenses.search.text.is_empty());
    assert!(rt.find(&format!("bill-{}", all.last().unwrap())).is_some());
    assert!(!rt.state.is_dirty());
}

#[test]
fn utilities_group_and_category_comparison_switch_independently() {
    let mut rt = demo_runtime();
    let water = format!("expenses/yoy-{}", category(&rt.state.data, "Water"));
    assert!(rt.find(&water).is_none());
    rt.click("expenses/utilities-group");
    frames(&mut rt, 2);
    assert!(rt.find(&water).is_some());
    rt.click("expenses/comparison-trigger");
    frames(&mut rt, 15);
    rt.click("expenses/comparison-option-percent");
    frames(&mut rt, 25);
    assert!(matches!(rt.state.expenses.comparison, super::tables::Column::Percent));
    assert!(rt.find(&water).is_some());
    rt.click("expenses/utilities-group");
    frames(&mut rt, 2);
    assert!(rt.find(&water).is_none());
}

#[test]
fn a_tag_from_last_year_keeps_the_menu_without_an_empty_column() {
    let mut d = demo::data();
    let last = demo::today().year() - 1;
    d.bills.iter_mut().find(|b| b.date.year() == last).unwrap().tags.push("travel".into());
    let mut rt = runtime(App::scene(d, Route::Expenses));
    rt.frame(0.0);
    assert!(rt.find("expenses/tags-menu-trigger").is_some());
    assert!(!shows_text(&rt.accessibility_json(), "Resize Tags"));
    rt.update(|s, _| s.set_expense_year(last));
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Resize Tags"));
}
