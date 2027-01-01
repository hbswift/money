//! CSV export (B7): one open book, one dataset, a readable extract for a
//! spreadsheet (a Money file is still the complete copy). Opened from the Expenses button
//! (the list's own filters carried in), Settings › This book › File, or File › Export CSV…
//! (every bill; from Net worth, every balance). The file is written on the store's thread through a temp file, never inside
//! Books or the backup history, and its contents are never logged. The text format is
//! `model::csv`. Bills and Snapshots each keep their own period and options while the
//! dialog is open; a bill filter never applies to balances.

use std::path::{Path, PathBuf};

use rune::Tx;
use rune_kit::SelectState;

use crate::app::{App, Route};
use crate::model::csv::BalanceRow;
use crate::model::expenses::{Period, Scope};
use crate::model::periods::Choice;
use crate::model::tags::TagFilter;
use crate::model::{Bill, CategoryId, Date};

/// Where an export was started from, which decides what it carries in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Bills,
    Payees,
    Grid,
}

/// The list's restrictions an export from Expenses keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Filters {
    pub scope: Scope,
    pub tags: TagFilter,
    pub category: Option<CategoryId>,
    /// An exact payee (B9's key): the drill.
    pub payee: Option<String>,
    /// A payee search on Payees (B9's key, a substring).
    pub payee_search: String,
    pub linked: bool,
    pub search: String,
}

impl Filters {
    fn is_empty(&self) -> bool {
        *self == Filters::default()
    }
}

/// The dialog while open.
#[derive(Clone, Debug, Default)]
pub struct Dialog {
    /// Snapshots chosen in the selector (else Bills).
    pub snapshots: bool,
    /// Bills' period. `None`: all dates.
    pub period: Option<Choice>,
    pub period_menu: SelectState,
    pub filters: Filters,
    pub tags: bool,
    pub notes: bool,
    /// Snapshots' own period (`None`: all dates) and notes.
    pub snap_period: Option<Choice>,
    pub snap_notes: bool,
    /// Choose dates while open (B7 workflow 3), for the dataset shown.
    pub dates: Option<crate::expenses::period::DatesForm>,
    /// Each dataset's last chosen dates, still offered once another period is picked.
    pub custom: Option<Period>,
    pub snap_custom: Option<Period>,
    pub writing: bool,
    pub error: Option<(String, String)>,
}

/// Cached date bounds per dataset for Export CSV's period picker.
#[derive(Clone, Debug, Default)]
pub(crate) struct PeriodDates {
    pub first: Option<Date>,
    pub last: Option<Date>,
    pub max_by_year: std::collections::BTreeMap<i32, Date>,
}

/// CSV's state: the dialog, and what the last export came to.
#[derive(Default)]
pub struct Ui {
    pub dialog: Option<Dialog>,
    /// "Exported 232 bills to Home - Bills - 2026.csv." with its path, for Show in Finder.
    pub done: Option<(String, PathBuf)>,
    /// A write under way: the book it was started in (`books.epoch`) and whether it is
    /// snapshots. An answer for another book, or none under way, is only logged.
    pub writing: Option<(u64, bool, bool)>,
    pub(crate) dates_cache: rune::Selector<PeriodDates>,
    pub(crate) bills_preview_cache: rune::Selector<crate::model::csv::BillsPreviewSummary>,
}

/// Why a CSV wasn't written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteError {
    Managed,
    Unavailable(String),
    Permission,
    Full,
    /// The write failed but a file now stands at the destination: whether it is whole
    /// can't be told.
    Unknown,
    Other(String),
}

impl WriteError {
    /// The callout's two lines.
    pub fn words(&self) -> (String, String) {
        let head = "The CSV couldn\u{2019}t be saved.".to_owned();
        match self {
            WriteError::Managed => (head, "Choose a location outside Books and Money\u{2019}s backup history.".into()),
            WriteError::Unavailable(v) => (head, format!("The disk \u{201c}{v}\u{201d} is unavailable. Reconnect it or choose another location. No file was written.")),
            WriteError::Permission => (head, "Money can\u{2019}t write to this folder. Choose another location.".into()),
            WriteError::Full => (head, "There isn\u{2019}t enough space on this disk. Free some space or choose another location.".into()),
            WriteError::Unknown => ("Money couldn\u{2019}t confirm that the CSV was saved.".into(), "Check the destination before trying again.".into()),
            WriteError::Other(_) => (head, "Money couldn\u{2019}t save the CSV. Check the location and try again.".into()),
        }
    }
}

