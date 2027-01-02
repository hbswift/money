//! Stable record ids. Each is a number from [`super::Data::new_id`], unique across the whole
//! document and never reused, saved as a plain JSON number. Use them (not indices) to refer to
//! records from other records, UI state and element keys (`format!("networth/account-{id}")`).

use std::fmt;

use serde::{Deserialize, Serialize};

macro_rules! id_type {
    ($($(#[$m:meta])* $name:ident),* $(,)?) => {$(
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub u64);

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    )*};
}

id_type! {
    /// An [`super::Account`].
    AccountId,
    /// A [`super::Snapshot`].
    SnapshotId,
    /// An [`super::ExpenseCategory`].
    CategoryId,
    /// A [`super::Bill`].
    BillId,
    /// An [`super::Attachment`].
    AttachmentId,
    /// A [`super::Scenario`].
    ScenarioId,
    /// A [`super::holdings::Holding`].
    HoldingId,
    /// A [`super::pay::Person`].
    PersonId,
    /// A [`super::pay::PayLine`].
    PayLineId,
    /// A [`super::pay::Bonus`].
    BonusId,
    /// A [`super::reminders::Reminder`].
    ReminderId,
    /// A [`super::subscriptions::Subscription`].
    SubscriptionId,
    /// A [`super::income::Receipt`].
    ReceiptId,
    /// A [`super::goals::Goal`].
    GoalId,
    /// A [`super::life_events::LifeEvent`].
    LifeEventId,
    /// A [`super::projection_saved::SavedForecast`].
    SavedForecastId,
    /// A [`super::milestones::Milestone`].
    MilestoneId,
    /// A [`super::schedules::IncomeSchedule`].
    IncomeScheduleId,
}
