//! CSV export (B7, the bills half): one open book, one dataset, a readable extract for a
//! spreadsheet (a Money file is still the complete copy). Opened from the Expenses button
//! (the list's own filters carried in), Settings › This book › File, or File › Export CSV…
//! (every bill). The file is written on the store's thread through a temp file, never inside
//! Books or the backup history, and its contents are never logged. The text format is
//! `model::csv`.
//!
//! Snapshots (the balances half) come with B4 and B8; the selector shows them, off.

use std::path::{Path, PathBuf};

use rune::{El, Tx, col, el, row, text};
use rune_kit::{Checkbox, Kit, SegmentedControl, Select, SelectOption, SelectState};

use crate::app::App;
use crate::model::expenses::{Period, Scope};
use crate::model::periods::Choice;
use crate::model::tags::TagFilter;
use crate::model::{BillId, CategoryId, Date, Money};
use crate::ui::{FormDialog, icons, theme};

/// Where an export was started from, which decides what it carries in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Bills,
    Payees,
    Grid,
}

/// The list's restrictions an export from Expenses keeps.
#[derive(Clone, Debug, Default, PartialEq)]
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
    /// `None`: all dates.
    pub period: Option<Choice>,
    pub period_menu: SelectState,
    pub filters: Filters,
    pub tags: bool,
    pub notes: bool,
    pub writing: bool,
    pub error: Option<(String, String)>,
}

/// CSV's state: the dialog, and what the last export came to.
#[derive(Default)]
pub struct Ui {
    pub dialog: Option<Dialog>,
    /// "Exported 232 bills to Home - Bills - 2026.csv." with its path, for Show in Finder.
    pub done: Option<(String, PathBuf)>,
}

/// Why a CSV wasn't written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteError {
    Managed,
    Unavailable(String),
    Permission,
    Full,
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
            WriteError::Other(_) => (head, "Money couldn\u{2019}t save the CSV. Check the location and try again.".into()),
        }
    }
}

/// Writes `bytes` to `dest` (on the store's thread): refused inside Books or the history.
pub fn write(root: &Path, dest: &Path, bytes: &[u8]) -> Result<(), WriteError> {
    let history = crate::backups::history::backups_dir(root);
    if crate::books::folder::in_books(root, dest) || dest.starts_with(&history) {
        return Err(WriteError::Managed);
    }
    if let Some(parent) = dest.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
    {
        let volume = parent.components().nth(2).map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
        return Err(WriteError::Unavailable(volume));
    }
    crate::books::write::export_bytes(dest, bytes).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => WriteError::Permission,
        std::io::ErrorKind::StorageFull => WriteError::Full,
        _ => WriteError::Other(e.to_string()),
    })
}

impl App {
    /// File › Export CSV…, Settings › Export CSV… (`None`: every bill) and the Expenses
    /// button (the list's period and filters carried in).
    pub fn open_csv_export(&mut self, from: Option<Origin>) {
        if self.book.is_none() || self.read_only() || self.books.locked.is_some() {
            return;
        }
        let mut d = Dialog::default();
        if let Some(origin) = from {
            let ui = &self.expenses;
            d.period = Some(ui.choice(self.today));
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
        }
        self.csv.done = None;
        self.csv.dialog = Some(d);
    }

    /// The bills the dialog exports, newest first.
    pub fn csv_bills(&self) -> Vec<BillId> {
        let Some(d) = &self.csv.dialog else { return Vec::new() };
        let span = csv_span(self, d);
        let f = &d.filters;
        let tagged = f.tags.is_active().then(|| self.data.tagged(&f.tags));
        let data = tagged.as_ref().unwrap_or(&self.data);
        let mut ids = data.matching_in(span, f.scope, f.category, &f.search);
        ids.retain(|id| self.data.bill(*id).is_some_and(|b| {
            let key = crate::model::payees::key(&b.payee);
            f.payee.as_ref().is_none_or(|p| *p == key)
                && (f.payee_search.is_empty() || (if key.is_empty() { "no payee".to_owned() } else { key.clone() }).contains(&f.payee_search))
                && (!f.linked || b.debt.is_some())
        }));
        ids
    }

