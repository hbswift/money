//! Review row state, reasons, user decisions, and evaluation context.

use serde::Deserialize;
use serde::Serialize;

use super::layout::SourceKind;
use super::parse::ParsedRow;
use super::split::{DraftSplitLine, SplitIssue};
use super::types::HandledOutcome;
use super::types::HandledRow;
use super::types::ImportFileId;
use super::types::ImportRowId;
use super::types::MerchantRule;
use super::types::SourceAccount;
use super::types::SourceAccountId;
use crate::model::AccountId;
use crate::model::BillId;
use crate::model::CategoryId;
use crate::model::Data;
use crate::model::Date;
use crate::model::IncomeScheduleId;
use crate::model::Money;
use crate::model::ReceiptId;
use crate::model::SplitLine;
use crate::model::payees;

/// Stable identifier of an existing receipt or scheduled income slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum IncomeCandidateKey {
    Receipt(ReceiptId),
    Schedule {
        schedule: IncomeScheduleId,
        nominal: Date,
    },
}

/// User's explicit Pays-debt choice on a row, kept apart from history suggestions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DebtDecision {
    /// User explicitly linked this payable debt.
    Set(AccountId),
    /// User explicitly cleared a suggested debt so recomputing does not re-apply it.
    Cleared,
}

/// Resolved Pays-debt link on a row, distinguishing a history suggestion from a user choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DebtLink {
    pub account: AccountId,
    /// True when suggested from consistent past bills; false when chosen by the user.
    pub suggested: bool,
}

/// What the user explicitly decided on a row, kept apart from Money's computed classification.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowDecision {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<UserOutcome>,
    /// Explicit choice held before the row was skipped, restored by [`super::ReviewAction::Restore`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_skip: Option<UserOutcome>,
    /// Existing bills the user declined via "Add separately" so they don't re-flag this row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dismissed_bills: Vec<BillId>,
    /// Existing receipts or scheduled slots the user declined when confirming income separately.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dismissed_income: Vec<IncomeCandidateKey>,
    /// User chose to add this row even though an identical row was handled in an earlier import.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_already_imported: bool,
    /// User chose to add this row even though Money classified it as a transfer or card payment.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_transfer_override: bool,
    /// Optional tags on purchases and refunds (never on income).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Explicit Pays-debt choice (set or cleared); `None` lets Money suggest from past bills.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debt: Option<DebtDecision>,
}

impl RowDecision {
    pub fn is_empty(&self) -> bool {
        self.action.is_none()
            && self.before_skip.is_none()
            && self.dismissed_bills.is_empty()
            && self.dismissed_income.is_empty()
            && !self.allow_already_imported
            && !self.allow_transfer_override
            && self.tags.is_empty()
            && self.debt.is_none()
    }
}

/// Explicit disposition chosen by the user for a single row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UserOutcome {
    Bill { category: CategoryId },
    Split { lines: Vec<DraftSplitLine> },
    AddSeparatelyAsBill,
    Income,
    UseExistingBill(BillId),
    UseExistingReceipt(ReceiptId),
    UseScheduledIncome {
        schedule: IncomeScheduleId,
        nominal: Date,
        /// True when the person selected a held schedule match (settled on post via
        /// `resolve_pending_match`); false for an upcoming slot the schedule will record itself.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        held: bool,
    },
    Skip,
}

/// High-level filter bucket matching the stat bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RowBucket {
    Ready,
    ToReview,
    Skipped,
}

/// Where Money's automatic category suggestion came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SuggestionSource {
    MerchantRule,
    PastPayee,
    BankCategory,
}

/// What a Ready row will post to the book.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadyKind {
    Bill {
        category: CategoryId,
        splits: Vec<SplitLine>,
        suggestion: Option<SuggestionSource>,
        is_refund: bool,
    },
    Income,
    /// A held schedule match that posting will settle with `RecordBoth` (recording its receipt).
    ScheduledIncome {
        schedule: IncomeScheduleId,
        nominal: Date,
    },
}

