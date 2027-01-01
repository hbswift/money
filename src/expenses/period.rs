//! The Spending period (B10): the picker beside the title (calendar years, the last 12
//! months, the last 12 full months, Choose dates), the Choose dates dialog, and the line
//! above the figures that names the dates and what changes compare.
//!
//! The period is this session's, per open book (`expenses::Ui::period`): nothing of it is
//! saved, and opening another book starts again on the current year.

use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Kit, Menu, MenuEntry, MenuItem};

use crate::app::App;
use crate::model::expenses::{Period, Scope};
use crate::model::periods::{Choice, range_no_year, range_words, whole_month};
use crate::model::spending::{BillSelection, Window};
use crate::model::{Date, Money};
use crate::ui::{DateDraft, DateInput, FormDialog, icons, theme};

/// The Choose dates dialog's two dates.
#[derive(Clone, Debug)]
pub struct DatesForm {
    pub from: DateDraft,
    pub to: DateDraft,
}

/// The button beside the title that opens a menu of what the view shows: Spending's period
/// and Budgets' year are both this one, so the year sits in the same place, in the same type,
/// in both views.
pub fn trigger(k: &Kit, label: &str, on_press: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    Button::new(label.to_owned())
        .variant(ButtonVariant::Ghost)
        .trailing_with(|ink| rune::icon(&icons::CHEVRON_DOWN, 12.0).color(ink))
        .on_press(on_press)
        .build(k)
}

/// The picker beside the title: a menu named "Spending period, {selection}".
pub fn picker(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let ui = &s.expenses;
    let choice = ui.choice(s.today);
    let label = choice.label();
    let trigger = trigger(k, &label, |s: &mut App, _: &mut Tx| {
        s.expenses.period_menu = !s.expenses.period_menu;
        if !s.expenses.period_menu {
            s.expenses.period_month_menu = false;
        }
    })
        .key("expenses/period-button")
        .label(format!("Spending period, {label}"))
        .help(range_words(choice.resolve(s.today)));
    let mut m = Menu::new("expenses/period")
        .trigger(trigger)
        .open(ui.period_menu)
        .min_width(217.0)
        .max_width(217.0)
        .focus_return("expenses/period-button")
        .on_close(|s: &mut App| {
            s.expenses.period_menu = false;
            s.expenses.period_month_menu = false;
        });
    if ui.period_menu {
        let bill_months = s.data.bill_months(s.today);
        let in_months = matches!(choice, Choice::Dates(p) if bill_months.iter().any(|&first| whole_month(first) == p));
        let months: Vec<MenuEntry> = bill_months.into_iter().map(|first| {
            let p = whole_month(first);
            MenuEntry::item(
                MenuItem::new(format!("{} {}", first.month_long(), first.year()))
                    .key(format!("expenses/period-month-{}-{:02}", first.year(), first.month()))
                    .checked(choice == Choice::Dates(p))
                    .on_select_tx(move |s: &mut App, tx: &mut Tx| s.choose_spending_period(Choice::Dates(p), tx)),
            )
        }).collect();
        m = m.group_label("Calendar years");
        for year in s.data.bill_years(s.today) {
            m = m.item(MenuItem::new(year.to_string()).key(format!("expenses/period-{year}"))
                .checked(choice == Choice::Year(year))
                .on_select_tx(move |s: &mut App, tx: &mut Tx| s.choose_spending_period(Choice::Year(year), tx)));
        }
        let all = s.data.all_years(s.today);
        m = m.item(MenuItem::new("All years").key("expenses/period-all").checked(matches!(choice, Choice::All(_)))
            .on_select_tx(move |s: &mut App, tx: &mut Tx| s.choose_spending_period(Choice::All(all), tx)));
        m = m.separator().group_label("Through today")
            .item(MenuItem::new("Last 12 months").key("expenses/period-last-12").checked(choice == Choice::Last12)
                .on_select_tx(|s: &mut App, tx: &mut Tx| s.choose_spending_period(Choice::Last12, tx)))
            .separator()
            .item(MenuItem::new("Last 12 full months").key("expenses/period-full-months").checked(choice == Choice::Last12Full)
                .on_select_tx(|s: &mut App, tx: &mut Tx| s.choose_spending_period(Choice::Last12Full, tx)))
            .item(MenuItem::new("Month").key("expenses/period-month").checked(in_months)
                .submenu(months, ui.period_month_menu)
                .on_submenu(|s: &mut App, open| s.expenses.period_month_menu = open))
            .item(MenuItem::new("Choose dates\u{2026}").key("expenses/period-dates").checked(matches!(choice, Choice::Dates(_)) && !in_months)
                .on_select(|s: &mut App| s.open_choose_dates()));
    }
    m.build(k, layer)
}