/// Writes `bytes` to `dest` (on the store's thread): refused inside Books or the history.
pub fn write(root: &Path, dest: &Path, bytes: &[u8]) -> Result<(), WriteError> {
    // Compared as the disk resolves them (a link or `..` can't lead into the history).
    if crate::books::folder::in_books(root, dest) || crate::books::folder::in_history(root, dest) {
        return Err(WriteError::Managed);
    }
    if let Some(parent) = dest.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
    {
        let volume = parent.components().nth(2).map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
        return Err(WriteError::Unavailable(volume));
    }
    let existed = dest.exists();
    crate::books::write::export_bytes(dest, bytes).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => WriteError::Permission,
        std::io::ErrorKind::StorageFull => WriteError::Full,
        _ if !existed && dest.exists() => WriteError::Unknown,
        _ => WriteError::Other(e.to_string()),
    })
}

/// Why Export CSV is off in a book from a newer Money (B7): only its file's own bytes are
/// exported, through Export a copy.
pub const NEWER: &str = "CSV export isn’t available in a read-only book.";

impl App {
    /// File › Export CSV…, Settings › Export CSV… (`None`: every bill, or every balance
    /// from File while on Net worth) and the Expenses button (the list's period and filters
    /// carried in).
    pub fn open_csv_export(&mut self, from: Option<Origin>) {
        if self.book.is_none() || self.read_only() || self.books.locked.is_some() {
            return;
        }
        let mut d = Dialog::default();
        if let Some(origin) = from {
            let ui = &self.expenses;
            // All years is this dialog's own All dates.
            d.period = Some(ui.choice(self.today)).filter(|c| !matches!(c, Choice::All(_)));
            if let Some(Choice::Dates(p)) = d.period {
                d.custom = Some(p);
            }
            d.filters.scope = ui.scope;
            d.filters.tags = ui.tags.clone();
            if origin != Origin::Grid {
                d.filters.category = ui.category;
            }
            match origin {
                Origin::Bills => {
                    d.filters.payee = ui.payee.clone();
                    d.filters.linked = ui.linked_only;
                    d.filters.search = ui.search.text.trim().to_owned();
                }
                Origin::Payees => d.filters.payee_search = crate::model::payees::key(&ui.payee_search.text),
                Origin::Grid => {}
            }
        } else {
            d.snapshots = self.route == Route::NetWorth;
        }
        self.csv.done = None;
        self.csv.dialog = Some(d);
    }

    /// Cached single-pass preview summary for Export CSV's Bills dialog.
    pub(crate) fn csv_bills_preview(&self, d: &Dialog) -> std::rc::Rc<crate::model::csv::BillsPreviewSummary> {
        let span = csv_span(self, d);
        let f = &d.filters;
        self.csv.bills_preview_cache.get_or_compute(
            (self.data_revision, span, f.clone()),
            || {
                crate::model::csv::bills_preview_summary(&self.data, span, f.scope, f.category, &f.search, |b| {
                    if (f.linked && b.debt.is_none()) || !f.tags.matches(b) {
                        return false;
                    }
                    if f.payee.is_none() && f.payee_search.is_empty() {
                        return true;
                    }
                    let key = crate::model::payees::key(&b.payee);
                    let label = if key.is_empty() { "no payee" } else { &key };
                    f.payee.as_ref().is_none_or(|p| *p == key) && label.contains(&f.payee_search)
                })
            },
        )
    }

    /// The bills the dialog exports, newest first.
    pub fn csv_bills(&self) -> Vec<&Bill> {
        let Some(d) = &self.csv.dialog else { return Vec::new() };
        self.csv_bills_in(csv_span(self, d))
    }

    /// [`App::csv_bills`] over `span` (Choose dates's preview).
    pub fn csv_bills_in(&self, span: Period) -> Vec<&Bill> {
        let Some(d) = &self.csv.dialog else { return Vec::new() };
        let f = &d.filters;
        self.data.matching_bill_rows(span, f.scope, f.category, &f.search, |b| {
            if (f.linked && b.debt.is_none()) || !f.tags.matches(b) {
                return false;
            }
            if f.payee.is_none() && f.payee_search.is_empty() {
                return true;
            }
            let key = crate::model::payees::key(&b.payee);
            // A blank payee has an empty key in a drill but is searchable as "No payee".
            let label = if key.is_empty() { "no payee" } else { &key };
            f.payee.as_ref().is_none_or(|p| *p == key) && label.contains(&f.payee_search)
        })
    }

    /// The balances the dialog exports, in the file's order.
    pub fn csv_balances(&self) -> Vec<BalanceRow> {
        let Some(d) = &self.csv.dialog else { return Vec::new() };
        crate::model::csv::balance_rows(&self.data, span_of(self, d.snap_period))
    }

    /// How many rows the dialog would write.
    fn csv_rows(&self) -> usize {
        match &self.csv.dialog {
            Some(d) if d.snapshots => self.csv_balances().len(),
            Some(_) => self.csv_bills().len(),
            None => 0,
        }
    }

