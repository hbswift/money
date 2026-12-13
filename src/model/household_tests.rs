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
