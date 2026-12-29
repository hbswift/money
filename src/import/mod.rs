//! CSV import screens and app operations.
//!
//! Every change to saved book data goes through [`crate::app::App::edit`] and refuses read-only,
//! locked, changing, or absent books.

mod actions;
mod copy;
mod detail;
mod detail_actions;
mod dialogs;
pub mod files;
mod mapping;
mod mapping_view;
mod merchants;
mod picker;
mod picker_accounts;
mod picker_actions;
mod picker_preview;
mod post_dialog;
mod read_job;
mod review;
mod review_actions;
pub mod scene_data;
pub mod scenes;
mod tags;
mod transactions;

#[cfg(test)]
mod account_tests;
#[cfg(test)]
mod fixes_tests;
#[cfg(test)]
mod picker_tests;
#[cfg(test)]
mod r3_review_tests;
#[cfg(test)]
mod r3_tests;
#[cfg(test)]
mod r4_tests;
#[cfg(test)]
mod review_r2_tests;
#[cfg(test)]
mod review_tests;
#[cfg(test)]
mod staged_account_tests;
#[cfg(test)]
mod store_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod ui_tests;

use std::collections::HashSet;
use std::fmt;

use rune::{Cx, El, Tx, col, icon, row, text};
use rune_kit::{Kit, SelectState, TableState};

pub use files::{PickerState, ReadFileOutcome, read_csv_files_job};
pub use mapping::MappingDialog;

use crate::app::{App, Route};
use crate::model::CategoryId;
use crate::model::book::plural;
use crate::model::csv_import::{
    ImportRowId, PostError, PostOutcome, PostRecheck, ReviewError, ReviewFilter, SourceAccountId,
};
use crate::ui::{Banner, Screen, TextDraft, buttons, icons, theme};

/// Why Import CSV is disabled in a book from a newer Money.
pub const NEWER: &str = "CSV import isn\u{2019}t available in a read-only book.";

/// The two views inside the Import transactions page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImportView {
    #[default]
    Transactions,
    Merchants,
}

/// Which expandable sections are open in the Review and post dialog.
#[derive(Clone, Debug, Default)]
pub struct PostDialog {
    pub show_bills: bool,
    pub show_refunds: bool,
    pub show_income: bool,
    pub show_skipped: bool,
    pub show_rules: bool,
    pub error: Option<String>,
}

