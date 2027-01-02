//! The domain: everything the app saves, as plain data with pure functions and no Rune imports.
//!
//! [`Data`] is the whole saved document. Feature arithmetic (snapshot comparison, expense
//! rollups, the projection engine) goes in the feature's model file (`accounts.rs`,
//! `expenses.rs`, `projection.rs`) as pure functions with unit tests; views only format.

pub mod accounts;
mod accounts_history;
pub mod attachments;
pub mod budgets;
mod balances;
pub mod book;
pub mod cashflow_calendar;
pub mod coins;
pub mod credit;
pub mod csv;
pub mod csv_import;
pub mod currency;
mod date;
pub mod demo;
pub mod demo_more;
pub mod expenses;
pub mod flow;
pub mod forecast;
pub mod freshness;
pub mod holdings;
pub mod household;
pub mod income;
mod ids;
pub mod invest;
pub mod life_events;
pub mod loans;
pub mod milestones;
mod money;
mod money_fmt;
pub mod overview;
pub mod pay;
pub mod payees;
pub mod pay_joint;
pub mod pay_tax;
pub mod payday;
pub mod periods;
pub mod places;
pub mod portfolio;
pub mod prices;
pub mod projection;
pub mod projection_compare;
mod projection_edit;
mod projection_rates;
pub mod projection_saved;
pub mod release;
pub mod receipt_export;
pub mod reminders;
pub mod retire;
pub mod retire_book;
pub mod retention;
pub mod saved;
pub mod saved_change;
pub mod saved_links;
pub mod schedules;
pub mod schedules_cadence;
pub mod schedules_due;
pub mod schedules_edit;
pub mod schedules_pay;
pub mod goals;
pub mod grouping;
pub mod month;
pub mod monthly_review;
pub mod inflation;
pub mod spending;
mod spending_bundle;
pub mod spending_change;
pub mod spending_trend;
pub mod splits;
pub mod subscription_charges;
pub mod subscription_report;
pub mod subscriptions;
pub mod tags;
pub mod tax_tables;
pub mod tiers;
mod trend;
pub mod updates;

use serde::{Deserialize, Serialize};

// The model's API for every screen; some items await the screens that use them.
#[allow(unused_imports)]
pub use accounts::{Account, AccountCategory, AccountKind, Balance, Snapshot, Totals};
pub use attachments::Attachment;
pub use book::{BookColor, BookIcon, BookSummary};
#[allow(unused_imports)]
pub use date::{Date, month_short};
pub use expenses::{Bill, ExpenseCategory};
pub use splits::SplitLine;
pub use ids::{AccountId, AttachmentId, BillId, BonusId, CategoryId, HoldingId, IncomeScheduleId, PayLineId, PersonId, ReceiptId, ReminderId, GoalId, LifeEventId, MilestoneId, SavedForecastId, ScenarioId, SnapshotId, SubscriptionId};
#[allow(unused_imports)]
pub use money::{MAX_CENTS, MINUS, Money, ParseMoneyError, group_thousands, has_symbol};
#[allow(unused_imports)]
pub use money_fmt::{MASK, MoneyFmt, MoneyFmtOwned};
pub use projection::{Assumption, Scenario, ScenarioPreset};

/// The saved file format's version. 2 since the format guard (`books::guard`): builds from
/// before it know only 1 and set a file of 2 aside as "from a newer Money" rather than open it
/// and drop what they don't know. Bump it only for a change no older build could read at all.
pub const VERSION: u32 = 2;

/// The format level: goes up by one whenever a build adds something to the file (a new field,
/// a new kind of value), never for a build that changes nothing in it. A book whose level is
/// above this build's opens read-only ([`Data::is_newer`]): this build would drop what it
/// doesn't know, so it writes nothing. Adding a field means `#[serde(default)]` **and**
/// raising this. 1: everything in the file at 0.1.0; 2: CSV import state (`Data::import`);
/// 3: split purchases (`Bill::splits` and CSV import draft splits), receipts (`Bill::files`),
/// subscriptions (`Data::subscriptions`), life events (`Data::life_events`), saved forecasts
/// (`Data::forecasts`), milestones (`Data::milestones`) and monthly reviews
/// (`Data::reviewed_months`), which came before any release had it.
pub const LEVEL: u32 = 3;

