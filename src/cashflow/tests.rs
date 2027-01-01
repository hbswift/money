//! Cash flow (B2): the months and the period to the cent, the loan gap withholding the rate,
//! Pay filling a draft only, a receipt saved and its duplicate check, a bill linked.

use crate::app::{App, Route};
use crate::model::household::{bill_on, household, missing_student_loan, unlinked_student_loan};
use crate::model::{Data, Date, Money};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("date"))
}

#[test]
fn the_year_and_november_match_the_design() {
    let app = App::scene(household(), Route::CashFlow);
    let months = super::months::rows(&app);
    assert_eq!(months.len(), 11);
    let nov = &months[0];
    assert_eq!(super::months::month_words(nov.span, false), "Nov 1 \u{2013} 20");
    assert_eq!((nov.flow.income, nov.flow.spent, nov.flow.kept(), nov.flow.rate_tenths()), (Money::from_cents(284_281), Money::from_cents(473_320), Some(Money::from_cents(-189_039)), Some(-665)));
    let march = months.iter().find(|m| m.span.from.month() == 3).unwrap_or_else(|| panic!("march"));
    assert_eq!((march.flow.income, march.flow.rate_tenths()), (Money::from_cents(1_395_145), Some(512)));
    let total = app.data.flow(app.cashflow_span());
    assert_eq!((total.income, total.spent, total.linked, total.rate_tenths()), (Money::from_cents(11_213_098), Money::from_cents(5_960_337), Money::from_cents(3_817_000), Some(468)));
}

#[test]
fn a_missing_loan_payment_withholds_kept_and_the_rate() {
    let app = App::scene(missing_student_loan(), Route::CashFlow);
    let gaps = app.data.loan_gaps(app.cashflow_span(), app.today);
    assert_eq!(gaps.len(), 1);
    assert_eq!(gaps[0].month, day(2026, 11, 1));
    let mut rt = crate::testutil::runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(crate::testutil::shows_text(&tree, "No bill linked to Student Loan in November."));
    assert!(crate::testutil::shows_text(&tree, "Savings rate: incomplete"));
}

#[test]
fn pay_fills_the_draft_and_saving_records_one_receipt() {
    let mut app = App::scene(household(), Route::CashFlow);
    let mut tx = rune::Tx::default();
    app.open_receipt_form(&mut tx);
    { let id = app.data.pay.people[1].id; app.fill_receipt_from_pay(id, &mut tx) };
    let f = app.cashflow.form.as_ref().unwrap_or_else(|| panic!("form"));
    // No comma in the text: the field draws `3,974.94` (`ui::grouping`). Sam's share of the
    // couple's joint return (`model::pay_joint`).
    assert_eq!((f.amount.edit.text.as_str(), f.source.value()), ("3974.94", "Sam"));
    assert_eq!(crate::model::grouping::drawn(&f.amount.edit.text), "3,974.94");
    let n = app.data.receipts.len();
    let pay_before = app.data.pay.clone();
    app.save_receipt(false, false).unwrap_or_else(|| panic!("saved"));
    assert_eq!(app.data.receipts.len(), n + 1);
    assert_eq!(app.data.pay, pay_before, "Pay is never changed");
    // The same source, amount and date again asks first.
    app.open_receipt_form(&mut tx);
    { let id = app.data.pay.people[1].id; app.fill_receipt_from_pay(id, &mut tx) };
    assert!(app.save_receipt(false, false).is_none());
    assert!(app.cashflow.duplicate.is_some());
    assert!(app.save_receipt(false, true).is_some());
    assert_eq!(app.data.receipts.len(), n + 2);
}

