use super::*;
use crate::model::Money;
use crate::model::household::household;

fn date(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(Date::today)
}

#[test]
fn an_end_of_month_anchor_clamps_only_each_result() {
    let r = Reminder { id: ReminderId(1), payee: "Rent".into(), category: CategoryId(1), debt: None, seed: None, every: 1, anchor: date(2027, 1, 31), paused: false, fill_amount: true, resolved: Vec::new() };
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
    assert!(d.unskip_reminder(water, 0));
    // Log a bill for it: one bill, the occurrence resolved; the next is Dec 20.
    let category = d.reminder(water).map(|r| r.category).unwrap_or_default();
    let bill = d.add_bill(crate::model::expenses::BillInput { date: today, category, amount: Money::from_cents(4_768), payee: "Municipal Water".into(), note: String::new(), tags: Vec::new(), debt: None });
    assert!(d.resolve_reminder(water, 0, Some(bill)));
    assert_eq!(d.reminder(water).map(|r| r.next().1), Some(date(2026, 12, 20)));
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