/// One existing bill in the book that may duplicate an import row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BillCandidate {
    pub bill: BillId,
    pub date: Date,
    pub payee: String,
    pub category: CategoryId,
    pub amount: Money,
}

/// One existing receipt, held schedule match, or upcoming scheduled payment matching a deposit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IncomeCandidate {
    Receipt {
        id: ReceiptId,
        date: Date,
        source: String,
        amount: Money,
        scheduled: bool,
    },
    HeldScheduleMatch {
        schedule: IncomeScheduleId,
        nominal: Date,
        date: Date,
        source: String,
        amount: Money,
    },
    UpcomingSchedule {
        schedule: IncomeScheduleId,
        nominal: Date,
        date: Date,
        source: String,
        amount: Money,
    },
}

impl IncomeCandidate {
    pub fn key(&self) -> IncomeCandidateKey {
        match *self {
            IncomeCandidate::Receipt { id, .. } => IncomeCandidateKey::Receipt(id),
            IncomeCandidate::HeldScheduleMatch { schedule, nominal, .. }
            | IncomeCandidate::UpcomingSchedule { schedule, nominal, .. } => {
                IncomeCandidateKey::Schedule { schedule, nominal }
            }
        }
    }

    pub fn date(&self) -> Date {
        match *self {
            IncomeCandidate::Receipt { date, .. }
            | IncomeCandidate::HeldScheduleMatch { date, .. }
            | IncomeCandidate::UpcomingSchedule { date, .. } => date,
        }
    }

    pub fn source(&self) -> &str {
        match self {
            IncomeCandidate::Receipt { source, .. }
            | IncomeCandidate::HeldScheduleMatch { source, .. }
            | IncomeCandidate::UpcomingSchedule { source, .. } => source,
        }
    }

    pub fn amount(&self) -> Money {
        match *self {
            IncomeCandidate::Receipt { amount, .. }
            | IncomeCandidate::HeldScheduleMatch { amount, .. }
            | IncomeCandidate::UpcomingSchedule { amount, .. } => amount,
        }
    }
}

/// Why a prior user decision was returned to To review during recomputation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InvalidationReason {
    CategoryDeleted,
    CategoryArchived,
    MatchedBillDeleted,
    MatchedBillChanged,
    MatchedBillClaimedByAnotherRow,
    MatchedReceiptDeleted,
    MatchedReceiptChanged,
    MatchedIncomeClaimedByAnotherRow,
    MatchedScheduleGone,
    DebtDeleted,
    DebtIneligible,
    RowNowAlreadyImported,
}

/// Why a row needs the user's attention in To review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewReason {
    NeedsCategory {
        hint: Option<CategoryId>,
    },
    ConflictingHistory {
        categories: Vec<CategoryId>,
    },
    IncompleteSplit {
        issue: SplitIssue,
    },
    UnclearTransfer,
    PossibleDuplicate {
        candidates: Vec<BillCandidate>,
    },
    Deposit {
        matches: Vec<IncomeCandidate>,
    },
}

/// Why a row is excluded from posting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkipReason {
    AlreadyImported {
        handled_on: Date,
        previous_outcome: HandledOutcome,
    },
    ZeroAmount,
    Transfer {
        counterpart: Option<ImportRowId>,
        other_account: Option<SourceAccountId>,
    },
    MatchedExistingBill(BillId),
    MatchedExistingReceipt(ReceiptId),
    MatchedScheduledIncome {
        schedule: IncomeScheduleId,
        nominal: Date,
    },
    /// A held schedule match whose receipt of the same date, source and amount is already in the
    /// book; posting settles it with `KeepOne` without adding another receipt.
    SettleHeldSchedule {
        schedule: IncomeScheduleId,
        nominal: Date,
        receipt: ReceiptId,
    },
    UserSkipped,
}

/// The one state enum for every row in an import review (derived on load / recompute, never saved).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowState {
    Ready(ReadyKind),
    ToReview {
        reason: ReviewReason,
        changed: Option<InvalidationReason>,
    },
    Skipped(SkipReason),
}

