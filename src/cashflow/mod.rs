//! Cash flow (B2): what arrived against what was spent, month by month, and the receipts
//! themselves. Its own screen, fourth in the sidebar (View › Cash Flow ⌘4), with its own
//! period (B10's presets, apart from Expenses' and never past today).
//!
//! Income is only the receipts recorded here; spent is every logged bill once (loan payments
//! included, in full). Kept = income − spent and the savings rate = kept ÷ income, withheld
//! for a month known to be missing a loan payment (`model::loans`). Pay can fill a receipt's
//! draft (the owner's one exception to "Pay feeds nothing else"); it never records one.
//!
//! Keys are `cashflow/…`.

mod income;
mod loans;
mod months;
mod receipt_form;
mod source_input;
pub mod scenes;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod entry_tests;
#[cfg(test)]
mod stack_tests;
#[cfg(test)]
mod period_tests;
#[cfg(test)]
mod loan_tests;

use rune::{Cx, El, Tx, row};
use rune_kit::{Kit, Menu, MenuItem, SegmentedControl, SelectState};

use crate::instant::PickNow;
use crate::app::{App, Scene};
use crate::model::expenses::Period;
use crate::model::periods::{Choice, range_words};
use crate::model::{Date, ReceiptId};
use crate::ui::{Screen, TopBar, buttons, icons, page_gapped};

pub use receipt_form::ReceiptForm;

/// Cash flow's transient view state.
#[derive(Default)]
pub struct Ui {
    /// The Income list rather than By month.
    pub income: bool,
    /// A receipt just added on a date the period shown leaves out (B2 workflow 6).
    pub outside: Option<crate::model::ReceiptId>,
    /// Cash flow's own period; `None` follows the current year.
    pub period: Option<Choice>,
    pub period_menu: bool,
    pub dates: Option<crate::expenses::period::DatesForm>,
    pub last_dates: Option<Period>,
    /// The receipt form, while open.
    pub form: Option<ReceiptForm>,
    /// The kit may call the date edit lens on blur after Return closed the form.
    closed_date: crate::ui::DateDraft,
    /// The receipt waiting for delete confirmation.
    pub delete: Option<ReceiptId>,
    /// A receipt the form would record again: waiting for "Record again".
    pub duplicate: bool,
    /// The Income list's source filter (B9's key) and its menu.
    pub source: Option<String>,
    pub source_menu: SelectState,
    /// The month detail (78), by its first day.
    pub month: Option<Date>,
    /// The months review (68), by month, and its picker.
    pub review: Option<Date>,
    pub review_menu: SelectState,
    /// Loans without linked bills (B2: several loans with nothing linked, Review loans…).
    pub review_loans: bool,
    /// The Income list oldest first (its Date header toggles; newest first to start).
    pub oldest_first: bool,
    /// Link a bill (71): the debt and the month.
    pub link: Option<loans::LinkDialog>,
    /// The first month the compact table shows, counted back from the newest.
    pub page: usize,
    /// A month's receipts opened from its detail (B2 workflow 2): a temporary date chip over
    /// the Income list, with the period and source it set aside.
    pub drill: Option<IncomeDrill>,
}

/// The Income list's temporary dates, and what they set aside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncomeDrill {
    pub span: Period,
    pub period: Option<Choice>,
    pub source: Option<String>,
}

pub const SCENES: &[Scene] = scenes::SCENES;

impl Ui {
    /// The period chosen (a month's dates while its receipts are drilled into).
    pub fn choice(&self, today: Date) -> Choice {
        if let Some(d) = &self.drill {
            return Choice::Dates(d.span);
        }
        self.period.unwrap_or(Choice::Year(today.year()))
    }
}

impl App {
    /// Cash flow's dates: the period chosen, never past today.
    pub fn cashflow_span(&self) -> Period {
        let p = self.cashflow.choice(self.today).resolve(self.today);
        Period { from: p.from, to: p.to.min(self.today) }
    }

    /// The dates chosen as they are named: Cash flow's dates, or the chosen dates themselves
    /// when they haven't arrived yet (never a range that ends before it starts).
    pub fn cashflow_named_span(&self) -> Period {
        let span = self.cashflow_span();
        if span.from > span.to { self.cashflow.choice(self.today).resolve(self.today) } else { span }
    }

    pub fn set_cashflow_period(&mut self, choice: Choice) {
        // A period chosen ends a drill (and is kept).
        self.cashflow.drill = None;
        self.cashflow.outside = None;
        self.cashflow.period = Some(choice);
        self.cashflow.period_menu = false;
        self.cashflow.page = 0;
    }
}

