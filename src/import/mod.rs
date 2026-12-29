//! CSV import app operations (PR 3: no screens yet; PR 4 builds the UI over these methods).
//!
//! Every change to saved book data goes through [`crate::app::App::edit`] and refuses read-only,
//! locked, changing, or absent books.

mod actions;

#[cfg(test)]
mod fixes_tests;
#[cfg(test)]
mod store_tests;
#[cfg(test)]
mod tests;

use std::fmt;

use crate::model::CategoryId;
use crate::model::csv_import::{PostError, PostOutcome, PostRecheck, ReviewError, SourceAccountId};

/// Transient UI state for CSV import (reset whenever another book opens).
#[derive(Clone, Debug, Default)]
pub struct Ui {
    /// Whether the CSV import review is currently open on screen (`false` after "Save draft").
    pub open: bool,
    /// Last pre-post recheck that returned rows to To review without applying anything.
    pub recheck: Option<PostRecheck>,
    /// Outcome of the most recent successful post in this session.
    pub last_post: Option<PostOutcome>,
}

/// Why an import operation on [`crate::app::App`] was refused (privacy-safe: no transaction
/// details in error text).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportError {
    NoOpenBook,
    BookLocked,
    BookReadOnly,
    BookBusy,
    EmptyFiles,
    UnknownSourceAccount(SourceAccountId),
    EmptyName,
    NoDraft,
    CategoryNotFound(CategoryId),
    CategoryArchived(CategoryId),
    Review(ReviewError),
    Post(PostError),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportError::NoOpenBook => f.write_str("Open a book before importing transactions."),
            ImportError::BookLocked => f.write_str("Unlock this book before importing transactions."),
            ImportError::BookReadOnly => {
                f.write_str("This book is read-only and cannot receive an import.")
            }
            ImportError::BookBusy => {
                f.write_str("Wait for the current book operation to finish before importing.")
            }
            ImportError::EmptyFiles => f.write_str("Choose at least one CSV file to review."),
            ImportError::UnknownSourceAccount(_) => {
                f.write_str("Choose a valid source account for each CSV file.")
            }
            ImportError::EmptyName => f.write_str("Enter a name."),
            ImportError::NoDraft => f.write_str("There is no open import draft."),
            ImportError::CategoryNotFound(_) => f.write_str("Category no longer exists."),
            ImportError::CategoryArchived(_) => f.write_str("Archived categories cannot be used."),
            ImportError::Review(e) => e.fmt(f),
            ImportError::Post(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ImportError {}
