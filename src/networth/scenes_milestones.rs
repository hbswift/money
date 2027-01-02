//! Milestones' scenes: the designed household with five, and the list's and the chart's other
//! states.

use super::{HistoryView, Tab};
use crate::app::{App, Route, Scene};
use crate::model::household::{household, with_milestones};
use crate::model::milestones::MilestoneInput;
use crate::model::{Data, Date, demo};
use crate::ui::{DateDraft, TextDraft};

fn open(s: &mut App, d: Data) {
    *s = App::scene(d, Route::NetWorth);
    s.networth.tab = Tab::Snapshots;
    s.networth.history_view = HistoryView::Milestones;
}

fn listed(s: &mut App) {
    open(s, with_milestones(household()));
}

fn add(d: &mut Data, name: &str, (year, month, day): (i32, u32, u32), note: &str) {
    d.add_milestone(&MilestoneInput { name: name.into(), date: Date::new(year, month, day), note: note.into() });
}

/// Words as long as they can be, the second name without a space, beside the largest amounts.
fn long(s: &mut App) {
    let mut d = demo::extreme();
    let (name, note) = ("Everything we ever owed on the house and both cars, paid off", "The last of the payments left the joint account that morning, a little over nineteen years after the first. We kept the letter from the bank, and the lender sent the title of the newer car in the same week.");
    add(&mut d, name, (2025, 6, 1), note);
    add(&mut d, &"W".repeat(60), (2026, 2, 3), note);
    if let Some(latest) = d.snapshots.iter().rev().find(|x| x.date <= demo::today()).map(|x| x.date) {
        d.add_milestone(&MilestoneInput { name: name.into(), date: Some(latest), note: note.into() });
    }
    open(s, d);
}

pub const SCENES: &[Scene] = &[
    ("networth-milestones", listed),
    ("networth-milestones-chosen", |s| {
        listed(s);
        s.networth.milestones.chosen = s.data.milestones[2..4].iter().map(|m| m.id).collect();
    }),
    ("networth-milestones-overview", |s| *s = App::scene(with_milestones(household()), Route::NetWorth)),
    ("networth-milestones-lines", |s| {
        listed(s);
        s.networth.breakdown = true;
        s.networth.hover = Some(3);
    }),
    ("networth-milestones-hidden", |s| {
        listed(s);
        s.networth.milestones.hidden = true;
    }),
    ("networth-milestones-empty", |s| open(s, household())),
    // None has a marker: two before the first snapshot, one after the latest, one still ahead.
    ("networth-milestones-outside", |s| {
        let mut d = household();
        add(&mut d, "Opened the first savings account", (2009, 3, 2), "");
        add(&mut d, "Bought a home", (2019, 8, 15), "Closed a week early.");
        add(&mut d, "Last student loan payment", (2026, 11, 15), "");
        add(&mut d, "Retire", (2041, 6, 1), "Typed into the file by hand.");
        open(s, d);
    }),
    // Three years of snapshots with thirty-two: some a few days apart, five on one day.
    ("networth-milestones-many", |s| {
        let mut d = household();
        let first = d.snapshots.first().cloned();
        for i in 1..=18 {
            if let Some(mut x) = first.clone() {
                x.date = x.date.add_months(-i);
                x.id = crate::model::SnapshotId(d.new_id());
                d.snapshots.insert(0, x);
            }
        }
        for i in 0..27_u32 {
            let date = Date::new(2024, 1, 20).map(|x| x.add_days(i64::from(i * i) + i64::from(i) * 7));
            d.add_milestone(&MilestoneInput { name: format!("Payment {} of the last loan", i + 1), date, note: String::new() });
        }
        for name in ["Wedding", "Moved in together", "Sold the old car", "Closed a card", "Wedding"] {
            add(&mut d, name, (2026, 9, 12), "");
        }
        open(s, d);
    }),
    ("networth-milestones-one-snapshot", |s| {
        let mut d = with_milestones(household());
        d.snapshots.truncate(4);
        d.snapshots.drain(..3);
        open(s, d);
    }),
    ("networth-milestones-no-snapshot", |s| {
        let mut d = with_milestones(household());
        d.snapshots.clear();
        open(s, d);
    }),
    ("networth-milestones-long", long),
    ("networth-milestones-long-edit", |s| {
        long(s);
        let id = s.data.milestones.get(1).map(|m| m.id);
        s.open_milestone_form(id);
    }),
    ("networth-milestones-long-remove", |s| {
        long(s);
        let id = s.data.milestones.get(1).map(|m| m.id);
        s.open_milestone_form(id);
        s.networth.milestones.removing = id;
    }),
    ("networth-milestones-newer", |s| {
        listed(s);
        s.data.level = crate::model::LEVEL + 1;
    }),
    ("networth-milestones-add", |s| {
        open(s, household());
        s.open_milestone_form(None);
    }),
    ("networth-milestones-invalid", |s| {
        open(s, household());
        s.open_milestone_form(None);
        let input = MilestoneInput { name: String::new(), date: Date::new(2031, 6, 1), note: "n".repeat(240) };
        let errors = s.data.check_milestone(&input, s.today);
        if let (Some(f), Some(date)) = (&mut s.networth.milestones.form, input.date) {
            f.date = DateDraft::new(date);
            f.note = TextDraft::new(&input.note);
            (f.name.error, f.date.error, f.note.error) = (errors.name, errors.date, errors.note);
        }
    }),
    ("networth-milestones-edit", |s| {
        listed(s);
        let id = s.data.milestones.first().map(|m| m.id);
        s.open_milestone_form(id);
    }),
    ("networth-milestones-remove", |s| {
        listed(s);
        let id = s.data.milestones.first().map(|m| m.id);
        s.open_milestone_form(id);
        s.networth.milestones.removing = id;
    }),
];
