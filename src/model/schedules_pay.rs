//! Link between a recurring income schedule and the person in Pay it was filled from.
//!
//! When a schedule is saved from a draft filled from Pay, it remembers the person and the Pay
//! figure copied at fill time (`PayLink`, format level 7). Comparing `PayLink` against Pay's
//! current take-home per payday and frequency on `today` lets Cash flow show a quiet notice
//! when Pay changes (a raise, a line or tax-table edit, a joint-return partner change, a
//! frequency change, or a tax-year roll), without ever changing the schedule's amount
//! automatically.
//!
//! Keep / drop rules:
//! - Filling from Pay (in New or Edit schedule) sets `PayLink` to that person's current
//!   take-home per payday and frequency.
//! - Typing over the schedule's amount, source, frequency, or dates keeps the link (the
//!   comparison is against what Pay said at fill time, not the schedule's own amount).
//! - Unlinking clears `pay_link` explicitly on save.
//! - Deleting a person in Pay clears `pay_link` on any schedules linked to them, and any
//!   missing person id (e.g. from a hand-edited file) is treated as unlinked without error.

use serde::{Deserialize, Serialize};

use super::pay::Frequency as PayFrequency;
use super::schedules::{IncomeSchedule, ScheduleStatus};
use super::{Data, Date, Money, PersonId};

/// Remembered Pay origin stored on an [`IncomeSchedule`] (format level 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PayLink {
    pub person: PersonId,
    /// Take-home per payday copied from Pay when filled.
    pub amount: Money,
    /// Pay frequency copied from Pay when filled.
    pub frequency: PayFrequency,
}

/// How a schedule's remembered [`PayLink`] compares with Pay's current figures on `today`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PayLinkStatus {
    /// Pay's current take-home per payday and frequency still match what was copied.
    Current {
        person: PersonId,
        person_name: String,
    },
    /// Pay's current take-home per payday and/or frequency differ from what was copied.
    Changed {
        person: PersonId,
        person_name: String,
        copied_amount: Money,
        copied_frequency: PayFrequency,
        /// Current positive take-home per payday, or `None` when Pay has no positive take-home.
        current_amount: Option<Money>,
        current_frequency: PayFrequency,
    },
}

impl PayLinkStatus {
    pub fn is_changed(&self) -> bool {
        matches!(self, PayLinkStatus::Changed { .. })
    }

    pub fn person(&self) -> PersonId {
        match self {
            PayLinkStatus::Current { person, .. } | PayLinkStatus::Changed { person, .. } => *person,
        }
    }

    pub fn person_name(&self) -> &str {
        match self {
            PayLinkStatus::Current { person_name, .. } | PayLinkStatus::Changed { person_name, .. } => person_name,
        }
    }
}

impl Data {
    /// Builds a [`PayLink`] from `person`'s current take-home per payday and frequency on
    /// `today`, or `None` if the person does not exist or has no positive take-home.
    pub fn pay_link_for(&self, person: PersonId, today: Date) -> Option<PayLink> {
        let p = self.person(person)?;
        let amount = self.payday_take_home(p, today).filter(|m| m.is_positive())?;
        Some(PayLink { person: p.id, amount, frequency: p.frequency })
    }

    /// Compares a [`PayLink`] against Pay's current figures on `today`.
    /// Returns `None` if the linked person no longer exists.
    pub fn pay_link_status(&self, link: PayLink, today: Date) -> Option<PayLinkStatus> {
        let p = self.person(link.person)?;
        let current_amount = self.payday_take_home(p, today).filter(|m| m.is_positive());
        let current_frequency = p.frequency;
        if current_amount == Some(link.amount) && current_frequency == link.frequency {
            Some(PayLinkStatus::Current { person: p.id, person_name: p.name.clone() })
        } else {
            Some(PayLinkStatus::Changed {
                person: p.id,
                person_name: p.name.clone(),
                copied_amount: link.amount,
                copied_frequency: link.frequency,
                current_amount,
                current_frequency,
            })
        }
    }

    /// Compares `sc.pay_link` against Pay's current figures on `today`.
    pub fn schedule_pay_status(&self, sc: &IncomeSchedule, today: Date) -> Option<PayLinkStatus> {
        sc.pay_link.and_then(|link| self.pay_link_status(link, today))
    }

    /// Returns `Some(PayLinkStatus::Changed { .. })` when `sc` is an active (valid, non-ended)
    /// schedule whose linked Pay figure or frequency now differs on `today`.
    pub fn schedule_pay_change(&self, sc: &IncomeSchedule, today: Date) -> Option<PayLinkStatus> {
        if !sc.is_valid() || sc.status(today) == ScheduleStatus::Ended {
            return None;
        }
        self.schedule_pay_status(sc, today).filter(PayLinkStatus::is_changed)
    }
}

#[cfg(test)]
#[path = "schedules_pay_tests.rs"]
mod tests;
