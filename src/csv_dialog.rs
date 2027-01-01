//! The Export CSV dialog (windows 46–50): the dataset, its period and options, the readable-file note,
//! a three-row preview and Choose location.

use rune::{Color, El, TextStyle, Tx, col, row, text};
use rune_kit::{Checkbox, Kit, SegmentedControl, Select, SelectOption};

use super::{Dialog, Filters};
use crate::instant::PickNow;
use crate::app::App;
use crate::model::book::plural;
use crate::model::expenses::Scope;
use crate::model::periods::Choice;
use crate::model::{Date, Money};
use crate::ui::{FormDialog, icons, theme};

/// The filters said in a line: scope, tags, category, payee, linked, search.
fn filter_words(s: &App, f: &Filters) -> String {
    let mut parts = Vec::new();
    if f.scope == Scope::Utilities { parts.push("Utilities only".to_owned()); }
    if f.tags.is_active() { parts.push(format!("Tagged {}", f.tags.words())); }
    if let Some(c) = f.category { parts.push(crate::expenses::category_name(&s.data, c)); }
    if let Some(p) = &f.payee {
        // Unnamed bills (the empty key) are "No payee", as the Payees tab names them.
        let named = (!p.is_empty()).then(|| s.data.bills.iter().find(|b| crate::model::payees::key(&b.payee) == *p).map(|b| crate::model::payees::tidy(&b.payee))).flatten();
        parts.push(named.unwrap_or_else(|| "No payee".to_owned()));
    }
    if !f.payee_search.is_empty() { parts.push(format!("Payees matching \u{201c}{}\u{201d}", f.payee_search)); }
    if f.linked { parts.push("Linked loan bills".into()); }
    if !f.search.is_empty() { parts.push(format!("\u{201c}{}\u{201d}", f.search)); }
    parts.join(" \u{b7} ")
}