/// The Choose dates dialog (64, 65): From and Through, a preview of what they hold, and Show
/// spending, off while the dates are incomplete or reversed.
pub fn dates_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(form) = &s.expenses.dates else { return };
    // Dates only choose what is shown: usable in a book that can't be changed.
    let _looking = crate::ui::edits::looking();
    let (from, to) = (form.from.date(), form.to.date());
    let fields = row().w_full().gap(16.0).items_start()
        .child(col().grow(1.0).w(0.0).child(DateInput::new(&form.from).label("From").inline(true).key("expenses/dates/from")
            .build(k, layer, |s: &mut App| &mut s.expenses.dates.get_or_insert_with(|| blank(s.today)).from)))
        .child(col().grow(1.0).w(0.0).child(DateInput::new(&form.to).label("Through").inline(true).key("expenses/dates/to")
            .build(k, layer, |s: &mut App| &mut s.expenses.dates.get_or_insert_with(|| blank(s.today)).to)));
    let preview = match (from, to) {
        (Some(a), Some(b)) if b < a => Some(crate::ui::Banner::error_alert(k, &format!("Choose an end date on or after {}.", a.short())).key("expenses/dates/error")),
        (Some(a), Some(b)) => {
            let p = Period { from: a, to: b };
            let sel = BillSelection::new(s.expenses.scope, s.expenses.tags.clone());
            let utilities = s.data.utility_id_set();
            let (mut n, mut sum) = (0usize, Money::ZERO);
            for bill in s.data.selected_bills(p, &sel) {
                n += 1;
                sum += bill.scope_amount(sel.scope, &utilities);
            }
            Some(preview(k, &crate::model::book::plural(n, "bill"), &sum.format(s.money_fmt()), &range_words(p)))
        }
        _ => None,
    };
    let ok = matches!((from, to), (Some(a), Some(b)) if a <= b);
    let mut dialog = FormDialog::new("expenses/dates", "Choose dates")
        .in_book(s, k)
        .width(456.0)
        .open(true)
        .privacy(crate::ui::privacy::dialog_notice(s, k, "expenses/dates"))
        .field(fields);
    if let Some(preview) = preview {
        dialog = dialog.field(preview);
    }
    dialog
        .field(row().w_full().gap(8.0).items_start()
            .child(rune::icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
            .child(text("Both dates are included. A custom period stays fixed. Last 12 months moves forward daily.")
                .font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0)))
        .submit_enabled(ok)
        .submit("Show spending", |s: &mut App, tx: &mut Tx| s.submit_choose_dates(tx))
        .on_cancel(|s: &mut App, _: &mut Tx| s.expenses.dates = None)
        .build(k, layer);
}

fn blank(today: Date) -> DatesForm {
    DatesForm { from: DateDraft::new(today), to: DateDraft::new(today) }
}

fn preview(k: &Kit, count: &str, sum: &str, range: &str) -> El {
    row().key("expenses/dates/preview").w_full().gap(12.0).items_center().py(12.0).px(12.0).radius(8.0).fill(theme::tint(k)).role("status")
        .label(format!("{range}: {count}, {sum}"))
        .child(text(count.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0))
        .child(text(sum.to_owned()).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base).single_line())
}

/// One to ten in words, numerals after.
fn count_words(n: i64) -> String {
    const WORDS: [&str; 11] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
    usize::try_from(n).ok().and_then(|i| WORDS.get(i)).map_or_else(|| n.to_string(), |w| (*w).to_owned())
}

/// `Nov 21 – 30, 2025`: a span inside one month said once.
fn span(p: Period) -> String {
    if p.from.year() == p.to.year() && p.from.month() == p.to.month() && p.from != p.to {
        return format!("{} {} \u{2013} {}, {}", p.from.month_short(), p.from.day(), p.to.day(), p.to.year());
    }
    range_words(p)
}

/// What the "Which dates are compared?" note says, paragraph by paragraph, with the two
/// amount rows as `(range, amount)` pairs.
pub struct Note {
    pub before: Vec<String>,
    pub rows: Vec<(String, String)>,
    pub after: Vec<String>,
}