/// The whole saved document.
///
/// Invariants every mutation keeps (and [`Data::normalize`] restores after loading):
/// snapshots are sorted by date with at most one per date; `next_id` is above every id in use
/// (or at the top of a `u64`, after a hand-edited id there: see [`Data::new_id`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub version: u32,
    /// The format level of the build that last saved the file ([`LEVEL`]); 0 in a file from
    /// before the guard.
    pub level: u32,
    pub settings: Settings,
    pub accounts: Vec<Account>,
    /// Oldest first, one per date.
    pub snapshots: Vec<Snapshot>,
    pub categories: Vec<ExpenseCategory>,
    pub bills: Vec<Bill>,
    pub scenarios: Vec<Scenario>,
    /// What accounts are made of (`model::holdings`): their current make-up, not history.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub holdings: Vec<holdings::Holding>,
    /// Salaries, taxes and deductions, bonuses and raises (`model::pay`).
    #[serde(skip_serializing_if = "pay::Pay::is_empty")]
    pub pay: pay::Pay,
    /// The Retirement page's inputs (`model::retire`).
    #[serde(skip_serializing_if = "retire::Retirement::is_default")]
    pub retire: retire::Retirement,
    /// Projections' "A regular investment" inputs.
    #[serde(skip_serializing_if = "invest::InvestPlan::is_default")]
    pub invest: invest::InvestPlan,
    /// Budget targets by category and year (`model::budgets`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub budgets: Vec<budgets::Target>,
    /// Recurring-bill reminders (`model::reminders`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reminders: Vec<reminders::Reminder>,
    /// Confirmed, archived and dismissed recurring charges (`model::subscriptions`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub subscriptions: Vec<subscriptions::Subscription>,
    /// Income received (`model::income`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub receipts: Vec<income::Receipt>,
    /// Recurring income schedules (`model::schedules`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub income_schedules: Vec<schedules::IncomeSchedule>,
    /// Net paid in between adjacent snapshots (`model::saved`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paid_in: Vec<saved::PaidIn>,
    /// Goals (`model::goals`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub goals: Vec<goals::Goal>,
    /// Dated deposits and withdrawals to try against the scenarios (`model::life_events`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub life_events: Vec<life_events::LifeEvent>,
    /// Projections kept as they were, to compare with later balances (`model::projection_saved`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub forecasts: Vec<projection_saved::SavedForecast>,
    /// Dates marked on net worth's history (`model::milestones`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub milestones: Vec<milestones::Milestone>,
    /// The note and the finish a person left in a month, by month (`model::monthly_review`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reviewed_months: Vec<monthly_review::ReviewedMonth>,
    /// Projections in today's money and the inflation rate it uses (`model::inflation`).
    #[serde(skip_serializing_if = "inflation::Inflation::is_default")]
    pub inflation: inflation::Inflation,
    /// CSV import source accounts, column mappings, merchant rules, handled rows and open draft.
    #[serde(default, skip_serializing_if = "csv_import::ImportData::is_empty")]
    pub import: csv_import::ImportData,
    /// The next id [`Data::new_id`] hands out. Ids are unique across every kind of record.
    pub next_id: u64,
}

/// User preferences that are part of the document (one book's).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Shown before amounts: `$`, `€`, `£`, `kr`. The symbol of the book's currency
    /// (`model::currency`), set with its code.
    pub currency_symbol: String,
    /// The book's colour: says whose money this is, never good or bad. Added with books; a file
    /// without it (or with a colour a later version added) is blue.
    #[serde(deserialize_with = "book::lenient_color")]
    pub color: BookColor,
    /// The book's icon: what its tile shows. A file without it (or with an icon a later
    /// version added) has the book.
    #[serde(deserialize_with = "book::lenient_icon")]
    pub icon: BookIcon,
    /// The book's currency as a code (`USD`), one of `model::currency`'s list: what fetched
    /// prices are compared with, and what says whether two books can be added up. A new book
    /// stores `USD` ([`Data::new_file`]). Empty in a file that doesn't say: it still loads, and
    /// Refresh prices asks before sending anything.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub currency_code: String,
    /// Settings' Prices switch, with `price_services`: the owner allows, for this book, the
    /// price services to be asked when "Refresh prices" is pressed (the app's only network
    /// access). Read through `Data::prices_on`, which wants every service named.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub price_consent: bool,
    /// The price services allowed (`yahoo`, `coingecko`): the switch writes them all, and is
    /// on only while they are all here (a file from when each was agreed to separately, with
    /// one missing, reads as off). Names, so a service a later version adds doesn't make this
    /// file unreadable.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub price_services: Vec<String>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { currency_symbol: "$".into(), color: BookColor::default(), icon: BookIcon::default(), currency_code: String::new(), price_consent: false, price_services: Vec::new() }
    }
}

