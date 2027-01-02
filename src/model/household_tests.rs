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
    let per: Vec<(String, Option<Money>)> = d.pay.people.iter().map(|p| (p.name.clone(), d.payday_take_home(p, today))).collect();
    // The couple files one joint return (`model::pay_joint`; the design drew each on their own pay).
    assert_eq!(per, vec![("Alex".to_owned(), Some(Money::from_cents(268_667))), ("Sam".to_owned(), Some(Money::from_cents(397_494)))]);
}

#[test]
fn the_reminders_are_next_due_as_designed() {
    let d = household();
    let next: Vec<(String, Date)> = d.reminders.iter().map(|r| (r.payee.clone(), d.reminder_next(r).1)).collect();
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
    later.add_bill(crate::model::expenses::BillInput { date: date(2026, 11, 25), category: cat, amount: Money::from_cents(31_000), payee: "EdLoan Services".into(), note: String::new(), tags: Vec::new(), debt: student, splits: Vec::new() });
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
    let (rid, i) = d.reminder(edloan(&d)).map(|r| (r.id, d.reminder_next(r).0)).unwrap_or_else(|| panic!());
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

/// The household with EdLoan's Nov 15 bill moved to `to` (its reminder still answered by it).
fn student_bill_moved(to: Date) -> Data {
    let mut d = household();
    if let Some(b) = d.bills.iter_mut().find(|b| b.payee == "EdLoan Services" && b.date == date(2026, 11, 15)) {
        b.date = to;
    }
    d
}

/// Astra round 2, 5: a bill dated after today is no payment, whatever reminder it answers;
/// one in another month excuses the occurrence but leaves the month "Logged bills only";
/// a payment in another month never stands in for this month's being inside the dates.
#[test]
fn a_future_or_another_months_answer_is_no_payment_this_month() {
    use crate::model::loans::Unsure;
    let today = demo::today();
    let nov = Period { from: date(2026, 11, 1), to: today };
    let student = |d: &Data| d.accounts.iter().find(|a| a.name == "Student Loan").map(|a| a.id).unwrap_or_else(|| panic!("loan"));
    // Moved to Nov 25 (after today): November's due date has passed with nothing paid.
    let d = student_bill_moved(date(2026, 11, 25));
    assert_eq!(d.loan_gaps(nov, today).iter().map(|g| (g.debt, g.month)).collect::<Vec<_>>(), [(student(&d), date(2026, 11, 1))]);
    // Moved to Oct 31: the occurrence is answered by October's payment; November says so.
    let d = student_bill_moved(date(2026, 10, 31));
    assert!(d.loan_gaps(nov, today).is_empty());
    let notes = d.loan_notes(nov, today);
    assert_eq!(notes.iter().map(|n| (n.debt, n.why)).collect::<Vec<_>>(), [(student(&d), Unsure::Elsewhere)]);
    assert!(notes[0].qualifies());
    // Oct 16 – Nov 20: October's mortgage (Oct 5) is outside the dates, whatever November's is.
    let mortgage = household().accounts.iter().find(|a| a.name == "Mortgage").map(|a| a.id).unwrap_or_else(|| panic!("mortgage"));
    let notes = household().loan_notes(Period { from: date(2026, 10, 16), to: today }, today);
    assert!(notes.iter().any(|n| n.debt == mortgage && n.month == date(2026, 10, 1) && n.why == Unsure::Outside), "{notes:?}");
    assert!(!notes.iter().any(|n| n.month == date(2026, 11, 1)), "{notes:?}");
}

/// Gemini round 2, 3: the last 12 months start mid-month; that first month's payments fell
/// before the dates, and its notes say so.
#[test]
fn a_period_starting_mid_month_says_its_first_months_payments_are_outside() {
    use crate::model::loans::Unsure;
    let today = demo::today();
    let notes = household().loan_notes(Period { from: date(2025, 11, 21), to: today }, today);
    let first: Vec<Unsure> = notes.iter().filter(|n| n.month == date(2025, 11, 1)).map(|n| n.why).collect();
    assert_eq!(first, [Unsure::Outside, Unsure::Outside, Unsure::Outside], "{notes:?}");
}