/// Builds the "Which dates are compared?" note from already-computed totals (no bill scans).
pub fn note_with(
    s: &App,
    w: &Window,
    has_last: bool,
    full: Money,
    this: Money,
    prior: Money,
    first_bill: Option<Date>,
) -> Note {
    let sym = s.money_fmt();
    let Some(last) = w.last.filter(|_| has_last) else {
        return Note { before: vec!["There are no earlier bills for these dates. Money shows the full total without a change.".into()], rows: Vec::new(), after: Vec::new() };
    };
    let mut before = Vec::new();
    let mut after = Vec::new();
    if let (Some(first), Some(_)) = (first_bill, w.since) {
        let original = w.full.from.with_year(w.full.from.year() - 1);
        let months = crate::model::periods::buckets(Period { from: original, to: last.from.add_days(-1) }).len();
        if s.expenses.tags.is_active() {
            before.push(format!("The first matching bill is dated {}.", first.short()));
        } else if months > 1 {
            before.push("Tracking began after the earlier period started.".into());
        } else {
            before.push(format!("{}\u{2019}s first bill is dated {}. There\u{2019}s no earlier {} to compare.", s.book_name(), first.short(), original.month_long()));
        }
    } else {
        before.push("The same dates are used in both years.".into());
    }
    if last.to >= w.this.from {
        before.push("These ranges share some dates.".into());
    }
    let rows = vec![
        (range_words(w.this), this.format(sym)),
        (range_words(last), prior.format(sym)),
        ("Change".to_owned(), (this - prior).format_signed(sym)),
    ];
    if w.this.from > w.full.from {
        let cut = Period { from: w.full.from, to: w.this.from.add_days(-1) };
        let days = cut.from.days_until(cut.to) + 1;
        let tail = if days == 1 { "That day is omitted only from changes.".to_owned() } else { format!("Those {} days are omitted only from changes.", count_words(days)) };
        after.push(format!("The full {} includes {} from {}. {tail}", full.format(sym), (full - this).format(sym), span(cut)));
    }
    Note { before, rows, after }
}

/// The line over the figures on a non-calendar page using pre-computed totals (zero bill scans).
#[allow(clippy::too_many_arguments)]
pub fn date_line_for(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    w: &Window,
    compact: bool,
    has_last: bool,
    full: Money,
    this: Money,
    prior: Money,
    first_bill: Option<Date>,
) -> El {
    let mut left = row().gap(8.0).items_center().shrink().min_w(0.0)
        .child(text(range_words(w.full)).font(k.ty.ui_medium).color(k.c.text_base).single_line());
    if !compact {
        left = left.child(text(w.choice.kind_words()).font(k.ty.ui).color(k.c.text_muted).single_line());
    }
    let long = w.this.from.add_months(12) <= w.this.to;
    let words = match (has_last, compact, long) {
        (false, _, _) => "No earlier period to compare".to_owned(),
        (true, true, _) => format!("Changes use {}.", range_no_year(w.this)),
        (true, false, true) => "Changes compare the same dates one year earlier.".to_owned(),
        (true, false, false) => format!("Changes compare {} in both years.", range_no_year(w.this)),
    };
    let note = note_with(s, w, has_last, full, this, prior, first_bill);
    let tip = crate::ui::info::info_tip_rows(k, layer, "expenses/compared", "Which dates are compared?", &note.before, &note.rows, &note.after,
        s.expenses.period_info, |s: &mut App, open| s.expenses.period_info = open);
    let right = row().gap(8.0).items_center().shrink().min_w(0.0)
        .child(text(words).font(k.ty.ui).color(k.c.text_muted).wrap().shrink().min_w(0.0))
        .child(tip);
    row().key("expenses/period-line").w_full().min_h(24.0).gap(16.0).items_center().flex_wrap().justify_between()
        .label(format!("{} {}", range_words(w.full), w.choice.kind_words()))
        .child(left).child(right)
}

/// The line over the figures on a non-calendar page (62): the dates and their kind, and what
/// changes compare with the "i".
pub fn date_line(s: &App, k: &Kit, layer: &mut Vec<El>, w: &Window, compact: bool) -> El {
    let scope = s.expenses.scope;
    let sel = BillSelection::new(scope, s.expenses.tags.clone());
    let has_last = w.last.is_some_and(|p| s.data.has_selected_bills(p, &sel));
    let (full, this, prior) = match w.last.filter(|_| has_last) {
        Some(last) => (s.data.selected_total(w.full, &sel), s.data.selected_total(w.this, &sel), s.data.selected_total(last, &sel)),
        None => (Money::ZERO, Money::ZERO, Money::ZERO),
    };
    let first = has_last.then(|| s.data.first_bill_date_for(&sel.tags)).flatten();
    date_line_for(s, k, layer, w, compact, has_last, full, this, prior, first)
}

