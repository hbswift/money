//! Reading and parsing bank and credit-card CSV files (PR 1 of CSV import).
//!
//! Pure model code: takes file bytes, recognises known bank exports (Chase credit card, Chase
//! checking, American Express) or applies a saved column mapping, and returns typed rows plus
//! every row error without silently dropping anything.

pub mod classify;
pub mod filename;
pub mod layout;
pub mod parse;
pub mod payee;
pub mod reader;

pub use classify::StatementKind;
pub use filename::{FileNameHints, hints_from_filename};
pub use layout::{
    AmountColumns, AmountSign, BuiltinLayout, ColumnMapping, DateOrder, DateOrderSuggestion,
    DetectedLayout, LayoutSignature, MIN_TRANSACTION_YEAR, MappingError, SourceKind,
    SuggestedMapping, detect_layout, infer_date_order, layout_signature, suggest_mapping,
};
pub use parse::{
    ParseResult, ParsedRow, PreviewRow, RowError, parse_builtin, parse_mapped, preview_mapped,
};
pub use payee::{tidy_payee, tidy_payee_for_kind};
pub use reader::{CsvReadError, CsvRow, CsvTable, MAX_ROWS, read_csv, read_csv_with_limit};

#[cfg(test)]
#[path = "fixtures_tests.rs"]
mod fixtures_tests;

#[cfg(test)]
#[path = "layout_tests.rs"]
mod layout_tests;

#[cfg(test)]
#[path = "parse_tests.rs"]
mod parse_tests;
