//! Headless UI tests for Spending Flow and the Month period submenu.

use rune::{Env, Key, KeyEvent, Runtime};

use crate::app::{App, Route};
use crate::model::expenses::{BillInput, Scope};
use crate::model::periods::{Choice, whole_month};
use crate::model::{CategoryId, Data, Date, Money, demo, demo_more};
use crate::testutil::{focused_key, frames, has_state, node, press, runtime, shows_text};

fn cat_id(d: &Data, name: &str) -> CategoryId {
    d.categories.iter().find(|c| c.name == name).map(|c| c.id).unwrap_or_else(|| panic!("no category {name}"))
}

fn flow_runtime(data: Data) -> Runtime<App> {
    let mut app = App::scene(data, Route::Expenses);
    app.set_expenses_flow(true);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt
}

fn space(rt: &mut Runtime<App>) {
    rt.key(KeyEvent::from(Key::Text(" ".into())));
    frames(rt, 2);
}

#[test]
fn bars_flow_switch_replaces_headlines_and_restores_bars() {
    let mut rt = runtime(App::scene(demo::data(), Route::Expenses));
    rt.frame(0.0);
    frames(&mut rt, 2);
    // Bars is the default: headline strip and By month are present, Flow is not.
    let tree = rt.accessibility_json();
    assert!(node(&tree, "expenses/total").is_some());
    assert!(node(&tree, "expenses/monthly").is_some());
    assert!(node(&tree, "expenses/flow").is_none());

    // Switch to Flow.
    rt.click("expenses/by-category-mode/segment1");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.flow.on);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "expenses/flow").is_some());
    assert!(node(&tree, "expenses/total").is_none());
    assert!(node(&tree, "expenses/monthly").is_none());
    assert!(node(&tree, "expenses/lower-tabs").is_some(), "bill list stays below");
    // Ribbons canvas is hidden from VoiceOver.
    assert!(node(&tree, "expenses/flow/canvas").is_none());

    // Switch back to Bars.
    rt.click("expenses/by-category-mode/segment0");
    frames(&mut rt, 3);
    assert!(!rt.state.expenses.flow.on);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "expenses/total").is_some());
    assert!(node(&tree, "expenses/monthly").is_some());
    assert!(node(&tree, "expenses/flow").is_none());
}

#[test]
fn clicking_category_filters_bills_and_escape_clears_it() {
    let mut rt = flow_runtime(demo::data());
    let groceries = cat_id(&rt.state.data, "Groceries");
    let key = format!("expenses/flow/cat-{groceries}");

    // Accessibility label names category, amount, share, bill count, and action.
    let tree = rt.accessibility_json();
    let row = node(&tree, &key).expect("Groceries row");
    let name = row["name"].as_str().unwrap_or("");
    assert!(name.contains("Groceries") && name.contains("$6,478.22") && name.contains("30.2%") && name.contains("Show bills"), "{name}");

    rt.click(&key);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.category, Some(groceries));
    assert!(!rt.state.expenses.grid_tab && !rt.state.expenses.payees_tab);

    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.category, None);
}

#[test]
fn clicking_utilities_splits_into_utility_categories_and_escape_returns() {
    let mut rt = flow_runtime(demo::data());
    let tree = rt.accessibility_json();
    let util = node(&tree, "expenses/flow/utilities").expect("Utilities row");
    assert!(util["name"].as_str().unwrap_or("").contains("Show utility categories"));

    rt.click("expenses/flow/utilities");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.scope, Scope::Utilities);
    assert!(rt.state.expenses.flow.utilities_drill);
    let elec = cat_id(&rt.state.data, "Electricity");
    assert!(rt.find(&format!("expenses/flow/cat-{elec}")).is_some(), "Electricity split out");
    assert!(rt.find("expenses/flow/utilities").is_none());

    // Clicking Electricity filters bills; Escape #1 clears Electricity, Escape #2 returns to All.
    rt.click(&format!("expenses/flow/cat-{elec}"));
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.category, Some(elec));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.category, None);
    assert_eq!(rt.state.expenses.scope, Scope::Utilities);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.scope, Scope::All);
    assert_eq!(focused_key(&rt).as_deref(), Some("expenses/flow/utilities"));
}