/// Transient UI state for CSV import (reset whenever another book opens).
pub struct Ui {
    /// Whether the CSV import review page is currently open on screen (`false` after "Save draft").
    pub open: bool,
    /// Transactions vs Merchants view inside the review page.
    pub view: ImportView,
    /// Shared account and status filters across both views.
    pub filter: ReviewFilter,
    /// Active row shown in the detail tray / expanded merchant group.
    pub selected: Option<ImportRowId>,
    /// Whether the single-row detail card / expanded group is shown.
    pub detail_open: bool,
    /// Virtualized table state for Transactions (multi-select enabled).
    pub table: TableState,
    /// Last laid-out height of the Transactions table (reveals the selected row when height changes).
    pub table_height: f32,
    /// Additional selected rows (used by scenes and cleared on single-row select / Clear).
    pub multi_selected: HashSet<ImportRowId>,
    /// Account filter dropdown state.
    pub account_menu: SelectState,
    /// Detail card category dropdown state.
    pub detail_cat_menu: SelectState,
    /// Unapplied category pick in the open detail card (clears when the row changes).
    pub detail_cat_pick: Option<(ImportRowId, CategoryId)>,
    /// Detail card Pays-debt dropdown state.
    pub detail_debt_menu: SelectState,
    /// Unapplied "Remember in {book}" tick in the open detail card (clears when the row changes).
    pub detail_remember: Option<ImportRowId>,
    /// Single-row tag input state (synced to `selected`).
    pub detail_tags_row: Option<ImportRowId>,
    pub detail_tags: crate::expenses::tag_input::TagsDraft,
    /// Bulk selection bar category dropdown and tag input state.
    pub bulk_cat_menu: SelectState,
    pub bulk_tags_open: bool,
    pub bulk_tags: crate::expenses::tag_input::TagsDraft,
    /// Rows that were selected when `bulk_tags` text was typed.
    pub bulk_tags_rows: Vec<ImportRowId>,
    /// Inline status/feedback line in review (e.g. from bulk actions or errors).
    pub feedback: Option<String>,
    /// Choose CSV files / Files in this import dialog.
    pub picker: Option<PickerState>,
    /// Monotonic id for off-thread CSV read requests so cancelled pickers ignore late replies.
    pub next_read_id: u64,
    /// Match columns dialog for an unfamiliar CSV layout.
    pub mapping: Option<MappingDialog>,
    /// Merchant rules dialog.
    pub rules_open: bool,
    /// Transfer pair inspection dialog for a row.
    pub pair_row: Option<ImportRowId>,
    /// Row errors list dialog.
    pub errors_open: bool,
    /// Review and post confirmation dialog.
    pub post_dialog: Option<PostDialog>,
    /// Draft saved confirmation dialog.
    pub draft_saved: bool,
    /// Discard draft confirmation dialog.
    pub discard_confirm: bool,
    /// Last pre-post recheck that returned rows to To review without applying anything.
    pub recheck: Option<PostRecheck>,
    /// Outcome of the most recent successful post in this session (shown as a line on Spending).
    pub last_post: Option<PostOutcome>,
    /// Number of unread row errors from the most recent posted batch (for post summary).
    pub last_post_unread: usize,
    /// Book revision and date at which the open draft was last recomputed (keeps Spending's
    /// draft strip counts fresh after bills/receipts change without dirtying the book).
    pub draft_synced_rev: Option<u64>,
    pub draft_synced_today: Option<crate::model::Date>,
    /// Scratch states for safe lenses after a dialog closes.
    pub(crate) scratch_select: SelectState,
    pub(crate) scratch_text: TextDraft,
}

impl Default for Ui {
    fn default() -> Ui {
        Ui {
            open: false,
            view: ImportView::Transactions,
            filter: ReviewFilter::default(),
            selected: None,
            detail_open: true,
            table: TableState::new().key("import/transactions/table").multi_select(true),
            table_height: 0.0,
            multi_selected: HashSet::new(),
            account_menu: SelectState::default(),
            detail_cat_menu: SelectState::default(),
            detail_cat_pick: None,
            detail_debt_menu: SelectState::default(),
            detail_remember: None,
            detail_tags_row: None,
            detail_tags: Default::default(),
            bulk_cat_menu: SelectState::default(),
            bulk_tags_open: false,
            bulk_tags: Default::default(),
            bulk_tags_rows: Vec::new(),
            feedback: None,
            picker: None,
            next_read_id: 0,
            mapping: None,
            rules_open: false,
            pair_row: None,
            errors_open: false,
            post_dialog: None,
            draft_saved: false,
            discard_confirm: false,
            recheck: None,
            last_post: None,
            last_post_unread: 0,
            draft_synced_rev: None,
            draft_synced_today: None,
            scratch_select: SelectState::default(),
            scratch_text: TextDraft::default(),
        }
    }
}

impl Ui {
    /// Resets all review state (selection, category, tags, Remember, filters, menus, dialogs),
    /// keeping only the posted-summary line and the monotonic read-request counter.
    pub fn reset_review(&mut self) {
        let last_post = self.last_post.take();
        let last_post_unread = self.last_post_unread;
        let next_read_id = self.next_read_id;
        *self = Ui::default();
        self.last_post = last_post;
        self.last_post_unread = last_post_unread;
        self.next_read_id = next_read_id;
    }

    /// Resets everything, including the posted-summary line (called when another book opens).
    pub fn reset_all(&mut self) {
        self.reset_review();
        self.last_post = None;
        self.last_post_unread = 0;
    }

