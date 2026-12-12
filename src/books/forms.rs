//! The drafts behind the New book and Rename dialogs.

use std::path::PathBuf;

use crate::books::folder::{Preview, ReadError};
use crate::model::{BookColor, BookIcon};
use crate::ui::{PasswordDraft, TextDraft};

/// New book: a name, a colour, an icon, and what to start from.
pub struct NewBook {
    pub name: TextDraft,
    pub color: BookColor,
    /// The book's icon: the book itself until another is picked.
    pub icon: BookIcon,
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
    /// An optional password for a new empty book, typed twice.
    pub password: PasswordDraft,
    pub again: PasswordDraft,
    /// The password of an encrypted file chosen for import (asked for before its preview).
    pub file_password: PasswordDraft,
}

impl NewBook {
    pub fn new(name: &str, color: BookColor) -> NewBook {
        NewBook {
            name: TextDraft::new(name),
            color,
            icon: BookIcon::default(),
            from_file: false,
            source: None,
            preview: None,
            suggested: name.to_owned(),
            error: None,
            password: PasswordDraft::default(),
            again: PasswordDraft::default(),
            file_password: PasswordDraft::default(),
        }
    }

    /// Whether the chosen file was read and is a Money file.
    /// The chosen file is encrypted and hasn't been opened yet (no password, or a wrong one).
    pub fn file_locked(&self) -> bool {
        matches!(self.preview, Some(Err(ReadError::Locked { .. })))
    }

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
