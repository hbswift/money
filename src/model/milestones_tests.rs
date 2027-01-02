//! Milestones: what one may be, where it is along the history, and that it changes nothing else.

use super::*;
use crate::model::{Money, demo};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn input(name: &str, date: Date, note: &str) -> MilestoneInput {
    MilestoneInput { name: name.into(), date: Some(date), note: note.into() }
}

fn add(d: &mut Data, name: &str, date: Date) -> MilestoneId {
    d.add_milestone(&input(name, date, "")).unwrap()
}

/// Everything in the book but its milestones and the count of ids.
fn rest(d: &Data) -> Data {
    Data { milestones: Vec::new(), next_id: 0, ..d.clone() }
}

/// The demo with snapshots only on Jan 1, Jan 11 and Mar 1, 2026.
fn three() -> Data {
    let mut d = demo::data();
    d.snapshots.truncate(3);
    for (s, date) in d.snapshots.iter_mut().zip([on(2026, 1, 1), on(2026, 1, 11), on(2026, 3, 1)]) {
        s.date = date;
    }
    d
}

#[test]
fn two_on_one_day_are_each_their_own_and_number_as_added() {
    let mut d = demo::data();
    let later = add(&mut d, "Bought a home", on(2026, 6, 1));
    let first = add(&mut d, "Paid off the car", on(2025, 9, 1));
    let second = add(&mut d, "Paid off the car", on(2025, 9, 1));
    let order = |d: &Data| d.milestones_in_order().iter().map(|m| m.id).collect::<Vec<_>>();
    assert_eq!(order(&d), [first, second, later]);
    d.update_milestone(second, &input("Sold the old car", on(2025, 9, 1), "For parts"));
    assert_eq!((d.milestone(first).unwrap().name.as_str(), d.milestone(second).unwrap().note.as_str()), ("Paid off the car", "For parts"));
    d.remove_milestone(first);
    assert_eq!(order(&d), [second, later]);
}

#[test]
fn nothing_done_to_a_milestone_touches_the_history_or_the_other_way_round() {
    let mut d = demo::data();
    d.snapshots[3].note = "Moved house".into();
    let (before, history) = (rest(&d), d.history());
    let same_day = d.snapshots[3].date;
    let a = add(&mut d, "Moved house", same_day);
    let b = add(&mut d, "Between two snapshots", same_day.add_days(9));
    assert_eq!(rest(&d), before, "adding");
    d.update_milestone(a, &input("Moved", same_day.add_days(-4), "A note of its own"));
    assert_eq!(rest(&d), before, "editing");
    let kept = d.milestones.clone();
    let id = d.snapshots[3].id;
    d.delete_snapshot(id);
    assert_eq!(d.milestones, kept, "a snapshot deleted");
    let mut d = Data { milestones: kept, ..before.clone() };
    d.remove_milestone(a);
    d.remove_milestone(b);
    assert_eq!(rest(&d), before, "removing");
    assert_eq!(d.history(), history);
}

#[test]
fn a_day_has_a_recorded_figure_or_the_nearest_one_within_thirty_days() {
    let d = three();
    let history = d.history();
    let near = |date: Date| nearest_recorded(&history, date).map(|h| (h.date, h.totals.net_worth)).unwrap();
    let worth = |i: usize| (history[i].date, history[i].totals.net_worth);
    assert_eq!(near(on(2026, 1, 11)), worth(1), "on its day");
    assert_eq!(near(on(2026, 1, 5)), worth(0));
    assert_eq!(near(on(2026, 1, 6)), worth(0), "as near to both: the earlier");
    assert_eq!(near(on(2026, 1, 7)), worth(1));
    assert_eq!(near(on(2025, 12, 2)), worth(0), "30 days before the first");
    assert_eq!(near(on(2026, 3, 31)), worth(2), "30 days after the latest");
    for far in [on(2009, 3, 2), on(2025, 12, 1), on(2026, 4, 1), on(2026, 11, 1)] {
        assert!(nearest_recorded(&history, far).is_none(), "{far:?}");
    }
    assert!(nearest_recorded(&[], on(2026, 1, 1)).is_none());
}