/// The period picker: "Cash flow period, {selection}".
fn picker(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let ui = &s.cashflow;
    let choice = ui.choice(s.today);
    let label = choice.label();
    let trigger = rune_kit::Button::new(label.clone()).variant(rune_kit::ButtonVariant::Ghost)
        .trailing_with(|ink| rune::icon(&icons::CHEVRON_DOWN, 12.0).color(ink))
        .on_press(|s: &mut App, _: &mut Tx| s.cashflow.period_menu = !s.cashflow.period_menu)
        .build(k).key("cashflow/period-button")
        .label(format!("Cash flow period, {label}")).help(range_words(s.cashflow_named_span()));
    let mut m = Menu::new("cashflow/period").trigger(trigger).open(ui.period_menu).min_width(217.0).max_width(217.0)
        .focus_return("cashflow/period-button")
        .on_close(|s: &mut App| s.cashflow.period_menu = false);
    if ui.period_menu {
        let mut years: Vec<i32> = s.data.bill_years(s.today);
        years.extend(s.data.receipts.iter().map(|r| r.date.year()));
        years.sort_unstable_by(|a, b| b.cmp(a));
        years.dedup();
        m = m.group_label("Calendar years");
        for y in years {
            m = m.item(MenuItem::new(y.to_string()).key(format!("cashflow/period-{y}")).checked(choice == Choice::Year(y))
                .on_select(move |s: &mut App| s.set_cashflow_period(Choice::Year(y))));
        }
        m = m.separator().group_label("Through today")
            .item(MenuItem::new("Last 12 months").key("cashflow/period-last-12").checked(choice == Choice::Last12)
                .on_select(|s: &mut App| s.set_cashflow_period(Choice::Last12)))
            .separator()
            .item(MenuItem::new("Last 12 full months").key("cashflow/period-full-months").checked(choice == Choice::Last12Full)
                .on_select(|s: &mut App| s.set_cashflow_period(Choice::Last12Full)))
            .item(MenuItem::new("Choose dates\u{2026}").key("cashflow/period-dates").checked(matches!(choice, Choice::Dates(_)))
                .on_select(|s: &mut App| s.open_cashflow_dates()));
    }
    m.build(k, layer)
}

/// Link a bill and the months review, for screens that open them (Saved vs grew, the
/// Overview).
pub fn shared_dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    loans::dialogs(s, k, layer);
}

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    receipt_form::dialogs(s, k, layer);
    loans::dialogs(s, k, layer);
    if !loans::editing_from_review(s) {
        months::detail_dialog(s, k, layer);
    }
    months::dates_dialog(s, k, layer);
    let tabs = SegmentedControl::new(&["By month", "Income"], Some(usize::from(s.cashflow.income)))
        .label("Cash flow view").as_tabs().scrolls(false)
        .width(Some(crate::ui::theme::segments_width(k, &["By month", "Income"])))
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| {
            // Leaving the Income list ends a month's drill: its own period and source come back.
            if i == 0 {
                s.end_income_drill();
            }
            s.cashflow.income = i == 1;
        })
        .build(&crate::ui::theme::segments(k)).key("cashflow/view");
    let add_bill = buttons::secondary("Add bill\u{2026}").icon(&icons::PLUS)
        .on_press(|s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
        .build(k).key("cashflow/add-bill");
    let mut header = TopBar::new("Cash flow").context(picker(s, k, layer)).action(add_bill)
        .fixed_row(crate::ui::view_row("cashflow/view-row", tabs, None));
    let empty = s.data.receipts.iter().all(|r| !s.cashflow_span().contains(r.date));
    // With no receipt in the dates the page's own Add income… is the one primary button.
    if !empty {
        header = header.action(buttons::primary("Add income\u{2026}").icon(&icons::PLUS)
            .on_press(|s: &mut App, tx: &mut Tx| s.open_receipt_form(tx))
            .build(k).key("cashflow/add-income"));
    }
    let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
    let width = crate::ui::page_width(cx.window_size().0, sidebar);
    let compact = width < 682.0;
    let mut sections = if s.cashflow.income { income::page(s, k, layer, compact) } else { months::page(s, k, compact) };
    if s.cashflow.outside.is_some() {
        sections.insert(0, row().key("cashflow/outside").w_full().gap(10.0).items_center().role("status")
            .child(rune::text("Income added outside this period.").font(k.ty.ui).color(k.c.text_muted))
            .child(buttons::section_action("Show entry").on_press(crate::instant::switching(|s: &mut App, tx: &mut Tx| s.show_outside_receipt(tx))).build(k).key("cashflow/outside/show"))
            .child(buttons::section_action("Dismiss").on_press(|s: &mut App, _: &mut Tx| s.cashflow.outside = None).build(k).key("cashflow/outside/dismiss")));
    }
    header.over(page_gapped(k, "cashflow", if compact { 13.0 } else { 20.0 }, sections))
}

impl App {
    /// Show entry: Income on the receipt's calendar year, every source, the row in view.
    pub fn show_outside_receipt(&mut self, tx: &mut Tx) {
        let Some(id) = self.cashflow.outside.take() else { return };
        let Some(year) = self.data.receipt(id).map(|r| r.date.year()) else { return };
        self.cashflow.drill = None;
        self.cashflow.period = Some(Choice::Year(year));
        self.cashflow.source = None;
        self.cashflow.income = true;
        tx.scroll_center_in_instant("cashflow/page", format!("cashflow/receipt-{id}"));
        // The list builds only the rows in view: the focus lands once the row is shown.
        tx.focus_when_shown(format!("cashflow/receipt-{id}"), false);
    }
}

impl Ui {
    /// A dialog of Cash flow's is open (menu commands wait for it).
    pub fn dialog_open(&self) -> bool {
        self.form.is_some() || self.delete.is_some() || self.dates.is_some() || self.month.is_some() || self.review.is_some() || self.review_loans || self.link.is_some()
    }
}
