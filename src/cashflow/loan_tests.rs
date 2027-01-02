//! Review rounds 3 and 4 (Astra 4, 5, 7, 13; round 4's Opus 1 and Astra 1, 2): Cash flow's
//! loans where they meet reminders, bills and the chosen dates.

use crate::app::{App, Route};
use crate::model::household::{bill_on, household};
use crate::model::{AccountCategory, AccountId, Data, Date, Money, ReminderId};
use crate::testutil::{frames, node, runtime, shows_text, type_text};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("date"))
}

fn id(d: &Data, name: &str) -> AccountId {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("{name}"))
}

fn reminder(d: &Data, payee: &str) -> ReminderId {
    d.reminders.iter().find(|r| r.payee == payee).map(|r| r.id).unwrap_or_else(|| panic!("{payee}"))
}

/// Astra 4: a reminder's debt changed from its next occurrence leaves the payments already
/// made with the debt they paid (no false gaps on the new one), and editing an old bill's note
/// keeps its answer.
#[test]
fn a_reminders_new_debt_starts_at_its_next_occurrence() {
    let mut d = household();
    let student = id(&d, "Student Loan");
    let ed = reminder(&d, "EdLoan Services");
    let new = d.add_account("Replacement loan", AccountCategory::Loan);
    d.record_balance(day(2026, 11, 20), new, Money::from_units(2000));
    let mut app = App::scene(d, Route::Expenses);
    app.expenses.view = crate::expenses::View::Recurring;
    let mut rt = runtime(app);
    frames(&mut rt, 2);
    rt.update(|s, tx| {
        s.open_edit_reminder(ed, tx);
        if let Some(f) = &mut s.expenses.reminder_form { f.debt = Some(new); }
    });
    frames(&mut rt, 3);
    rt.click("expenses/reminder/submit");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.reminder_form.is_none(), "saved");
    assert_eq!(rt.state.data.reminder(ed).and_then(|r| r.debt), Some(new));
    let year = crate::model::expenses::Period { from: day(2026, 1, 1), to: day(2026, 11, 20) };
    assert!(rt.state.data.loan_gaps(year, rt.state.today).is_empty(), "{:?}", rt.state.data.loan_gaps(year, rt.state.today));
    assert!(rt.state.data.loan_notes(year, rt.state.today).iter().all(|n| n.debt != new));
    // The Nov 15 Student Loan bill: only its note changes.
    let bill = bill_on(&rt.state.data, "EdLoan Services", day(2026, 11, 15)).unwrap_or_else(|| panic!("bill"));
    rt.update(|s, tx| s.open_edit_bill_focused(bill, tx));
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("expenses/bill/note", false));
    type_text(&mut rt, "just a note");
    rt.click("expenses/bill/submit");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.form.is_none(), "saved");
    assert_eq!(rt.state.data.bill(bill).and_then(|b| b.debt), Some(student));
    assert!(rt.state.data.reminder(ed).is_some_and(|r| r.resolves(bill)), "still the answer");
    assert!(rt.state.expenses.status.is_none(), "nothing reopened: {:?}", rt.state.expenses.status.as_ref().map(|s| s.words.clone()));
    // The next occurrence (Dec 15) is the new debt's.
    let next = rt.state.data.reminder(ed).map(|r| rt.state.data.reminder_next(r).1);
    assert_eq!(next, Some(day(2026, 12, 15)));
}

/// Moving an old bill off the debt it paid still opens its occurrence again.
#[test]
fn a_bill_moved_off_its_debt_still_opens_its_occurrence_again() {
    let mut app = App::scene(household(), Route::Expenses);
    let ed = reminder(&app.data, "EdLoan Services");
    let bill = bill_on(&app.data, "EdLoan Services", day(2026, 11, 15)).unwrap_or_else(|| panic!("bill"));
    app.open_edit_bill(bill);
    if let Some(f) = &mut app.expenses.form { f.debt = None; }
    assert!(app.submit_bill_form().is_some());
    assert!(!app.data.reminder(ed).is_some_and(|r| r.resolves(bill)));
}

/// Round 4's follow-up: a reminder's debt changed from one loan to another, then an old
/// answering bill edited to the new debt: it now matches the reminder, so its answer stays.
#[test]
fn an_old_answer_brought_to_the_reminders_new_debt_keeps_its_answer() {
    let mut d = household();
    let ed = reminder(&d, "EdLoan Services");
    let new = d.add_account("Replacement loan", AccountCategory::Loan);
    d.record_balance(day(2026, 11, 20), new, Money::from_units(2000));
    if let Some(r) = d.reminder_mut(ed) { r.debt = Some(new); }
    let mut app = App::scene(d, Route::Expenses);
    let bill = bill_on(&app.data, "EdLoan Services", day(2026, 11, 15)).unwrap_or_else(|| panic!("bill"));
    app.open_edit_bill(bill);
    if let Some(f) = &mut app.expenses.form { f.debt = Some(new); }
    assert!(app.submit_bill_form().is_some());
    assert_eq!(app.data.bill(bill).and_then(|b| b.debt), Some(new));
    assert!(app.data.reminder(ed).is_some_and(|r| r.resolves(bill)), "still the answer");
    assert!(app.expenses.status.is_none(), "nothing reopened: {:?}", app.expenses.status.as_ref().map(|s| s.words.clone()));
}

