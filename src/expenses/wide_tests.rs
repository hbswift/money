//! The bill list beside the charts, in a large window: choosing a bill moves nothing, so a
//! double-click stays on the row it was made on.

use rune::{Env, Runtime};

use crate::app::{App, Route};
use crate::model::household::household;
use crate::model::{BillId, Date, demo, demo_more};
use crate::model::expenses::Period;
use crate::testutil::frames;

fn wide(app: App, size: (f32, f32)) -> Runtime<App> {
    let mut rt = crate::rune_app().init(move || app).headless_runtime(size, Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt
}

/// Where everything of Spending's is in the window: the list's header, rows and hint, and the
/// figures and charts around it. (Rows below the table's edge are mounted as they are needed.)
fn places(rt: &Runtime<App>) -> Vec<(String, [f32; 4])> {
    let table = rect(rt, "expenses/bills/table");
    let row = |k: &str| k.starts_with("bill-") || k.starts_with("expenses/bills/open-");
    rt.elements().into_iter().filter(|e| !e.exiting)
        .filter_map(|e| Some((e.key?, e.rect)))
        .filter(|(k, r)| if row(k) { r[1] < table[1] + table[3] } else { k.starts_with("expenses/") })
        .collect()
}

fn rect(rt: &Runtime<App>, key: &str) -> [f32; 4] {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("{key}")).rect
}

/// The `n`th bill in view, from the top.
fn nth(rt: &Runtime<App>, n: usize) -> BillId {
    let mut rows: Vec<(i32, BillId)> = rt.elements().into_iter()
        .filter_map(|e| Some((e.rect[1] as i32, super::bills::parse_row_id(e.key.as_deref()?)?))).collect();
    rows.sort();
    rows.get(n).map(|r| r.1).unwrap_or_else(|| panic!("row {n} of {}", rows.len()))
}

fn press_at(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_down(x, y);
    frames(rt, 4);
    rt.pointer_up(x, y);
    frames(rt, 4);
}

type Setup = (&'static str, fn() -> App);

const LISTS: &[Setup] = &[
    ("a plain list", || App::scene(demo::data(), Route::Expenses)),
    ("a tagged book", || App::scene(demo_more::tagged(), Route::Expenses)),
    ("a tag chosen", || {
        let mut s = App::scene(demo_more::tagged(), Route::Expenses);
        s.toggle_tag_filter("reimbursable");
        s
    }),
    ("a payee's bills", || {
        let mut s = App::scene(household(), Route::Expenses);
        s.expenses.payee = Some(crate::model::payees::key("Costco"));
        s
    }),
    ("a Cash flow month's bills", || {
        let day = |d| Date::new(2026, 10, d).unwrap_or_else(|| panic!("date"));
        let mut s = App::scene(household(), Route::Expenses);
        s.start_drill(None, Period { from: day(1), to: day(31) });
        s
    }),
];

#[test]
fn a_double_click_opens_the_bill_it_was_made_on() {
    std::thread::scope(|scope| {
        for (what, app) in LISTS {
            scope.spawn(move || [(1549.0, 900.0), (1728.0, 1080.0)].map(|size| double_click(&format!("{what} at {size:?}"), app(), size)));
        }
    });
}

fn double_click(what: &str, app: App, size: (f32, f32)) {
    let mut rt = wide(app, size);
    assert!(rect(&rt, "expenses/lower")[0] > rect(&rt, "expenses/charts")[0] + 100.0, "{what}: beside the charts");
    let before = places(&rt);
    let id = nth(&rt, 2);
    let r = rect(&rt, &super::bills::row_id(id));
    let at = (r[0] + r[2] * 0.4, r[1] + r[3] * 0.5);
    rt.pointer_move(at.0, at.1);
    press_at(&mut rt, at);
    assert_eq!(super::bills::selected(&rt.state, &[id]), Some(id), "{what}: chosen");
    let after = places(&rt);
    let moved: Vec<_> = before.iter().zip(&after).filter(|(a, b)| a != b).collect();
    assert!(moved.is_empty() && after.len() == before.len(), "{what}: choosing a bill moves {moved:?}");
    press_at(&mut rt, at);
    assert_eq!(rt.state.expenses.form.as_ref().and_then(|f| f.editing), Some(id), "{what}: the second press opens it");
}

/// Edit and Delete are under the list whether or not a bill is chosen, and work once one is.
#[test]
fn edit_and_delete_wait_under_the_list() {
    let mut rt = wide(App::scene(demo::data(), Route::Expenses), (1728.0, 1080.0));
    let table = rect(&rt, "expenses/bills/table");
    for key in ["expenses/bills/edit", "expenses/bills/delete"] {
        assert!(rect(&rt, key)[1] >= table[1] + table[3], "{key} is under the list");
    }
    rt.click("expenses/bills/edit");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.form.is_none(), "off with nothing chosen");
    let id = nth(&rt, 1);
    rt.click(&super::bills::row_id(id));
    frames(&mut rt, 3);
    rt.click("expenses/bills/delete");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.delete, Some(id));
}