#[test]
fn a_receipt_must_be_positive_and_not_in_the_future() {
    let mut app = App::scene(household(), Route::CashFlow);
    let mut tx = rune::Tx::default();
    app.open_receipt_form(&mut tx);
    if let Some(f) = &mut app.cashflow.form {
        f.amount.set_text("0");
        f.date = crate::ui::DateDraft::new(day(2026, 11, 21));
    }
    assert!(app.save_receipt(false, false).is_none());
    let f = app.cashflow.form.as_ref().unwrap_or_else(|| panic!("form"));
    assert_eq!(f.amount.error.as_deref(), Some("Enter a positive amount."));
    assert_eq!(f.date.error.as_deref(), Some("Enter a date on or before today."));
}

#[test]
fn linking_a_bill_already_logged_changes_no_spending() {
    let mut app = App::scene(unlinked_student_loan(), Route::CashFlow);
    let student = app.data.accounts.iter().find(|a| a.name == "Student Loan").map(|a| a.id).unwrap_or_default();
    assert_eq!(app.data.unlinked_loans(app.today), vec![student]);
    let before = app.data.flow(app.cashflow_span());
    app.open_link_bill(student, day(2026, 11, 1));
    let bill = bill_on(&app.data, "EdLoan Services", day(2026, 11, 15));
    if let Some(l) = &mut app.cashflow.link {
        l.chosen = bill;
    }
    app.link_bill();
    let after = app.data.flow(app.cashflow_span());
    assert_eq!((after.spent, after.income), (before.spent, before.income));
    assert_eq!(after.linked - before.linked, Money::from_cents(31_000));
    assert!(app.data.unlinked_loans(app.today).is_empty());
}

/// A net refund keeps its minus in the strip, as Kept does (B2: exact signed cells).
#[test]
fn a_net_refund_is_spent_below_zero_with_its_minus() {
    let mut app = App::scene(Data::new_file(), Route::CashFlow);
    let scene = super::scenes::SCENES.iter().find(|(name, _)| *name == "cashflow-refund").unwrap_or_else(|| panic!("scene"));
    (scene.1)(&mut app);
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let strip = crate::testutil::node(&tree, "cashflow/figures").unwrap_or_else(|| panic!("no strip: {tree}"));
    let spent = crate::testutil::find(strip, &|n| n["name"].as_str().is_some_and(|s| s.starts_with("Spent: "))).unwrap_or_else(|| panic!("no Spent: {strip}"));
    assert_eq!(spent["name"], "Spent: \u{2212}$20.00");
    let shown: Vec<&str> = spent["children"].as_array().into_iter().flatten().filter_map(|c| c["name"].as_str()).collect();
    assert_eq!(shown, ["Spent", "\u{2212}", "$20", "1 bill"]);
}

/// The Income list builds only the rows in view, and a row opens its receipt by Return as by a
/// click.
#[test]
fn a_long_income_list_builds_only_what_is_in_view_and_return_opens_a_row() {
    let mut d = household();
    let start = day(2016, 1, 1);
    for m in 0..120 {
        let date = start.add_months(m);
        d.add_receipt(crate::model::income::ReceiptInput { date, amount: Money::from_cents(100_000), source: "Old job".into(), note: String::new() });
    }
    let mut app = App::scene(d, Route::CashFlow);
    app.cashflow.view = crate::cashflow::View::Income;
    app.cashflow.period = Some(crate::model::periods::Choice::Dates(crate::model::expenses::Period { from: start, to: app.today }));
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::frames(&mut rt, 3);
    let shown = rt.state.data.receipts_in(rt.state.cashflow_span()).len();
    assert!(shown > 150, "{shown}");
    let tree = rt.accessibility_json();
    let list = crate::testutil::node(&tree, "cashflow/receipts").unwrap_or_else(|| panic!("no list: {tree}"));
    let built = list.to_string().matches("\"key\":\"cashflow/receipt-").count();
    assert!(built > 0 && built < 40, "{built} rows built of {shown}");
    // The newest receipt is first; Return on it opens its form.
    let newest = rt.state.data.receipts_in(rt.state.cashflow_span()).first().map(|r| r.id).unwrap_or_else(|| panic!("none"));
    let key = format!("cashflow/receipt-{newest}");
    rt.update(move |_, tx| tx.focus(&key, true));
    crate::testutil::press(&mut rt, rune::Key::Enter);
    crate::testutil::frames(&mut rt, 2);
    assert_eq!(rt.state.cashflow.form.as_ref().and_then(|f| f.editing), Some(newest));
}