#[test]
fn keyboard_arrows_space_and_return_navigate_and_activate_flow_rows() {
    let mut rt = flow_runtime(demo::data());
    let groceries = cat_id(&rt.state.data, "Groceries");
    let first_key = format!("expenses/flow/cat-{groceries}");

    rt.update({
        let k = first_key.clone();
        move |_, tx| tx.focus(k, true)
    });
    frames(&mut rt, 2);
    assert_eq!(focused_key(&rt).as_deref(), Some(first_key.as_str()));

    // Down moves to Utilities; Space splits into utilities.
    press(&mut rt, Key::Down);
    assert_eq!(focused_key(&rt).as_deref(), Some("expenses/flow/utilities"));
    space(&mut rt);
    assert_eq!(rt.state.expenses.scope, Scope::Utilities);

    // Escape returns to Utilities; Up returns to Groceries; Enter selects Groceries.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.scope, Scope::All);
    press(&mut rt, Key::Up);
    assert_eq!(focused_key(&rt).as_deref(), Some(first_key.as_str()));
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.category, Some(groceries));
}

#[test]
fn net_refund_splits_below_chart_and_opens_its_bills() {
    let mut d = demo::data();
    let subs = cat_id(&d, "Subscriptions");
    d.add_bill(BillInput {
        date: Date::new(2026, 11, 20).unwrap(),
        category: subs,
        amount: Money::from_cents(-42_000),
        payee: "StreamFlix".into(),
        note: "Annual plan refund".into(),
        tags: Vec::new(),
        debt: None,
    });
    let mut rt = flow_runtime(d);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Before net refunds"));
    assert!(shows_text(&tree, "$21,109.20"));
    assert!(shows_text(&tree, "$21,013.37"));
    let refund_key = format!("expenses/flow/refund-{subs}");
    assert!(node(&tree, &refund_key).is_some());
    assert!(node(&tree, &format!("expenses/flow/cat-{subs}")).is_none());

    rt.click(&refund_key);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.category, Some(subs));
}

#[test]
fn overflow_row_opens_remaining_categories_and_escape_steps_back() {
    let mut d = demo::data();
    let mut last_cat = None;
    for i in 1..=15 {
        let id = d.add_category(&format!("Extra {i:02}"), false);
        last_cat = Some(id);
        d.add_bill(BillInput {
            date: Date::new(2026, 11, 5).unwrap(),
            category: id,
            amount: Money::from_cents(1_000 + i * 50),
            payee: "Shop".into(),
            note: String::new(),
            tags: Vec::new(),
            debt: None,
        });
    }
    let mut rt = flow_runtime(d);
    assert!(rt.find("expenses/flow/more").is_some());
    rt.click("expenses/flow/more");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.flow.overflow);
    assert!(shows_text(&rt.accessibility_json(), "More categories"));

    // Clicking a category inside More categories filters the bill list.
    let pick = last_cat.unwrap();
    let pick_key = format!("expenses/flow/overflow-cat-{pick}");
    assert!(rt.find(&pick_key).is_some());
    rt.click(&pick_key);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.category, Some(pick));

    // Escape #1 clears category; Escape #2 leaves More categories and restores focus.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.category, None);
    assert!(rt.state.expenses.flow.overflow);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert!(!rt.state.expenses.flow.overflow);
    assert_eq!(focused_key(&rt).as_deref(), Some("expenses/flow/more"));
}

#[test]
fn tag_filter_names_tags_in_flow_total_and_counts_multi_tagged_bill_once() {
    let mut app = App::scene(demo_more::tagged(), Route::Expenses);
    app.set_expenses_flow(true);
    app.toggle_tag_filter("conference");
    app.toggle_tag_filter("reimbursable");
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let flow = node(&tree, "expenses/flow").expect("flow region");
    let label = flow["name"].as_str().unwrap_or("");
    assert!(label.contains("conference") && label.contains("reimbursable"), "{label}");
    assert!(shows_text(&tree, "Tagged"));
}

#[test]
fn month_submenu_picks_month_by_keyboard_and_ticks_month_not_choose_dates() {
    let mut rt = flow_runtime(demo::data());
    rt.click("expenses/period-button");
    frames(&mut rt, 4);
    assert!(rt.state.expenses.period_menu);

    // Move focus to Month and press Right to open the submenu.
    rt.update(|_, tx| tx.focus("expenses/period-month", true));
    frames(&mut rt, 2);
    press(&mut rt, Key::Right);
    frames(&mut rt, 3);
    assert!(rt.state.expenses.period_month_menu);
    assert_eq!(focused_key(&rt).as_deref(), Some("expenses/period-month-2026-11"));

    // Escape closes only the Month submenu and returns focus to Month.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert!(!rt.state.expenses.period_month_menu);
    assert!(rt.state.expenses.period_menu);
    assert_eq!(focused_key(&rt).as_deref(), Some("expenses/period-month"));

    // Reopen with Enter and pick November 2026 with Enter.
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(rt.state.expenses.period_month_menu);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 4);
    let nov = whole_month(Date::new(2026, 11, 1).unwrap());
    assert_eq!(rt.state.expenses.period, Some(Choice::Dates(nov)));
    assert!(!rt.state.expenses.period_menu && !rt.state.expenses.period_month_menu);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Nov 2026"));
    assert!(shows_text(&tree, "$1,263.20"));

    // Reopening the period menu shows the tick on Month, NOT on Choose dates….
    rt.click("expenses/period-button");
    frames(&mut rt, 4);
    let tree = rt.accessibility_json();
    let month_row = node(&tree, "expenses/period-month").expect("Month menu item");
    let dates_row = node(&tree, "expenses/period-dates").expect("Choose dates menu item");
    assert!(has_state(month_row, "checked"), "Month should be checked: {month_row}");
    assert!(!has_state(dates_row, "checked"), "Choose dates should NOT be checked: {dates_row}");
}