    /// Whether any CSV import modal dialog is open (menu commands wait for it).
    pub fn dialog_open(&self) -> bool {
        self.picker.is_some()
            || self.mapping.is_some()
            || self.rules_open
            || self.pair_row.is_some()
            || self.errors_open
            || self.post_dialog.is_some()
            || self.draft_saved
            || self.discard_confirm
    }
}

/// Mounts any open CSV import modal dialog (picker works from any screen via File menu).
pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    picker::dialog(s, k, layer);
    mapping_view::dialog(s, k, layer);
    post_dialog::dialog(s, k, layer);
    dialogs::all(s, k, layer);
}

/// Keeps `import.selected` pointing to a visible row after filters or files change.
impl App {
    /// The single place selection changes in the review: commits any typed tag text on the old
    /// row(s) before changing selection. Returns `false` (leaving selection intact with the inline
    /// error visible) when a typed tag is invalid.
    pub(crate) fn set_import_selection(&mut self, next: Option<ImportRowId>, open_detail: bool) -> bool {
        if !self.import.bulk_tags.typed().trim().is_empty() {
            let cur = self.selected_import_rows();
            let changing = cur != self.import.bulk_tags_rows || cur.len() <= 1;
            if changing && !self.flush_typed_bulk_tags() {
                self.restore_bulk_tag_selection();
                return false;
            }
        }
        let detail_going =
            self.import.selected != next || !open_detail || self.import.table.selected_len() > 1;
        if detail_going && !self.flush_typed_detail_tags() {
            if let Some(prev) = self.import.selected {
                self.import.table.select(copy::row_key(prev));
                self.import.multi_selected.clear();
                self.import.detail_open = true;
            }
            return false;
        }
        if self.import.selected != next {
            self.import.detail_cat_pick = None;
            self.import.detail_remember = None;
            self.import.selected = next;
        }
        self.import.detail_open = open_detail && next.is_some();
        if let Some(id) = next {
            if self.import.table.selected_len() <= 1 {
                self.import.table.select(copy::row_key(id));
                self.import.multi_selected.clear();
                self.import.bulk_tags_open = false;
                self.import.bulk_tags.typing.error = None;
                self.import.bulk_tags_rows.clear();
            }
        } else {
            self.import.multi_selected.clear();
            self.import.bulk_tags_open = false;
            self.import.bulk_tags.typing.error = None;
            self.import.bulk_tags_rows.clear();
        }
        self.sync_detail_tags();
        true
    }

    /// Closes the detail panel (or collapses the expanded merchant group), committing typed tags.
    /// Keeps the card open with the error shown when a typed tag is invalid.
    pub fn close_import_detail(&mut self) -> bool {
        if !self.flush_typed_detail_tags() {
            return false;
        }
        self.import.detail_open = false;
        true
    }

    pub fn sync_import_selection(&mut self) {
        let Some(draft) = self.data.import.draft.as_ref() else {
            self.set_import_selection(None, false);
            return;
        };
        // Reset account filter when its last file was removed from the draft.
        if let Some(acct) = self.import.filter.account
            && !draft.files.iter().any(|f| f.source_account == acct)
        {
            self.import.filter.account = None;
        }
        let visible = draft.filtered_rows(&self.import.filter);
        let still_there = self.import.selected.is_some_and(|id| visible.iter().any(|r| r.id == id));
        let (target, open_detail) = if still_there {
            (self.import.selected, self.import.detail_open)
        } else {
            let pick = visible
                .iter()
                .find(|r| r.state.bucket() == crate::model::csv_import::RowBucket::ToReview)
                .or_else(|| visible.first())
                .map(|r| r.id);
            (pick, pick.is_some())
        };
        self.set_import_selection(target, open_detail);
    }

    /// Entry point from Go To: resumes an open draft or opens the CSV picker.
    pub fn open_import_from_goto(&mut self) {
        if self.read_only() || self.books.locked.is_some() || self.book.is_none() {
            return;
        }
        self.navigate(Route::Expenses);
        if self.has_import_draft() {
            let _ = self.resume_import_draft();
            self.sync_import_selection();
        } else {
            self.open_csv_import(false);
        }
    }
}