impl Default for RowState {
    fn default() -> Self {
        RowState::ToReview { reason: ReviewReason::NeedsCategory { hint: None }, changed: None }
    }
}

impl RowState {
    pub fn bucket(&self) -> RowBucket {
        match self {
            RowState::Ready(_) => RowBucket::Ready,
            RowState::ToReview { .. } => RowBucket::ToReview,
            RowState::Skipped(_) => RowBucket::Skipped,
        }
    }

    /// Prototype status label: Rule, Mapped, Refund, Ready / Confirm, Compare, Income? /
    /// Duplicate, Transfer, In book, Skipped.
    pub fn label(&self) -> &'static str {
        match self {
            RowState::Ready(ReadyKind::Bill { splits, suggestion, is_refund, .. }) => {
                if !splits.is_empty() {
                    "Split"
                } else {
                    match suggestion {
                        Some(_) if *is_refund => "Refund",
                        Some(SuggestionSource::MerchantRule) => "Rule",
                        Some(SuggestionSource::PastPayee | SuggestionSource::BankCategory) => "Mapped",
                        None => "Ready",
                    }
                }
            }
            RowState::Ready(ReadyKind::Income | ReadyKind::ScheduledIncome { .. }) => "Ready",
            RowState::ToReview { reason: ReviewReason::PossibleDuplicate { .. }, .. } => "Compare",
            RowState::ToReview { reason: ReviewReason::Deposit { matches }, .. } => {
                if matches.is_empty() { "Income?" } else { "Compare" }
            }
            RowState::ToReview { reason: ReviewReason::IncompleteSplit { .. }, .. } => "Finish split",
            RowState::ToReview {
                reason:
                    ReviewReason::NeedsCategory { .. }
                    | ReviewReason::ConflictingHistory { .. }
                    | ReviewReason::UnclearTransfer,
                ..
            } => "Confirm",
            RowState::Skipped(SkipReason::AlreadyImported { .. }) => "Duplicate",
            RowState::Skipped(SkipReason::Transfer { .. }) => "Transfer",
            RowState::Skipped(
                SkipReason::MatchedExistingBill(_)
                | SkipReason::MatchedExistingReceipt(_)
                | SkipReason::MatchedScheduledIncome { .. }
                | SkipReason::SettleHeldSchedule { .. },
            ) => "In book",
            RowState::Skipped(SkipReason::UserSkipped | SkipReason::ZeroAmount) => "Skipped",
        }
    }

    pub fn category(&self) -> Option<CategoryId> {
        match self {
            RowState::Ready(ReadyKind::Bill { category, .. }) => Some(*category),
            _ => None,
        }
    }

    pub fn splits(&self) -> &[SplitLine] {
        match self {
            RowState::Ready(ReadyKind::Bill { splits, .. }) => splits,
            _ => &[],
        }
    }
}

/// One row inside an [`super::ImportReview`].
///
/// Only the stable id, file reference (`file`, `row_index`) and explicit [`RowDecision`] are
/// saved in the book; the parsed row itself lives once in [`super::ImportFile::rows`], and
/// `state`, `debt`, `source_account`, and `occurrence` are recomputed on opening.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReviewRow {
    pub id: ImportRowId,
    pub file: ImportFileId,
    /// 0-based index of this row's [`ParsedRow`] inside its [`super::ImportFile::rows`].
    pub row_index: usize,
    #[serde(default, skip_serializing_if = "RowDecision::is_empty")]
    pub decision: RowDecision,
    /// Cached index of `file` inside `ImportReview::files` (rebuilt on load/sync).
    #[serde(skip)]
    pub(crate) file_idx: usize,
    /// Derived from `file.source_account` (rebuilt on load/sync).
    #[serde(skip)]
    pub source_account: SourceAccountId,
    /// 0-based repeat index among identical row identities in this import (rebuilt on load/sync).
    #[serde(skip)]
    pub occurrence: usize,
    /// Computed state against the book (rebuilt by `recompute`).
    #[serde(skip)]
    pub state: RowState,
    /// Resolved Pays-debt link (either suggested from past bills or explicitly chosen).
    #[serde(skip)]
    pub debt: Option<DebtLink>,
}

