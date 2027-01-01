//! Headless UI tests for Spending Flow scrolling, focus restoration, hover/keyboard priority,
//! drill cleanup, and no-positive-streams tag display.

use rune::{Env, Key, Runtime};

use crate::app::{App, Route};
use crate::model::expenses::{BillInput, Scope};
use crate::model::flow::FlowKind;
use crate::model::periods::whole_month;
use crate::model::{BillId, CategoryId, Data, Date, Money, demo};
use crate::testutil::{DT, focused_key, frames, node, press, runtime, shows_text};

fn cat_id(d: &Data, name: &str) -> CategoryId {
    d.categories.iter().find(|c| c.name == name).map(|c| c.id).unwrap_or_else(|| panic!("no category {name}"))
}

pub(super) fn sized_runtime(app: App, size: (f32, f32)) -> Runtime<App> {
    let mut rt = crate::rune_app().init(move || app).headless_runtime(size, Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt
}

pub(super) fn rect_of(rt: &Runtime<App>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing element {key}"))
        .rect
}

pub(super) fn in_page_view(rt: &Runtime<App>, key: &str) -> bool {
    let page = rect_of(rt, "expenses/page");
    let r = rect_of(rt, key);
    r[1] >= page[1] - 2.0 && r[1] + r[3] <= page[1] + page[3] + 2.0
}

fn matching_bills(rt: &Runtime<App>) -> Vec<BillId> {
    let ui = &rt.state.expenses;
    let tagged = ui.tags.is_active().then(|| rt.state.data.tagged(&ui.tags));
    let d = tagged.as_ref().unwrap_or(&rt.state.data);
    let period = d.window(ui.choice(rt.state.today), rt.state.today).full;
    let mut ids = d.matching_in(period, ui.scope, ui.category, &ui.search.text);
    if ui.linked_only {
        ids.retain(|id| d.bill(*id).is_some_and(|b| b.debt.is_some()));
    }
    ids
}

/// Asserts that `expenses/lower/head` and the first three matching bills (or all of them if
/// fewer) are inside `expenses/page`, with the head above the bills.
pub(super) fn assert_head_and_bills_in_view(rt: &Runtime<App>, label: &str) {
    let page = rect_of(rt, "expenses/page");
    let head = rect_of(rt, "expenses/lower/head");
    assert!(
        head[1] >= page[1] - 2.0 && head[1] + head[3] <= page[1] + page[3] + 2.0,
        "{label}: lower/head out of view: head={head:?} page={page:?}"
    );
    let bills = matching_bills(rt);
    assert!(!bills.is_empty(), "{label}: expected at least one bill");
    let expected = bills.len().min(3);
    let mut prev_bottom = head[1] + head[3];
    for (i, id) in bills.iter().take(expected).enumerate() {
        let key = super::bills::row_id(*id);
        let r = rect_of(rt, &key);
        assert!(r[3] > 0.0, "{label}: bill {i} ({key}) has zero height: {r:?}");
        assert!(
            r[1] >= prev_bottom - 1.0,
            "{label}: bill {i} ({key}) is not below previous edge ({prev_bottom}): {r:?}"
        );
        assert!(
            r[1] >= page[1] - 2.0 && r[1] + r[3] <= page[1] + page[3] + 2.0,
            "{label}: bill {i} ({key}) out of page viewport: row={r:?} head={head:?} page={page:?}"
        );
        prev_bottom = r[1] + r[3];
    }
}

fn many_data_with_multi_bill_overflow() -> (Data, CategoryId, CategoryId) {
    let mut d = demo::data();
    let day = |m, dd| Date::new(2026, m, dd).unwrap();
    let dining = d.add_category("Dining out", false);
    d.add_bill(BillInput { date: day(11, 5), category: dining, amount: Money::from_cents(16_750), payee: "Bistro".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    let travel = d.add_category("Travel", false);
    for dd in 1..=4 {
        d.add_bill(BillInput { date: day(11, dd), category: travel, amount: Money::from_cents(3_500), payee: "Air".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    }
    for i in 1..=14 {
        let id = d.add_category(&format!("Extra {i:02}"), false);
        d.add_bill(BillInput { date: day(11, 6), category: id, amount: Money::from_cents(1_500 + i * 200), payee: "Shop".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    }
    (d, dining, travel)
}

#[test]
fn opening_category_shows_head_and_first_three_bills_at_both_sizes_from_all_sources() {
    // 1. Diagram at 860x560 (Groceries has >3 bills) and at 1180x760 (minimal scroll).
    for (size, label) in [((860.0, 560.0), "diagram 860x560"), ((1180.0, 760.0), "diagram 1180x760")] {
        let mut app = App::scene(demo::data(), Route::Expenses);
        app.set_expenses_flow(true);
        let mut rt = sized_runtime(app, size);
        let groceries = cat_id(&rt.state.data, "Groceries");
        let diag_before = rect_of(&rt, "expenses/flow/diagram")[1];

        rt.click(&format!("expenses/flow/cat-{groceries}"));
        frames(&mut rt, 2);
        rt.settle_all();
        rt.frame(DT);
        assert_eq!(rt.state.expenses.category, Some(groceries));
        assert_head_and_bills_in_view(&rt, label);

        if size.0 >= 1180.0 {
            let diag_after = rect_of(&rt, "expenses/flow/diagram")[1];
            let shift = (diag_before - diag_after).abs();
            assert!(
                shift < 80.0,
                "1180x760 main diagram should not jump far when bills already fit: shift={shift} (before={diag_before}, after={diag_after})"
            );
        }
    }

    // 2. Refund row at both sizes.
    for (size, label) in [((860.0, 560.0), "refund 860x560"), ((1180.0, 760.0), "refund 1180x760")] {
        let mut d = demo::data();
        let subs = cat_id(&d, "Subscriptions");
        d.add_bill(BillInput {
            date: Date::new(2026, 11, 20).unwrap(),
            category: subs,
            amount: Money::from_cents(-42_000),
            payee: "StreamFlix".into(),
            note: "Refund".into(),
            tags: Vec::new(),
            debt: None, splits: Vec::new()
        });
        let mut app = App::scene(d, Route::Expenses);
        app.set_expenses_flow(true);
        let mut rt = sized_runtime(app, size);
        rt.update({
            let k = format!("expenses/flow/refund-{subs}");
            move |_, tx| tx.scroll_into_view_in("expenses/page", k)
        });
        frames(&mut rt, 3);
        rt.click(&format!("expenses/flow/refund-{subs}"));
        frames(&mut rt, 2);
        rt.settle_all();
        rt.frame(DT);
        assert_eq!(rt.state.expenses.category, Some(subs));
        assert_head_and_bills_in_view(&rt, label);
    }

    // 3. More categories at both sizes (1-bill Dining out and 4-bill Travel).
    for (size, tag) in [((860.0, 560.0), "860x560"), ((1180.0, 760.0), "1180x760")] {
        let (d, dining, travel) = many_data_with_multi_bill_overflow();
        let mut app = App::scene(d, Route::Expenses);
        app.set_expenses_flow(true);
        let mut rt = sized_runtime(app, size);
        rt.update(|_, tx| tx.scroll_into_view_in("expenses/page", "expenses/flow/more"));
        frames(&mut rt, 3);
        rt.click("expenses/flow/more");
        frames(&mut rt, 3);
        assert!(rt.state.expenses.flow.overflow);

        rt.click(&format!("expenses/flow/overflow-cat-{dining}"));
        frames(&mut rt, 2);
        rt.settle_all();
        rt.frame(DT);
        assert_eq!(rt.state.expenses.category, Some(dining));
        assert_head_and_bills_in_view(&rt, &format!("overflow 1-bill {tag}"));

        // Scroll back to Travel in More categories and open a 4-bill category.
        rt.update({
            let k = format!("expenses/flow/overflow-cat-{travel}");
            move |_, tx| tx.scroll_into_view_in("expenses/page", k)
        });
        frames(&mut rt, 3);
        rt.click(&format!("expenses/flow/overflow-cat-{travel}"));
        frames(&mut rt, 2);
        rt.settle_all();
        rt.frame(DT);
        assert_eq!(rt.state.expenses.category, Some(travel));
        assert_head_and_bills_in_view(&rt, &format!("overflow 4-bill {tag}"));
    }
}

#[test]
fn opening_utilities_or_more_while_scrolled_brings_start_into_view() {
    // 860x560: expenses-flow scrolled 130, then Utilities.
    let mut app = App::scene(demo::data(), Route::Expenses);
    app.set_expenses_flow(true);
    let mut rt = sized_runtime(app, (860.0, 560.0));
    rt.update(|_, tx| tx.scroll_to_y("expenses/page", 130.0));
    frames(&mut rt, 3);
    assert!(!in_page_view(&rt, "expenses/flow/header"), "precondition: header scrolled above viewport");

    rt.click("expenses/flow/utilities");
    frames(&mut rt, 4);
    assert_eq!(rt.state.expenses.scope, Scope::Utilities);
    assert!(in_page_view(&rt, "expenses/flow/header"), "Utilities header must be in view");
    let first_key = focused_key(&rt).expect("first utility row focused");
    assert!(first_key.starts_with("expenses/flow/cat-"), "unexpected focused key: {first_key}");
    assert!(in_page_view(&rt, &first_key), "focused utility row must be in view");

    // 860x560: expenses-flow-many scrolled 230, then More categories.
    let (d, _, _) = many_data_with_multi_bill_overflow();
    let mut app2 = App::scene(d, Route::Expenses);
    app2.set_expenses_flow(true);
    let mut rt2 = sized_runtime(app2, (860.0, 560.0));
    rt2.update(|_, tx| tx.scroll_to_y("expenses/page", 230.0));
    frames(&mut rt2, 3);
    assert!(!in_page_view(&rt2, "expenses/flow/header"), "precondition: header scrolled above viewport");

    rt2.click("expenses/flow/more");
    frames(&mut rt2, 4);
    assert!(rt2.state.expenses.flow.overflow);
    assert_eq!(focused_key(&rt2).as_deref(), Some("expenses/flow/back"));
    assert!(in_page_view(&rt2, "expenses/flow/back"), "Back button must be in view");
    assert!(in_page_view(&rt2, "expenses/flow/overflow-head"), "More categories heading must be in view");
}

#[test]
fn end_drill_clears_utilities_drill_overflow_and_category_from() {
    let mut app = App::scene(demo::data(), Route::Expenses);
    app.set_expenses_flow(true);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    // 1. Pick Utilities only by hand.
    rt.click("expenses/scope/segment1");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.scope, Scope::Utilities);
    assert!(rt.state.expenses.flow.utilities_drill.is_none());

    // 2. From Cash flow open a month's bills.
    let nov = whole_month(Date::new(2026, 11, 1).unwrap());
    rt.update(move |s, tx| s.show_bills_for(nov, false, tx));
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.scope, Scope::All);
    assert!(rt.state.expenses.drill.is_some());

    // 3. Click Utilities in Flow.
    rt.click("expenses/flow/utilities");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.scope, Scope::Utilities);
    assert!(rt.state.expenses.flow.utilities_drill.is_some());

    // 4. Remove the dates chip (calls end_drill).
    rt.update(|_, tx| tx.scroll_into_view_in("expenses/page", "expenses/drill-dates/remove"));
    frames(&mut rt, 3);
    rt.click("expenses/drill-dates/remove");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.drill.is_none());
    assert_eq!(rt.state.expenses.scope, Scope::Utilities);
    assert!(rt.state.expenses.flow.utilities_drill.is_none(), "end_drill must clear utilities_drill");
    assert!(rt.state.expenses.flow.category_from.is_none());
    assert!(!rt.state.expenses.flow.overflow);

    // 5. Escape must NOT undo the hand-chosen Utilities only scope.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.scope, Scope::Utilities, "Escape must keep hand-chosen Utilities only");
}

#[test]
fn escape_after_bill_list_or_ribbon_click_restores_focus_to_category_row() {
    let mut app = App::scene(demo::data(), Route::Expenses);
    app.set_expenses_flow(true);
    let mut rt = sized_runtime(app, (860.0, 560.0));
    let groceries = cat_id(&rt.state.data, "Groceries");
    let g_key = format!("expenses/flow/cat-{groceries}");

    // Path 1: open Groceries, then click a bill in the bill table so focus moves away.
    rt.click(&g_key);
    frames(&mut rt, 4);
    assert_eq!(rt.state.expenses.category, Some(groceries));
    let first_bill = super::bills::row_id(matching_bills(&rt)[0]);
    rt.click(&first_bill);
    frames(&mut rt, 3);
    assert_ne!(focused_key(&rt).as_deref(), Some(g_key.as_str()), "focus moved to bill list");

    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.category, None);
    assert_eq!(focused_key(&rt).as_deref(), Some(g_key.as_str()), "Escape returns focus to Groceries row");
    assert_eq!(rt.state.expenses.flow.focus, Some(FlowKind::Category(groceries)), "ring visible on keyboard Escape");
    assert!(in_page_view(&rt, &g_key), "Groceries row scrolled back into view");

    // Path 2: open Groceries by clicking its ribbon on the canvas (focus is nowhere on rows).
    rt.update(|_, tx| tx.blur());
    frames(&mut rt, 2);
    let canvas = rect_of(&rt, "expenses/flow/canvas");
    let g_rect = rect_of(&rt, &g_key);
    let (rx, ry) = (canvas[0] + canvas[2] - 4.0, g_rect[1] + g_rect[3] * 0.5);
    rt.pointer_move(rx, ry);
    frames(&mut rt, 2);
    rt.pointer_down(rx, ry);
    rt.pointer_up(rx, ry);
    rt.frame(DT);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.category, Some(groceries));
    assert_ne!(focused_key(&rt).as_deref(), Some(g_key.as_str()));

    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.category, None);
    assert_eq!(focused_key(&rt).as_deref(), Some(g_key.as_str()), "Escape after ribbon click focuses row");
    assert_eq!(rt.state.expenses.flow.focus, Some(FlowKind::Category(groceries)));
    assert!(in_page_view(&rt, &g_key));

    // Path 3: non-keyboard escape_bill_category focuses row without a keyboard ring.
    rt.click(&g_key);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.category, Some(groceries));
    rt.update(|s, tx| s.escape_bill_category(tx));
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.category, None);
    assert_eq!(focused_key(&rt).as_deref(), Some(g_key.as_str()));
    assert_eq!(rt.state.expenses.flow.focus, None, "non-keyboard return leaves no focus ring");
}

