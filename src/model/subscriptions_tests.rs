//! Made-up payees and figures throughout.

use super::*;
use crate::model::cashflow_calendar::EntryId;
use crate::model::expenses::Period;
use crate::model::household::household;
use crate::model::loans::Unsure;
use crate::model::month::Signal;

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("{y}-{m}-{d}"))
}

fn saved(stage: Stage) -> Subscription {
    Subscription { id: SubscriptionId(1), payee: "StreamFlix".into(), every: 1, bills: vec![BillId(7)], reminder: None, stage, pauses: Vec::new() }
}

#[test]
fn a_pause_ends_by_itself_on_the_day() {
    let mut s = saved(Stage::Active);
    let (from, until) = (day(2026, 11, 30), day(2027, 2, 28));
    assert!(s.take(Step::Pause { until }, from));
    let on = Pause { from, until };
    for (today, phase) in [(from, Phase::Paused(on)), (day(2027, 2, 27), Phase::Paused(on)), (until, Phase::Active), (day(2030, 1, 1), Phase::Active), (day(2026, 11, 29), Phase::Active)] {
        assert_eq!(s.phase(today), phase, "{today}");
    }
}

#[test]
fn steps_go_only_where_they_can() {
    let today = day(2026, 11, 20);
    let mut s = saved(Stage::Active);
    assert!(!s.take(Step::Pause { until: today }, today), "a pause that is over before it begins");
    assert!(!s.take(Step::Pause { until: day(2026, 1, 1) }, today));
    assert!(!s.take(Step::Resume, today) && !s.take(Step::Restore, today));
    assert!(s.take(Step::Pause { until: day(2027, 1, 20) }, today));
    // The date moves: still one pause. Then it is resumed early, and paused again.
    let later = day(2026, 12, 5);
    assert!(s.take(Step::Pause { until: day(2027, 3, 1) }, later));
    assert_eq!(s.pauses, vec![Pause { from: today, until: day(2027, 3, 1) }]);
    assert!(s.take(Step::Resume, later));
    assert!(s.take(Step::Pause { until: day(2027, 2, 1) }, day(2026, 12, 20)));
    assert_eq!(s.pauses, vec![Pause { from: today, until: later }, Pause { from: day(2026, 12, 20), until: day(2027, 2, 1) }]);
    // Archiving ends the pause, so restoring leaves it active.
    let ended = day(2026, 11, 14);
    assert!(s.take(Step::Archive { ended }, day(2026, 12, 25)));
    assert!(!s.take(Step::Pause { until: day(2027, 9, 1) }, day(2026, 12, 25)));
    assert!(s.take(Step::Archive { ended: day(2026, 12, 14) }, day(2026, 12, 26)));
    assert_eq!(s.phase(today), Phase::Archived { ended: day(2026, 12, 14) });
    assert!(s.take(Step::Restore, day(2026, 12, 26)));
    assert_eq!(s.phase(day(2026, 12, 26)), Phase::Active);
    // Paused and resumed on one day: nothing was paused.
    let mut s = saved(Stage::Active);
    assert!(s.take(Step::Pause { until: day(2027, 1, 20) }, today) && s.take(Step::Resume, today));
    assert!(s.pauses.is_empty());
    assert!(!saved(Stage::Dismissed).take(Step::Archive { ended }, today));
}

/// The household with Fiberlink (a monthly reminder, next due Dec 3) a subscription.
fn linked() -> (Data, SubscriptionId, ReminderId) {
    let mut d = household();
    let bills = d.bills.iter().filter(|b| b.payee == "Fiberlink").map(|b| b.id).collect();
    let id = d.add_subscription("Fiberlink", 1, bills, Stage::Active);
    let reminder = d.subscription(id).and_then(|s| s.reminder).unwrap_or_else(|| panic!("linked to its reminder"));
    (d, id, reminder)
}

fn calendar_has(d: &Data, r: ReminderId, (y, m): (i32, u32), today: Date) -> bool {
    d.cashflow_calendar(y, m, today).entries.iter().any(|e| matches!(e.id, EntryId::ReminderOccurrence { reminder, .. } if reminder == r))
}

