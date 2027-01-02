//! Milestones: named dates that mattered, marked on net worth's history. Nothing adds one but
//! the person, and nothing else in the book reads or changes them.
//!
//! A milestone is a day, not a balance. What it says of net worth is only ever a snapshot's own
//! figure with that snapshot's date ([`nearest_recorded`]), and between two snapshots it has a
//! place along the chart ([`Place::Chart`]) and no height.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::accounts::HistoryEntry;
use super::{Data, Date, MilestoneId};

pub const MAX_MILESTONE_NAME: usize = 60;
pub const MAX_MILESTONE_NOTE: usize = 200;
/// How far from a milestone a snapshot can be and still say something of it.
pub const NEAR_DAYS: i64 = 30;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Milestone {
    pub id: MilestoneId,
    pub date: Date,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// What the form hands over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MilestoneInput {
    pub name: String,
    pub date: Option<Date>,
    pub note: String,
}

/// Why a milestone can't be saved, field by field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MilestoneErrors {
    pub name: Option<String>,
    pub date: Option<String>,
    pub note: Option<String>,
}

/// Where a day is on the history chart, whose points are the snapshots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// On point `at`, or `past` of the way (by days) from it to the next.
    Chart { at: usize, past: f32 },
    BeforeFirst,
    AfterLatest,
    /// Still to come: a hand-edited file, or a clock put back.
    Ahead,
    /// Fewer than two snapshots: there is no chart.
    NoChart,
}

/// One line with single spaces, whatever was typed or pasted.
fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The snapshot on `date`, or else the one nearest it within [`NEAR_DAYS`]: the earlier of two as
/// near. `history` is in date order, as `Data::history` gives it.
pub fn nearest_recorded(history: &[HistoryEntry], date: Date) -> Option<&HistoryEntry> {
    let after = history.partition_point(|h| h.date < date);
    let beside = &history[after.saturating_sub(1)..history.len().min(after + 1)];
    beside.iter().min_by_key(|h| h.date.days_until(date).abs()).filter(|h| h.date.days_until(date).abs() <= NEAR_DAYS)
}

impl Data {
    pub fn milestone(&self, id: MilestoneId) -> Option<&Milestone> {
        self.milestones.iter().find(|m| m.id == id)
    }

    /// As they are listed and numbered: by date, then as added.
    pub fn milestones_in_order(&self) -> Vec<&Milestone> {
        let mut all: Vec<&Milestone> = self.milestones.iter().collect();
        all.sort_by_key(|m| m.date);
        all
    }

    pub fn milestone_place(&self, date: Date, today: Date) -> Place {
        if date > today {
            return Place::Ahead;
        }
        if self.snapshots.len() < 2 {
            return Place::NoChart;
        }
        let Some(at) = self.snapshots.partition_point(|s| s.date <= date).checked_sub(1) else { return Place::BeforeFirst };
        let on = self.snapshots[at].date;
        if on == date {
            return Place::Chart { at, past: 0.0 };
        }
        let Some(next) = self.snapshots.get(at + 1) else { return Place::AfterLatest };
        Place::Chart { at, past: on.days_until(date) as f32 / on.days_until(next.date) as f32 }
    }

    pub fn check_milestone(&self, input: &MilestoneInput, today: Date) -> MilestoneErrors {
        let mut e = MilestoneErrors::default();
        let name = tidy(&input.name);
        if name.is_empty() {
            e.name = Some("Enter a name for the milestone.".into());
        } else if name.chars().count() > MAX_MILESTONE_NAME {
            e.name = Some(format!("Use at most {MAX_MILESTONE_NAME} characters."));
        }
        match input.date {
            None => e.date = Some("Enter a date.".into()),
            Some(d) if d > today => e.date = Some("Choose today or an earlier date. For a target still ahead, add a goal in Projections.".into()),
            Some(_) => {}
        }
        if tidy(&input.note).chars().count() > MAX_MILESTONE_NOTE {
            e.note = Some(format!("Use at most {MAX_MILESTONE_NOTE} characters."));
        }
        e
    }

    /// Adds a milestone (after `check_milestone`, which it does nothing without).
    pub fn add_milestone(&mut self, input: &MilestoneInput) -> Option<MilestoneId> {
        let date = input.date?;
        let id = MilestoneId(self.new_id());
        self.milestones.push(Milestone { id, date, name: tidy(&input.name), note: tidy(&input.note) });
        Some(id)
    }

    pub fn update_milestone(&mut self, id: MilestoneId, input: &MilestoneInput) {
        let Some(m) = self.milestones.iter_mut().find(|m| m.id == id) else { return };
        m.date = input.date.unwrap_or(m.date);
        m.name = tidy(&input.name);
        m.note = tidy(&input.note);
    }

    pub fn remove_milestone(&mut self, id: MilestoneId) {
        self.milestones.retain(|m| m.id != id);
    }

    /// Gives a milestone whose id an earlier one has (a hand-edited file) an id of its own.
    pub(super) fn normalize_milestones(&mut self) {
        let mut seen = HashSet::new();
        for i in 0..self.milestones.len() {
            if !seen.insert(self.milestones[i].id) {
                let id = MilestoneId(self.new_id());
                self.milestones[i].id = id;
                seen.insert(id);
            }
        }
    }
}

#[cfg(test)]
#[path = "milestones_tests.rs"]
mod tests;
