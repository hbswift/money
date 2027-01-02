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
mod index;
pub mod layout;
pub mod matching;
pub mod parse;
pub mod payee;
pub mod post;
pub mod preview;
pub mod reader;
pub mod recompute;
pub mod review;
pub mod split;
pub mod state;
pub mod transfers;
pub mod types;

pub use actions::{ReviewAction, ReviewError, StepOutcome};
pub use book::ImportData;
pub use classify::StatementKind;
pub use filename::hints_from_filename;
pub use layout::{
    AmountColumns, AmountSign, BuiltinLayout, ColumnMapping, DateOrder, DetectedLayout,
    LayoutSignature, SourceKind, detect_layout_for_file, infer_date_order, layout_signature,
    suggest_mapping,
};
pub use parse::{
    ParseResult, ParsedRow, PreviewRow, RowError, parse_builtin, parse_mapped, preview_mapped,
};
pub use post::{PostConfirmation, PostError, PostOutcome, PostRecheck, PostResult};
pub use preview::{MerchantGroup, PostingPreview, ReviewFilter, SkippedBreakdown, StatusCounts};
pub use reader::{CsvReadError, CsvTable, read_csv};
pub use review::{FileInput, ImportReview};
pub use split::{DraftSplitLine, SplitIssue};
pub use state::{
    BillCandidate, DebtDecision, IncomeCandidate, InvalidationReason, ReadyKind, ReviewReason,
    ReviewRow, RowBucket, RowState, SkipReason, SuggestionSource,
};
pub use types::{
    AccountLayout, FileRowError, HandledOutcome, HandledRow, ImportFile, ImportFileId, ImportRowId,
    MerchantRule, RowIdentity, SourceAccount, SourceAccountId, SourceAccountSuggestion,
    collapse_whitespace, suggest_source_account_for_table, upsert_account_layout,
};

#[cfg(test)]
pub use categories::CategorySuggestion;
#[cfg(test)]
pub use filename::FileNameHints;
#[cfg(test)]
pub use layout::{
    DateOrderSuggestion, MIN_TRANSACTION_YEAR, MappingError, SuggestedMapping, detect_layout,
};
pub use matching::MATCH_WINDOW_DAYS;
#[cfg(test)]
pub use matching::MAX_DUPLICATE_CANDIDATES;
#[cfg(test)]
pub use reader::{CsvRow, MAX_ROWS, read_csv_with_limit};
pub use state::UserOutcome;

#[cfg(test)]
pub use state::{DebtLink, IncomeCandidateKey, ReviewContext, RowDecision};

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

#[cfg(test)]
#[path = "review_r3_tests.rs"]
mod review_r3_tests;

#[cfg(test)]
#[path = "review_r4_tests.rs"]
mod review_r4_tests;

#[cfg(test)]
#[path = "split_tests.rs"]
mod split_tests;