/// The one rule: everything that reads the reminder agrees, before, during and after a pause,
/// with nothing saved in between.
#[test]
fn a_linked_reminder_agrees_everywhere() {
    let (mut d, id, r) = linked();
    let today = day(2026, 11, 20);
    assert!(d.step_subscription(id, Step::Pause { until: day(2027, 2, 15) }, today));
    let saved = d.clone();
    let pending = |on: Date| d.pending_reminders(on).iter().any(|p| p.0 == r);
    let overview = |on: Date| d.month_signals(on, 10).iter().any(|s| matches!(s, Signal::Reminder { id, .. } if *id == r));
    let state = |on: Date| d.reminder(r).map(|r| d.reminder_state(r, on));
    for on in [today, day(2026, 12, 3), day(2027, 2, 14)] {
        assert_eq!(state(on), Some(ReminderState::PausedUntil(day(2027, 2, 15))));
        assert!(!pending(on) && !overview(on), "{on}");
    }
    // December to February's 3rds are inside it; March's is the next, wherever it is asked.
    for on in [today, day(2027, 2, 15), day(2027, 3, 10)] {
        assert_eq!(d.reminder(r).map(|r| d.reminder_next(r).1), Some(day(2027, 3, 3)));
        for (ym, shown) in [((2026, 12), false), ((2027, 1), false), ((2027, 2), false), ((2027, 3), true)] {
            assert_eq!(calendar_has(&d, r, ym, on), shown, "{ym:?} on {on}");
        }
    }
    assert_eq!(state(day(2027, 2, 15)), Some(ReminderState::Active));
    assert!(!pending(day(2027, 2, 20)), "nothing to catch up on");
    assert!(pending(day(2027, 3, 3)));
    assert_eq!(d, saved, "reading changes nothing");
}

#[test]
fn what_was_due_before_the_pause_is_there_after_it() {
    let (mut d, id, r) = linked();
    let today = day(2026, 12, 10);
    assert!(d.pending_reminders(today).iter().any(|p| p.0 == r && p.2 == day(2026, 12, 3)));
    assert!(d.step_subscription(id, Step::Pause { until: day(2027, 2, 1) }, today));
    assert!(!d.pending_reminders(today).iter().any(|p| p.0 == r));
    assert!(d.pending_reminders(day(2027, 2, 1)).iter().any(|p| p.0 == r && p.2 == day(2026, 12, 3)));
}

#[test]
fn archiving_stops_the_reminder_and_restoring_leaves_it_paused() {
    let (mut d, id, r) = linked();
    let today = day(2026, 11, 20);
    let bills = d.bills.clone();
    assert!(d.step_subscription(id, Step::Archive { ended: day(2026, 11, 3) }, today));
    assert_eq!(d.reminder(r).map(|r| d.reminder_state(r, today)), Some(ReminderState::Paused));
    assert!(!calendar_has(&d, r, (2026, 12), today));
    assert!(d.step_subscription(id, Step::Restore, today));
    assert!(d.reminder(r).is_some_and(|r| r.paused), "until the person resumes it");
    assert_eq!(d.bills, bills);
    // By hand, as any paused reminder is: nothing missed is due.
    let (from, date) = d.reminder(r).map(|r| d.reminder_resumes(r, day(2027, 1, 10))).unwrap_or_else(|| panic!());
    assert_eq!(date, day(2027, 2, 3));
    if let Some(r) = d.reminder_mut(r) { r.resume_at(from); }
    assert!(!d.pending_reminders(day(2027, 1, 10)).iter().any(|p| p.0 == r));
}

#[test]
fn an_open_pause_by_hand_outlasts_the_subscriptions() {
    let (mut d, id, r) = linked();
    let today = day(2026, 11, 20);
    if let Some(r) = d.reminder_mut(r) { r.paused = true; }
    assert!(d.step_subscription(id, Step::Pause { until: day(2027, 1, 1) }, today));
    assert_eq!(d.reminder(r).map(|r| d.reminder_state(r, day(2027, 6, 1))), Some(ReminderState::Paused));
    // Resuming it by hand during the subscription's pause still waits for the pause.
    assert_eq!(d.reminder(r).map(|r| d.reminder_resumes(r, today).1), Some(day(2027, 1, 3)));
}