/// The household with November's Cedar Mortgage bill unlinked and its reminder open again,
/// and an unrelated bill from another payee in the same month.
fn cedar_open() -> (App, crate::model::AccountId, crate::model::BillId, crate::model::BillId, crate::model::ReminderId) {
    let mut d = household();
    let mortgage = d.accounts.iter().find(|a| a.name == "Mortgage").map(|a| a.id).unwrap_or_else(|| panic!("mortgage"));
    let cedar = bill_on(&d, "Cedar Mortgage", day(2026, 11, 5)).unwrap_or_else(|| panic!("Cedar bill"));
    if let Some(b) = d.bills.iter_mut().find(|b| b.id == cedar) { b.debt = None; }
    let rid = d.reminders.iter().find(|r| r.payee == "Cedar Mortgage").map(|r| r.id).unwrap_or_else(|| panic!("reminder"));
    if let Some(r) = d.reminder_mut(rid) { r.resolved.retain(|x| x.bill != Some(cedar)); }
    let other = d.categories.iter().find(|c| c.name == "Other").map(|c| c.id).unwrap_or_default();
    let extra = d.add_bill(crate::model::expenses::BillInput { date: day(2026, 11, 10), category: other, amount: Money::from_cents(50_000), payee: "Extra principal".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    (App::scene(d, Route::CashFlow), mortgage, cedar, extra, rid)
}

/// Astra 5: linking a payment answers a reminder only when it is that reminder's bill (its
/// payee and category, in its month), and the dialog says so first.
#[test]
fn linking_a_payment_clears_only_its_own_reminder_and_says_so() {
    let (mut app, mortgage, cedar, extra, rid) = cedar_open();
    let open = |app: &App| app.data.reminder(rid).map(|r| r.resolved.len()).unwrap_or_default();
    let before = open(&app);
    assert_eq!(app.data.reminder_linked_by(extra, mortgage), None);
    app.open_link_bill(mortgage, day(2026, 11, 1));
    if let Some(l) = &mut app.cashflow.link { l.chosen = Some(extra); }
    app.link_bill();
    assert_eq!(app.data.bill(extra).and_then(|b| b.debt), Some(mortgage), "linked");
    assert_eq!(open(&app), before, "Cedar's reminder is still open");
    // The Cedar bill itself: the dialog names the reminder it clears, and linking clears it.
    app.open_link_bill(mortgage, day(2026, 11, 1));
    if let Some(l) = &mut app.cashflow.link { l.chosen = Some(cedar); }
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::frames(&mut rt, 3);
    assert!(crate::testutil::shows_text(&rt.accessibility_json(), "This also clears the Nov 5, 2026 reminder for Cedar Mortgage."));
    rt.click("cashflow/link/submit");
    crate::testutil::frames(&mut rt, 2);
    assert!(rt.state.data.reminder(rid).is_some_and(|r| r.resolves(cedar)));
}

/// Astra 15: a bill the search no longer shows can't be linked by Return; Saved vs grew's
/// interval offers a refund too, and its own dates.
#[test]
fn link_a_bill_links_only_what_is_shown_and_saved_vs_grew_takes_any_sign() {
    let (mut app, mortgage, _, extra, _) = cedar_open();
    app.open_link_bill(mortgage, day(2026, 11, 1));
    if let Some(l) = &mut app.cashflow.link {
        l.chosen = Some(extra);
        l.search = rune::TextEdit::new("cedar");
    }
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    let submit = crate::testutil::node(&tree, "cashflow/link/submit").unwrap_or_else(|| panic!("{tree}"));
    // Only the Cedar bill is shown, so it, not the hidden one, is what Link bill would link.
    rt.click("cashflow/link/submit");
    crate::testutil::frames(&mut rt, 2);
    assert!(!crate::testutil::has_state(submit, "disabled"));
    assert_eq!(rt.state.data.bill(extra).and_then(|b| b.debt), None, "the hidden bill isn't linked");
    // Saved vs grew: a refund in Oct 1 – Oct 31 can be linked, and the dates are the interval's.
    let other = rt.state.data.categories.iter().find(|c| c.name == "Other").map(|c| c.id).unwrap_or_default();
    rt.update(move |s, _| {
        s.edit(|d| { d.add_bill(crate::model::expenses::BillInput { date: day(2026, 10, 20), category: other, amount: Money::from_cents(-1_500), payee: "Lender refund".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() }); });
        s.open_link_bill_span(mortgage, day(2026, 10, 1), day(2026, 11, 1));
    });
    crate::testutil::frames(&mut rt, 3);
    let refund = bill_on(&rt.state.data, "Lender refund", day(2026, 10, 20)).unwrap_or_else(|| panic!("refund"));
    let tree = rt.accessibility_json();
    assert!(crate::testutil::shows_text(&tree, "Choose a bill you already logged from Oct 1 through Oct 31, 2026."), "{tree}");
    assert!(crate::testutil::node(&tree, &format!("cashflow/link/bill-{refund}")).is_some(), "the refund is offered: {tree}");
    rt.click(&format!("cashflow/link/bill-{refund}"));
    crate::testutil::frames(&mut rt, 1);
    rt.click("cashflow/link/submit");
    crate::testutil::frames(&mut rt, 2);
    assert_eq!(rt.state.data.bill(refund).and_then(|b| b.debt), Some(mortgage));
}

/// Astra minors: income added outside the period shown says so and Show entry goes to it; a
/// source called "All" is a source, not the "All sources" choice.
#[test]
fn income_outside_the_period_and_a_source_called_all() {
    let mut app = App::scene(household(), Route::CashFlow);
    app.set_cashflow_period(crate::model::periods::Choice::Dates(crate::model::expenses::Period { from: day(2026, 9, 1), to: day(2026, 9, 30) }));
    let mut tx = rune::Tx::default();
    app.open_receipt_form(&mut tx);
    if let Some(f) = &mut app.cashflow.form {
        f.amount = crate::ui::AmountDraft::grouped(Some(Money::from_cents(10_000)));
        f.source = crate::ui::TextDraft::new("All");
        f.date = crate::ui::DateDraft::new(day(2026, 10, 2));
    }
    let id = app.save_receipt(false, false).unwrap_or_else(|| panic!("saved"));
    assert_eq!(app.cashflow.outside, Some(id));
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::frames(&mut rt, 2);
    assert!(crate::testutil::shows_text(&rt.accessibility_json(), "Income added outside this period."));
    rt.click("cashflow/outside/show");
    crate::testutil::frames(&mut rt, 2);
    assert_eq!(rt.state.cashflow.period, Some(crate::model::periods::Choice::Year(2026)));
    assert_eq!(rt.state.cashflow.view, crate::cashflow::View::Income);
    // The source "All" filters to itself.
    rt.update(|s, _| s.cashflow.source = Some(crate::model::payees::key("All")));
    crate::testutil::frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(crate::testutil::node(&tree, &format!("cashflow/receipt-{id}")).is_some(), "{tree}");
    assert!(crate::testutil::shows_text(&tree, "1 entry"), "only the one from All");
}

/// Gemini 17: typing in Source clears its error, and a date's error is said once.
#[test]
fn the_income_forms_errors_clear_and_are_said_once() {
    let mut app = App::scene(household(), Route::CashFlow);
    let mut tx = rune::Tx::default();
    app.open_receipt_form(&mut tx);
    if let Some(f) = &mut app.cashflow.form {
        f.source.error = Some("Use at most 80 characters.".into());
        f.date.error = Some("Enter a date on or before today.".into());
    }
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::frames(&mut rt, 2);
    let tree = rt.accessibility_json().to_string();
    assert_eq!(tree.matches("Enter a date on or before today.").count(), 1, "{tree}");
    rt.update(|_, tx| tx.focus("cashflow/receipt/source", false));
    crate::testutil::frames(&mut rt, 1);
    crate::testutil::type_text(&mut rt, "x");
    crate::testutil::frames(&mut rt, 1);
    assert!(rt.state.cashflow.form.as_ref().is_some_and(|f| f.source.error.is_none()));
}

/// Gemini round 2, 3: the detail of a month the period starts in the middle of shows that
/// month's loan notes.
#[test]
fn the_first_month_of_the_last_12_months_says_its_payments_are_outside_the_dates() {
    let mut app = App::scene(household(), Route::CashFlow);
    app.cashflow.period = Some(crate::model::periods::Choice::Last12);
    let mut rt = crate::testutil::runtime(app);
    rt.frame(0.0);
    rt.update(|_, tx| tx.scroll_center_in_instant("cashflow/page", "cashflow/month-2025-11-21"));
    crate::testutil::frames(&mut rt, 3);
    rt.click("cashflow/month-2025-11-21");
    crate::testutil::frames(&mut rt, 3);
    assert_eq!(rt.state.cashflow.month, Some(day(2025, 11, 21)));
    let tree = rt.accessibility_json();
    assert!(crate::testutil::shows_text(&tree, "Mortgage bill outside these dates."), "{tree}");
}

/// Gemini round 2, 4: income recorded, but none in the chosen dates: the no-income page
/// (22), not a blank source and a button that does nothing.
#[test]
fn income_with_none_in_the_dates_shows_the_no_income_page() {
    let mut app = App::scene(household(), Route::CashFlow);
    app.cashflow.view = crate::cashflow::View::Income;
    app.cashflow.period = Some(crate::model::periods::Choice::Year(2024));
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(crate::testutil::shows_text(&tree, "No income recorded for 2024"), "{tree}");
    assert!(!crate::testutil::shows_text(&tree, "No income from"), "{tree}");
    // A source filter left on a source no receipt has any more says so plainly.
    let mut app = App::scene(household(), Route::CashFlow);
    app.cashflow.view = crate::cashflow::View::Income;
    app.cashflow.source = Some("gone".into());
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(crate::testutil::shows_text(&tree, "No income from this source in this period"), "{tree}");
}

/// Astra round 2, 14: a month's income entries open under a removable date chip; Cash flow's
/// own period and source come back when it goes.
#[test]
fn a_months_income_is_a_chip_over_the_period_and_source() {
    use crate::model::periods::Choice;
    let mut app = App::scene(household(), Route::CashFlow);
    app.set_cashflow_period(Choice::Last12);
    app.cashflow.source = Some("alex".into());
    let nov = crate::model::expenses::Period { from: day(2026, 11, 1), to: day(2026, 11, 20) };
    app.show_receipts_for(nov);
    assert!(app.cashflow.view == crate::cashflow::View::Income && app.cashflow.source.is_none());
    assert_eq!(app.cashflow_span(), nov);
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::frames(&mut rt, 2);
    assert!(crate::testutil::node(&rt.accessibility_json(), "cashflow/drill-dates").is_some());
    rt.click("cashflow/drill-dates/remove");
    crate::testutil::frames(&mut rt, 2);
    assert_eq!(rt.state.cashflow.choice(rt.state.today), Choice::Last12);
    assert_eq!(rt.state.cashflow.source.as_deref(), Some("alex"));
    assert!(rt.state.cashflow.drill.is_none());
}

/// Astra round 2, 15 (B2, Loan gaps): with several loans linked to nothing, Review loans lists
/// them all, each with its own actions; with several loans missing in a month, an edit from
/// the review keeps the rows left, and the review goes once nothing is left.
#[test]
fn reviews_list_every_loan_and_stay_until_resolved() {
    use crate::model::household::missing_november_loans;
    // Two loans with nothing linked: the Student Loan and the Auto Loan.
    let mut d = unlinked_student_loan();
    let auto = d.accounts.iter().find(|a| a.name == "Auto Loan").map(|a| a.id).unwrap_or_else(|| panic!("auto"));
    for b in &mut d.bills { if b.debt == Some(auto) { b.debt = None; } }
    for r in &mut d.reminders { if r.debt == Some(auto) { r.debt = None; } }
    let mut rt = crate::testutil::runtime(App::scene(d, Route::CashFlow));
    crate::testutil::frames(&mut rt, 2);
    rt.click("cashflow/review-loans");
    crate::testutil::frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(crate::testutil::shows_text(&tree, "Loans without linked bills"), "{tree}");
    assert!(crate::testutil::node(&tree, &format!("cashflow/review-loans/{auto}/link")).is_some(), "the second loan has its own row: {tree}");
    rt.click(&format!("cashflow/review-loans/{auto}/link"));
    crate::testutil::frames(&mut rt, 3);
    assert_eq!(rt.state.cashflow.link.as_ref().map(|l| l.debt), Some(auto));
    assert!(rt.state.cashflow.review_loans, "the review waits behind Link a bill");
    // Three loans missing in November: linking one keeps the other two in the review.
    let mut app = App::scene(missing_november_loans(), Route::CashFlow);
    app.cashflow.review = Some(day(2026, 11, 1));
    let mortgage = app.data.accounts.iter().find(|a| a.name == "Mortgage").map(|a| a.id).unwrap_or_else(|| panic!("mortgage"));
    let other = app.data.categories.iter().find(|c| c.name == "Housing").map(|c| c.id).unwrap_or_default();
    let bill = app.edit(|d| d.add_bill(crate::model::expenses::BillInput { date: day(2026, 11, 5), category: other, amount: Money::from_cents(264_000), payee: "Cedar Mortgage".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() }));
    app.open_link_bill(mortgage, day(2026, 11, 1));
    if let Some(l) = &mut app.cashflow.link { l.chosen = Some(bill); }
    app.link_bill();
    assert_eq!(app.cashflow.review, Some(day(2026, 11, 1)), "two loans are still missing");
    assert_eq!(app.data.loan_gaps(app.cashflow_span(), app.today).len(), 2);
}

/// Astra round 2, 15: the Overview's Review {month}… opens this month's review whatever period
/// Cash flow showed before.
#[test]
fn the_overviews_review_opens_this_month_over_dates_that_hold_it() {
    let mut app = App::scene(crate::model::household::missing_november_loans(), Route::Overview);
    app.set_cashflow_period(crate::model::periods::Choice::Dates(crate::model::expenses::Period { from: day(2026, 10, 1), to: day(2026, 10, 31) }));
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::frames(&mut rt, 2);
    rt.click("overview/month/gaps-action");
    crate::testutil::frames(&mut rt, 3);
    assert_eq!(rt.state.route, Route::CashFlow);
    let tree = rt.accessibility_json();
    assert!(crate::testutil::node(&tree, "cashflow/review/loans").is_some_and(|t| t.to_string().contains("Mortgage")), "{tree}");
}

/// Astra round 2, 17 (B2, Entry and editing 1): the Date header turns the list oldest first
/// and back.
#[test]
fn the_date_header_sorts_the_income_list() {
    let mut app = App::scene(household(), Route::CashFlow);
    app.cashflow.view = crate::cashflow::View::Income;
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::frames(&mut rt, 2);
    let first = |rt: &rune::Runtime<App>| {
        let tree = rt.accessibility_json().to_string();
        let pat = "\"key\":\"cashflow/receipt-";
        let at = tree.find(pat).map_or(0, |i| i + pat.len());
        tree[at..].chars().take_while(|c| c.is_ascii_digit()).collect::<String>()
    };
    let newest = rt.state.data.receipts.iter().max_by_key(|r| (r.date, r.id)).map(|r| r.id.0.to_string()).unwrap_or_default();
    let oldest = rt.state.data.receipts.iter().filter(|r| r.date.year() == 2026).min_by_key(|r| r.date).map(|r| r.id.0.to_string()).unwrap_or_default();
    assert_eq!(first(&rt), newest);
    rt.click("cashflow/receipts/sort");
    crate::testutil::frames(&mut rt, 2);
    assert!(rt.state.cashflow.oldest_first);
    assert_eq!(first(&rt), oldest);
}

/// Astra round 2, 17 (B2, Entry and editing 5): Source suggests the book's sources by prefix,
/// the most recent first; Down and Return take one, Escape shuts the list first, Tab keeps
/// what was typed.
#[test]
fn source_suggests_the_books_sources_as_typed() {
    use rune::Key;
    assert_eq!(household().source_suggestions("a"), ["Alex"]);
    assert!(household().source_suggestions("Alex").is_empty(), "a source exactly: nothing to suggest");
    assert!(household().source_suggestions("").is_empty());
    let mut app = App::scene(household(), Route::CashFlow);
    let mut tx = rune::Tx::default();
    app.open_receipt_form(&mut tx);
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("cashflow/receipt/source", false));
    crate::testutil::frames(&mut rt, 1);
    crate::testutil::type_text(&mut rt, "s");
    crate::testutil::frames(&mut rt, 2);
    assert!(rt.find("cashflow/receipt/source-0").is_some(), "the list is up");
    assert!(crate::testutil::shows_text(&rt.accessibility_json(), "Suggestions: Sam"));
    crate::testutil::press(&mut rt, Key::Escape);
    crate::testutil::frames(&mut rt, 2);
    assert!(rt.find("cashflow/receipt/source-0").is_none());
    assert!(!crate::testutil::shows_text(&rt.accessibility_json(), "Suggestions:"));
    assert!(rt.state.cashflow.form.is_some(), "Escape shut the list, not the dialog");
    crate::testutil::type_text(&mut rt, "a");
    crate::testutil::frames(&mut rt, 2);
    crate::testutil::press(&mut rt, Key::Enter);
    crate::testutil::frames(&mut rt, 2);
    let f = rt.state.cashflow.form.as_ref().unwrap_or_else(|| panic!("Return took the suggestion, not the form"));
    assert_eq!(f.source.edit.text, "Sam");
    assert!(f.source.edit.focused, "the field keeps the focus");
}

/// Round 4's follow-up (B2): a month with neither a receipt nor a bill is four dashes, Spent
/// included; a month with bills keeps its figure and the total adds what there is.
#[test]
fn a_month_with_nothing_recorded_shows_four_dashes() {
    let mut app = App::scene(Data::new_file(), Route::CashFlow);
    let scene = crate::cashflow::SCENES.iter().find(|(n, _)| *n == "cashflow-quiet-months").unwrap_or_else(|| panic!("scene"));
    (scene.1)(&mut app);
    let months = super::months::rows(&app);
    let oct = months.iter().find(|m| m.span.from.month() == 10).unwrap_or_else(|| panic!("october"));
    assert_eq!(oct.flow.spent_shown(), None);
    let mut rt = crate::testutil::runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    let row = crate::testutil::node(&tree, "cashflow/month-2026-10-01").unwrap_or_else(|| panic!("{tree}"));
    assert!(crate::testutil::shows_text(row, "No income or bills recorded"), "{row}");
    assert!(!crate::testutil::shows_text(row, "$0.00"), "{row}");
    let sep = crate::testutil::node(&tree, "cashflow/month-2026-09-01").unwrap_or_else(|| panic!("{tree}"));
    assert!(crate::testutil::shows_text(sep, "$412.50"), "{sep}");
    let total = crate::testutil::node(&tree, "cashflow/total").unwrap_or_else(|| panic!("{tree}"));
    assert!(crate::testutil::shows_text(total, "$802.25"), "{total}");
    // October's own detail dashes Spent too (review 6).
    rt.update(|s, _| s.cashflow.month = Some(day(2026, 10, 1)));
    crate::testutil::frames(&mut rt, 30);
    let tree = rt.accessibility_json();
    let detail = crate::testutil::node(&tree, "cashflow/month-detail").unwrap_or_else(|| panic!("{tree}"));
    fn names(n: &rune::rune_json::Value, out: &mut Vec<String>) {
        out.extend(n.get("name").and_then(rune::rune_json::Value::as_str).map(str::to_owned));
        for c in n.get("children").and_then(rune::rune_json::Value::as_array).into_iter().flatten() {
            names(c, out);
        }
    }
    let mut seen = Vec::new();
    names(detail, &mut seen);
    let at = seen.iter().position(|n| n == "Spent on all bills").unwrap_or_else(|| panic!("{seen:?}"));
    assert_eq!(seen.get(at + 1).map(String::as_str), Some("\u{2014}"), "{seen:?}");
}

/// Round 4's follow-up: Review months stays open while any month in it is still missing a
/// payment; settling the month it shows moves it to the newest one left, and the last closes
/// it.
#[test]
fn review_months_stays_while_another_month_is_missing_a_payment() {
    let d = crate::model::household::without_bills(household(), &[("EdLoan Services", day(2026, 10, 15)), ("EdLoan Services", day(2026, 11, 15))]);
    let mut app = App::scene(d, Route::CashFlow);
    let student = app.data.accounts.iter().find(|a| a.name == "Student Loan").map(|a| a.id).unwrap_or_else(|| panic!("student loan"));
    let category = app.data.reminders.iter().find(|r| r.payee == "EdLoan Services").map(|r| r.category).unwrap_or_default();
    assert_eq!(app.data.loan_gaps(app.cashflow_span(), app.today).len(), 2);
    app.cashflow.review = Some(day(2026, 11, 1));
    let settle = |app: &mut App, date: Date| {
        let bill = app.edit(|d| d.add_bill(crate::model::expenses::BillInput { date, category, amount: Money::from_cents(31_500), payee: "EdLoan Services".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() }));
        app.open_link_bill(student, date.first_of_month());
        if let Some(l) = &mut app.cashflow.link { l.chosen = Some(bill); }
        app.link_bill();
    };
    settle(&mut app, day(2026, 11, 15));
    assert_eq!(app.cashflow.review, Some(day(2026, 10, 1)), "October is still missing its payment");
    settle(&mut app, day(2026, 10, 15));
    assert_eq!(app.cashflow.review, None, "nothing left in the review");
}

#[test]
fn kept_that_rounds_to_nothing_has_no_minus() {
    use crate::model::expenses::BillInput;
    use crate::model::income::ReceiptInput;
    let mut d = Data::new_file();
    let cat = d.categories[0].id;
    d.add_receipt(ReceiptInput { date: day(2026, 1, 5), amount: Money::from_units(100), source: "Pay".into(), note: String::new() });
    d.add_bill(BillInput { date: day(2026, 1, 6), category: cat, amount: Money::from_cents(10_025), payee: "Shop".into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
    let mut app = App::scene(d, Route::CashFlow);
    app.today = day(2026, 3, 15);
    let mut rt = crate::testutil::runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    let figures = crate::testutil::node(&tree, "cashflow/figures").unwrap_or_else(|| panic!("figures")).to_string();
    // Kept is −$0.25: the headline reads "$0", and a separate minus beside it read "−$0".
    assert!(figures.contains("\"name\":\"$0\""), "{figures}");
    assert!(!figures.contains("\"name\":\"\u{2212}\""), "{figures}");
    assert!(figures.contains("Kept: \u{2212}$0.25"), "the exact figure is still said");
}