/// The Import transactions review screen.
pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    review::view(s, cx, k, layer)
}

/// Draft strip shown above the bills list on Spending while a draft exists in the book.
pub fn draft_strip(s: &App, k: &Kit) -> Option<El> {
    let draft = s.data.import.draft.as_ref()?;
    if s.read_only() {
        return None;
    }
    let counts = draft.counts(None);
    let summary = format!(
        "{} \u{b7} {} \u{b7} {} to review",
        plural(draft.files.len(), "file"),
        plural(counts.all, "transaction"),
        counts.to_review
    );
    Some(
        row()
            .key("import/draft-strip")
            .w_full()
            .px(14.0)
            .py(10.0)
            .gap(12.0)
            .items_center()
            .flex_wrap()
            .radius(11.0)
            .fill(theme::selected(k))
            .role("status")
            .child(icon(&icons::FOLDER, 18.0).color(k.c.text_accent).a11y_hidden())
            .child(
                col()
                    .grow(1.0)
                    .min_w(140.0)
                    .gap(1.0)
                    .child(text("Saved draft").font(k.ty.ui_medium).color(k.c.text_base).single_line())
                    .child(text(summary).font(k.ty.small).color(k.c.text_muted).single_line().truncate()),
            )
            .child(
                row()
                    .gap(8.0)
                    .items_center()
                    .child(
                        buttons::build_danger(
                            buttons::row_danger("Discard")
                                .on_press(|s: &mut App, _: &mut Tx| s.import.discard_confirm = true),
                            k,
                        )
                        .key("import/draft-strip/discard"),
                    )
                    .child(
                        buttons::section_action("Resume review")
                            .on_press(crate::instant::switching(|s: &mut App, _: &mut Tx| {
                                let _ = s.resume_import_draft();
                                s.sync_import_selection();
                            }))
                            .build(k)
                            .key("import/draft-strip/resume"),
                    ),
            ),
    )
}

/// Post-import status line shown on Spending after posting a batch.
pub fn post_banner(s: &App, k: &Kit) -> Option<El> {
    let out = s.import.last_post.as_ref()?;
    let sym = s.symbol();
    let mut parts = Vec::new();
    if out.bills > 0 {
        parts.push(plural(out.bills, "bill"));
    }
    if out.refunds > 0 {
        parts.push(plural(out.refunds, "refund"));
    }
    if out.receipts > 0 {
        parts.push(plural(out.receipts, "receipt"));
    }
    let mut msg = if parts.is_empty() {
        format!("Saved import decisions ({} skipped)", out.skipped.total())
    } else {
        let mut msg = format!("Imported {} ({})", copy::entries_words(out.entries), parts.join(", "));
        if !out.spending_added.is_zero() {
            msg.push_str(&format!(" \u{b7} Spending {}", out.spending_added.format(sym)));
        }
        if !out.income_added.is_zero() {
            msg.push_str(&format!(" \u{b7} Income {}", out.income_added.format(sym)));
        }
        msg
    };
    if s.import.last_post_unread > 0 {
        msg.push_str(&format!(
            " \u{b7} {} couldn\u{2019}t be read",
            plural(s.import.last_post_unread, "row")
        ));
    }
    msg.push('.');
    let detail = msg;
    Some(
        Banner::Info
            .row(k, false)
            .key("import/post-banner")
            .child(icon(&icons::OK_CIRCLE, 16.0).color(theme::gain(k)).a11y_hidden())
            .child(text(detail).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
            .child(
                buttons::section_action("Dismiss")
                    .on_press(|s: &mut App, _: &mut Tx| s.import.last_post = None)
                    .build(k)
                    .key("import/post-banner/dismiss"),
            ),
    )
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
            ImportError::Review(e) => e.fmt(f),
            ImportError::Post(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ImportError {}