#[test]
fn a_day_is_placed_by_its_date_between_snapshots_and_nowhere_outside_them() {
    let mut d = three();
    let today = on(2026, 11, 20);
    let place = |d: &Data, date: Date| d.milestone_place(date, today);
    assert_eq!(place(&d, on(2026, 1, 1)), Place::Chart { at: 0, past: 0.0 });
    assert_eq!(place(&d, on(2026, 1, 6)), Place::Chart { at: 0, past: 0.5 });
    assert_eq!(place(&d, on(2026, 1, 11)), Place::Chart { at: 1, past: 0.0 });
    assert_eq!(place(&d, on(2026, 3, 1)), Place::Chart { at: 2, past: 0.0 });
    assert_eq!(place(&d, on(2025, 12, 31)), Place::BeforeFirst);
    assert_eq!(place(&d, on(2026, 3, 2)), Place::AfterLatest);
    assert_eq!(place(&d, today), Place::AfterLatest, "today is not ahead");
    assert_eq!(place(&d, today.add_days(1)), Place::Ahead);
    // A day beside a snapshot is never taken for its day, however far off the next one is.
    d.snapshots[2].date = on(9999, 12, 31);
    let Place::Chart { at: 1, past } = place(&d, on(2026, 1, 12)) else { panic!("between") };
    assert!(past > 0.0);
    d.snapshots.truncate(1);
    assert_eq!(place(&d, on(2026, 1, 1)), Place::NoChart);
    d.snapshots.clear();
    assert_eq!(place(&d, on(2026, 1, 1)), Place::NoChart);
}

#[test]
fn a_name_and_a_past_date_are_needed_and_the_note_is_not() {
    let d = demo::data();
    let today = on(2026, 11, 20);
    let check = |i: &MilestoneInput| d.check_milestone(i, today);
    assert_eq!(check(&input("Paid off the car", today, "")), MilestoneErrors::default());
    let none = check(&MilestoneInput { name: " \n ".into(), ..Default::default() });
    assert_eq!(none.name.as_deref(), Some("Enter a name for the milestone."));
    assert_eq!(none.date.as_deref(), Some("Enter a date."));
    let ahead = check(&input("Retire", today.add_days(1), "")).date.unwrap();
    assert!(ahead.contains("goal in Projections"), "{ahead}");
    let long = |n: usize| "é".repeat(n);
    assert_eq!(check(&input(&long(MAX_MILESTONE_NAME), today, &long(MAX_MILESTONE_NOTE))), MilestoneErrors::default());
    let over = check(&input(&long(MAX_MILESTONE_NAME + 1), today, &long(MAX_MILESTONE_NOTE + 1)));
    assert!(over.name.is_some() && over.note.is_some());
}

#[test]
fn words_are_saved_as_one_tidy_line() {
    let mut d = demo::data();
    let id = d.add_milestone(&input("  Paid off\tthe car ", on(2026, 1, 1), " Last payment.\r\n\r\nNo more loans. ")).unwrap();
    let m = d.milestone(id).unwrap();
    assert_eq!((m.name.as_str(), m.note.as_str()), ("Paid off the car", "Last payment. No more loans."));
}

#[test]
fn a_book_without_them_reads_and_writes_as_before() {
    let d = demo::data();
    let json = serde_json::to_string(&d).unwrap();
    assert!(!json.contains("milestones"));
    assert!(serde_json::from_str::<Data>(&json).unwrap().milestones.is_empty());
    let mut d = d;
    add(&mut d, "Paid off the car", on(2026, 1, 1));
    let json = serde_json::to_string(&d).unwrap();
    assert!(!json.contains(r#""name":"Paid off the car","note""#), "no empty note: {json}");
    assert_eq!(serde_json::from_str::<Data>(&json).unwrap(), d);
}

#[test]
fn a_repeated_id_in_a_hand_edited_file_becomes_two_milestones_to_remove_apart() {
    let mut d = demo::data();
    let id = add(&mut d, "First", on(2026, 1, 1));
    let copy = Milestone { name: "Second".into(), ..d.milestone(id).unwrap().clone() };
    d.milestones.push(copy);
    d.next_id = 1;
    d.normalize();
    assert_eq!(d.milestones[0].id, id);
    assert_ne!(d.milestones[1].id, id);
    assert!(d.accounts.iter().all(|a| a.id.0 != d.milestones[1].id.0) && d.next_id > d.milestones[1].id.0);
    d.remove_milestone(id);
    assert_eq!(d.milestones.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["Second"]);
    assert_eq!(d.history().len(), demo::data().history().len());
    assert!(d.history()[0].totals.net_worth != Money::ZERO);
}