    /// Choose location: the save panel, then the write.
    pub fn choose_csv_location(&mut self, tx: &mut Tx) {
        let Some(d) = &self.csv.dialog else { return };
        if self.csv_rows() == 0 || d.writing {
            return;
        }
        let book = self.book_name().to_owned();
        let (what, period) = if d.snapshots { ("Snapshots", d.snap_period) } else { ("Bills", d.period) };
        let name = format!("{} - {what} - {}.csv", crate::model::book::name_from_file(&book), period_file_words(self, period));
        let epoch = self.books.epoch;
        let mut options = rune::FileDialogOptions::new().filter("CSV", &["csv"]).confirm_label("Export");
        options.title = "Export CSV".into();
        options.file_name = Some(name);
        tx.save_file(options, move |s: &mut App, result, _: &mut Tx| {
            let picked = match result {
                Ok(p) => p,
                Err(_) => {
                    if let Some(d) = &mut s.csv.dialog {
                        d.error = Some(("The CSV couldn\u{2019}t be saved.".into(), "The save dialog couldn\u{2019}t open. Try again.".into()));
                    }
                    return;
                }
            };
            let Some(dest) = picked else { return };
            if s.books.epoch != epoch || s.csv.dialog.is_none() {
                s.csv.dialog = None;
                return;
            }
            s.write_csv(dest);
        });
    }

    /// Hands the reviewed selection to the store's thread.
    pub fn write_csv(&mut self, dest: PathBuf) {
        let Some(d) = &self.csv.dialog else { return };
        let bills_list = if d.snapshots { Vec::new() } else { self.csv_bills() };
        let file = if d.snapshots {
            crate::model::csv::balances(&self.data, &self.csv_balances(), d.snap_notes)
        } else {
            crate::model::csv::bills(&self.data, &bills_list, d.filters.scope, d.filters.category, d.tags, d.notes)
        };
        let split_rows = !d.snapshots && file.rows != bills_list.len();
        let book = self.book_name().to_owned();
        let job = crate::store::Job::WriteCsv { book, dest, text: file.text, rows: file.rows };
        match &self.store {
            Some(store) => {
                store.run(job);
                self.csv.writing = Some((self.books.epoch, d.snapshots, split_rows));
                if let Some(d) = &mut self.csv.dialog {
                    d.writing = true;
                    d.error = None;
                }
            }
            None => {
                if let Some(d) = &mut self.csv.dialog {
                    d.error = Some(("The CSV couldn\u{2019}t be saved.".into(), "Money couldn\u{2019}t save the CSV. Check the location and try again.".into()));
                }
            }
        }
    }

    /// The store's answer.
    pub fn csv_written(&mut self, dest: PathBuf, rows: usize, result: Result<(), WriteError>) {
        // Only the write this book's dialog started is said (the log has every one).
        let Some((epoch, snapshots, split_rows)) = self.csv.writing.take() else { return };
        if epoch != self.books.epoch {
            return;
        }
        match result {
            Ok(()) => {
                let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let word = if snapshots { "balance" } else if split_rows { "row" } else { "bill" };
                self.csv.dialog = None;
                self.csv.done = Some((format!("Exported {} to {name}.", crate::model::book::plural(rows, word)), dest));
            }
            Err(e) => {
                if let Some(d) = &mut self.csv.dialog {
                    d.writing = false;
                    d.error = Some(e.words());
                }
            }
        }
    }
}

/// The dialog's dates: all of them, or the period chosen (through what the book holds).
fn csv_span(s: &App, d: &Dialog) -> Period {
    span_of(s, d.period)
}

fn span_of(s: &App, period: Option<Choice>) -> Period {
    match period {
        None => Period { from: Date::new(1, 1, 1).unwrap_or(s.today), to: Date::new(9999, 12, 31).unwrap_or(s.today) },
        Some(c) => c.resolve(s.today),
    }
}

/// The period in a file name: `2026`, `All dates`, `2026-09-01 to 2026-11-20`.
fn period_file_words(s: &App, period: Option<Choice>) -> String {
    match period {
        None => "All dates".into(),
        Some(Choice::Year(y)) => y.to_string(),
        Some(c) => {
            let p = c.resolve(s.today);
            format!("{} to {}", p.from.iso(), p.to.iso())
        }
    }
}

#[path = "csv_dialog.rs"]
mod dialog;
#[path = "csv_scenes.rs"]
mod scenes;
pub use dialog::dialog;
pub use scenes::SCENES;

#[cfg(test)]
#[path = "csv_tests.rs"]
mod tests;

impl Ui {
    /// The Export CSV dialog is open.
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }
}
