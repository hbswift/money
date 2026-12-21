//! Calendar cadence definitions and O(1) slot arithmetic for recurring income schedules.
//!
//! Civil dates only (years 1..=9999); no UTC timestamps or business-day shifts.

use serde::{Deserialize, Serialize};

use super::pay::Frequency as PayFrequency;
use super::{Date, IncomeScheduleId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ScheduledOrigin {
    pub schedule: IncomeScheduleId,
    pub nominal: Date,
}

/// The second calendar day of a twice-a-month schedule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecondDay {
    Day(u8),
    #[default]
    LastDay,
}

impl SecondDay {
    /// Resolves this second day in `(year, month)`, clamping to the month's final day.
    pub fn day_in(self, year: i32, month: u32) -> Option<u32> {
        let last = Date::days_in_month(year, month)?;
        Some(match self {
            SecondDay::Day(d) => u32::from(d).min(last),
            SecondDay::LastDay => last,
        })
    }

    pub fn label(self) -> String {
        match self {
            SecondDay::Day(d) => ordinal(d),
            SecondDay::LastDay => "Last day".into(),
        }
    }

    /// Lowercase phrase used in validation messages (`"the last day"` or `"30th"`).
    pub fn words(self) -> String {
        match self {
            SecondDay::Day(d) => ordinal(d),
            SecondDay::LastDay => "the last day".into(),
        }
    }
}

/// `1st`, `2nd`, `3rd`, `4th`...
pub fn ordinal(day: u8) -> String {
    let suffix = match (day % 10, day % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{day}{suffix}")
}

/// The seven schedule frequencies in UI picker order (window 85).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CadenceKind {
    Daily,
    Weekly,
    EveryTwoWeeks,
    TwiceAMonth,
    #[default]
    Monthly,
    Quarterly,
    Yearly,
}

impl CadenceKind {
    pub const ALL: [CadenceKind; 7] = [
        CadenceKind::Daily,
        CadenceKind::Weekly,
        CadenceKind::EveryTwoWeeks,
        CadenceKind::TwiceAMonth,
        CadenceKind::Monthly,
        CadenceKind::Quarterly,
        CadenceKind::Yearly,
    ];

    pub fn id(self) -> &'static str {
        match self {
            CadenceKind::Daily => "daily",
            CadenceKind::Weekly => "weekly",
            CadenceKind::EveryTwoWeeks => "every_two_weeks",
            CadenceKind::TwiceAMonth => "twice_a_month",
            CadenceKind::Monthly => "monthly",
            CadenceKind::Quarterly => "quarterly",
            CadenceKind::Yearly => "yearly",
        }
    }

    pub fn from_id(id: &str) -> Option<CadenceKind> {
        Self::ALL.into_iter().find(|k| k.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            CadenceKind::Daily => "Daily",
            CadenceKind::Weekly => "Weekly",
            CadenceKind::EveryTwoWeeks => "Every two weeks",
            CadenceKind::TwiceAMonth => "Twice a month",
            CadenceKind::Monthly => "Monthly",
            CadenceKind::Quarterly => "Quarterly",
            CadenceKind::Yearly => "Yearly",
        }
    }

    pub fn supports_last_day(self) -> bool {
        matches!(self, CadenceKind::Monthly | CadenceKind::Quarterly | CadenceKind::Yearly)
    }
}

/// How often a schedule pays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Cadence {
    Daily,
    Weekly,
    EveryTwoWeeks,
    TwiceAMonth { first: u8, second: SecondDay },
    Monthly {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        last_day: bool,
    },
    Quarterly {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        last_day: bool,
    },
    Yearly {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        last_day: bool,
    },
}

impl Cadence {
    pub fn from_pay(freq: PayFrequency) -> Cadence {
        match freq {
            PayFrequency::Weekly => Cadence::Weekly,
            PayFrequency::EveryTwoWeeks => Cadence::EveryTwoWeeks,
            PayFrequency::TwiceAMonth => Cadence::TwiceAMonth { first: 15, second: SecondDay::LastDay },
            PayFrequency::Monthly => Cadence::Monthly { last_day: false },
        }
    }

    pub fn kind(self) -> CadenceKind {
        match self {
            Cadence::Daily => CadenceKind::Daily,
            Cadence::Weekly => CadenceKind::Weekly,
            Cadence::EveryTwoWeeks => CadenceKind::EveryTwoWeeks,
            Cadence::TwiceAMonth { .. } => CadenceKind::TwiceAMonth,
            Cadence::Monthly { .. } => CadenceKind::Monthly,
            Cadence::Quarterly { .. } => CadenceKind::Quarterly,
            Cadence::Yearly { .. } => CadenceKind::Yearly,
        }
    }

    pub fn is_last_day(self) -> bool {
        matches!(self, Cadence::Monthly { last_day: true } | Cadence::Quarterly { last_day: true } | Cadence::Yearly { last_day: true })
    }