impl Default for Data {
    /// An empty document with no categories or scenarios. A new file starts from
    /// [`Data::new_file`] instead.
    fn default() -> Data {
        Data {
            version: VERSION,
            level: LEVEL,
            settings: Settings::default(),
            accounts: Vec::new(),
            snapshots: Vec::new(),
            categories: Vec::new(),
            bills: Vec::new(),
            scenarios: Vec::new(),
            holdings: Vec::new(),
            pay: pay::Pay::default(),
            retire: retire::Retirement::default(),
            invest: invest::InvestPlan::default(),
            budgets: Vec::new(),
            reminders: Vec::new(),
            subscriptions: Vec::new(),
            receipts: Vec::new(),
            income_schedules: Vec::new(),
            paid_in: Vec::new(),
            goals: Vec::new(),
            life_events: Vec::new(),
            forecasts: Vec::new(),
            milestones: Vec::new(),
            reviewed_months: Vec::new(),
            inflation: Default::default(),
            import: csv_import::ImportData::default(),
            next_id: 1,
        }
    }
}

impl Data {
    /// What a brand-new file contains: the default expense categories and the three default
    /// scenarios, in US dollars, and nothing else.
    pub fn new_file() -> Data {
        let mut d = Data::default();
        d.set_currency(&currency::DEFAULT);
        for (name, utility) in expenses::DEFAULT_CATEGORIES {
            let id = CategoryId(d.new_id());
            d.categories.push(ExpenseCategory { id, name: (*name).into(), utility: *utility, archived: false });
        }
        for preset in ScenarioPreset::ALL {
            let id = ScenarioId(d.new_id());
            d.scenarios.push(Scenario { id, name: preset.name().into(), preset: Some(preset), assumptions: Vec::new() });
        }
        d
    }

    /// A fresh id, unique across every kind of record in this document. Wrap it in the id type
    /// you need: `AccountId(d.new_id())`.
    ///
    /// Ids count on from `next_id`. A hand-edited file may hold any id up to the top of a
    /// `u64`, so when there is no room to count on (`next_id` is `u64::MAX`, where
    /// [`Data::normalize`] leaves it after such an id) the id is the largest one no record in
    /// the book holds, worked out afresh each time. It never panics, wraps or returns an id a
    /// record holds; every caller puts the new record in the book before asking again.
    pub fn new_id(&mut self) -> u64 {
        let id = self.next_id.max(1);
        if id < u64::MAX {
            self.next_id = id + 1;
            return id;
        }
        let mut held: Vec<u64> = self.record_ids().collect();
        held.sort_unstable_by(|a, b| b.cmp(a));
        held.dedup();
        // Walk down from the top past every id in use: the first gap is free. A book can't
        // hold anywhere near 2^64 records, so a gap is always found.
        let mut free = u64::MAX;
        for h in held {
            if h < free {
                break;
            }
            free = h.saturating_sub(1);
        }
        free
    }

    /// Whether a newer Money saved this book (its format level is above this build's): it is
    /// shown read-only and never written, or what this build doesn't know would be lost.
    pub fn is_newer(&self) -> bool {
        self.level > LEVEL
    }

    /// The configured currency symbol.
    pub fn symbol(&self) -> &str {
        &self.settings.currency_symbol
    }

