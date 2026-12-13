//! The drafts behind the New book, Import and Rename dialogs.

use std::path::PathBuf;

use crate::books::crypt::Secret;
use crate::books::folder::{Preview, ReadError};
use crate::model::{BookColor, BookIcon};
use crate::ui::{PasswordDraft, TextDraft};

/// New book: a name, a colour, an icon and an optional password. Always an empty book (a
/// Money file comes in through [`ImportBook`]).
pub struct NewBook {
    pub name: TextDraft,
    pub color: BookColor,
    /// The book's icon: the book itself until another is picked.
    pub icon: BookIcon,
    /// A problem with the whole form (the store refused it).
    pub error: Option<String>,
    /// An optional password, typed twice.
    pub password: PasswordDraft,
    pub again: PasswordDraft,
}

impl NewBook {
    pub fn new(name: &str, color: BookColor) -> NewBook {
        NewBook { name: TextDraft::new(name), color, icon: BookIcon::default(), error: None, password: PasswordDraft::default(), again: PasswordDraft::default() }
    }
}

/// Importing a Money file: the file chosen, what reading it found, and the name its book
/// will get. Nothing is asked but an encrypted file's password: the name comes from the
/// file's name, the colour and the icon from inside the file.
pub struct ImportBook {
    /// The file chosen.
    pub source: PathBuf,
    /// What reading `source` found (`None` while it is being read).
    pub preview: Option<Result<Preview, ReadError>>,
    /// The name the book will get: the file's name, numbered on if a book already has it.
    pub name: String,
    /// The password of an encrypted file (asked for before its contents can be summarised).
    pub file_password: PasswordDraft,
    /// The password the file was last read with. Once that reading has opened an encrypted
    /// file, this is what the import is sent with, whatever has been done to the field
    /// since: the preview promised a book that keeps this password.
    pub opened_with: Option<Secret>,
    /// A problem with the import itself (the store refused it).
    pub error: Option<String>,
    /// Restoring a backup from the history on this Mac (`crate::backups`): which book's, and
    /// when it was made. The preview speaks of a backup then.
    pub backup: Option<crate::backups::restore::Origin>,
}

impl ImportBook {
    pub fn new(source: PathBuf, name: String) -> ImportBook {
        ImportBook { source, preview: None, name, file_password: PasswordDraft::default(), opened_with: None, error: None, backup: None }
    }

    /// The chosen file is encrypted and hasn't been opened yet (no password, or a wrong one).
    pub fn file_locked(&self) -> bool {
        matches!(self.preview, Some(Err(ReadError::Locked { .. })))
    }

    /// The chosen file was read and is a Money file: it can be imported.
    pub fn importable(&self) -> bool {
        matches!(self.preview, Some(Ok(_)))
    }

    /// The colour and the icon of the book in the file, once they are known: from its
    /// summary, or, for an encrypted file not opened yet, from its envelope.
    pub fn marks(&self) -> Option<(BookColor, BookIcon)> {
        match &self.preview {
            Some(Ok(p)) => Some((p.summary.color, p.summary.icon)),
            Some(Err(ReadError::Locked { color, icon, .. })) => Some((*color, *icon)),
            _ => None,
        }
    }

    /// The file's name, for the dialog.
    pub fn file(&self) -> String {
        self.source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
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