/// The Period list for the chosen dataset: all dates, the years from the latest record (or
/// today) down to the one before the earliest, the two rolling periods, a custom range.
fn period_select(s: &App, k: &Kit, layer: &mut Vec<El>, d: &Dialog) -> El {
    let dates = s.csv.dates_cache.get_or_compute((s.data_revision, d.snapshots), || {
        let mut out = super::PeriodDates::default();
        let iter: Box<dyn Iterator<Item = Date> + '_> = if d.snapshots {
            Box::new(s.data.snapshots.iter().filter(|x| !x.balances.is_empty()).map(|x| x.date))
        } else {
            Box::new(s.data.bills.iter().map(|b| b.date))
        };
        for dt in iter {
            out.first = Some(out.first.map_or(dt, |a| a.min(dt)));
            out.last = Some(out.last.map_or(dt, |b| b.max(dt)));
            out.max_by_year
                .entry(dt.year())
                .and_modify(|e| {
                    if dt > *e {
                        *e = dt;
                    }
                })
                .or_insert(dt);
        }
        out
    });
    let period = if d.snapshots { d.snap_period } else { d.period };
    let first = dates.first;
    let last = dates.last;
    let mut options = Vec::new();
    let all = match (first, last) {
        (Some(a), Some(b)) => format!("All dates  \u{b7}  {} \u{2013} {}", a.month_year(), b.month_year()),
        _ => "All dates".into(),
    };
    options.push(SelectOption::new("all", all));
    let top = last.map_or(s.today.year(), |l| l.year().max(s.today.year()));
    let bottom = first.map_or(s.today.year(), |f| (f.year() - 1).max(1));
    for y in (bottom..=top).rev() {
        let inside = dates.max_by_year.get(&y).copied();
        let label = match inside {
            Some(b) => {
                let end = if y < s.today.year() { Date::new(y, 12, 31).unwrap_or(b) } else { b.max(s.today.min(Date::new(y, 12, 31).unwrap_or(s.today))) };
                format!("{y}  \u{b7}  Jan 1 \u{2013} {} {}", end.month_short(), end.day())
            }
            None => y.to_string(),
        };
        options.push(SelectOption::new(y.to_string(), label));
    }
    options.push(SelectOption::new("last12", "Last 12 months"));
    options.push(SelectOption::new("full", "Last 12 full months"));
    // The dates last chosen for this dataset stay offered after another period is picked.
    let custom = if d.snapshots { d.snap_custom } else { d.custom }.or(match period { Some(Choice::Dates(p)) => Some(p), _ => None });
    if let Some(p) = custom {
        options.push(SelectOption::new("custom", crate::model::periods::range_words(p)));
    }
    options.push(SelectOption::new("choose", "Choose dates\u{2026}"));
    let current = match period {
        None => "all".to_owned(),
        Some(Choice::Year(y)) => y.to_string(),
        Some(Choice::Last12) => "last12".into(),
        Some(Choice::Last12Full) => "full".into(),
        Some(Choice::Dates(_)) => "custom".into(),
        // Spending's All years opens this dialog on All dates (`open_csv_export`).
        Some(Choice::All(_)) => "all".into(),
    };
    Select::options("csv/period", &options).appearance(rune_kit::SelectAppearance::Field).fill().label("Period").current(Some(&current))
        .open_state(&d.period_menu, |s: &mut App| &mut s.csv.dialog.get_or_insert_with(Dialog::default).period_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            let today = s.today;
            let Some(d) = &mut s.csv.dialog else { return };
            let custom = if d.snapshots { d.snap_custom } else { d.custom };
            let slot = if d.snapshots { &mut d.snap_period } else { &mut d.period };
            if id == "choose" {
                // Prefilled with the dates shown (all dates: the book's own, or today).
                let shown = slot.map(|c| c.resolve(today)).unwrap_or(crate::model::expenses::Period { from: today, to: today });
                d.dates = Some(crate::expenses::period::DatesForm { from: crate::ui::DateDraft::new(shown.from), to: crate::ui::DateDraft::new(shown.to) });
                return;
            }
            *slot = match id {
                "all" => None,
                "last12" => Some(Choice::Last12),
                "full" => Some(Choice::Last12Full),
                "custom" => custom.map(Choice::Dates).or(*slot),
                y => y.parse().ok().map(Choice::Year).or(*slot),
            };
        })
        .build(k, layer)
}

/// A preview cell: one line, cut with its whole text as help; amounts trail.
/// A bill's category as the file names it.
fn d_category(s: &App, c: crate::model::CategoryId) -> String {
    s.data.category(c).map_or_else(|| "Unknown category".to_owned(), |c| c.name.clone())
}

fn cell(w: String, grow: f32, min: f32, end: bool, font: TextStyle, ink: Color) -> El {
    let t = text(w.clone()).font(font).color(ink).single_line().truncate().help_when_truncated(w);
    row().grow(grow).w(0.0).min_w(min).child(if end { t.align(rune::Align::End).w_full() } else { t })
}

/// The three-row preview table.
fn preview_table(k: &Kit, label: String, cols: &[(String, f32, bool)], rows: Vec<Vec<String>>) -> El {
    // Keep the ISO dates and the currency in the heading legible even with both
    // optional columns. Long payees, categories and notes still have expansion help.
    let body = theme::tabular(k.ty.small);
    let widths: Vec<_> = cols.iter().enumerate().map(|(i, (heading, _, _))| {
        let header = rune::text::measure(heading, &[], k.ty.small_medium, None).0;
        let date = if i == 0 { rune::text::measure("2000-01-01", &[], body, None).0 } else { 0.0 };
        header.max(date).ceil() + 4.0
    }).collect();
    let mut table = col().key("csv/preview").w_full().radius(12.0).border(1.0, k.c.border_weak).clip_rounded(12.0).label(label)
        .child(row().w_full().h(24.0).gap(8.0).px(12.0).items_center().fill(theme::tint(k))
            .children(cols.iter().zip(&widths).map(|((h, g, e), min)| cell(h.clone(), *g, *min, *e, k.ty.small_medium, k.c.text_muted))));
    for vals in rows {
        table = table.child(row().w_full().h(28.0).gap(8.0).px(12.0).items_center().border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
            .children(vals.into_iter().zip(cols).zip(&widths).map(|((v, (_, g, e)), min)| cell(v, *g, *min, *e, body, k.c.text_base))));
    }
    table
}

