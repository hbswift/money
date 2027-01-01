//! Headless UI tests for Spending Flow scrolling, focus, hit-testing, Escape, and state
//! invariants (checking on-screen bounds with real clicks and real key presses).

use rune::{Env, Key, KeyEvent, Runtime};

use super::View;
use crate::app::{App, Route};
use crate::model::expenses::{BillInput, Period, Scope};
use crate::model::flow::FlowKind;
use crate::model::periods::{Choice, whole_month};
use crate::model::{CategoryId, Data, Date, Money, demo};
use crate::testutil::{DT, focused_key, frames, press, runtime};

fn cat_id(d: &Data, name: &str) -> CategoryId {
    d.categories.iter().find(|c| c.name == name).map(|c| c.id).unwrap_or_else(|| panic!("no category {name}"))
}

fn small_runtime(app: App) -> Runtime<App> {
    let mut rt = crate::rune_app().init(move || app).headless_runtime((860.0, 560.0), Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt
}

fn rect_of(rt: &Runtime<App>, key: &str) -> [f32; 4] {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("missing element {key}")).rect
}

fn in_page_view(rt: &Runtime<App>, key: &str) -> bool {
    let page = rect_of(rt, "expenses/page");
    let r = rect_of(rt, key);
    r[1] >= page[1] - 2.0 && r[1] + r[3] <= page[1] + page[3] + 2.0
}

fn space(rt: &mut Runtime<App>) {
    rt.key(KeyEvent::from(Key::Text(" ".into())));
    frames(rt, 3);
}

fn focused_path(rt: &Runtime<App>) -> Option<String> {
    rt.elements().into_iter().find(|e| e.focused).map(|e| e.path)
}

#[test]
fn bars_flow_switch_keeps_by_category_in_view_and_preserves_focus() {
    let mut rt = small_runtime(App::scene(demo::data(), Route::Expenses));
    // Scroll Bars down to By category so scroll_y is well past 0.
    rt.update(|_, tx| tx.scroll_key_to("expenses/yoy-total", 14.0));
    frames(&mut rt, 3);
    assert!(in_page_view(&rt, "expenses/yoy-total"));

    // Keyboard switch: focus Bars segment, press Right to switch to Flow.
    rt.update(|_, tx| tx.focus_in("expenses/by-category-mode", "segment0", true));
    frames(&mut rt, 2);
    press(&mut rt, Key::Right);
    frames(&mut rt, 3);
    assert!(rt.state.expenses.flow.on);
    assert_eq!(focused_key(&rt).as_deref(), Some("segment1"));
    assert!(focused_path(&rt).as_deref().is_some_and(|p| p.contains("by-category-mode")), "focus stayed on Bars/Flow: {:?}", focused_path(&rt));
    assert!(in_page_view(&rt, "expenses/flow/header"), "By category heading must be in view");
    let page = rect_of(&rt, "expenses/page");
    let diag = rect_of(&rt, "expenses/flow/diagram");
    assert!(diag[1] >= page[1] && diag[1] < page[1] + page[3], "diagram must be in viewport, not above: {diag:?} vs {page:?}");

    // Switch back Flow -> Bars with Left: By category stays in view and focus stays on control.
    press(&mut rt, Key::Left);
    frames(&mut rt, 3);
    assert!(!rt.state.expenses.flow.on);
    assert_eq!(focused_key(&rt).as_deref(), Some("segment0"));
    assert!(focused_path(&rt).as_deref().is_some_and(|p| p.contains("by-category-mode")), "focus stayed on Bars/Flow: {:?}", focused_path(&rt));
    assert!(in_page_view(&rt, "expenses/yoy-total"), "Bars By category heading must be in view");
    let yoy = rect_of(&rt, "expenses/yoy");
    assert!(yoy[1] >= page[1] - 2.0 && yoy[1] + 80.0 <= page[1] + page[3], "Bars By category body in view: {yoy:?} vs {page:?}");

    // Mouse click from scrolled Bars to Flow must also keep By category in view and never jump focus to Bills tab.
    rt.click("expenses/by-category-mode/segment1");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.flow.on);
    assert!(in_page_view(&rt, "expenses/flow/header"));
    assert!(focused_path(&rt).as_deref().is_none_or(|p| !p.contains("lower-tabs")), "focus must not jump to Bills tab: {:?}", focused_path(&rt));
}