/// Astra 5: Log bill on November's review, with October still open too, is about November's
/// occurrence: the bill already logged in November is offered, and October stays open.
#[test]
fn log_bill_from_a_later_months_review_is_about_that_month() {
    let mut d = crate::model::household::missing_student_loan();
    let student = id(&d, "Student Loan");
    let ed = reminder(&d, "EdLoan Services");
    let october = bill_on(&d, "EdLoan Services", day(2026, 10, 15)).unwrap_or_else(|| panic!("october"));
    d.reopen_for_bill(october);
    d.bills.retain(|b| b.id != october);
    // November's payment, logged but not linked.
    let h = household();
    let mut paid = bill_on(&h, "EdLoan Services", day(2026, 11, 15)).and_then(|b| h.bill(b).cloned()).unwrap_or_else(|| panic!("bill"));
    paid.debt = None;
    let nov_bill = paid.id;
    d.bills.push(paid);
    let mut app = App::scene(d, Route::CashFlow);
    app.cashflow.review = Some(day(2026, 11, 1));
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    rt.click(&format!("cashflow/review/{student}/log"));
    frames(&mut rt, 3);
    let m = rt.state.expenses.matching.as_ref().unwrap_or_else(|| panic!("the match question"));
    let due = rt.state.data.reminder(ed).map(|r| r.date_of(m.occurrence));
    assert_eq!(due, Some(day(2026, 11, 15)), "November's occurrence");
    rt.click("expenses/match/submit");
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.bill(nov_bill).and_then(|b| b.debt), Some(student));
    let year = crate::model::expenses::Period { from: day(2026, 1, 1), to: day(2026, 11, 20) };
    let gaps = rt.state.data.loan_gaps(year, rt.state.today);
    assert_eq!(gaps.iter().map(|g| g.month).collect::<Vec<_>>(), vec![day(2026, 10, 1)], "October stays open");
}

/// Astra 7: with Last 12 full months chosen, the unlinked loan's actions are about October
/// (the latest month of those dates), not today's month.
#[test]
fn a_periods_loan_actions_use_its_latest_month() {
    let mut app = App::scene(crate::model::household::unlinked_student_loan(), Route::CashFlow);
    app.set_cashflow_period(crate::model::periods::Choice::Last12Full);
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    assert!(node(&rt.accessibility_json(), "cashflow/unlinked/link").is_some());
    rt.click("cashflow/unlinked/link");
    frames(&mut rt, 3);
    let span = rt.state.cashflow.link.as_ref().and_then(|l| l.span);
    assert_eq!(span, Some(crate::model::expenses::Period { from: day(2026, 10, 1), to: day(2026, 10, 31) }));
    rt.click("cashflow/link/cancel");
    frames(&mut rt, 3);
    rt.click("cashflow/unlinked/log");
    frames(&mut rt, 3);
    let date = rt.state.expenses.form.as_ref().and_then(|f| f.date.date());
    assert_eq!(date, Some(day(2026, 10, 31)));
}

/// Astra 13: a loan with no balance, no bill and no reminder says nothing about the rate; with
/// a balance owed recorded it is an unlinked loan.
#[test]
fn a_loan_with_no_balance_and_nothing_linked_says_nothing() {
    let mut d = household();
    let other = d.add_account("Other loan", AccountCategory::Loan);
    let today = day(2026, 11, 20);
    assert!(d.unlinked_loans(today).is_empty());
    let mut rt = runtime(App::scene(d.clone(), Route::CashFlow));
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "cashflow/unlinked").is_none(), "{tree}");
    d.record_balance(today, other, Money::from_units(100));
    assert_eq!(d.unlinked_loans(today), vec![other]);
    d.record_balance(today, other, Money::ZERO);
    assert!(d.unlinked_loans(today).is_empty(), "paid off");
}

