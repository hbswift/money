//! Add income / Edit income (21, 72): the amount that arrived, its source, date and note.
//! With people in Pay, one button each fills the amount and source from Pay's take-home per
//! payday (the owner's exception to "Pay feeds nothing else"): it only fills the draft, and
//! the receipt saved keeps no link to Pay.

use rune::{El, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, TextInput};

use crate::app::App;
use crate::model::income::ReceiptInput;
use crate::model::{Date, Money, ReceiptId};
use crate::ui::{AmountDraft, ConfirmDialog, DateDraft, DateInput, FormDialog, TextDraft, theme};

const HELP: &str = "Enter what arrived after deductions.";
const FROM_PAY: &str = "Pay\u{2019}s take-home per payday. Check it against what arrived.";

/// The receipt form while open.
#[derive(Clone, Debug, Default)]
pub struct ReceiptForm {
    pub editing: Option<ReceiptId>,
    pub amount: AmountDraft,
    pub source: TextDraft,
    pub date: DateDraft,
    pub note: TextDraft,
    /// The line under the amount.
    pub hint: String,
    /// Receipts saved since the form opened (Add another).
    pub added: Vec<ReceiptId>,
    /// Save and stay was asked for (kept while a duplicate is confirmed).
    pub stay: bool,
    /// Source's suggestions: the highlighted one, and whether Escape (or a choice) shut them
    /// (`cashflow::source_input`).
    pub source_pick: usize,
    pub source_closed: bool,
}

fn form(s: &mut App) -> &mut ReceiptForm {
    s.cashflow.form.get_or_insert_with(ReceiptForm::default)
}

impl App {
    /// File › Add Income… and the page's button: the receipt form dated today.
    pub fn open_receipt_form(&mut self, tx: &mut Tx) {
        let hint = if self.data.pay.people.is_empty() { HELP } else { FROM_PAY };
        self.cashflow.form = Some(ReceiptForm { date: DateDraft::new(self.today), hint: hint.into(), ..ReceiptForm::default() });
        tx.focus_when_shown("cashflow/receipt/amount", true);
    }

    /// Use a recent entry: its source, amount and note, today's date, the amount selected.
    pub fn open_receipt_from(&mut self, source: &str, amount: Money, note: &str, date: Date, tx: &mut Tx) {
        let mut a = AmountDraft::grouped(Some(amount));
        let n = a.edit.text.len();
        a.edit.set_selection(0, n);
        self.cashflow.form = Some(ReceiptForm {
            amount: a,
            source: TextDraft::new(source),
            note: TextDraft::new(note),
            date: DateDraft::new(self.today),
            hint: format!("From {}  \u{b7}  {HELP}", date_short(date, self.today)),
            ..ReceiptForm::default()
        });
        tx.focus_when_shown("cashflow/receipt/amount", true);
    }

    /// Edit income: the receipt's values.
    pub fn open_edit_receipt(&mut self, id: ReceiptId, tx: &mut Tx) {
        let Some(r) = self.data.receipt(id).cloned() else { return };
        self.cashflow.form = Some(ReceiptForm {
            editing: Some(id),
            amount: AmountDraft::new(Some(r.amount)),
            source: TextDraft::new(&r.source),
            note: TextDraft::new(&r.note),
            date: DateDraft::new(r.date),
            hint: HELP.into(),
            ..ReceiptForm::default()
        });
        tx.focus_when_shown("cashflow/receipt/amount", true);
    }

    /// A Pay button: the person's take-home per payday and name in the amount and source.
    pub fn fill_receipt_from_pay(&mut self, person: crate::model::PersonId, tx: &mut Tx) {
        let today = self.today;
        let Some(p) = self.data.pay.people.iter().find(|p| p.id == person) else { return };
        let Some(amount) = self.data.payday_take_home(p, today).filter(|m| m.is_positive()) else { return };
        let name = p.name.clone();
        let f = form(self);
        f.amount = AmountDraft::grouped(Some(amount));
        let n = f.amount.edit.text.len();
        f.amount.edit.set_selection(0, n);
        f.source = TextDraft::new(&name);
        f.hint = FROM_PAY.into();
        tx.focus("cashflow/receipt/amount", true);
    }

