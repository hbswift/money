//! Reading, parsing, and reviewing bank and credit-card CSV files (PRs 1 & 2 of CSV import).
//!
//! Pure model code:
//! - **Reading & parsing (PR 1):** takes file bytes, recognises known bank exports (Chase credit
//!   card, Chase checking, American Express) or applies a saved column mapping, and returns typed
//!   rows plus every row error without silently dropping anything.
//! - **Review logic (PR 2):** takes parsed files and the book, collapses same-account overlaps,
//!   and classifies every row with stable ids, keeping user decisions separate from Money's
//!   computed state so recomputing preserves valid decisions and returns invalidated ones to
//!   To review with a reason.
//!
//! # Precedence
//! When a row could be several things, [`ImportReview::recompute`] applies rules in this order:
//! 1. Handled before (`SkipReason::AlreadyImported`)
//! 2. Zero amount (`SkipReason::ZeroAmount`)
//! 3. Transfer pair or clear one-sided card payment (`SkipReason::Transfer`)
//! 4. Possible duplicate of an existing bill (`ReviewReason::PossibleDuplicate`)
//! 5. Deposit on checking or savings (`ReviewReason::Deposit`)
//! 6. Category & Pays-debt suggestion (merchant rule, then consistent past payee, then mapped bank category)

pub mod actions;
pub mod actions_edit;
pub mod book;
pub mod categories;
pub mod classify;
pub mod filename;
pub mod layout;
pub mod matching;
pub mod parse;
pub mod payee;
pub mod post;
pub mod preview;
pub mod reader;
pub mod recompute;
pub mod review;
pub mod state;
pub mod transfers;
pub mod types;

pub use actions::{ReviewAction, ReviewError, StepOutcome};
pub use book::ImportData;
pub use categories::CategorySuggestion;
pub use post::{PostError, PostOutcome, PostRecheck, PostResult};
pub use classify::StatementKind;
pub use filename::{FileNameHints, hints_from_filename};
pub use layout::{
    AmountColumns, AmountSign, BuiltinLayout, ColumnMapping, DateOrder, DateOrderSuggestion,
    DetectedLayout, LayoutSignature, MIN_TRANSACTION_YEAR, MappingError, SourceKind,
    SuggestedMapping, detect_layout, infer_date_order, layout_signature, suggest_mapping,
};
pub use matching::{MATCH_WINDOW_DAYS, MAX_DUPLICATE_CANDIDATES};
pub use parse::{
    ParseResult, ParsedRow, PreviewRow, RowError, parse_builtin, parse_mapped, preview_mapped,
};
pub use payee::{tidy_payee, tidy_payee_for_kind};
pub use preview::{MerchantGroup, PostingPreview, ReviewFilter, SkippedBreakdown, StatusCounts};
pub use reader::{CsvReadError, CsvRow, CsvTable, MAX_ROWS, read_csv, read_csv_with_limit};
pub use review::{FileInput, ImportReview};
pub use state::{
    BillCandidate, DebtDecision, DebtLink, IncomeCandidate, IncomeCandidateKey,
    InvalidationReason, ReadyKind, ReviewContext, ReviewReason, ReviewRow, RowBucket, RowDecision,
    RowState, SkipReason, SuggestionSource, UserOutcome,
};
pub use types::{
    HandledOutcome, HandledRow, ImportFile, ImportFileId, ImportRowId, MerchantRule, RowIdentity,
    SourceAccount, SourceAccountId, SourceAccountSuggestion, suggest_source_account,
};

#[cfg(test)]
#[path = "fixtures_tests.rs"]
mod fixtures_tests;

#[cfg(test)]
#[path = "layout_tests.rs"]
mod layout_tests;

#[cfg(test)]
#[path = "parse_tests.rs"]
mod parse_tests;

#[cfg(test)]
#[path = "review_worked_tests.rs"]
mod review_worked_tests;

#[cfg(test)]
#[path = "review_matching_tests.rs"]
mod review_matching_tests;

#[cfg(test)]
#[path = "review_deposits_tests.rs"]
mod review_deposits_tests;

#[cfg(test)]
#[path = "review_actions_tests.rs"]
mod review_actions_tests;

#[cfg(test)]
#[path = "review_fixes_tests.rs"]
mod review_fixes_tests;