#[test]
fn keyboard_focus_beats_resting_pointer_until_pointer_moves_again() {
    let mut app = App::scene(demo::data(), Route::Expenses);
    app.set_expenses_flow(true);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    let groceries = cat_id(&rt.state.data, "Groceries");
    let g_key = format!("expenses/flow/cat-{groceries}");
    let g_rect = rect_of(&rt, &g_key);
    let (gx, gy) = (g_rect[0] + g_rect[2] * 0.5, g_rect[1] + g_rect[3] * 0.5);

    // Rest the pointer on Groceries row.
    rt.pointer_move(gx, gy);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.flow.hover, Some(FlowKind::Category(groceries)));

    // Give Groceries keyboard focus and press Down to move to Utilities while pointer stays still.
    rt.update({
        let k = g_key.clone();
        move |_, tx| tx.focus(k, true)
    });
    frames(&mut rt, 2);
    press(&mut rt, Key::Down);
    frames(&mut rt, 2);
    assert_eq!(focused_key(&rt).as_deref(), Some("expenses/flow/utilities"));
    assert_eq!(rt.state.expenses.flow.focus, Some(FlowKind::Utilities));
    assert_eq!(rt.state.expenses.flow.hover, None, "resting pointer must not keep old ribbon highlighted");

    // Moving the pointer slightly over Groceries reclaims hover.
    rt.pointer_move(gx + 3.0, gy);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.flow.hover, Some(FlowKind::Category(groceries)));

    // Same when pointer rests on a ribbon in the canvas.
    let canvas = rect_of(&rt, "expenses/flow/canvas");
    let (cx, cy) = (canvas[0] + canvas[2] - 4.0, canvas[1] + 20.0);
    rt.pointer_move(cx, cy);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.flow.hover, Some(FlowKind::Category(groceries)));
    press(&mut rt, Key::Down);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.flow.hover, None, "arrow key clears canvas hover too");
    assert!(rt.state.expenses.flow.focus.is_some());
    rt.pointer_move(cx - 2.0, cy);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.flow.hover, Some(FlowKind::Category(groceries)));
}