    /// Add income / Save changes (and Add another when `stay`): validated; an identical
    /// receipt asks "Record this income again?" first unless `again`.
    pub fn save_receipt(&mut self, stay: bool, again: bool) -> Option<ReceiptId> {
        let symbol = self.symbol().to_owned();
        let today = self.today;
        let f = self.cashflow.form.as_mut()?;
        f.stay = stay;
        let amount = f.amount.validate(&symbol, false);
        if amount.is_some_and(|a| !a.is_positive()) {
            f.amount.error = Some("Enter a positive amount.".into());
        }
        let date = f.date.validate();
        if date.is_some_and(|d| d > today) {
            f.date.error = Some("Enter a date on or before today.".into());
        }
        let source = f.source.value().trim().to_owned();
        f.source.error = (source.chars().count() > 80).then(|| "Use at most 80 characters.".into());
        let note = f.note.value().trim().to_owned();
        f.note.error = (note.chars().count() > 240).then(|| "Use at most 240 characters.".into());
        if f.amount.error.is_some() || f.date.error.is_some() || f.source.error.is_some() || f.note.error.is_some() {
            return None;
        }
        let (Some(amount), Some(date)) = (amount, date) else { return None };
        let input = ReceiptInput { date, amount, source, note };
        let editing = f.editing;
        if !again && self.data.duplicate_receipt(&input, editing).is_some() {
            self.cashflow.duplicate = true;
            return None;
        }
        self.cashflow.duplicate = false;
        match editing {
            Some(id) => {
                self.edit(|d| d.update_receipt(id, input));
                self.cashflow.form = None;
                Some(id)
            }
            None => {
                let kept = (input.date, input.source.clone());
                let id = self.edit(|d| d.add_receipt(input));
                // Outside the period shown: it stays, and says so (B2 workflow 6).
                self.cashflow.outside = (self.route == crate::app::Route::CashFlow && !self.cashflow_span().contains(kept.0)).then_some(id);
                if stay {
                    let f = form(self);
                    f.added.push(id);
                    f.amount = AmountDraft::default();
                    f.note = TextDraft::default();
                    f.date = DateDraft::new(kept.0);
                    f.source = TextDraft::new(&kept.1);
                } else {
                    self.cashflow.form = None;
                }
                Some(id)
            }
        }
    }

    /// Delete entry, confirmed.
    pub fn confirm_delete_receipt(&mut self) {
        if let Some(id) = self.cashflow.delete.take() {
            self.edit(|d| d.delete_receipt(id));
            self.cashflow.form = None;
        }
    }
}

fn date_short(d: Date, today: Date) -> String {
    if d.year() == today.year() { format!("{} {}", d.month_short(), d.day()) } else { d.short() }
}

fn detail(k: &Kit, entry: &TextDraft, label: &str, key: &str, get: fn(&mut ReceiptForm) -> &mut TextDraft) -> El {
    let style = theme::body(14.0, 520.0, 19.0);
    let shown = if entry.edit.text.is_empty() { "Optional" } else { &entry.edit.text };
    let space = (260.0 - rune::text::measure(shown, &[], style, None).0.ceil() - 25.0).max(0.0);
    TextInput::new(&entry.edit).disabled(crate::ui::edits::locked()).label(label).placeholder("Optional")
        .text_style(style).plain().width(Some(260.0)).height(36.0).leading(el().w(space))
        .invalid(entry.error.is_some())
        .on_edit(move |s: &mut App| &mut get(form(s)).edit)
        // Typing clears the field's error, as every other field does.
        .on_change(move |s: &mut App, _: &mut Tx| get(form(s)).error = None)
        .build(k).key(key.to_owned()).mr(-8.0)
}

fn line(k: &Kit, label: &str, value: El, error: Option<&String>, last: bool) -> El {
    let mut l = col().w_full().child(row().w_full().gap(8.0).min_h(49.0).items_center()
        .child(text(label.to_owned()).font(theme::body(14.0, 450.0, 19.0)).color(k.c.text_muted))
        .child(col().grow(1.0).w(0.0).min_w(0.0).items_end().child(value)));
    if let Some(e) = error {
        l = l.child(row().w_full().justify_end().pb(6.0).child(text(e.clone()).font(k.ty.small).color(k.c.danger.fg).role("alert")));
    }
    if last { l } else { l.border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak) }
}

pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if let Some(f) = &s.cashflow.form {
        receipt_dialog(s, k, layer, f);
    }
    if s.cashflow.duplicate && let Some(f) = &s.cashflow.form {
        let words = format!("There\u{2019}s already an entry for {} on {} for {}.",
            if f.source.value().trim().is_empty() { "Income" } else { f.source.value().trim() },
            f.date.date().map(|d| d.short()).unwrap_or_default(),
            f.amount.parse(s.symbol(), false).map(|m| m.format(s.symbol())).unwrap_or_default());
        let stay = f.stay;
        ConfirmDialog::new("cashflow/duplicate", "Record this income again?", words).width(420.0).open(true).cancel_is_default()
            .confirm("Record again", move |s: &mut App, _: &mut Tx| { s.save_receipt(stay, true); })
            .on_cancel(|s: &mut App, _: &mut Tx| s.cashflow.duplicate = false)
            .build(k, layer);
    }
    if let Some(r) = s.cashflow.delete.and_then(|id| s.data.receipt(id)) {
        ConfirmDialog::new("cashflow/delete-receipt", "Delete this income entry?",
            format!("{} \u{b7} {} \u{b7} {} will be removed from Cash flow. Your bills and balances won\u{2019}t change.", r.source_label(), r.date.short(), r.amount.format(s.symbol())))
            .width(420.0).open(true).cancel_is_default()
            .confirm("Delete entry", |s: &mut App, _: &mut Tx| s.confirm_delete_receipt())
            .on_cancel(|s: &mut App, _: &mut Tx| s.cashflow.delete = None)
            .build(k, layer);
    }
}

