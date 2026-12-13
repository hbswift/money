use super::*;
use crate::model::household::{household, missing_student_loan, with_goals};

#[test]
fn the_households_november_has_all_four() {
    let d = with_goals(household());
    let today = crate::model::demo::today();
    let rows = d.month_signals(today, 10);
    assert_eq!(rows.len(), 4, "{rows:?}");
    match &rows[0] {
        Signal::Reminder { id, matches, .. } => {
            assert_eq!(d.reminder(*id).map(|r| r.payee.as_str()), Some("Municipal Water"));
            assert_eq!(*matches, 0);
        }
        other => panic!("{other:?}"),
    }
    match &rows[1] {
        Signal::Budget { category, spent, limit } => {
            assert_eq!(d.category(*category).map(|c| c.name.as_str()), Some("Gas"));
            assert_eq!((spent.cents(), limit.cents()), (9_316, 8_000));
        }
        other => panic!("{other:?}"),
    }
    match &rows[2] {
        Signal::Cash { flow, logged_only } => {
            assert_eq!(flow.income.cents(), 284_281);
            assert_eq!(flow.spent.cents(), 473_320);
            assert_eq!(flow.bills, 17);
            assert_eq!(flow.kept().map(|m| m.cents()), Some(-189_039));
            assert_eq!(flow.rate_tenths(), Some(-665));
            assert!(!logged_only);
        }
        other => panic!("{other:?}"),
    }
    match &rows[3] {
        Signal::Goal { balance, tenths, .. } => assert_eq!((balance.cents(), *tenths), (3_505_349, 876)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_missing_loan_replaces_the_rate_and_isnt_repeated_as_a_reminder() {
    let d = with_goals(missing_student_loan());
    let rows = d.month_signals(crate::model::demo::today(), 10);
    assert!(matches!(rows[0], Signal::Reminder { .. }), "{rows:?}");
    assert!(matches!(rows[2], Signal::Gap { .. }), "{rows:?}");
    if let Signal::Gap { debt, .. } = rows[2] {
        assert_eq!(d.account(debt).map(|a| a.name.as_str()), Some("Student Loan"));
    }
}

#[test]
fn nothing_to_say_is_no_section() {
    let d = crate::model::demo::data();
    assert!(d.month_signals(crate::model::demo::today(), 10).is_empty());
}

/// Astra 14: with no income this month there is no cash row, so a missing loan's reminder
/// surfaces on its own rather than being taken for the cash row's alert.
#[test]
fn without_income_a_missing_loan_is_its_reminder() {
    let mut d = missing_student_loan();
    let today = crate::model::demo::today();
    d.receipts.retain(|r| r.date.first_of_month() != today.first_of_month());
    let rows = d.month_signals(today, 10);
    assert!(rows.iter().all(|r| !matches!(r, Signal::Gap { .. } | Signal::Gaps { .. } | Signal::Cash { .. })), "{rows:?}");
    // Water and the student loan are both due: two reminders.
    assert!(matches!(rows[0], Signal::Reminders(2)), "{rows:?}");
}