    /// Choose location…: the save panel, then the write.
    pub fn choose_csv_location(&mut self, tx: &mut Tx) {
        let Some(d) = &self.csv.dialog else { return };
        let ids = self.csv_bills();
        if ids.is_empty() || d.writing {
            return;
        }
        let book = self.book_name().to_owned();
        let name = format!("{} - Bills - {}.csv", crate::model::book::name_from_file(&book), period_file_words(self, d));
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
        let ids = self.csv_bills();
        let file = crate::model::csv::bills(&self.data, &ids, d.tags, d.notes);
        let book = self.book_name().to_owned();
        let job = crate::store::Job::WriteCsv { book, dest, text: file.text, rows: file.rows };
        match &self.store {
            Some(store) => {
                store.run(job);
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
        match result {
            Ok(()) => {
                let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.csv.dialog = None;
                self.csv.done = Some((format!("Exported {} to {name}.", crate::model::book::plural(rows, "bill")), dest));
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
    match d.period {
        None => Period { from: Date::new(1, 1, 1).unwrap_or(s.today), to: Date::new(9999, 12, 31).unwrap_or(s.today) },
        Some(c) => c.resolve(s.today),
    }
}

/// The period in a file name: `2026`, `All dates`, `2026-09-01 to 2026-11-20`.
fn period_file_words(s: &App, d: &Dialog) -> String {
    match d.period {
        None => "All dates".into(),
        Some(Choice::Year(y)) => y.to_string(),
        Some(c) => {
            let p = c.resolve(s.today);
            format!("{} to {}", p.from.iso(), p.to.iso())
        }
    }
}

/// The filters said in a line: scope, tags, category, payee, linked, search.
fn filter_words(s: &App, f: &Filters) -> String {
    let mut parts = Vec::new();
    if f.scope == Scope::Utilities { parts.push("Utilities only".to_owned()); }
    if f.tags.is_active() { parts.push(format!("Tagged {}", f.tags.words())); }
    if let Some(c) = f.category { parts.push(crate::expenses::category_name(&s.data, c)); }
    if let Some(p) = &f.payee { parts.push(s.data.bills.iter().find(|b| crate::model::payees::key(&b.payee) == *p).map_or_else(|| "No payee".to_owned(), |b| crate::model::payees::tidy(&b.payee))); }
    if !f.payee_search.is_empty() { parts.push(format!("Payees matching \u{201c}{}\u{201d}", f.payee_search)); }
    if f.linked { parts.push("Linked loan bills".into()); }
    if !f.search.is_empty() { parts.push(format!("\u{201c}{}\u{201d}", f.search)); }
    parts.join(" \u{b7} ")
}

fn period_select(s: &App, k: &Kit, layer: &mut Vec<El>, d: &Dialog) -> El {
    let dates: Vec<Date> = s.data.bills.iter().map(|b| b.date).collect();
    let first = dates.iter().min().copied();
    let last = dates.iter().max().copied();
    let mut options = Vec::new();
    let all = match (first, last) {
        (Some(a), Some(b)) => format!("All dates  \u{b7}  {} \u{2013} {}", a.month_year(), b.month_year()),
        _ => "All dates".into(),
    };
    options.push(SelectOption::new("all", all));
    let top = last.map_or(s.today.year(), |l| l.year().max(s.today.year()));
    let bottom = first.map_or(s.today.year(), |f| (f.year() - 1).max(1));
    for y in (bottom..=top).rev() {
        let inside: Vec<Date> = dates.iter().copied().filter(|d| d.year() == y).collect();
        let label = match inside.iter().max() {
            Some(b) => {
                let end = if y < s.today.year() { Date::new(y, 12, 31).unwrap_or(*b) } else { (*b).max(s.today.min(Date::new(y, 12, 31).unwrap_or(s.today))) };
                format!("{y}  \u{b7}  Jan 1 \u{2013} {} {}", end.month_short(), end.day())
            }
            None => y.to_string(),
        };
        options.push(SelectOption::new(y.to_string(), label));
    }
    options.push(SelectOption::new("last12", "Last 12 months"));
    options.push(SelectOption::new("full", "Last 12 full months"));
    if let Some(Choice::Dates(p)) = d.period {
        options.push(SelectOption::new("custom", crate::model::periods::range_words(p)));
    }
    let current = match d.period {
        None => "all".to_owned(),
        Some(Choice::Year(y)) => y.to_string(),
        Some(Choice::Last12) => "last12".into(),
        Some(Choice::Last12Full) => "full".into(),
        Some(Choice::Dates(_)) => "custom".into(),
    };
    Select::options("csv/period", &options).appearance(rune_kit::SelectAppearance::Field).fill().label("Period").current(Some(&current))
        .open_state(&d.period_menu, |s: &mut App| &mut s.csv.dialog.get_or_insert_with(Dialog::default).period_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            let Some(d) = &mut s.csv.dialog else { return };
            d.period = match id {
                "all" => None,
                "last12" => Some(Choice::Last12),
                "full" => Some(Choice::Last12Full),
                "custom" => d.period,
                y => y.parse().ok().map(Choice::Year).or(d.period),
            };
        })
        .build(k, layer)
}

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(d) = &s.csv.dialog else { return };
    let sym = s.symbol();
    let code = s.data.currency().map_or("", |c| c.code).to_owned();
    let ids = s.csv_bills();
    let total: Money = ids.iter().filter_map(|id| s.data.bill(*id)).map(|b| b.amount).sum();
    let dataset = SegmentedControl::new(&["Bills", "Snapshots"], Some(0)).label("What to export")
        .width(None).segment_state(1, rune_kit::State::Disabled)
        .on_pick(|_: &mut App, _: usize, _: &mut Tx| {})
        .build(&theme::segments(k)).key("csv/dataset");
    let mut form = FormDialog::new("csv", "Export CSV").in_book(s, k).width(535.0).open(true)
        .field(row().w_full().child(dataset))
        .field(col().w_full().gap(6.0).child(text("Period").font(k.ty.ui_medium).color(k.c.text_base)).child(period_select(s, k, layer, d)));
    if !d.filters.is_empty() {
        form = form.field(row().w_full().gap(10.0).items_center()
            .child(text(format!("Filtered to {}", filter_words(s, &d.filters))).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0))
            .child(crate::ui::buttons::section_action("Clear filters").on_press(|s: &mut App, _: &mut Tx| if let Some(d) = &mut s.csv.dialog { d.filters = Filters::default(); }).build(k).key("csv/clear-filters")));
    }
    if s.data.bills.is_empty() {
        form = form.field(crate::ui::EmptyState::new("No bills to export", "Log a bill in Expenses or choose Snapshots.").icon(&icons::FILE).short().build(k));
    } else if ids.is_empty() {
        let period = match d.period { Some(Choice::Year(y)) => y.to_string(), Some(c) => crate::model::periods::range_words(c.resolve(s.today)), None => "this book".into() };
        form = form.field(crate::ui::EmptyState::new(format!("No bills in {period}"), format!("Choose another period or export all {} in {}.", crate::model::book::plural(s.data.bills.len(), "bill"), s.book_name()))
            .icon(&icons::FILE).short()
            .before_action("csv/use-all", "Use all dates", |s: &mut App, _: &mut Tx| if let Some(d) = &mut s.csv.dialog { d.period = None; d.filters = Filters::default(); })
            .build(k));
    } else {
        let boxes = row().w_full().gap(21.0)
            .child(Checkbox::new(d.tags).label("Include tags").on_toggle(|s: &mut App| if let Some(d) = &mut s.csv.dialog { d.tags = !d.tags; }).build(k).key("csv/tags"))
            .child(Checkbox::new(d.notes).label("Include notes").on_toggle(|s: &mut App| if let Some(d) = &mut s.csv.dialog { d.notes = !d.notes; }).build(k).key("csv/notes"));
        form = form.field(boxes);
        let sample: Vec<BillId> = ids.iter().take(3).copied().collect();
        let file = crate::model::csv::bills(&s.data, &sample, d.tags, d.notes);
        let all = crate::model::csv::bills(&s.data, &ids, d.tags, d.notes);
        let mut cols: Vec<(String, f32, bool)> = vec![("Date".into(), 1.0, false), ("Payee".into(), 1.27, false), ("Category".into(), 1.09, false), (format!("Amount ({code})"), 1.0, true)];
        if d.tags { cols.push(("Tags".into(), 1.0, false)); }
        if d.notes { cols.push(("Note".into(), 1.0, false)); }
        let cell = |w: String, grow: f32, end: bool, font: rune::TextStyle, ink: rune::Color| {
            let t = text(w.clone()).font(font).color(ink).single_line().truncate().help_when_truncated(w);
            row().grow(grow).w(0.0).min_w(0.0).child(if end { t.align(rune::Align::End).w_full() } else { t })
        };
        let mut table = col().key("csv/preview").w_full().radius(11.0).border(1.0, k.c.border_weak).clip_rounded(11.0)
            .label(format!("CSV preview, {} \u{b7} {}", crate::model::book::plural(ids.len(), "bill"), total.format(sym)))
            .child(row().w_full().h(29.0).gap(9.0).px(12.0).items_center().fill(theme::tint(k))
                .children(cols.iter().map(|(h, g, e)| cell(h.clone(), *g, *e, k.ty.small_medium, k.c.text_muted))));
        for b in sample.iter().filter_map(|id| s.data.bill(*id)) {
            let category = crate::expenses::category_name(&s.data, b.category);
            let mut vals = vec![b.date.iso(), b.payee.clone(), category, crate::model::csv::amount(b.amount)];
            if d.tags { vals.push(b.tags.join(", ")); }
            if d.notes { vals.push(crate::model::csv::text_cell(&b.note).0); }
            table = table.child(row().w_full().h(34.0).gap(9.0).px(12.0).items_center().border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
                .children(vals.into_iter().zip(&cols).map(|(v, (_, g, e))| cell(v, *g, *e, theme::tabular(theme::body(12.8, 450.0, 18.0)), k.c.text_base))));
        }
        let _ = file;
        form = form.field(col().w_full().gap(8.0)
            .child(row().w_full().items_center()
                .child(text("Preview").font(k.ty.ui_medium).color(k.c.text_base).grow(1.0))
                .child(text(format!("{}  \u{b7}  {}", crate::model::book::plural(ids.len(), "bill"), total.format(sym))).font(theme::tabular(k.ty.ui)).color(k.c.text_muted).role("status")))
            .child(table)
            .child(text(format!("One row per bill. Amounts are in {code}. Refunds have a minus sign.")).font(k.ty.small).color(k.c.text_muted).wrap())
            .children(all.guarded.then(|| text("Money added a leading apostrophe to text that a spreadsheet could treat as a formula.").font(k.ty.small).color(k.c.text_muted).wrap())));
    }
    if let Some((head, detail)) = &d.error {
        form = form.field(row().key("csv/error").w_full().gap(9.0).items_start().py(11.0).px(13.0).radius(10.0).fill(k.c.danger.bg).role("alert")
            .child(rune::icon(&icons::WARNING, 16.0).color(k.c.danger.fg))
            .child(col().grow(1.0).w(0.0).child(text(head.clone()).font(k.ty.ui_medium).color(k.c.text_base)).child(text(detail.clone()).font(k.ty.ui).color(k.c.text_base).wrap())));
    }
    if !ids.is_empty() {
        let encrypted = s.books.security.is_some();
        form = form.field(if encrypted {
            row().key("csv/warning").w_full().gap(9.0).items_start().py(11.0).px(13.0).radius(10.0).fill(k.c.warning.bg).border(1.0, k.c.warning.border).role("status")
                .child(rune::icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
                .child(col().grow(1.0).w(0.0)
                    .child(text("Anyone with the CSV can read it.").font(k.ty.ui_medium).color(k.c.text_base))
                    .child(text(format!("{} stays encrypted. Its password won\u{2019}t protect the CSV.", s.book_name())).font(k.ty.ui).color(k.c.text_base).wrap()))
        } else {
            row().key("csv/warning").w_full().gap(9.0).items_start().py(11.0).px(13.0).radius(10.0).fill(theme::tint(k)).role("status")
                .child(rune::icon(&icons::INFO, 16.0).color(k.c.icon_muted))
                .child(text("Anyone with the CSV can read it. Money saves it without a password.").font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
        });
    }
    if d.writing {
        form = form.field(text("Saving CSV\u{2026}").font(k.ty.small).color(k.c.text_muted).role("status"));
    }
    let _ = el();
    form.submit_enabled(!ids.is_empty() && !d.writing)
        .submit("Choose location\u{2026}", |s: &mut App, tx: &mut Tx| s.choose_csv_location(tx))
        .on_cancel(|s: &mut App, _: &mut Tx| s.csv.dialog = None)
        .build(k, layer);
}

fn protected(s: &mut App, route: crate::app::Route) {
    *s = App::scene(crate::model::household::household(), route);
    let at = s.vault_now() - 2 * 3_600;
    s.books.security = Some(crate::books::vault::Security { id: "salt".into(), unlocked_at: at, window: 12 * 3_600, touch_id: true, can_touch_id: true });
}

fn from_bills(s: &mut App) {
    protected(s, crate::app::Route::Expenses);
    s.open_csv_export(Some(Origin::Bills));
}

fn failed(s: &mut App, e: WriteError) {
    from_bills(s);
    s.csv_written(PathBuf::from("/Volumes/Archive/Home - Bills - 2026.csv"), 232, Err(e));
}

/// CSV's scenes (windows 46, 47, 77 and the bills states).
pub const SCENES: &[crate::app::Scene] = &[
    ("settings-csv", |s| protected(s, crate::app::Route::Settings)),
    ("expenses-csv-bills", from_bills),
    ("expenses-bills-compact", |s| *s = App::scene(crate::model::household::household(), crate::app::Route::Expenses)),
    ("settings-csv-readable", |s| {
        *s = App::scene(crate::model::household::household(), crate::app::Route::Settings);
        s.open_csv_export(None);
    }),
    ("expenses-csv-filtered", |s| {
        protected(s, crate::app::Route::Expenses);
        s.expenses.payee = Some("costco".into());
        s.open_csv_export(Some(Origin::Bills));
    }),
    ("expenses-csv-tags-notes", |s| {
        protected(s, crate::app::Route::Expenses);
        if let Some(b) = s.data.bills.iter_mut().find(|b| b.payee == "Cloud Storage" && b.date == Date::new(2026, 11, 19).unwrap_or(b.date)) {
            b.tags = vec!["work".into(), "shared, family".into()];
            b.note = "Plan \"200 GB\"".into();
        }
        s.open_csv_export(Some(Origin::Bills));
        if let Some(d) = &mut s.csv.dialog {
            d.tags = true;
            d.notes = true;
        }
    }),
    ("settings-csv-spreadsheet-text", |s| {
        protected(s, crate::app::Route::Settings);
        if let Some(b) = s.data.bills.iter_mut().find(|b| b.payee == "Cloud Storage" && b.date == Date::new(2026, 11, 19).unwrap_or(b.date)) {
            b.note = "=renewal fee".into();
        }
        s.open_csv_export(None);
        if let Some(d) = &mut s.csv.dialog {
            d.notes = true;
        }
    }),
    ("settings-csv-dates", |s| {
        protected(s, crate::app::Route::Settings);
        s.open_csv_export(None);
        let p = Period { from: Date::new(2026, 9, 1).unwrap_or(s.today), to: s.today };
        if let Some(d) = &mut s.csv.dialog {
            d.period = Some(Choice::Dates(p));
        }
    }),
    ("settings-csv-writing", |s| {
        from_bills(s);
        if let Some(d) = &mut s.csv.dialog {
            d.writing = true;
        }
    }),
    ("settings-csv-written", |s| {
        protected(s, crate::app::Route::Settings);
        s.csv.done = Some(("Exported 232 bills to Home - Bills - 2026.csv.".into(), PathBuf::from("/Users/you/Documents/Home - Bills - 2026.csv")));
    }),
    ("settings-csv-failed", |s| failed(s, WriteError::Unavailable("Archive".into()))),
    ("settings-csv-permission", |s| failed(s, WriteError::Permission)),
    ("settings-csv-full", |s| failed(s, WriteError::Full)),
    ("settings-csv-managed", |s| failed(s, WriteError::Managed)),
    ("settings-csv-picker-error", |s| {
        from_bills(s);
        if let Some(d) = &mut s.csv.dialog {
            d.error = Some(("The CSV couldn\u{2019}t be saved.".into(), "The save dialog couldn\u{2019}t open. Try again.".into()));
        }
    }),
];

#[cfg(test)]
#[path = "csv_tests.rs"]
mod tests;
