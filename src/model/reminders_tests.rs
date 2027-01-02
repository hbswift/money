use super::*;
use crate::model::Money;
use crate::model::household::household;

fn date(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(Date::today)
}

#[test]
fn an_end_of_month_anchor_clamps_only_each_result() {
    let r = Reminder { id: ReminderId(1), payee: "Rent".into(), category: CategoryId(1), debt: None, seed: None, every: 1, anchor: date(2027, 1, 31), paused: false, fill_amount: true, resolved: Vec::new(), earlier: Vec::new() };
    assert_eq!(r.date_of(1), date(2027, 2, 28));
    assert_eq!(r.date_of(2), date(2027, 3, 31));
    assert_eq!(every_words(1), "Monthly");
    assert_eq!(every_words(3), "Every 3 months");
    assert_eq!(every_words(12), "Yearly");
}

#[test]
fn logging_skipping_and_reopening() {
    let mut d = household();
    let today = crate::model::demo::today();
    let water = d.reminders[0].id;
    assert_eq!(d.pending_reminders(today), vec![(water, 0, date(2026, 11, 20))]);
    let last = d.reminder(water).and_then(|r| d.last_logged(r)).map(|b| (b.date, b.amount));
    assert_eq!(last.map(|l| l.0), Some(date(2026, 10, 21)));
    // Skip, then undo.
    assert!(d.resolve_reminder(water, 0, None));
    assert!(d.pending_reminders(today).is_empty());
    assert!(d.unskip_reminder(water, 0, date(2026, 11, 20)));
    // Log a bill for it: one bill, the occurrence resolved; the next is Dec 20.
    let category = d.reminder(water).map(|r| r.category).unwrap_or_default();
    let bill = d.add_bill(crate::model::expenses::BillInput { date: today, category, amount: Money::from_cents(4_768), payee: "Municipal Water".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    assert!(d.resolve_reminder(water, 0, Some(bill)));
    assert_eq!(d.reminder(water).map(|r| d.reminder_next(r).1), Some(date(2026, 12, 20)));
    // The same bill can't answer another occurrence.
    assert!(!d.resolve_reminder(water, 1, Some(bill)));
    // Deleting it opens the occurrence again.
    let reopened = d.reopen_for_bill(bill);
    assert_eq!(reopened, vec![(water, date(2026, 11, 20))]);
}

#[test]
fn a_bill_already_logged_this_month_is_offered_as_a_match() {
    let mut d = household();
    let fiber = d.reminders[1].id;
    // Fiberlink's Nov 3 bill is in the book; a reminder due Nov 3 finds it.
    if let Some(r) = d.reminder_mut(fiber) {
        r.anchor = date(2026, 11, 3);
    }
    let r = d.reminder(fiber).cloned().unwrap_or_else(|| panic!("no reminder"));
    let matches = d.reminder_matches(&r, 0);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].date, date(2026, 11, 3));
}

fn monthly(anchor: Date) -> Reminder {
    Reminder { id: ReminderId(1), payee: "Rent".into(), category: CategoryId(1), debt: None, seed: None, every: 1, anchor, paused: false, fill_amount: true, resolved: Vec::new(), earlier: Vec::new() }
}

#[test]
fn a_new_schedule_keeps_every_answer_and_changes_only_what_is_unanswered() {
    // January, February and March answered; February's bill deleted, so February is open.
    let mut r = monthly(date(2026, 1, 10));
    for (i, b) in [(0, 101), (1, 102), (2, 103)] {
        r.resolved.push(Resolution { occurrence: i, bill: Some(BillId(b)) });
    }
    r.resolved.retain(|x| x.bill != Some(BillId(102)));
    assert_eq!(r.next_outside(&[]), (1, date(2026, 2, 10)));
    // The owner moves the next reminder to Feb 15.
    r.reschedule(1, date(2026, 2, 15));
    assert_eq!(r.next_outside(&[]), (0, date(2026, 2, 15)), "the date chosen, exactly");
    // March stays answered by its bill, as the new schedule's March; January is kept with its date.
    assert_eq!(r.resolution(1).and_then(|x| x.bill), Some(BillId(103)));
    assert_eq!(r.earlier, vec![Answered { date: date(2026, 1, 10), bill: Some(BillId(101)) }]);
    // Neither bill is free to answer anything again.
    assert!(r.resolves(BillId(101)) && r.resolves(BillId(103)));
    // After February, the next is April.
    r.resolved.push(Resolution { occurrence: 0, bill: None });
    assert_eq!(r.next_outside(&[]).1, date(2026, 4, 15));
}

#[test]
fn a_next_date_at_the_end_of_a_month_is_kept_as_chosen() {
    let mut r = monthly(date(2026, 2, 28));
    r.resolved.push(Resolution { occurrence: 0, bill: Some(BillId(7)) });
    r.reschedule(1, date(2026, 3, 31));
    assert_eq!(r.next_outside(&[]).1, date(2026, 3, 31), "not Mar 28 from an anchor worked back to Feb 28");
    assert_eq!(r.date_of(r.next_outside(&[]).0 + 1), date(2026, 4, 30));
    assert_eq!(r.date_of(r.next_outside(&[]).0 + 2), date(2026, 5, 31));
    assert!(r.resolves(BillId(7)));
}