fn privacy_note(s: &App, k: &Kit) -> El {
    let full_figures = if s.hide_amounts {
        " The exported CSV will contain the full figures, even while privacy mode is on."
    } else {
        ""
    };
    if s.books.security.is_some() {
        crate::ui::Banner::Warning.row(k, true).key("csv/warning").items_start()
            .child(rune::icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
            .child(col().grow(1.0).w(0.0)
                .child(text("Anyone with the CSV can read it.").font(k.ty.ui_medium).color(k.c.text_base))
                .child(text(format!("{} stays encrypted. Its password won\u{2019}t protect the CSV.{full_figures}", s.book_name())).font(k.ty.ui).color(k.c.text_base).wrap()))
    } else if s.hide_amounts {
        crate::ui::Banner::Warning.row(k, true).key("csv/warning").items_start()
            .child(rune::icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
            .child(text("Anyone with the CSV can read it. The exported CSV will contain the full figures, even while privacy mode is on.").font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
    } else {
        crate::ui::Banner::Info.row(k, true).key("csv/warning").items_start()
            .child(rune::icon(&icons::INFO, 16.0).color(k.c.icon_muted))
            .child(text("Anyone with the CSV can read it. Money saves it without a password.").font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
    }
}

/// Preview's heading, its count, the table and the lines under it.
fn preview(k: &Kit, count: String, table: El, lines: Vec<String>) -> El {
    col().w_full().gap(8.0)
        .child(row().w_full().items_center()
            .child(text("Preview").font(k.ty.ui_medium).color(k.c.text_base).grow(1.0))
            .child(text(count).font(theme::tabular(k.ty.ui)).color(k.c.text_muted).role("status")))
        .child(table)
        .children(lines.into_iter().map(|l| text(l).font(k.ty.small).color(k.c.text_muted).wrap()))
}

/// The period in an empty state's title: `2023`, or its dates.
fn period_words(s: &App, period: Option<Choice>) -> String {
    match period {
        Some(Choice::Year(y)) => y.to_string(),
        Some(c) => crate::model::periods::range_words(c.resolve(s.today)),
        None => "this book".into(),
    }
}

/// Bills: options, preview. Returns how many rows would be written.
fn bills_body(s: &App, k: &Kit, d: &Dialog, mut form: FormDialog<App>, code: &str) -> (FormDialog<App>, usize) {
    if s.data.bills.is_empty() {
        return (form.field(crate::ui::EmptyState::new("No bills to export", "Log a bill in Expenses or choose Snapshots.").icon(&icons::FILE).short()
            .action("csv/choose-snapshots", "Choose Snapshots", |s: &mut App, _: &mut Tx| if let Some(d) = &mut s.csv.dialog { d.snapshots = true; })
            .build(k)), 0);
    }
    let summary = s.csv_bills_preview(d);
    if summary.count == 0 {
        let title = format!("No bills in {}", period_words(s, d.period));
        let body = format!("Choose another period or export all {} in {}.", plural(s.data.bills.len(), "bill"), s.book_name());
        return (form.field(crate::ui::EmptyState::new(title, body).icon(&icons::FILE).short()
            .before_action("csv/use-all", "Use all dates", |s: &mut App, _: &mut Tx| if let Some(d) = &mut s.csv.dialog { d.period = None; d.filters = Filters::default(); })
            .build(k)), 0);
    }
    let sym = s.money_fmt();
    let total = summary.total;
    form = form.field(row().w_full().gap(24.0)
        .child(Checkbox::new(d.tags).label("Include tags").on_toggle(|s: &mut App| if let Some(d) = &mut s.csv.dialog { d.tags = !d.tags; }).build(k).key("csv/tags"))
        .child(Checkbox::new(d.notes).label("Include notes").on_toggle(|s: &mut App| if let Some(d) = &mut s.csv.dialog { d.notes = !d.notes; }).build(k).key("csv/notes")));
    let guarded = summary.guarded_base || (d.tags && summary.guarded_tags) || (d.notes && summary.guarded_notes);
    let mut cols: Vec<(String, f32, bool)> = vec![("Date".into(), 1.0, false), ("Payee".into(), 1.27, false), ("Category".into(), 1.09, false), (format!("Amount ({code})"), 1.0, true)];
    if d.tags { cols.push(("Tags".into(), 1.0, false)); }
    if d.notes { cols.push(("Note".into(), 1.0, false)); }
    let rows = summary.sample.iter().filter_map(|r| s.data.bills.get(r.bill).map(|b| (b, r))).map(|(b, r)| {
        // Each cell as the file holds it (its apostrophe, if guarded), without the quoting.
        let g = crate::model::csv::guarded;
        let category = d_category(s, r.category);
        let amt = if s.hide_amounts { crate::model::MASK.to_owned() } else { crate::model::csv::amount(r.amount) };
        let mut vals = vec![b.date.iso(), g(&b.payee), g(&category), amt];
        if d.tags { vals.push(g(&b.tags.join(", "))); }
        if d.notes { vals.push(g(&b.note)); }
        vals
    }).collect();
    let count = if summary.row_count != summary.count {
        format!("{} ({})  \u{b7}  {}", plural(summary.count, "bill"), plural(summary.row_count, "row"), total.format(sym))
    } else {
        format!("{}  \u{b7}  {}", plural(summary.count, "bill"), total.format(sym))
    };
    let table = preview_table(k, format!("CSV preview, {count}"), &cols, rows);
    let first_line = if summary.has_splits {
        format!("Split bills export as one row per category so category totals add up. Amounts are in {code}. Refunds have a minus sign.")
    } else {
        format!("One row per bill. Amounts are in {code}. Refunds have a minus sign.")
    };
    let mut lines = vec![first_line];
    if guarded { lines.push("Money added a leading apostrophe to text that a spreadsheet could treat as a formula.".into()); }
    (form.field(privacy_note(s, k)).field(preview(k, count, table, lines)), summary.count)
}

/// Snapshots: notes, preview. Returns how many rows would be written.
fn snapshots_body(s: &App, k: &Kit, d: &Dialog, mut form: FormDialog<App>, code: &str) -> (FormDialog<App>, usize) {
    let recorded: usize = s.data.snapshots.iter().map(|x| x.balances.len()).sum();
    if recorded == 0 {
        return (form.field(crate::ui::EmptyState::new("No balances to export", "Update balances in Net worth or choose Bills.").icon(&icons::FILE).short()
            .action("csv/choose-bills", "Choose Bills", |s: &mut App, _: &mut Tx| if let Some(d) = &mut s.csv.dialog { d.snapshots = false; })
            .build(k)), 0);
    }
    let rows = s.csv_balances();
    if rows.is_empty() {
        let title = format!("No balances in {}", period_words(s, d.snap_period));
        let body = format!("Choose another period or export all {} in {}.", plural(recorded, "balance"), s.book_name());
        return (form.field(crate::ui::EmptyState::new(title, body).icon(&icons::FILE).short()
            .before_action("csv/use-all", "Use all dates", |s: &mut App, _: &mut Tx| if let Some(d) = &mut s.csv.dialog { d.snap_period = None; })
            .build(k)), 0);
    }
    form = form.field(row().w_full()
        .child(Checkbox::new(d.snap_notes).label("Include snapshot notes").on_toggle(|s: &mut App| if let Some(d) = &mut s.csv.dialog { d.snap_notes = !d.snap_notes; }).build(k).key("csv/snapshot-notes")));
    let guarded = crate::model::csv::balances_guarded(&rows, d.snap_notes);
    let mut cols: Vec<(String, f32, bool)> = vec![("Date".into(), 1.05, false), ("Account".into(), 1.52, false), ("Kind".into(), 0.85, false), (format!("Balance ({code})"), 1.03, true)];
    if d.snap_notes { cols.push(("Snapshot note".into(), 1.0, false)); }
    let sample = crate::model::csv::balance_sample(&rows).into_iter().filter_map(|i| rows.get(i)).map(|r| {
        let g = crate::model::csv::guarded;
        let amt = if s.hide_amounts { crate::model::MASK.to_owned() } else { crate::model::csv::amount(r.amount) };
        let mut vals = vec![r.date.iso(), g(&r.account), r.kind().to_owned(), amt];
        if d.snap_notes { vals.push(g(&r.note)); }
        vals
    }).collect();
    let count = format!("{}  \u{b7}  {}", plural(crate::model::csv::snapshot_count(&rows), "snapshot"), plural(rows.len(), "balance"));
    let table = preview_table(k, format!("CSV preview, {count}"), &cols, sample);
    let mut lines = vec!["One row per recorded balance, including archived accounts. Debt amounts show what was owed.".to_owned()];
    if !s.hide_amounts && rows.iter().any(|r| r.debt && r.amount.is_negative()) { lines.push("A negative debt balance is a credit.".into()); }
    if guarded { lines.push("Money added a leading apostrophe to text that a spreadsheet could treat as a formula.".into()); }
    (form.field(privacy_note(s, k)).field(preview(k, count, table, lines)), rows.len())
}

/// The dates being chosen (made, harmlessly, if a late event finds none).
fn dates_of(s: &mut App) -> &mut crate::expenses::period::DatesForm {
    let today = s.today;
    s.csv.dialog.get_or_insert_with(Dialog::default).dates
        .get_or_insert_with(|| crate::expenses::period::DatesForm { from: crate::ui::DateDraft::new(today), to: crate::ui::DateDraft::new(today) })
}

/// Choose dates for this export only (B7 workflow 3; B10's dates sheet): Use dates goes
/// back to the same draft, Cancel keeps the old period.
fn dates_dialog(s: &App, k: &Kit, layer: &mut Vec<El>, d: &Dialog, form: &crate::expenses::period::DatesForm) {
    let (from, to) = (form.from.date(), form.to.date());
    let fields = row().w_full().gap(16.0).items_start()
        .child(col().grow(1.0).w(0.0).child(crate::ui::DateInput::new(&form.from).label("From").inline(true).key("csv/dates/from")
            .build(k, layer, |s: &mut App| &mut dates_of(s).from)))
        .child(col().grow(1.0).w(0.0).child(crate::ui::DateInput::new(&form.to).label("Through").inline(true).key("csv/dates/to")
            .build(k, layer, |s: &mut App| &mut dates_of(s).to)));
    let preview = match (from, to) {
        (Some(a), Some(b)) if b < a => text(format!("Choose an end date on or after {}.", a.short())).font(k.ty.small).color(k.c.danger.fg).role("alert"),
        (Some(a), Some(b)) => {
            let p = crate::model::expenses::Period { from: a, to: b };
            let words = if d.snapshots {
                let rows = crate::model::csv::balance_rows(&s.data, p);
                format!("{}  \u{b7}  {}", plural(crate::model::csv::snapshot_count(&rows), "snapshot"), plural(rows.len(), "balance"))
            } else {
                let bills = s.csv_bills_in(p);
                let utilities = s.data.categories.iter().filter(|c| c.utility).map(|c| c.id).collect();
                let total: Money = bills.iter().filter_map(|b| b.visible_amount(d.filters.scope, d.filters.category, &utilities)).sum();
                format!("{}  \u{b7}  {}", plural(bills.len(), "bill"), total.format(s.money_fmt()))
            };
            text(words).font(theme::tabular(k.ty.ui)).color(k.c.text_base).role("status")
        }
        _ => rune::el(),
    };
    let ok = matches!((from, to), (Some(a), Some(b)) if a <= b);
    FormDialog::new("csv/dates", "Export dates").in_book(s, k).width(456.0).open(true)
        .privacy((!d.snapshots).then(|| crate::ui::privacy::dialog_notice(s, k, "csv/dates")).flatten())
        .field(fields)
        .field(preview.key("csv/dates/preview"))
        .field(text("These dates apply only to this export.").font(k.ty.small).color(k.c.text_muted).wrap())
        .submit_enabled(ok)
        .submit("Use dates", |s: &mut App, _: &mut Tx| {
            let Some(d) = &mut s.csv.dialog else { return };
            let Some(f) = &mut d.dates else { return };
            let (Some(from), Some(to)) = (f.from.validate(), f.to.validate()) else { return };
            if to < from { return; }
            let p = crate::model::expenses::Period { from, to };
            if d.snapshots { d.snap_period = Some(Choice::Dates(p)); d.snap_custom = Some(p); } else { d.period = Some(Choice::Dates(p)); d.custom = Some(p); }
            d.dates = None;
            d.error = None;
        })
        .on_cancel(|s: &mut App, _: &mut Tx| if let Some(d) = &mut s.csv.dialog { d.dates = None; })
        .build(k, layer);
}

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(d) = &s.csv.dialog else { return };
    if let Some(form) = &d.dates {
        return dates_dialog(s, k, layer, d, form);
    }
    let code = s.data.currency().map_or("", |c| c.code).to_owned();
    let dataset = SegmentedControl::new(&["Bills", "Snapshots"], Some(usize::from(d.snapshots))).label("What to export").width(None)
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| if let Some(d) = &mut s.csv.dialog { d.snapshots = i == 1; d.error = None; })
        .build(&theme::segments(k)).key("csv/dataset");
    let mut form = FormDialog::new("csv", "Export CSV").in_book(s, k).width(600.0).open(true)
        .privacy(crate::ui::privacy::dialog_notice(s, k, "csv"))
        .field(row().w_full().child(dataset))
        .field(col().w_full().gap(4.0).child(text("Period").font(k.ty.ui_medium).color(k.c.text_base)).child(period_select(s, k, layer, d)));
    if !d.snapshots && !d.filters.is_empty() {
        form = form.field(row().w_full().gap(8.0).items_center()
            .child(text(format!("Filtered to {}", filter_words(s, &d.filters))).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0))
            .child(crate::ui::buttons::section_action("Clear filters").on_press(|s: &mut App, _: &mut Tx| if let Some(d) = &mut s.csv.dialog { d.filters = Filters::default(); }).build(k).key("csv/clear-filters")));
    }
    if let Some((head, detail)) = &d.error {
        form = form.field(crate::ui::Banner::Error.row(k, true).key("csv/error").items_start().role("alert")
            .child(rune::icon(&icons::WARNING, 16.0).color(k.c.danger.fg))
            .child(col().grow(1.0).w(0.0).child(text(head.clone()).font(k.ty.ui_medium).color(k.c.text_base)).child(text(detail.clone()).font(k.ty.ui).color(k.c.text_base).wrap())));
    }
    let (mut form, rows) = if d.snapshots { snapshots_body(s, k, d, form, &code) } else { bills_body(s, k, d, form, &code) };
    if d.writing {
        form = form.field(text("Saving CSV\u{2026}").font(k.ty.small).color(k.c.text_muted).role("status"));
    }
    form.submit_enabled(rows > 0 && !d.writing)
        .submit("Choose location", |s: &mut App, tx: &mut Tx| s.choose_csv_location(tx))
        // Not while the file is being written: its answer belongs to this dialog.
        .on_cancel(|s: &mut App, _: &mut Tx| if !s.csv.dialog.as_ref().is_some_and(|d| d.writing) { s.csv.dialog = None })
        .build(k, layer);
}