#[test]
fn no_positive_streams_total_shows_active_tags_with_any_and_all_wording() {
    let mut d = Data::new_file();
    let subs = cat_id(&d, "Subscriptions");
    let day = Date::new(2026, 11, 10).unwrap();
    d.add_bill(BillInput {
        date: day,
        category: subs,
        amount: Money::from_cents(-9_583),
        payee: "StreamFlix".into(),
        note: "Refund".into(),
        tags: vec!["trip".into(), "tax".into()],
        debt: None, splits: Vec::new()
    });
    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_flow(true);
    app.toggle_tag_filter("trip");
    app.toggle_tag_filter("tax");
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    let tree = rt.accessibility_json();
    let tags = node(&tree, "expenses/flow/tags").expect("tag line in no-positive view");
    assert!(shows_text(tags, "Tagged"));
    assert!(shows_text(tags, "trip"));
    assert!(shows_text(tags, "tax"));
    assert!(shows_text(tags, "or"), "any-tags wording: {tags}");
    assert!(!shows_text(tags, "and"));

    rt.update(|s, _| s.set_tags_all(true));
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    let tags = node(&tree, "expenses/flow/tags").expect("tag line in no-positive view (all)");
    assert!(shows_text(tags, "and"), "all-tags wording: {tags}");
    assert!(!shows_text(tags, "or"));
}