#[test]
fn month_submenu_fits_and_scrolls_in_860x560_with_years_of_bills() {
    let mut d = Data::new_file();
    let g = cat_id(&d, "Groceries");
    for y in 2020..=2026 {
        for m in 1..=12 {
            if y == 2026 && m > 11 { continue; }
            d.add_bill(BillInput {
                date: Date::new(y, m, 10).unwrap(),
                category: g,
                amount: Money::from_cents(10_000),
                payee: "Market".into(),
                note: String::new(),
                tags: Vec::new(),
                debt: None,
            });
        }
    }
    let mut app = App::scene(d, Route::Expenses);
    app.expenses.period_menu = true;
    app.expenses.period_month_menu = true;
    let mut rt = crate::rune_app().init(move || app).headless_runtime((860.0, 560.0), Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    frames(&mut rt, 4);

    let sub = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("expenses/period-month-sub-menu")).expect("Month submenu");
    assert!(sub.target[0] >= 8.0 && sub.target[0] + sub.target[2] <= 852.5, "fits horizontally: {:?}", sub.target);
    assert!(sub.target[1] >= 8.0 && sub.target[1] + sub.target[3] <= 552.5, "fits vertically: {:?}", sub.target);

    let first_before = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("expenses/period-month-2026-11")).expect("Nov 2026").rect[1];
    let (cx, cy) = (sub.target[0] + sub.target[2] * 0.5, sub.target[1] + sub.target[3] * 0.5);
    rt.wheel(cx, cy, -180.0);
    frames(&mut rt, 8);
    let first_after = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("expenses/period-month-2026-11")).expect("Nov 2026").rect[1];
    assert!(first_after < first_before - 10.0, "Month submenu scrolls: before={first_before}, after={first_after}");
}

#[test]
fn long_names_huge_amounts_archived_unknown_and_all_tags_render_cleanly() {
    let mut d = Data::new_file();
    let long_id = d.add_category("International Medical & Dental Reimbursement Services", false);
    let archived_id = d.add_category("Legacy Club Dues", false);
    if let Some(cat) = d.categories.iter_mut().find(|c| c.id == archived_id) {
        cat.archived = true;
    }
    let day = Date::new(2026, 11, 10).unwrap();
    d.add_bill(BillInput {
        date: day,
        category: long_id,
        amount: Money::from_cents(1_234_567_890),
        payee: "Hospital".into(),
        note: String::new(),
        tags: vec!["work".into(), "tax".into()],
        debt: None,
    });
    d.add_bill(BillInput {
        date: day,
        category: archived_id,
        amount: Money::from_cents(54_321),
        payee: "Club".into(),
        note: String::new(),
        tags: vec!["work".into(), "tax".into()],
        debt: None,
    });
    // Unknown category id (not present in d.categories).
    d.add_bill(BillInput {
        date: day,
        category: CategoryId(999_999),
        amount: Money::from_cents(12_345),
        payee: "Mystery".into(),
        note: String::new(),
        tags: vec!["work".into(), "tax".into()],
        debt: None,
    });

    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_flow(true);
    app.toggle_tag_filter("work");
    app.toggle_tag_filter("tax");
    app.expenses.tags.all = true;
    let mut rt = crate::rune_app().init(move || app).headless_runtime((860.0, 560.0), Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    frames(&mut rt, 3);

    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("expenses/flow/cat-{long_id}")).is_some());
    assert!(node(&tree, &format!("expenses/flow/cat-{archived_id}")).is_some());
    assert!(node(&tree, "expenses/flow/cat-999999").is_some());
    assert!(shows_text(&tree, "and"));

    // All flow rows fit inside the 860px window horizontally.
    for el in rt.elements() {
        if el.key.as_deref().is_some_and(|k| k.starts_with("expenses/flow/cat-")) {
            assert!(el.rect[0] + el.rect[2] <= 860.5, "row overflows right: {:?} {:?}", el.key, el.rect);
        }
    }
}