/// A linked reminder that is later given a debt: the loan checks follow the pause too.
#[test]
fn the_loan_checks_follow_the_pause() {
    let mut d = household();
    let (r, debt) = d.reminders.iter().find(|r| r.payee == "EdLoan Services").map(|r| (r.id, r.debt)).unwrap_or_else(|| panic!());
    let debt = debt.unwrap_or_else(|| panic!());
    let id = d.add_subscription("EdLoan Services", 1, Vec::new(), Stage::Active);
    d.link_subscription_reminder(id, r);
    let today = day(2026, 12, 20);
    let december = Period { from: day(2026, 12, 1), to: day(2026, 12, 31) };
    assert!(d.loan_gaps(december, today).iter().any(|g| g.debt == debt));
    assert!(d.step_subscription(id, Step::Pause { until: day(2027, 2, 1) }, day(2026, 12, 1)));
    assert!(!d.loan_gaps(december, today).iter().any(|g| g.debt == debt));
    assert!(d.loan_notes(december, today).iter().any(|n| n.debt == debt && n.why == Unsure::Paused));
}

#[test]
fn deleting_the_reminder_unlinks_it() {
    let (mut d, id, r) = linked();
    d.delete_reminder(r);
    assert!(d.reminder(r).is_none());
    assert_eq!(d.subscription(id).map(|s| s.reminder), Some(None));
}

#[test]
fn the_file_has_only_what_is_used_and_an_old_one_has_none() {
    assert!(!serde_json::to_string(&household()).unwrap_or_default().contains("subscriptions"));
    let old: Data = serde_json::from_str(r#"{"version":2,"level":2,"accounts":[],"snapshots":[],"categories":[],"bills":[],"scenarios":[],"settings":{}}"#).unwrap_or_else(|e| panic!("{e}"));
    assert!(old.subscriptions.is_empty());
    let (mut d, id, _) = linked();
    assert!(d.step_subscription(id, Step::Pause { until: day(2027, 2, 1) }, day(2026, 11, 20)));
    d.add_subscription("Book Corner", 1, vec![BillId(3)], Stage::Dismissed);
    let text = serde_json::to_string(&d).unwrap_or_default();
    assert!(text.contains(r#""pauses":[{"from":"2026-11-20","until":"2027-02-01"}]"#) && text.contains(r#""stage":"dismissed""#), "{text}");
    let back: Data = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back, d);
    assert!(d.step_subscription(id, Step::Archive { ended: day(2026, 11, 3) }, day(2026, 11, 20)));
    assert!(serde_json::to_string(&d).unwrap_or_default().contains(r#""stage":{"archived":{"ended":"2026-11-03"}}"#));
}

#[test]
fn a_hand_edited_record_is_put_right() {
    let (mut d, _, r) = linked();
    let mut second = saved(Stage::Active);
    second.every = 0;
    second.id = SubscriptionId(u64::from(u32::MAX));
    second.reminder = Some(r);
    second.pauses = vec![Pause { from: day(2027, 5, 1), until: day(2027, 4, 1) }, Pause { from: day(2027, 3, 1), until: day(2027, 4, 1) }, Pause { from: day(2026, 3, 1), until: day(2026, 4, 1) }];
    let mut third = saved(Stage::Active);
    third.reminder = Some(ReminderId(999_999));
    d.subscriptions.extend([second, third]);
    d.normalize();
    let [first, second, third] = &d.subscriptions[..] else { panic!("three") };
    assert_eq!((first.reminder, second.reminder, third.reminder), (Some(r), None, None), "one reminder, one subscription");
    assert_eq!((second.every, second.pauses.len(), second.pauses[0].from), (1, 2, day(2026, 3, 1)));
    assert!(d.next_id > u64::from(u32::MAX));
}