#[test]
fn clicking_category_reveals_top_of_lower_and_escape_returns_row_into_view() {
    let mut app = App::scene(demo::data(), Route::Expenses);
    app.set_expenses_flow(true);
    let mut rt = small_runtime(app);
    let groceries = cat_id(&rt.state.data, "Groceries");
    let key = format!("expenses/flow/cat-{groceries}");

    // Activate Groceries via keyboard so it holds focus.
    rt.update({
        let k = key.clone();
        move |_, tx| tx.focus(k, true)
    });
    frames(&mut rt, 2);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.category, Some(groceries));
    // The top of expenses/lower (tabs + filters) must be in view, not scrolled past above!
    assert!(in_page_view(&rt, "expenses/lower/head"), "lower head must be visible in viewport");
    assert!(in_page_view(&rt, "expenses/lower-tabs"), "lower tabs must be visible in viewport");

    // Escape clears category and brings Groceries row back into view while keeping focus on it.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.category, None);
    assert_eq!(focused_key(&rt).as_deref(), Some(key.as_str()));
    assert!(in_page_view(&rt, &key), "Groceries row must scroll back into view on Escape");
}

#[test]
fn utilities_keyboard_focuses_first_row_and_pointer_click_leaves_no_ring() {
    let mut app = App::scene(demo::data(), Route::Expenses);
    app.set_expenses_flow(true);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    // Keyboard open of Utilities focuses the first utility row with visible keyboard focus.
    let first_util = rt.state.data.spending_flow(Period::year(2026), Scope::Utilities, 9).items[0].kind;
    let FlowKind::Category(first_id) = first_util else { panic!("expected utility category") };
    let first_key = format!("expenses/flow/cat-{first_id}");
    rt.update(|_, tx| tx.focus("expenses/flow/utilities", true));
    frames(&mut rt, 2);
    space(&mut rt);
    assert_eq!(rt.state.expenses.scope, Scope::Utilities);
    assert_eq!(focused_key(&rt).as_deref(), Some(first_key.as_str()));
    assert_eq!(rt.state.expenses.flow.focus, Some(first_util));

    // Escape back, then open Utilities by mouse click: NO keyboard ring (`flow.focus == None`).
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.scope, Scope::All);
    rt.click("expenses/flow/utilities");
    rt.pointer_move(1.0, 1.0);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.scope, Scope::Utilities);
    assert_eq!(rt.state.expenses.flow.focus, None, "pointer click must not leave keyboard ring");

    // When all utilities net to a refund (no positive utility rows), keyboard open focuses first refund row.
    let mut d = Data::new_file();
    let elec = cat_id(&d, "Electricity");
    let g = cat_id(&d, "Groceries");
    let day = Date::new(2026, 11, 5).unwrap();
    d.add_bill(BillInput { date: day, category: g, amount: Money::from_cents(20_000), payee: "Market".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: day, category: elec, amount: Money::from_cents(-5_000), payee: "Power".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    let mut app2 = App::scene(d, Route::Expenses);
    app2.set_expenses_flow(true);
    let mut rt2 = runtime(app2);
    rt2.frame(0.0);
    frames(&mut rt2, 3);
    rt2.update(|_, tx| tx.focus("expenses/flow/refund-utilities", true));
    frames(&mut rt2, 2);
    space(&mut rt2);
    assert_eq!(rt2.state.expenses.scope, Scope::Utilities);
    assert_eq!(focused_key(&rt2).as_deref(), Some(format!("expenses/flow/refund-{elec}").as_str()));

    // Escape from Utilities opened from refund row returns focus to refund-utilities!
    press(&mut rt2, Key::Escape);
    frames(&mut rt2, 3);
    assert_eq!(rt2.state.expenses.scope, Scope::All);
    assert_eq!(focused_key(&rt2).as_deref(), Some("expenses/flow/refund-utilities"));
}

#[test]
fn escape_from_utilities_opened_in_more_categories_reopens_list_in_one_step() {
    let mut d = Data::new_file();
    let day = Date::new(2026, 11, 5).unwrap();
    for i in 1..=11 {
        let id = d.add_category(&format!("Big {i:02}"), false);
        d.add_bill(BillInput { date: day, category: id, amount: Money::from_cents(10_000 + i * 1_000), payee: "Shop".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    }
    let elec = cat_id(&d, "Electricity");
    d.add_bill(BillInput { date: day, category: elec, amount: Money::from_cents(500), payee: "Power".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });

    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_flow(true);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    rt.click("expenses/flow/more");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.flow.overflow);
    rt.update(|_, tx| tx.focus("expenses/flow/overflow-utilities", true));
    frames(&mut rt, 2);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.scope, Scope::Utilities);
    assert!(!rt.state.expenses.flow.overflow);

    // One Escape returns directly to More categories with focus on overflow-utilities.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.scope, Scope::All);
    assert!(rt.state.expenses.flow.overflow);
    assert_eq!(focused_key(&rt).as_deref(), Some("expenses/flow/overflow-utilities"));

    // Second Escape leaves More categories back to expenses/flow/more.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert!(!rt.state.expenses.flow.overflow);
    assert_eq!(focused_key(&rt).as_deref(), Some("expenses/flow/more"));
}

#[test]
fn arrows_home_end_scroll_target_rows_into_view() {
    let mut d = demo::data();
    let day = Date::new(2026, 11, 5).unwrap();
    let subs = cat_id(&d, "Subscriptions");
    d.add_bill(BillInput { date: day, category: subs, amount: Money::from_cents(-42_000), payee: "Refund".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    for i in 1..=16 {
        let id = d.add_category(&format!("Extra {i:02}"), false);
        d.add_bill(BillInput { date: day, category: id, amount: Money::from_cents(1_000 + i * 20), payee: "Shop".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    }
    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_flow(true);
    let mut rt = small_runtime(app);

    let g = cat_id(&rt.state.data, "Groceries");
    let top_key = format!("expenses/flow/cat-{g}");
    let refund_key = format!("expenses/flow/refund-{subs}");
    rt.update({
        let k = top_key.clone();
        move |_, tx| tx.focus(k, true)
    });
    frames(&mut rt, 2);
    // End jumps to the refund row below the diagram and scrolls it into view.
    press(&mut rt, Key::End);
    frames(&mut rt, 3);
    assert_eq!(focused_key(&rt).as_deref(), Some(refund_key.as_str()));
    assert!(in_page_view(&rt, &refund_key), "End must scroll refund row into view");
    // Home jumps back to the top row and scrolls it into view.
    press(&mut rt, Key::Home);
    frames(&mut rt, 3);
    assert_eq!(focused_key(&rt).as_deref(), Some(top_key.as_str()));
    assert!(in_page_view(&rt, &top_key), "Home must scroll top row into view");

    // In More categories, End scrolls the last overflow row into view.
    rt.click("expenses/flow/more");
    frames(&mut rt, 3);
    let first_ov = rt.elements().into_iter().filter_map(|e| e.key).find(|k| k.starts_with("expenses/flow/overflow-cat-")).expect("first overflow");
    let last_ov = rt.elements().into_iter().filter_map(|e| e.key).rfind(|k| k.starts_with("expenses/flow/overflow-cat-")).expect("last overflow");
    rt.update({
        let k = first_ov.clone();
        move |_, tx| tx.focus(k, true)
    });
    frames(&mut rt, 2);
    press(&mut rt, Key::End);
    frames(&mut rt, 3);
    assert_eq!(focused_key(&rt).as_deref(), Some(last_ov.as_str()));
    assert!(in_page_view(&rt, &last_ov), "End in More categories must scroll last row into view");
}

#[test]
fn mouse_click_and_canvas_press_hit_test_without_stuck_ring() {
    let mut app = App::scene(demo::data(), Route::Expenses);
    app.set_expenses_flow(true);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    // Mouse click on a category row then moving pointer away leaves no keyboard ring or dimmed ribbons.
    let g = cat_id(&rt.state.data, "Groceries");
    let g_key = format!("expenses/flow/cat-{g}");
    rt.click(&g_key);
    rt.pointer_move(1.0, 1.0);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.category, Some(g));
    assert_eq!(rt.state.expenses.flow.focus, None, "mouse click must not set flow.focus");
    assert_eq!(rt.state.expenses.flow.hover, None, "hover clears when pointer leaves");

    // Canvas press hit-tests the press point itself, not stale hover.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.category, None);
    let canvas = rect_of(&rt, "expenses/flow/canvas");
    // Hover near top-right of canvas (Groceries), then click directly in empty bottom-left corner without moving.
    rt.pointer_move(canvas[0] + canvas[2] - 4.0, canvas[1] + 20.0);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.flow.hover, Some(FlowKind::Category(g)));
    let empty_x = canvas[0] + 20.0;
    let empty_y = canvas[1] + canvas[3] - 4.0;
    rt.pointer_down(empty_x, empty_y);
    rt.pointer_up(empty_x, empty_y);
    rt.frame(DT);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.category, None, "pressing empty canvas space must not act on stale hover");
}

#[test]
fn overflow_lifecycle_escape_visibility_and_hand_utilities_scope() {
    // 10 positive categories: at 1180 (cap 9) overflow has 2 rows; at 1800 (cap 12) all 10 fit.
    let mut d = Data::new_file();
    let day = Date::new(2026, 11, 5).unwrap();
    let mut extra_bills = Vec::new();
    for i in 1..=10 {
        let id = d.add_category(&format!("Cat {i:02}"), false);
        let b = d.add_bill(BillInput { date: day, category: id, amount: Money::from_cents(2_000 + i * 500), payee: "Shop".into(), note: String::new(), tags: vec!["trip".into()], debt: None, splits: Vec::new() });
        extra_bills.push(b);
    }
    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_flow(true);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    // Opening More categories then switching view or starting a drill or toggling Any/All closes it.
    rt.click("expenses/flow/more");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.flow.overflow);
    rt.click("expenses/view/segment1");
    frames(&mut rt, 2);
    assert!(!rt.state.expenses.flow.overflow, "set_expenses_view closes overflow");
    rt.click("expenses/view/segment0");
    frames(&mut rt, 2);
    rt.click("expenses/flow/more");
    frames(&mut rt, 3);
    rt.update(|s, _| s.start_drill(None, Period::year(2026)));
    frames(&mut rt, 2);
    assert!(!rt.state.expenses.flow.overflow, "start_drill closes overflow");
    rt.update(|s, _| s.end_drill());
    frames(&mut rt, 2);

    rt.click("expenses/flow/more");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.flow.overflow);
    rt.update(|s, _| s.set_tags_all(true));
    frames(&mut rt, 2);
    assert!(!rt.state.expenses.flow.overflow, "changing Any/All closes overflow");

    // Deleting a bill that still leaves overflow rows keeps More categories open;
    // deleting one more so all remaining fit hides overflow and Escape skips FlowOverflow!
    let extra = rt.state.data.add_category("Cat 11", false);
    let b11 = rt.state.data.add_bill(BillInput { date: day, category: extra, amount: Money::from_cents(1_000), payee: "Shop".into(), note: String::new(), tags: vec!["trip".into()], debt: None, splits: Vec::new() });
    frames(&mut rt, 2);
    rt.update(|s, _| s.toggle_tag_filter("trip"));
    frames(&mut rt, 2);
    rt.click("expenses/flow/more");
    frames(&mut rt, 3);
    assert!(rt.state.flow_overflow_shown());

    // Delete b11 -> 10 remain (> 9) -> More categories stays open!
    rt.update(move |s, _| { s.ask_delete_bill(b11); s.confirm_delete_bill(); });
    frames(&mut rt, 2);
    assert!(rt.state.flow_overflow_shown(), "still has overflow rows, so stays open");

    // Delete extra_bills[0] -> 9 remain (<= 9) -> diagram shows, and Escape clears Tags (not silent FlowOverflow)!
    let b_drop = extra_bills[0];
    rt.update(move |s, _| { s.ask_delete_bill(b_drop); s.confirm_delete_bill(); });
    frames(&mut rt, 2);
    assert!(!rt.state.flow_overflow_shown());
    assert!(rt.find("expenses/flow/diagram").is_some());
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert!(!rt.state.expenses.tags.is_active(), "Escape must not be a silent FlowOverflow no-op");

    // Hand-chosen "Utilities only" is never undone by Escape.
    rt.click("expenses/scope/segment1");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.scope, Scope::Utilities);
    assert!(rt.state.expenses.flow.utilities_drill.is_none());
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.scope, Scope::Utilities, "hand-chosen Utilities only must stay on Escape");

    // Utilities drill in a period with NO utility bills still escapes back to All spending.
    let mut rt_util = runtime(App::scene(demo::data(), Route::Expenses));
    rt_util.frame(0.0);
    frames(&mut rt_util, 2);
    rt_util.update(|s, _| s.set_expenses_flow(true));
    frames(&mut rt_util, 2);
    rt_util.click("expenses/flow/utilities");
    frames(&mut rt_util, 2);
    assert_eq!(rt_util.state.expenses.scope, Scope::Utilities);
    rt_util.update(|s, _| s.set_spending_period(Choice::Dates(whole_month(Date::new(2024, 1, 1).unwrap()))));
    frames(&mut rt_util, 2);
    press(&mut rt_util, Key::Escape);
    frames(&mut rt_util, 2);
    assert_eq!(rt_util.state.expenses.scope, Scope::All);

    // Wider window hiding overflow also skips FlowOverflow on Escape.
    let mut d_wide = Data::new_file();
    for i in 1..=10 {
        let id = d_wide.add_category(&format!("W {i:02}"), false);
        d_wide.add_bill(BillInput { date: day, category: id, amount: Money::from_cents(2_000 + i * 100), payee: "S".into(), note: String::new(), tags: vec!["t".into()], debt: None, splits: Vec::new() });
    }
    let mut app_w = App::scene(d_wide, Route::Expenses);
    app_w.set_expenses_flow(true);
    app_w.toggle_tag_filter("t");
    let mut rt_w = runtime(app_w);
    rt_w.frame(0.0);
    frames(&mut rt_w, 2);
    rt_w.click("expenses/flow/more");
    frames(&mut rt_w, 2);
    assert!(rt_w.state.flow_overflow_shown());
    rt_w.set_viewport((1800.0, 1047.0), 1.0);
    frames(&mut rt_w, 3);
    assert!(!rt_w.state.flow_overflow_shown());
    assert!(rt_w.find("expenses/flow/diagram").is_some());
    press(&mut rt_w, Key::Escape);
    frames(&mut rt_w, 2);
    assert!(!rt_w.state.expenses.tags.is_active(), "Escape skips hidden FlowOverflow after widening window");
    assert_eq!(rt_w.state.expenses.view, View::Spending);
}

#[test]
fn opening_category_in_flow_clears_search_and_linked_filter_but_keeps_period_scope_tags() {
    let mut app = App::scene(crate::model::demo_more::tagged(), Route::Expenses);
    app.set_expenses_flow(true);
    let nov = Choice::Dates(whole_month(Date::new(2026, 9, 1).unwrap()));
    app.set_spending_period(nov);
    app.toggle_tag_filter("reimbursable");
    app.expenses.search = rune::TextEdit::new("zzzz-no-match");
    app.expenses.linked_only = true;
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    let transport = cat_id(&rt.state.data, "Transport");
    rt.click(&format!("expenses/flow/cat-{transport}"));
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.category, Some(transport));
    assert!(rt.state.expenses.search.text.is_empty(), "search must be cleared");
    assert!(!rt.state.expenses.linked_only, "linked_only must be cleared");
    assert_eq!(rt.state.expenses.period, Some(nov), "period kept");
    assert_eq!(rt.state.expenses.scope, Scope::All, "scope kept");
    assert!(rt.state.expenses.tags.has("reimbursable"), "tags kept");
    assert!(rt.find("expenses/bills/none").is_none(), "matching bills are shown, not an empty list");
}