impl App {
    /// The period the Spending page shows.
    pub fn set_spending_period(&mut self, choice: Choice) {
        // Choosing a period ends a drill's temporary dates (Gemini 7: the choice would be hidden).
        // On Trends, drop the drill without restoring pre-drill Spending scope/tags (`return_to`
        // keeps the full drill for Back/Escape).
        if self.expenses.view == super::View::Trends {
            self.expenses.drill = None;
        } else {
            self.end_drill();
        }
        self.expenses.outside = None;
        self.expenses.period = Some(choice);
        self.expenses.period_menu = false;
        self.expenses.period_month_menu = false;
        self.expenses.period_info = false;
        self.expenses.hover = None;
        self.expenses.flow.close_overflow();
        self.expenses.flow.category_from = None;
        self.prune_what_changed_state();
        self.prune_trends_state();
    }

    /// All years goes on reaching from the first bill to the last as bills change.
    pub fn keep_all_years(&mut self) {
        if matches!(self.expenses.period, Some(Choice::All(_))) {
            self.expenses.period = Some(Choice::All(self.data.all_years(self.today)));
        }
    }

    /// A period chosen from the menu: [`App::set_spending_period`], whose ending a drill may
    /// put back the lower tab or the payee shown, so its commit is landed when it does
    /// (`crate::instant`; a plain change of period keeps its motion).
    pub fn choose_spending_period(&mut self, choice: Choice, tx: &mut Tx) {
        self.set_spending_period(choice);
        self.land_switch(tx);
    }

    /// Choose dates: the dialog, prefilled with the last fixed range or the dates shown.
    pub fn open_choose_dates(&mut self) {
        self.expenses.period_menu = false;
        self.expenses.period_month_menu = false;
        let p = self.expenses.last_dates.unwrap_or_else(|| self.expenses.choice(self.today).resolve(self.today));
        self.expenses.dates = Some(DatesForm { from: DateDraft::new(p.from), to: DateDraft::new(p.to) });
    }

    /// Show spending: both dates at once, or nothing while they're incomplete or reversed.
    pub fn submit_choose_dates(&mut self, tx: &mut Tx) {
        let Some(f) = &mut self.expenses.dates else { return };
        let (from, to) = (f.from.validate(), f.to.validate());
        let (Some(from), Some(to)) = (from, to) else { return };
        if to < from {
            return;
        }
        let p = Period { from, to };
        self.expenses.dates = None;
        self.expenses.last_dates = Some(p);
        self.choose_spending_period(Choice::Dates(p), tx);
    }
}

/// "Bill added outside this period." with Show bill: above the page's figures, so it is there
/// with no bill in the period and on every tab (B10).
pub fn outside_line(s: &App, k: &Kit) -> Option<El> {
    s.outside_bill()?;
    Some(row().key("expenses/outside").w_full().gap(8.0).items_center().role("status")
        .child(text("Bill added outside this period.").font(k.ty.ui).color(k.c.text_muted))
        .child(crate::ui::buttons::section_action("Show bill").on_press(crate::instant::switching(|s: &mut App, tx: &mut Tx| s.show_outside_bill(tx))).build(k).key("expenses/outside/show"))
        .child(crate::ui::buttons::section_action("Dismiss").on_press(|s: &mut App, _: &mut Tx| s.expenses.outside = None).build(k).key("expenses/outside/dismiss")))
}

