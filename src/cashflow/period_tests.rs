//! Review round 3: Cash flow's dates (Gemini 3, the Income view for dates that haven't come;
//! Gemini 6, one Add income…).

use crate::app::{App, Route};
use crate::model::expenses::Period;
use crate::model::household::household;
use crate::model::periods::Choice;
use crate::model::Date;
use crate::testutil::{frames, node, runtime, shows_text};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("date"))
}

/// Gemini 3: dates after today on Income are "These dates haven't arrived yet", as on By
/// month; the picker names them the right way round, and Choose dates starts on them.
#[test]
fn income_for_dates_that_havent_come_says_so() {
    let mut app = App::scene(household(), Route::CashFlow);
    app.set_cashflow_period(Choice::Year(2027));
    app.cashflow.view = crate::cashflow::View::Income;
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "These dates haven\u{2019}t arrived yet"), "{tree}");
    assert!(!shows_text(&tree, "No income recorded"), "{tree}");
    assert!(!shows_text(&tree, "Nov 20, 2026"), "nothing names a range ending before it starts: {tree}");
    assert!(node(&tree, "cashflow/add-income").is_none(), "no Add income… for dates to come");
    // The picker's tooltip names these dates.
    assert_eq!(rt.state.cashflow_named_span(), Period { from: day(2027, 1, 1), to: day(2027, 12, 31) });
    rt.click("cashflow/future-choose");
    frames(&mut rt, 3);
    let f = rt.state.cashflow.dates.as_ref().unwrap_or_else(|| panic!("Choose dates"));
    assert_eq!((f.from.date(), f.to.date()), (Some(day(2027, 1, 1)), Some(day(2027, 12, 31))));
}

/// Gemini 6: Income with receipts in other dates only has one primary Add income… (the
/// page's).
#[test]
fn income_with_no_receipt_in_the_dates_has_one_add_income() {
    let mut app = App::scene(household(), Route::CashFlow);
    app.set_cashflow_period(Choice::Dates(Period { from: day(2026, 11, 18), to: day(2026, 11, 19) }));
    app.cashflow.view = crate::cashflow::View::Income;
    assert!(!app.data.receipts.is_empty());
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "cashflow/add-income").is_none(), "{tree}");
    assert!(shows_text(&tree, "Add income\u{2026}"), "the page's own: {tree}");
}
