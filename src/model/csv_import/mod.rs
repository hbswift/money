//! Reading and parsing bank and credit-card CSV files (PR 1 of CSV import).
//!
//! Pure model code: takes file bytes, recognises known bank exports (Chase credit card, Chase
//! checking, American Express) or applies a saved column mapping, and returns typed rows plus
//! every row error without silently dropping anything.

pub mod filename;
pub mod layout;
pub mod reader;

pub use filename::{FileNameHints, hints_from_filename};
pub use layout::{
    AmountColumns, AmountSign, BuiltinLayout, ColumnMapping, DateOrder, DateOrderSuggestion,
    DetectedLayout, LayoutSignature, MIN_TRANSACTION_YEAR, MappingError, SourceKind,
    SuggestedMapping, detect_layout, infer_date_order, layout_signature, suggest_mapping,
};
pub use reader::{CsvReadError, CsvRow, CsvTable, MAX_ROWS, read_csv, read_csv_with_limit};

#[cfg(test)]
#[path = "layout_tests.rs"]
mod layout_tests;