fn receipt_dialog(s: &App, k: &Kit, layer: &mut Vec<El>, f: &ReceiptForm) {
    let editing = f.editing.is_some();
    let sym = s.symbol();
    let a = &f.amount;
    let shown = if a.edit.text.is_empty() { "0.00".to_owned() } else { crate::model::grouping::drawn(&a.edit.text) };
    let shown = shown.as_str();
    let measure = |size| rune::text::measure(shown, &[], theme::display(size), None).0.ceil() + rune::text::measure(sym, &[], theme::display(size * 0.86), None).0.ceil();
    let size = (45.0 * (364.0 / measure(45.0)).min(1.0)).max(21.0);
    let width = (measure(size) + 29.0).min(400.0);
    let input = TextInput::new(&a.edit).disabled(crate::ui::edits::locked())
        .label("Income amount").description(a.error.as_deref().unwrap_or(&f.hint)).placeholder("0.00")
        .plain().caret_color(theme::blue(k)).text_style(theme::display(size)).width(Some(width)).height(56.0)
        .leading(text(sym.to_owned()).font(theme::display(size * 0.86)).color(k.c.text_muted).mr(-4.0))
        .invalid(a.error.is_some())
        .replace_ranges(crate::ui::grouping::commas(&a.edit.text))
        .on_edit(|s: &mut App| &mut form(s).amount.edit)
        .on_change(|s: &mut App, _: &mut Tx| {
            let a = &mut form(s).amount;
            crate::ui::grouping::draw(&mut a.edit, &mut a.prior);
            a.error = None;
        })
        .build(k).key("cashflow/receipt/amount");
    let mut top = col().w_full().items_center().pt(5.0).pb(6.0).gap(2.0)
        .child(text("Amount").font(k.ty.ui_medium).color(k.c.text_muted))
        .child(input);
    match &a.error {
        Some(e) => top = top.child(text(e.clone()).font(k.ty.small).color(k.c.danger.fg).role("alert")),
        None => top = top.child(text(f.hint.clone()).font(k.ty.small).color(k.c.text_muted).wrap()),
    }
    if !editing && !s.data.pay.people.is_empty() {
        let mut pay = row().gap(10.0).flex_wrap().justify_center().pt(8.0);
        for p in &s.data.pay.people {
            let id = p.id;
            let amount = s.data.payday_take_home(p, s.today).filter(|m| m.is_positive());
            let label = match amount { Some(m) => format!("{}  \u{b7}  {}", p.name, m.format(sym)), None => p.name.clone() };
            let mut b = Button::new(label).variant(ButtonVariant::Neutral).control_size(ControlSize::Small).disabled(amount.is_none() || crate::ui::edits::locked())
                .on_press(move |s: &mut App, tx: &mut Tx| s.fill_receipt_from_pay(id, tx)).build(k).key(format!("cashflow/receipt/pay-{id}"));
            b = match amount {
                Some(m) => b.label(format!("Fill income from {}, {} take-home per payday", p.name, m.format(sym))),
                None => b.append_control_description("No positive take-home amount is available. Enter what arrived."),
            };
            pay = pay.child(b);
        }
        top = top.child(pay);
    }
    let date = DateInput::new(&f.date).inline(false).label("Date").key("cashflow/receipt/date")
        .build_with_submit(k, layer, |s: &mut App| {
            let ui = &mut s.cashflow;
            ui.form.as_mut().map_or(&mut ui.closed_date, |f| &mut f.date)
        }, |s| { s.save_receipt(false, false); });
    let sources = super::source_input::shown(s, f);
    let details = col().w_full().px(15.0).radius(14.0).fill(theme::card_fill(k)).border(1.0, k.c.border_weak)
        .child(line(k, "Source", source_field(k, f, &sources), f.source.error.as_ref(), false))
        // The date field says its own error.
        .child(line(k, "Date", date, None, false))
        .child(line(k, "Note", detail(k, &f.note, "Note", "cashflow/receipt/note", |f| &mut f.note), f.note.error.as_ref(), true));
    let mut d = FormDialog::new("cashflow/receipt", if editing { "Edit income" } else { "Add income" })
        .in_book(s, k).width(462.0).open(true)
        .field(top).field(details.mb(8.0));
    if let Some(id) = f.editing {
        d = d.field(row().w_full().child(crate::ui::buttons::row_edit("Delete\u{2026}")
            .on_press(move |s: &mut App, _: &mut Tx| s.cashflow.delete = Some(id)).build(k).key("cashflow/receipt/delete")))
            .submit("Save changes", |s: &mut App, _: &mut Tx| { s.save_receipt(false, false); });
    } else {
        d = d.secondary("Add another", |s: &mut App, tx: &mut Tx| {
            if s.save_receipt(true, false).is_some() { tx.focus("cashflow/receipt/amount", true); }
        }).submit("Add income", |s: &mut App, _: &mut Tx| { s.save_receipt(false, false); });
    }
    if let Some(last) = f.added.last().and_then(|id| s.data.receipt(*id)) {
        d = d.saved(Some(format!("Saved {} \u{b7} {} \u{b7} {}", f.added.len(), last.source_label(), last.amount.format(sym)))).cancel_label("Done");
    }
    let _ = el();
    d.on_cancel(|s: &mut App, _: &mut Tx| s.cashflow.form = None).build(k, layer);
    // The suggestions hang above the dialog.
    layer.extend(super::source_input::list(k, f, &sources));
}

/// Source, with its suggestions' keys caught before the field (and the dialog) take them.
fn source_field(k: &Kit, f: &ReceiptForm, sources: &[String]) -> El {
    let style = theme::body(14.0, 520.0, 19.0);
    let entry = &f.source;
    let shown = if entry.edit.text.is_empty() { "Optional" } else { &entry.edit.text };
    let space = (260.0 - rune::text::measure(shown, &[], style, None).0.ceil() - 25.0).max(0.0);
    let mut input = TextInput::new(&entry.edit).disabled(crate::ui::edits::locked()).label("Source").placeholder("Optional")
        .text_style(style).plain().width(Some(260.0)).height(36.0).leading(el().w(space))
        .invalid(entry.error.is_some())
        .on_edit(|s: &mut App| &mut form(s).source.edit)
        .on_change(|s: &mut App, _: &mut Tx| {
            let f = form(s);
            f.source.error = None;
            f.source_pick = 0;
            f.source_closed = false;
        });
    if let Some(words) = super::source_input::offered(sources) {
        input = input.description(words);
    }
    row().on_key_preview(super::source_input::on_key).child(input.build(k).key(super::source_input::INPUT).mr(-8.0))
}