    /// Restores the invariants after loading a file someone may have edited by hand: sorts
    /// snapshots by date (keeping the last of any same-date duplicates), keeps one balance per
    /// account in each snapshot (the last, as for same-date snapshots, so every screen reads
    /// the same one) and moves `next_id` past every id in use (saturating: at the top of a `u64` it stays
    /// there, and [`Data::new_id`] finds free ids below it).
    pub fn normalize(&mut self) {
        self.snapshots.sort_by_key(|s| s.date);
        let mut deduped: Vec<Snapshot> = Vec::with_capacity(self.snapshots.len());
        for s in self.snapshots.drain(..) {
            match deduped.last_mut() {
                Some(last) if last.date == s.date => *last = s,
                _ => deduped.push(s),
            }
        }
        self.snapshots = deduped;
        self.next_id = self.next_id.max(self.max_record_id().saturating_add(1));
        // Ensure every snapshot has a unique id (a hand-edited file could repeat an id on two
        // different dates). Walk newest-first so the latest snapshot keeps its id, and remap any
        // Saved vs grew `paid_in` entry whose original adjacent pair is unambiguous.
        let old_snap_ids: Vec<SnapshotId> = self.snapshots.iter().map(|s| s.id).collect();
        let mut seen_snap_ids = std::collections::HashSet::with_capacity(self.snapshots.len());
        let mut snap_ids_changed = false;
        for i in (0..self.snapshots.len()).rev() {
            if !seen_snap_ids.insert(self.snapshots[i].id) {
                let fresh = SnapshotId(self.new_id());
                self.snapshots[i].id = fresh;
                seen_snap_ids.insert(fresh);
                snap_ids_changed = true;
            }
        }
        if snap_ids_changed && !self.paid_in.is_empty() {
            for p in &mut self.paid_in {
                let valid_now = self.snapshots.windows(2).any(|w| w[0].id == p.from && w[1].id == p.to);
                if valid_now {
                    continue;
                }
                let mut matches = old_snap_ids.windows(2).enumerate().filter(|(_, w)| w[0] == p.from && w[1] == p.to);
                if let (Some((idx, _)), None) = (matches.next(), matches.next()) {
                    p.from = self.snapshots[idx].id;
                    p.to = self.snapshots[idx + 1].id;
                }
            }
        }
        for a in &mut self.accounts {
            a.normalize_breakdown();
            a.normalize_credit_limit();
        }
        for s in &mut self.snapshots {
            s.keep_last_balances();
        }
        for sc in &mut self.income_schedules {
            sc.normalize_loaded();
            if sc.pay_link.is_some_and(|l| !self.pay.people.iter().any(|p| p.id == l.person)) {
                sc.pay_link = None;
            }
        }
        for b in &mut self.bills {
            b.normalize_splits();
        }
        self.normalize_files();
        self.normalize_subscriptions();
        self.normalize_milestones();
        self.normalize_reviewed_months();
        self.import.normalize();
        self.next_id = self.next_id.max(self.max_record_id().saturating_add(1));
    }

    /// The largest id any record holds (0 with none).
    fn max_record_id(&self) -> u64 {
        self.record_ids().max().unwrap_or(0)
    }

    /// Every id a record holds.
    fn record_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self
            .accounts
            .iter()
            .map(|a| a.id.0)
            .chain(self.snapshots.iter().map(|s| s.id.0))
            .chain(self.categories.iter().map(|c| c.id.0))
            .chain(self.bills.iter().flat_map(|b| std::iter::once(b.id.0).chain(b.files.iter().map(|f| f.id.0))))
            .chain(self.scenarios.iter().map(|s| s.id.0))
            .chain(self.holdings.iter().map(|h| h.id.0))
            .chain(self.retire.incomes.iter().map(|i| i.id))
            .chain(self.reminders.iter().map(|r| r.id.0))
            .chain(self.subscriptions.iter().map(|s| s.id.0))
            .chain(self.receipts.iter().map(|r| r.id.0))
            .chain(self.receipts.iter().filter_map(|r| r.scheduled_origin.map(|o| o.schedule.0)))
            .chain(self.income_schedules.iter().map(|s| s.id.0))
            .chain(self.income_schedules.iter().filter_map(|s| s.pay_link.map(|l| l.person.0)))
            .chain(self.goals.iter().map(|g| g.id.0))
            // The account too: a new one never takes the id of a deleted one an event still names.
            .chain(self.life_events.iter().flat_map(|e| [e.id.0, e.account.0]))
            .chain(self.forecasts.iter().flat_map(|f| std::iter::once(f.id.0).chain(f.accounts.iter().map(|a| a.account.0))))
            .chain(self.milestones.iter().map(|m| m.id.0))
            .chain(self.pay.people.iter().flat_map(|p| {
                std::iter::once(p.id.0).chain(p.lines.iter().map(|l| l.id.0)).chain(p.bonuses.iter().map(|b| b.id.0))
            }))
            .chain(self.import.source_accounts.iter().map(|a| a.id.0))
            .chain(self.import.handled.iter().map(|h| h.source_account.0))
            .chain(self.import.draft.iter().flat_map(|d| d.files.iter().map(|f| f.source_account.0)))
    }
}

#[cfg(test)]
mod tests;