    /// Display text in the Income schedules list (`"Every two weeks"`, `"Monthly · Last day"`).
    pub fn display_label(self) -> String {
        match self {
            Cadence::Daily => "Daily".into(),
            Cadence::Weekly => "Weekly".into(),
            Cadence::EveryTwoWeeks => "Every two weeks".into(),
            Cadence::TwiceAMonth { first, second } => {
                let s = match second {
                    SecondDay::Day(d) => ordinal(d),
                    SecondDay::LastDay => "last day".into(),
                };
                format!("Twice a month \u{b7} {} & {s}", ordinal(first))
            }
            Cadence::Monthly { last_day: true } => "Monthly \u{b7} Last day".into(),
            Cadence::Monthly { last_day: false } => "Monthly".into(),
            Cadence::Quarterly { last_day: true } => "Quarterly \u{b7} Last day".into(),
            Cadence::Quarterly { last_day: false } => "Quarterly".into(),
            Cadence::Yearly { last_day: true } => "Yearly \u{b7} Last day".into(),
            Cadence::Yearly { last_day: false } => "Yearly".into(),
        }
    }

    /// Whether `self` and `anchor` form a valid calendar rule.
    pub fn is_valid(self, anchor: Date) -> bool {
        if !(1..=9999).contains(&anchor.year()) {
            return false;
        }
        match self {
            Cadence::TwiceAMonth { first, second } => {
                if !(1..=27).contains(&first) {
                    return false;
                }
                if let SecondDay::Day(d) = second
                    && (d <= first || d > 31)
                {
                    return false;
                }
                let Some(d2) = second.day_in(anchor.year(), anchor.month()) else { return false };
                anchor.day() == u32::from(first) || anchor.day() == d2
            }
            Cadence::Monthly { last_day: true }
            | Cadence::Quarterly { last_day: true }
            | Cadence::Yearly { last_day: true } => anchor.is_last_of_month(),
            _ => true,
        }
    }

    /// Zero-based nominal slot `index` from `anchor`, or `None` if past year 9999 or invalid.
    pub fn slot_at(self, anchor: Date, index: u64) -> Option<Date> {
        if !self.is_valid(anchor) {
            return None;
        }
        match self {
            Cadence::Daily => anchor.checked_add_days(i64::try_from(index).ok()?),
            Cadence::Weekly => anchor.checked_add_days(i64::try_from(index.checked_mul(7)?).ok()?),
            Cadence::EveryTwoWeeks => anchor.checked_add_days(i64::try_from(index.checked_mul(14)?).ok()?),
            Cadence::Monthly { last_day } => anchor.checked_shift_months(i64::try_from(index).ok()?, anchor.day(), last_day),
            Cadence::Quarterly { last_day } => anchor.checked_shift_months(i64::try_from(index.checked_mul(3)?).ok()?, anchor.day(), last_day),
            Cadence::Yearly { last_day } => anchor.checked_shift_months(i64::try_from(index.checked_mul(12)?).ok()?, anchor.day(), last_day),
            Cadence::TwiceAMonth { first, second } => {
                let anchor_is_second = anchor.day() != u32::from(first);
                let pos = index.checked_add(u64::from(anchor_is_second))?;
                let months = i64::try_from(pos / 2).ok()?;
                let is_second = (pos % 2) == 1;
                let base = anchor.checked_shift_months(months, 1, false)?;
                let day = if is_second { second.day_in(base.year(), base.month())? } else { u32::from(first) };
                Date::new(base.year(), base.month(), day)
            }
        }
    }

    /// First slot index `i` whose date is `>= target` (O(1)), or `None` if none exists in 1..=9999.
    pub fn first_index_on_or_after(self, anchor: Date, target: Date) -> Option<u64> {
        if !self.is_valid(anchor) {
            return None;
        }
        if target <= anchor {
            return Some(0);
        }
        let mut i = match self {
            Cadence::Daily => anchor.days_until(target).max(0) as u64,
            Cadence::Weekly => (anchor.days_until(target).max(0) as u64).div_ceil(7),
            Cadence::EveryTwoWeeks => (anchor.days_until(target).max(0) as u64).div_ceil(14),
            Cadence::Monthly { .. } => anchor.months_until(target).max(0) as u64,
            Cadence::Quarterly { .. } => (anchor.months_until(target).max(0) as u64) / 3,
            Cadence::Yearly { .. } => (anchor.months_until(target).max(0) as u64) / 12,
            Cadence::TwiceAMonth { first, .. } => {
                let dm = anchor.months_until(target).max(0) as u64;
                let anchor_is_second = anchor.day() != u32::from(first);
                (dm * 2).saturating_sub(u64::from(anchor_is_second))
            }
        };
        for _ in 0..4 {
            let d = self.slot_at(anchor, i)?;
            if d >= target {
                return Some(i);
            }
            i = i.checked_add(1)?;
        }
        None
    }
}