/// A period with no bills at all (66): what it covers, and two ways on.
pub fn no_bills(s: &App, k: &Kit, w: &Window) -> El {
    // One day is said as a day, never "from Jan 1 through Jan 1, 2027".
    let message = if w.full.from == w.full.to {
        format!("{} has no bills on {}. Choose another period or log a bill.", s.book_name(), w.full.to.short())
    } else {
        format!(
            "{} has no bills from {} through {}. Choose another period or log a bill.",
            s.book_name(),
            if w.full.from.year() == w.full.to.year() { format!("{} {}", w.full.from.month_short(), w.full.from.day()) } else { w.full.from.short() },
            w.full.to.short()
        )
    };
    crate::ui::EmptyState::new("No bills for these dates", message)
        .icon(&icons::CALENDAR)
        .before_action("expenses/period-empty-choose", "Choose dates", |s: &mut App, _: &mut Tx| s.open_choose_dates())
        .before_edit_action("expenses/import-csv", "Import CSV", |s: &mut App, _: &mut Tx| s.open_csv_import(false))
        .action_icon(&icons::PLUS)
        .action("expenses/period-empty-add", "Add bill", |s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
        .build(k)
        .key("expenses/period-empty")
}

/// In place of the chart and tables for a year with no bills (in scope).
pub(super) fn no_bills_in_year(s: &App, k: &Kit, year: i32) -> El {
    let scope = s.expenses.scope;
    let (title, mut message) = match scope {
        Scope::All => (format!("No bills in {year}"), format!("Bills you log dated {year} show up here.")),
        Scope::Utilities => (
            format!("No utility bills in {year}"),
            format!("Bills in utility categories dated {year} show up here. Switch to All spending to see the rest."),
        ),
    };
    let cmp = s.data.comparison(year, s.today);
    let last = s.data.total(cmp.last, scope);
    if cmp.to_date && s.data.has_bills(cmp.last, scope) {
        let what = if scope == Scope::Utilities { "utility bills" } else { "bills" };
        message = format!("{message} By {} you had logged {} of {what}.", cmp.last.to.short(), last.format(s.money_fmt()));
    }
    crate::ui::EmptyState::new(title, message)
        .icon(&icons::EXPENSES)
        .before_edit_action("expenses/import-csv", "Import CSV", |s: &mut App, _: &mut Tx| s.open_csv_import(false))
        .action("expenses/year-empty-add", "Add bill", |s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
        .build(k)
        .key("expenses/year-empty")
}

/// `Spent in 12 months`, `Spent in this period`: the strip's first title off the calendar.
pub fn spent_title(choice: Choice) -> &'static str {
    match choice {
        Choice::Dates(_) => "Spent in this period",
        Choice::All(_) => "Spent in all years",
        _ => "Spent in 12 months",
    }
}

/// `in 12 months` / `in this period`, for the utilities-only titles.
pub fn in_period(choice: Choice) -> &'static str {
    match choice {
        Choice::Dates(_) => "in this period",
        Choice::All(_) => "in all years",
        _ => "in 12 months",
    }
}

/// A bucket's axis label: the end months with a year (`Nov ’25`), every January with one on
/// a long period, other months short; thinned so labels don't collide.
pub fn axis_labels(buckets: &[(Date, Date)], width: f32) -> Vec<String> {
    let n = buckets.len();
    let long = n > 13;
    let every = if n == 0 { 1 } else { ((n as f32 * 34.0) / width.max(1.0)).ceil().max(1.0) as usize };
    let labels = buckets.iter().enumerate().map(|(i, (from, _))| {
        let end = i == 0 || i + 1 == n;
        let year = format!("{} \u{2019}{:02}", from.month_short(), from.year().rem_euclid(100));
        if n <= 12 && !long && buckets.first().is_some_and(|b| b.0.month() == 1) {
            return from.month_short().to_owned();
        }
        if (end && n > 1) || (long && from.month() == 1) { year }
        else if every > 1 && i % every != 0 { String::new() }
        else { from.month_short().to_owned() }
    }).collect::<Vec<String>>();
    // Neighbours that would collide: a label with a year next to another label gives way
    // (the last end month never does).
    let mut out = labels;
    for i in 1..n {
        let (a, b) = (out[i - 1].len(), out[i].len());
        if a == 0 || b == 0 || (a < 5 && b < 5) || n <= 13 {
            continue;
        }
        if i + 1 == n { out[i - 1].clear() } else { out[i].clear() }
    }
    out
}

/// A bucket's accessible name: `{dates}, total {a}, utilities {b}, other spending {c}, prior
/// year {d}` (or `no prior record`).
pub fn bucket_words(from: Date, to: Date, total: Money, utilities: Money, prior: Option<Money>, sym: crate::model::MoneyFmt<'_>) -> String {
    let dates = if from.day() == 1 && to == to.last_of_month() { from.month_year() } else { span(Period { from, to }) };
    let prior = prior.map_or_else(|| "no prior record".to_owned(), |p| format!("prior year {}", p.format(sym)));
    format!("{dates}, total {}, utilities {}, other spending {}, {prior}", total.format(sym), utilities.format(sym), (total - utilities).format(sym))
}