impl PartialEq for ReviewRow {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.file == other.file
            && self.row_index == other.row_index
            && self.decision == other.decision
    }
}

impl Eq for ReviewRow {}

impl ReviewRow {
    pub fn display_payee<'a>(&self, parsed: &'a ParsedRow) -> &'a str {
        &parsed.payee
    }

    pub fn merchant_key(&self, parsed: &ParsedRow) -> String {
        payees::key(self.display_payee(parsed))
    }

    pub fn is_income_row(&self) -> bool {
        matches!(
            self.state,
            RowState::Ready(ReadyKind::Income | ReadyKind::ScheduledIncome { .. })
                | RowState::ToReview { reason: ReviewReason::Deposit { .. }, .. }
                | RowState::Skipped(
                    SkipReason::MatchedExistingReceipt(_)
                        | SkipReason::MatchedScheduledIncome { .. }
                        | SkipReason::SettleHeldSchedule { .. }
                        | SkipReason::AlreadyImported {
                            previous_outcome: HandledOutcome::Receipt(_)
                                | HandledOutcome::ExistingReceipt(_)
                                | HandledOutcome::ScheduledIncome { .. },
                            ..
                        }
                )
        )
    }

    /// Whether this row can carry tags (purchases and refunds only; never income or zero-amount).
    pub fn allows_tags(&self, parsed: &ParsedRow, source_kind: SourceKind) -> bool {
        if parsed.amount.is_zero() || self.is_income_row() {
            return false;
        }
        if matches!(self.decision.action, Some(UserOutcome::Income)) {
            return false;
        }
        !(matches!(source_kind, SourceKind::Checking | SourceKind::Savings)
            && parsed.amount.is_negative()
            && !matches!(
                self.decision.action,
                Some(UserOutcome::Bill { .. } | UserOutcome::Split { .. } | UserOutcome::AddSeparatelyAsBill)
            ))
    }

    /// Whether this row can carry a "Pays debt" liability link.
    pub fn allows_debt(&self, parsed: &ParsedRow, source_kind: SourceKind) -> bool {
        self.allows_tags(parsed, source_kind)
    }

    /// True when this bill/refund row has a reversible choice (Add as refund on a deposit,
    /// Add separately on a duplicate/already-imported row, or a transfer override) that Undo can
    /// return to its original state.
    pub fn has_undoable_choice(&self, parsed: &ParsedRow, source_kind: SourceKind) -> bool {
        let refund_on_deposit = matches!(source_kind, SourceKind::Checking | SourceKind::Savings)
            && parsed.amount.is_negative()
            && matches!(
                self.decision.action,
                Some(UserOutcome::Bill { .. } | UserOutcome::Split { .. } | UserOutcome::AddSeparatelyAsBill)
            );
        refund_on_deposit
            || matches!(self.decision.action, Some(UserOutcome::AddSeparatelyAsBill))
            || !self.decision.dismissed_bills.is_empty()
            || !self.decision.dismissed_income.is_empty()
            || self.decision.allow_already_imported
            || self.decision.allow_transfer_override
    }
}

/// Read-only view of the book and saved CSV import metadata needed to evaluate a review.
#[derive(Clone, Copy)]
pub struct ReviewContext<'a> {
    pub data: &'a Data,
    pub source_accounts: &'a [SourceAccount],
    pub rules: &'a [MerchantRule],
    pub handled: &'a [HandledRow],
    pub today: Date,
}

impl<'a> ReviewContext<'a> {
    pub fn source_kind(&self, id: SourceAccountId) -> SourceKind {
        self.source_accounts
            .iter()
            .find(|a| a.id == id)
            .map_or(SourceKind::CreditCard, |a| a.kind)
    }
}
