//! The drafts behind the New book and Rename dialogs.

use std::path::PathBuf;

use crate::books::folder::{Preview, ReadError};
use crate::model::BookColor;
use crate::ui::TextDraft;

/// New book: a name, a colour, and what to start from.
pub struct NewBook {
    pub name: TextDraft,
    pub color: BookColor,
    /// "A Money file" rather than "An empty book".
    pub from_file: bool,
    /// The file chosen to import from.
    pub source: Option<PathBuf>,
    /// What reading `source` found (`None` while it's being read, or before a choice).
    pub preview: Option<Result<Preview, ReadError>>,
    /// The name Money last suggested: while the field still holds it, a chosen file's own
    /// suggestion replaces it; once something else is typed, it stays.
    pub suggested: String,
    /// A problem with the whole form (the store refused it).
    pub error: Option<String>,
}

impl NewBook {
    pub fn new(name: &str, color: BookColor) -> NewBook {
        NewBook {
            name: TextDraft::new(name),
            color,
            from_file: false,
            source: None,
            preview: None,
            suggested: name.to_owned(),
            error: None,
        }
    }

    /// Whether the chosen file was read and is a Money file.
    pub fn importable(&self) -> bool {
        matches!(self.preview, Some(Ok(_)))
    }
}

/// Rename: the book and its new name.
pub struct RenameBook {
    pub book: String,
    pub name: TextDraft,
}

impl RenameBook {
    pub fn new(book: &str) -> RenameBook {
        RenameBook { book: book.to_owned(), name: TextDraft::new(book) }
    }
}