#[test]
fn opening_category_resets_scrolled_bill_table_to_top() {
    let mut app = App::scene(demo::data(), Route::Expenses);
    app.set_expenses_flow(true);
    let mut rt = sized_runtime(app, (1180.0, 760.0));
    let groceries = cat_id(&rt.state.data, "Groceries");
    let all_bills = matching_bills(&rt);
    assert!(all_bills.len() > 25, "demo data should have many bills to scroll");
    let first_all_key = super::bills::row_id(all_bills[0]);

    // Bring the bill table into view so wheel events hit its viewport.
    rt.update(|_, tx| tx.scroll_to_y("expenses/page", 600.0));
    frames(&mut rt, 4);
    let vp_rect = |rt: &Runtime<App>| {
        let els = rt.elements();
        let table = els
            .iter()
            .find(|e| e.key.as_deref() == Some("expenses/bills/table"))
            .expect("bill table");
        let prefix = format!("{}/", table.path);
        els.into_iter()
            .find(|e| {
                e.path.starts_with(&prefix)
                    && e.key.as_deref() == Some("viewport")
                    && e.path.contains("viewport-scroll-area")
            })
            .expect("bill table viewport")
            .rect
    };
    let vp_before = vp_rect(&rt);
    let first_before = rect_of(&rt, &first_all_key);
    assert!(
        first_before[1] >= vp_before[1] - 2.0 && first_before[1] + first_before[3] <= vp_before[1] + vp_before[3] + 2.0,
        "precondition: newest bill starts inside table viewport: row={first_before:?} vp={vp_before:?}"
    );

    // Wheel the bill table well down and assert it really scrolled.
    let (cx, cy) = (vp_before[0] + vp_before[2] * 0.5, vp_before[1] + vp_before[3] * 0.5);
    for _ in 0..8 {
        rt.wheel(cx, cy, -240.0);
        frames(&mut rt, 2);
    }
    rt.settle_all();
    rt.frame(DT);
    let vp_after_wheel = vp_rect(&rt);
    let first_still_in_vp = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(first_all_key.as_str()))
        .is_some_and(|e| e.rect[1] + e.rect[3] > vp_after_wheel[1] + 2.0);
    assert!(!first_still_in_vp, "bill table must have scrolled past its first bill");

    // Scroll back to the Flow diagram and click Groceries.
    rt.update(|_, tx| tx.scroll_to_y("expenses/page", 0.0));
    frames(&mut rt, 4);
    rt.click(&format!("expenses/flow/cat-{groceries}"));
    frames(&mut rt, 2);
    rt.settle_all();
    rt.frame(DT);
    assert_eq!(rt.state.expenses.category, Some(groceries));

    // The first three Groceries bills must lie inside both the table's viewport and expenses/page.
    assert_head_and_bills_in_view(&rt, "scrolled table -> Groceries");
    let vp = vp_rect(&rt);
    let groceries_bills = matching_bills(&rt);
    assert!(groceries_bills.len() >= 3, "expected at least 3 Groceries bills");
    for (i, id) in groceries_bills.iter().take(3).enumerate() {
        let key = super::bills::row_id(*id);
        let r = rect_of(&rt, &key);
        assert!(
            r[1] >= vp[1] - 2.0 && r[1] + r[3] <= vp[1] + vp[3] + 2.0,
            "Groceries bill {i} ({key}) out of table viewport: row={r:?} vp={vp:?}"
        );
    }
}
