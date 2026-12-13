use super::*;
use crate::model::expenses::{Period, Scope};

fn date(y: i32, m: u32, d: u32) -> Date {
    on(y, m, d)
}

#[test]
fn the_household_has_the_designs_bills_receipts_and_totals() {
    let d = household();
    assert_eq!(d.bills.len(), 505);
    let year = Period { from: date(2026, 1, 1), to: date(2026, 11, 20) };
    assert_eq!(d.bills_in(year, Scope::All).count(), 232);
    assert_eq!(d.total(year, Scope::All), Money::from_cents(5_960_337));
    assert_eq!(d.total(year, Scope::Utilities), Money::from_cents(474_213));
    assert_eq!(d.total(Period { from: date(2025, 1, 1), to: date(2025, 11, 20) }, Scope::All), Money::from_cents(5_906_844));
    let flow = d.flow(year);
    assert_eq!((flow.receipts, flow.income), (34, Money::from_cents(11_213_098)));
    assert_eq!((flow.linked_bills, flow.linked), (33, Money::from_cents(3_817_000)));
    assert_eq!(flow.kept(), Some(Money::from_cents(5_252_761)));
    assert_eq!(flow.rate_tenths(), Some(468));
    let nov = d.flow(Period { from: date(2026, 11, 1), to: date(2026, 11, 20) });
    assert_eq!((nov.bills, nov.spent, nov.income), (17, Money::from_cents(473_320), Money::from_cents(284_281)));
    assert_eq!(nov.kept(), Some(Money::from_cents(-189_039)));
    assert_eq!(nov.rate_tenths(), Some(-665));
    assert_eq!(crate::model::income::rate_words(-665), "\u{2212}66.5%");
}

#[test]
fn loan_bills_come_after_the_days_own_bills() {
    let d = household();
    let dec15: Vec<&str> = d.bills.iter().filter(|b| b.date == date(2024, 12, 15)).map(|b| b.payee.as_str()).collect();
    assert_eq!(dec15, ["Shell", "EdLoan Services"]);
}

#[test]
fn pay_offers_the_designs_take_home_per_payday() {
    let d = household();
    let today = demo::today();
    let per: Vec<(String, Option<Money>)> = d.pay.people.iter().map(|p| (p.name.clone(), p.payday_take_home(today))).collect();
    assert_eq!(per, vec![("Alex".to_owned(), Some(Money::from_cents(284_281))), ("Sam".to_owned(), Some(Money::from_cents(436_586)))]);
}

#[test]
fn the_reminders_are_next_due_as_designed() {
    let d = household();
    let next: Vec<(String, Date)> = d.reminders.iter().map(|r| (r.payee.clone(), r.next().1)).collect();
    assert_eq!(
        next,
        vec![
            ("Municipal Water".to_owned(), date(2026, 11, 20)),
            ("Fiberlink".to_owned(), date(2026, 12, 3)),
            ("City Power & Light".to_owned(), date(2026, 12, 12)),
            ("Waste Services".to_owned(), date(2027, 1, 5)),
            ("Cedar Mortgage".to_owned(), date(2026, 12, 5)),
            ("Metro Auto Finance".to_owned(), date(2026, 12, 10)),
            ("EdLoan Services".to_owned(), date(2026, 12, 15)),
        ]
    );
    assert_eq!(d.pending_reminders(demo::today()).len(), 1);
}

#[test]
fn a_missing_loan_bill_is_a_known_gap_and_an_unlinked_loan_is_not() {
    let today = demo::today();
    let nov = Period { from: date(2026, 11, 1), to: date(2026, 11, 20) };
    let d = missing_student_loan();
    let gaps = d.loan_gaps(nov, today);
    assert_eq!(gaps.len(), 1);
    assert_eq!(d.account(gaps[0].debt).map(|a| a.name.as_str()), Some("Student Loan"));
    assert_eq!(d.flow(nov).spent, Money::from_cents(442_320));
    let all = missing_november_loans();
    assert_eq!(all.loan_gaps(nov, today).len(), 3);
    assert_eq!(all.flow(nov).spent, Money::from_cents(126_320));
    let u = unlinked_student_loan();
    assert!(u.loan_gaps(nov, today).is_empty());
    assert_eq!(u.unlinked_loans(today).len(), 1);
    assert_eq!(u.flow(nov).linked, Money::from_cents(316_000));
    assert!(household().loan_gaps(Period { from: date(2026, 1, 1), to: date(2026, 11, 20) }, today).is_empty());
}

