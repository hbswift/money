//! Review round 3 (Gemini 1, 2; Astra 6, 12): a parent dialog waits, unmounted, behind the
//! child it opened and comes back on the same month when the child finishes or is cancelled;
//! a review closes itself only when nothing is left in it.

use crate::app::{App, Route};
use crate::model::household::{bill_on, missing_november_loans, missing_student_loan, unlinked_student_loan};
use crate::model::{AccountId, Data, Date};
use crate::testutil::{frames, node, runtime, shows_text, type_text};

fn day(m: u32, d: u32) -> Date {
    Date::new(2026, m, d).unwrap_or_else(|| panic!("date"))
}

fn id(d: &Data, name: &str) -> AccountId {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("{name}"))
}

/// November's detail in the three-missing-loans book.
fn november() -> rune::Runtime<App> {
    let mut app = App::scene(missing_november_loans(), Route::CashFlow);
    app.cashflow.month = Some(day(11, 1));
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "Spent on all bills"));
    rt
}

#[test]
fn link_a_bill_from_a_months_detail_is_on_top_and_the_month_comes_back() {
    let mut rt = november();
    let student = id(&rt.state.data, "Student Loan");
    rt.click(&format!("cashflow/gap-{student}-2026-11-01/link"));
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Find a payee"), "Link a bill is the dialog on screen: {tree}");
    assert!(!shows_text(&tree, "Spent on all bills"), "the month waits behind it");
    rt.click("cashflow/link/cancel");
    frames(&mut rt, 3);
    assert_eq!(rt.state.cashflow.month, Some(day(11, 1)));
    assert!(shows_text(&rt.accessibility_json(), "Spent on all bills"), "the same month is back");
}

#[test]
fn log_bill_from_a_months_detail_comes_back_to_the_month_updated() {
    let mut rt = november();
    let student = id(&rt.state.data, "Student Loan");
    rt.click(&format!("cashflow/gap-{student}-2026-11-01/log"));
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "expenses/bill/amount").is_some(), "Add bill is on top: {tree}");
    assert!(rt.find("cashflow/month-detail").is_none(), "the month isn't mounted under it (no second scrim)");
    rt.update(|_, tx| tx.focus("expenses/bill/amount", false));
    type_text(&mut rt, "380");
    rt.click("expenses/bill/submit");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.form.is_none(), "saved");
    assert_eq!(rt.state.cashflow.month, Some(day(11, 1)));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Spent on all bills"), "the month is back");
    assert!(node(&tree, &format!("cashflow/gap-{student}-2026-11-01/link")).is_none(), "its gap is gone: {tree}");
}

#[test]
fn add_income_from_a_months_detail_comes_back_to_the_month() {
    let mut rt = november();
    rt.click("cashflow/month/secondary");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "cashflow/receipt/amount").is_some(), "Add income is on top: {tree}");
    assert!(!shows_text(&tree, "Spent on all bills"));
    assert_eq!(rt.state.cashflow.month, Some(day(11, 1)), "the month is kept meanwhile");
    rt.click("cashflow/receipt/cancel");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "Spent on all bills"), "the same month is back");
}

/// Gemini 2 / Astra 12: Log bill from the review onto a bill already logged, Use this bill: the
/// review was waiting behind the question, and goes once nothing is left in it.
#[test]
fn use_this_bill_from_a_review_settles_it() {
    let mut d = missing_student_loan();
    let student = id(&d, "Student Loan");
    // November's payment was logged, but not linked.
    let mut paid = household_bill();
    paid.debt = None;
    d.bills.push(paid);
    let mut app = App::scene(d, Route::CashFlow);
    app.cashflow.review = Some(day(11, 1));
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    rt.click(&format!("cashflow/review/{student}/log"));
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Use the bill you logged?"), "{tree}");
    assert!(node(&tree, "cashflow/review/loans").is_none(), "the review waits behind the question");
    rt.click("expenses/match/submit");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.matching.is_none());
    assert!(rt.state.data.loan_gaps(rt.state.cashflow_span(), rt.state.today).is_empty());
    assert!(rt.state.cashflow.review.is_none(), "nothing is left in the review: it goes");
}

/// The household's Nov 15 EdLoan Services bill.
fn household_bill() -> crate::model::Bill {
    let d = crate::model::household::household();
    bill_on(&d, "EdLoan Services", day(11, 15)).and_then(|b| d.bill(b).cloned()).unwrap_or_else(|| panic!("bill"))
}

/// Astra 12: Review loans… stays while a loan in it is still unlinked.
#[test]
fn review_loans_stays_until_no_loan_is_left() {
    let mut d = unlinked_student_loan();
    let auto = id(&d, "Auto Loan");
    let student = id(&d, "Student Loan");
    for b in &mut d.bills { if b.debt == Some(auto) { b.debt = None; } }
    for r in &mut d.reminders { if r.debt == Some(auto) { r.debt = None; } }
    let metro = bill_on(&d, "Metro Auto Finance", day(11, 10)).unwrap_or_else(|| panic!("metro"));
    let edloan = bill_on(&d, "EdLoan Services", day(11, 15)).unwrap_or_else(|| panic!("edloan"));
    let mut rt = runtime(App::scene(d, Route::CashFlow));
    frames(&mut rt, 2);
    rt.click("cashflow/review-loans");
    frames(&mut rt, 3);
    for (debt, bill, payee, left) in [(auto, metro, "Metro Auto", true), (student, edloan, "EdLoan", false)] {
        rt.click(&format!("cashflow/review-loans/{debt}/link"));
        frames(&mut rt, 3);
        // The one bill of that payee this month is chosen once the search shows only it.
        rt.update(|_, tx| tx.focus("cashflow/link/search", false));
        type_text(&mut rt, payee);
        frames(&mut rt, 2);
        rt.click("cashflow/link/submit");
        frames(&mut rt, 3);
        assert_eq!(rt.state.data.bill(bill).and_then(|b| b.debt), Some(debt));
        assert_eq!(rt.state.cashflow.review_loans, left, "open while a loan is left");
        if left {
            let tree = rt.accessibility_json();
            assert!(node(&tree, &format!("cashflow/review-loans/{student}/link")).is_some(), "the loan left is listed: {tree}");
        }
    }
}