#[test]
fn a_new_cadence_keeps_answers_its_months_dont_have_with_their_dates() {
    let mut r = monthly(date(2026, 1, 5));
    for i in 0..4 {
        r.resolved.push(Resolution { occurrence: i, bill: Some(BillId(200 + u64::from(i))) });
    }
    // From Feb 5, every 2 months: February and April are the new schedule's; March isn't.
    r.reschedule(2, date(2026, 2, 5));
    assert_eq!(r.resolved, vec![Resolution { occurrence: 0, bill: Some(BillId(201)) }, Resolution { occurrence: 1, bill: Some(BillId(203)) }]);
    assert_eq!(r.earlier.iter().map(|x| x.date).collect::<Vec<_>>(), vec![date(2026, 1, 5), date(2026, 3, 5)]);
    assert_eq!(r.next_outside(&[]).1, date(2026, 6, 5));
    // Deleting an earlier answer's bill opens nothing (that occurrence is no longer scheduled)
    // and frees the bill's link.
    let mut d = Data::new_file();
    d.reminders.push(r);
    assert!(d.reopen_for_bill(BillId(202)).is_empty());
    assert!(d.reminders[0].earlier.iter().all(|x| x.bill != Some(BillId(202))));
}

/// Gemini round 2, 12: the set worked out once for Use an existing bill is exactly what
/// asking bill by bill says.
#[test]
fn resolving_bills_is_bill_resolves_any_for_every_bill() {
    let d = crate::model::household::household();
    let set = d.resolving_bills();
    assert!(!set.is_empty());
    for b in &d.bills {
        assert_eq!(set.contains(&b.id), d.bill_resolves_any(b.id, None), "{:?}", b.id);
    }
}

/// Astra round 2, 6: a schedule that comes back to months answered under an earlier one
/// finds those answers again (nothing answered is offered as due twice).
#[test]
fn a_schedule_coming_back_finds_its_earlier_answers() {
    let mut r = monthly(date(2026, 1, 15));
    for i in 0..11 {
        r.resolved.push(Resolution { occurrence: i, bill: Some(BillId(300 + u64::from(i))) });
    }
    assert_eq!(r.next_outside(&[]).1, date(2026, 12, 15));
    r.reschedule(2, date(2026, 12, 15));
    assert_eq!(r.earlier.len(), 11);
    r.reschedule(1, date(2026, 11, 15));
    assert_eq!(r.resolution(0).and_then(|x| x.bill), Some(BillId(310)), "November's answer is November's again");
    assert_eq!(r.next_outside(&[]).1, date(2026, 12, 15));
    assert_eq!(r.earlier.len(), 10);
}

#[test]
fn undoing_a_skip_checks_the_date_it_was_made_for() {
    let mut d = household();
    let water = d.reminders[0].id;
    // Nov 20 and Dec 20 skipped; then the next date is edited back to Oct 20, so the Nov skip
    // is occurrence 1 and the Dec skip occurrence 2.
    assert!(d.resolve_reminder(water, 0, None));
    assert!(d.resolve_reminder(water, 1, None));
    if let Some(r) = d.reminder_mut(water) {
        r.reschedule(1, date(2026, 10, 20));
    }
    // An undo made for Dec 20 as occurrence 1 would take back Nov's skip: refused.
    assert!(!d.unskip_reminder(water, 1, date(2026, 12, 20)));
    let r = d.reminder(water).unwrap_or_else(|| panic!("reminder"));
    assert!(r.resolution(1).is_some() && r.resolution(2).is_some());
    // Made for the date it now has, it is undone.
    assert!(d.unskip_reminder(water, 2, date(2026, 12, 20)));
}

#[test]
fn an_edit_reopens_on_a_refund_or_a_debt_that_isnt_the_reminders() {
    let mut d = household();
    let ed = d.reminders.iter().find(|r| r.payee == "EdLoan Services").map(|r| r.id).unwrap_or_else(|| panic!("reminder"));
    let student = d.accounts.iter().find(|a| a.name == "Student Loan").map(|a| a.id);
    let auto = d.accounts.iter().find(|a| a.name == "Auto Loan").map(|a| a.id);
    let bill = crate::model::household::bill_on(&d, "EdLoan Services", date(2026, 11, 15)).unwrap_or_else(|| panic!("bill"));
    let amount = Money::from_cents(31_000);
    assert!(!d.edit_reopens(bill, amount, student), "nothing about its link changed");
    assert!(d.edit_reopens(bill, Money::from_cents(-100), student), "a refund");
    assert!(d.edit_reopens(bill, amount, None), "moved off the debt it paid");
    assert!(d.edit_reopens(bill, amount, auto), "moved to a debt that isn't the reminder's");
    // The reminder's debt changed to the Auto Loan: the old bill brought to it still matches.
    if let Some(r) = d.reminder_mut(ed) { r.debt = auto; }
    assert!(!d.edit_reopens(bill, amount, auto));
    // Round 4's follow-ups, review 5: a reminder with no debt takes any positive bill, so
    // no change of the bill's link reopens it; a refund still does.
    if let Some(r) = d.reminder_mut(ed) { r.debt = None; }
    assert!(!d.edit_reopens(bill, amount, None), "its debt removed");
    assert!(!d.edit_reopens(bill, amount, auto), "another debt");
    assert!(d.edit_reopens(bill, Money::from_cents(-100), student), "a refund");
}