/// Astra 7: a scheduled date outside the chosen dates is never warned about, and a payment
/// counts only once it is dated on or before today.
#[test]
fn a_loan_gap_needs_its_date_in_the_chosen_dates_and_a_payment_already_made() {
    let today = demo::today();
    let d = missing_student_loan();
    // Nov 16–20 leaves out the Nov 15 due date.
    assert!(d.loan_gaps(Period { from: date(2026, 11, 16), to: date(2026, 11, 20) }, today).is_empty());
    // Nov 10–20 holds it.
    assert_eq!(d.loan_gaps(Period { from: date(2026, 11, 10), to: date(2026, 11, 20) }, today).len(), 1);
    // A payment dated Nov 25 (after today) doesn't cover it yet.
    let mut later = d.clone();
    let student = later.accounts.iter().find(|a| a.name == "Student Loan").map(|a| a.id);
    let cat = later.categories[0].id;
    later.add_bill(crate::model::expenses::BillInput { date: date(2026, 11, 25), category: cat, amount: Money::from_cents(31_000), payee: "EdLoan Services".into(), note: String::new(), tags: Vec::new(), debt: student });
    assert_eq!(later.loan_gaps(Period { from: date(2026, 11, 1), to: date(2026, 11, 20) }, today).len(), 1);
}

/// Astra 8: a loan month Money can't call paid nor a known gap qualifies the rate, and says
/// why: a skipped occurrence, a paused schedule, no schedule and nothing yet this month, or a
/// payment outside the chosen dates (which only says so).
#[test]
fn loan_months_that_are_neither_paid_nor_a_gap_qualify_the_rate() {
    use crate::model::loans::Unsure;
    let today = demo::today();
    let nov = Period { from: date(2026, 11, 1), to: today };
    let student = |d: &Data| d.accounts.iter().find(|a| a.name == "Student Loan").map(|a| a.id).unwrap_or_else(|| panic!("loan"));
    let edloan = |d: &Data| d.reminders.iter().find(|r| r.payee == "EdLoan Services").map(|r| r.id).unwrap_or_else(|| panic!("reminder"));
    assert!(household().loan_notes(nov, today).is_empty(), "the household's November is complete");
    // Skipped.
    let mut d = missing_student_loan();
    let (rid, i) = d.reminder(edloan(&d)).map(|r| (r.id, r.next().0)).unwrap_or_else(|| panic!());
    d.resolve_reminder(rid, i, None);
    assert!(d.loan_gaps(nov, today).is_empty());
    assert_eq!(d.loan_notes(nov, today).iter().map(|n| (n.debt, n.why)).collect::<Vec<_>>(), [(student(&d), Unsure::Skipped)]);
    // Paused.
    let mut d = missing_student_loan();
    let rid = edloan(&d);
    if let Some(r) = d.reminder_mut(rid) { r.paused = true; }
    assert!(d.loan_gaps(nov, today).is_empty());
    assert!(d.loan_notes(nov, today).iter().any(|n| n.debt == student(&d) && n.why == Unsure::Paused && n.qualifies()));
    // No schedule: nothing linked yet this month.
    let mut d = missing_student_loan();
    let rid = edloan(&d);
    d.reminders.retain(|r| r.id != rid);
    assert_eq!(d.loan_notes(nov, today).iter().map(|n| (n.debt, n.why)).collect::<Vec<_>>(), [(student(&d), Unsure::NotYet)]);
    // Paid on Nov 15, dates Nov 16–20: covered, said in the detail.
    let late = Period { from: date(2026, 11, 16), to: today };
    let notes = household().loan_notes(late, today);
    assert!(notes.iter().any(|n| n.why == Unsure::Outside && !n.qualifies()), "{notes:?}");
}