/// Round 4 (Opus 1, Astra 1): a debt first set on a reminder that had none starts at its next
/// occurrence too. The payments already answered, logged unlinked, are no gaps on that debt;
/// linking one of them to it by hand keeps its answer; and a due date missed from here on
/// still counts.
#[test]
fn a_debt_first_set_on_a_reminder_starts_at_its_next_occurrence() {
    let mut d = household();
    let student = id(&d, "Student Loan");
    let ed = reminder(&d, "EdLoan Services");
    // The reminder was made without a debt, and its bills were logged from it unlinked.
    if let Some(r) = d.reminder_mut(ed) {
        r.debt = None;
    }
    for b in d.bills.iter_mut().filter(|b| b.payee == "EdLoan Services") {
        b.debt = None;
    }
    let year = crate::model::expenses::Period { from: day(2026, 1, 1), to: day(2026, 11, 20) };
    assert!(d.loan_gaps(year, day(2026, 11, 20)).iter().all(|g| g.debt != student));
    let mut app = App::scene(d, Route::Expenses);
    app.expenses.view = crate::expenses::View::Recurring;
    let mut rt = runtime(app);
    frames(&mut rt, 2);
    rt.update(|s, tx| {
        s.open_edit_reminder(ed, tx);
        if let Some(f) = &mut s.expenses.reminder_form {
            f.debt = Some(student);
        }
    });
    frames(&mut rt, 3);
    rt.click("expenses/reminder/submit");
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.reminder(ed).and_then(|r| r.debt), Some(student));
    let gaps = rt.state.data.loan_gaps(year, rt.state.today);
    assert!(gaps.iter().all(|g| g.debt != student), "paid months read as missing: {gaps:?}");
    // The owner links November's bill to the loan by hand: its answer stays.
    let bill = bill_on(&rt.state.data, "EdLoan Services", day(2026, 11, 15)).unwrap_or_else(|| panic!("bill"));
    rt.state.open_edit_bill(bill);
    if let Some(f) = &mut rt.state.expenses.form {
        f.debt = Some(student);
    }
    assert!(rt.state.submit_bill_form().is_some());
    assert!(rt.state.data.reminder(ed).is_some_and(|r| r.resolves(bill)), "linking an answer to the reminder's own debt opened it again");
    assert_eq!(rt.state.data.reminder(ed).map(|r| rt.state.data.reminder_next(r).1), Some(day(2026, 12, 15)));
    // December's payment, missed, is a gap on the debt the reminder now pays.
    let later = crate::model::expenses::Period { from: day(2026, 1, 1), to: day(2026, 12, 20) };
    let gaps = rt.state.data.loan_gaps(later, day(2026, 12, 20));
    assert_eq!(gaps.iter().filter(|g| g.debt == student).count(), 1, "{gaps:?}");
}

/// Round 4 (Astra 2): Use existing says that the bill it is about to use will be linked to
/// the reminder's debt, as the month's review does: for the bill chosen and shown, not for
/// one the search hides, and not for one already linked.
#[test]
fn use_existing_says_the_bill_will_be_linked_to_the_debt() {
    let mut d = crate::model::household::missing_student_loan();
    let ed = reminder(&d, "EdLoan Services");
    let student = id(&d, "Student Loan");
    // November's payment, logged under another name and not linked.
    let h = household();
    let mut paid = bill_on(&h, "EdLoan Services", day(2026, 11, 15)).and_then(|b| h.bill(b).cloned()).unwrap_or_else(|| panic!("bill"));
    paid.debt = None;
    paid.payee = "EdLoan EFT".into();
    let eft = paid.id;
    let category = paid.category;
    d.bills.push(paid);
    // An extra payment that already pays the loan and answers no reminder, so the list offers it.
    let linked = d.add_bill(crate::model::expenses::BillInput {
        date: day(2026, 11, 10),
        category,
        amount: Money::from_units(50),
        payee: "EdLoan extra".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: Some(student), splits: Vec::new()
    });
    let i = d.reminder(ed).map(|r| d.reminder_next(r).0).unwrap_or_else(|| panic!("reminder"));
    let mut app = App::scene(d, Route::Expenses);
    app.expenses.view = crate::expenses::View::Recurring;
    app.open_reminder_match(ed, i, true);
    if let Some(m) = &mut app.expenses.matching {
        m.chosen = Some(eft);
    }
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    let line = "This also links the bill to Student Loan.";
    assert!(shows_text(&rt.accessibility_json(), line), "the consequence is said before Use this bill");
    // A search that hides the chosen bill says nothing about it.
    rt.update(|s, _| {
        if let Some(m) = &mut s.expenses.matching {
            m.search = rune::TextEdit::new("zzz");
        }
    });
    frames(&mut rt, 3);
    assert!(!shows_text(&rt.accessibility_json(), line));
    // A bill that already pays the debt gains nothing: the question is asked, without the line.
    assert_eq!(rt.state.data.bill(linked).and_then(|b| b.debt), Some(student));
    rt.update(|s, _| {
        if let Some(m) = &mut s.expenses.matching {
            m.search = rune::TextEdit::new("");
            m.chosen = Some(linked);
        }
    });
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Use EdLoan extra on Nov 10, 2026"), "the linked bill is offered and asked about");
    assert!(!shows_text(&tree, line));
    // Using the unlinked bill links it, as said.
    rt.update(|s, _| {
        if let Some(m) = &mut s.expenses.matching {
            m.chosen = Some(eft);
        }
    });
    frames(&mut rt, 3);
    rt.click("expenses/match/submit");
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.bill(eft).and_then(|b| b.debt), Some(student));
}

/// One loan left in Review loans is "1 loan has", not "1 loans have".
#[test]
fn one_unlinked_loan_is_said_in_the_singular() {
    let mut d = household();
    for b in d.bills.iter_mut().filter(|b| b.payee == "EdLoan Services") {
        b.debt = None;
    }
    let ed = reminder(&d, "EdLoan Services");
    d.reminders.retain(|r| r.id != ed);
    let mut app = App::scene(d, Route::CashFlow);
    app.cashflow.review_loans = true;
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.unlinked_loans(rt.state.today).len(), 1);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "1 loan has no linked bills."), "singular");
    assert!(!shows_text(&tree, "1 loans have"));
}
