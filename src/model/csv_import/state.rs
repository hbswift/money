//! Review row state, reasons, user decisions, and evaluation context.

use serde::Deserialize;
use serde::Serialize;

use super::layout::SourceKind;
use super::parse::ParsedRow;
use super::types::HandledOutcome;
use super::types::HandledRow;
use super::types::ImportFileId;
use super::types::ImportRowId;
use super::types::MerchantRule;
use super::types::RowIdentity;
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

/// What the user explicitly decided on a row, kept apart from Money's computed classification.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowDecision {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<UserOutcome>,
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
    /// User-edited payee spelling (`None` uses `parsed.payee`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_payee: Option<String>,
    /// Optional tags on purchases and refunds (never on income).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Optional "Pays debt" link on a bill (eligible per `model::loans`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debt: Option<AccountId>,
}

/// Explicit disposition chosen by the user for a single row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UserOutcome {
    Bill { category: CategoryId },
    AddSeparatelyAsBill,
    Income,
    UseExistingBill(BillId),
    UseExistingReceipt(ReceiptId),
    UseScheduledIncome {
        schedule: IncomeScheduleId,
        nominal: Date,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SuggestionSource {
    MerchantRule,
    PastPayee,
    BankCategory,
}

/// What a Ready row will post to the book.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadyKind {
    Bill {
        category: CategoryId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        suggestion: Option<SuggestionSource>,
        is_refund: bool,
    },
    Income,
}

/// One existing bill in the book that may duplicate an import row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BillCandidate {
    pub bill: BillId,
    pub date: Date,
    pub payee: String,
    pub category: CategoryId,
    pub amount: Money,
}

/// One existing receipt, held schedule match, or upcoming scheduled payment matching a deposit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

/// Underlying review situation when a prior user decision no longer holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReviewFallback {
    NeedsCategory {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hint: Option<CategoryId>,
    },
    ConflictingHistory {
        categories: Vec<CategoryId>,
    },
    UnclearTransfer,
    PossibleDuplicate {
        candidates: Vec<BillCandidate>,
    },
    Deposit {
        matches: Vec<IncomeCandidate>,
    },
}

impl ReviewFallback {
    pub fn label(&self) -> &'static str {
        match self {
            ReviewFallback::PossibleDuplicate { .. } => "Compare",
            ReviewFallback::Deposit { matches } => {
                if matches.is_empty() { "Income?" } else { "Compare" }
            }
            ReviewFallback::NeedsCategory { .. }
            | ReviewFallback::ConflictingHistory { .. }
            | ReviewFallback::UnclearTransfer => "Confirm",
        }
    }
}

/// Why a prior user decision was returned to To review during recomputation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReviewReason {
    NeedsCategory {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hint: Option<CategoryId>,
    },
    ConflictingHistory {
        categories: Vec<CategoryId>,
    },
    UnclearTransfer,
    PossibleDuplicate {
        candidates: Vec<BillCandidate>,
    },
    Deposit {
        matches: Vec<IncomeCandidate>,
    },
    Invalidated {
        why: InvalidationReason,
        fallback: Box<ReviewFallback>,
    },
}

/// Why a row is excluded from posting.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkipReason {
    AlreadyImported {
        handled_on: Date,
        previous_outcome: HandledOutcome,
    },
    ZeroAmount,
    Transfer {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        counterpart: Option<ImportRowId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        other_account: Option<SourceAccountId>,
    },
    MatchedExistingBill(BillId),
    MatchedExistingReceipt(ReceiptId),
    MatchedScheduledIncome {
        schedule: IncomeScheduleId,
        nominal: Date,
    },
    UserSkipped,
}

/// The one state enum for every row in an import review.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RowState {
    Ready(ReadyKind),
    ToReview(ReviewReason),
    Skipped(SkipReason),
}

impl RowState {
    pub fn bucket(&self) -> RowBucket {
        match self {
            RowState::Ready(_) => RowBucket::Ready,
            RowState::ToReview(_) => RowBucket::ToReview,
            RowState::Skipped(_) => RowBucket::Skipped,
        }
    }

    /// Prototype status label: Rule, Mapped, Refund, Ready / Confirm, Compare, Income? /
    /// Duplicate, Transfer, In book, Skipped.
    pub fn label(&self) -> &'static str {
        match self {
            RowState::Ready(ReadyKind::Bill { suggestion, is_refund, .. }) => match suggestion {
                Some(_) if *is_refund => "Refund",
                Some(SuggestionSource::MerchantRule) => "Rule",
                Some(SuggestionSource::PastPayee | SuggestionSource::BankCategory) => "Mapped",
                None => "Ready",
            },
            RowState::Ready(ReadyKind::Income) => "Ready",
            RowState::ToReview(ReviewReason::PossibleDuplicate { .. }) => "Compare",
            RowState::ToReview(ReviewReason::Deposit { matches }) => {
                if matches.is_empty() { "Income?" } else { "Compare" }
            }
            RowState::ToReview(
                ReviewReason::NeedsCategory { .. }
                | ReviewReason::ConflictingHistory { .. }
                | ReviewReason::UnclearTransfer,
            ) => "Confirm",
            RowState::ToReview(ReviewReason::Invalidated { fallback, .. }) => fallback.label(),
            RowState::Skipped(SkipReason::AlreadyImported { .. }) => "Duplicate",
            RowState::Skipped(SkipReason::Transfer { .. }) => "Transfer",
            RowState::Skipped(
                SkipReason::MatchedExistingBill(_)
                | SkipReason::MatchedExistingReceipt(_)
                | SkipReason::MatchedScheduledIncome { .. },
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
}

/// One row inside an [`super::ImportReview`], with a stable id and its decision kept apart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewRow {
    pub id: ImportRowId,
    pub file: ImportFileId,
    pub source_account: SourceAccountId,
    pub identity: RowIdentity,
    /// 0-based repeat index among identical [`RowIdentity`] rows in this import.
    pub occurrence: usize,
    pub parsed: ParsedRow,
    pub state: RowState,
    #[serde(default)]
    pub decision: RowDecision,
}

impl ReviewRow {
    pub fn display_payee(&self) -> &str {
        self.decision.edited_payee.as_deref().unwrap_or(&self.parsed.payee)
    }

    pub fn merchant_key(&self) -> String {
        payees::key(self.display_payee())
    }

    pub fn is_income_row(&self) -> bool {
        match &self.state {
            RowState::Ready(ReadyKind::Income) | RowState::ToReview(ReviewReason::Deposit { .. }) => {
                true
            }
            RowState::ToReview(ReviewReason::Invalidated { fallback, .. }) => {
                matches!(fallback.as_ref(), ReviewFallback::Deposit { .. })
            }
            _ => false,
        }
    }

    /// Whether this row can carry tags (purchases and refunds only; never income or zero-amount).
    pub fn allows_tags(&self, source_kind: SourceKind) -> bool {
        if self.parsed.amount.is_zero() || self.is_income_row() {
            return false;
        }
        if matches!(self.decision.action, Some(UserOutcome::Income)) {
            return false;
        }
        !(matches!(source_kind, SourceKind::Checking | SourceKind::Savings)
            && self.parsed.amount.is_negative()
            && !matches!(
                self.decision.action,
                Some(UserOutcome::Bill { .. } | UserOutcome::AddSeparatelyAsBill)
            ))
    }

    /// Whether this row can carry a "Pays debt" liability link.
    pub fn allows_debt(&self, source_kind: SourceKind) -> bool {
        self.allows_tags(source_kind)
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
