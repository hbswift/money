//! Saved vs grew's dialogs (B4): Money in and out (33) for an adjacent pair of snapshots, a
//! debt's payments with an optional adjustment (75), and Choose an interval for a longer span.
//! Linked bills are never typed again: their sum fills a debt's net paid in.

use rune::{Align, El, Tx, col, el, row, text};
use rune_kit::{Kit, Select, SelectOption, SelectState};

use crate::app::App;
use crate::model::{AccountCategory, AccountId, Money, SnapshotId};
use crate::ui::{AmountDraft, AmountField, FormDialog, badges, theme};

/// One account's line in Money in and out.
#[derive(Clone, Debug, Default)]
pub struct Line {
    pub account: AccountId,
    /// What is typed (for an account with no linked bill in the pair).
    pub draft: AmountDraft,
    /// The staged adjustment (a debt with linked bills).
    pub adjustment: Option<Money>,
}

/// The adjustment being typed for a debt's linked bills (75).
#[derive(Clone, Debug, Default)]
pub struct Adjust {
    pub account: AccountId,
    pub draft: AmountDraft,
}

/// The dialogs' state.
#[derive(Clone, Debug, Default)]
pub struct SavedForm {
    pub from: SnapshotId,
    pub to: SnapshotId,
    pub lines: Vec<Line>,
    pub adjust: Option<Adjust>,
}

/// Choose an interval: the adjacent pairs inside the span, newest first.
#[derive(Clone, Debug, Default)]
pub struct Choose {
    pub pairs: Vec<(SnapshotId, SnapshotId)>,
    pub chosen: usize,
    pub menu: SelectState,
}

fn form(s: &mut App) -> &mut SavedForm {
    s.networth.saved.get_or_insert_with(SavedForm::default)
}

fn line(s: &mut App, i: usize) -> &mut Line {
    let f = form(s);
    if i >= f.lines.len() {
        f.lines.resize_with(i + 1, Line::default);
    }
    &mut f.lines[i]
}

/// What to enter for an account with no linked bills.
fn what(category: AccountCategory) -> &'static str {
    use AccountCategory::*;
    match category {
        Property | Vehicle | OtherAsset => "Purchases less sales",
        Mortgage | Loan | CreditCard | OtherLiability => "Payments less new debt",
        _ => "Deposits less withdrawals",
    }
}

impl App {
    /// Enter amounts / Edit amounts: the form for the pair shown, or Choose an interval when
    /// the two snapshots aren't neighbours.
    pub fn open_saved_amounts(&mut self) {
        let Some((from, to)) = super::saved::pair(self) else { return };
        if from == to {
            return;
        }
        if self.data.snapshot_after(from).map(|s| s.id) != Some(to) {
            let (Some(i), Some(j)) = (self.data.snapshots.iter().position(|s| s.id == from), self.data.snapshots.iter().position(|s| s.id == to)) else { return };
            let mut pairs: Vec<(SnapshotId, SnapshotId)> = self.data.snapshots[i..=j].windows(2).map(|w| (w[0].id, w[1].id)).collect();
            pairs.reverse();
            if pairs.is_empty() {
                return;
            }
            self.networth.choose = Some(Choose { pairs, ..Choose::default() });
            return;
        }
        self.open_saved_pair(from, to);
    }

    /// Money in and out for an adjacent pair.
    pub fn open_saved_pair(&mut self, from: SnapshotId, to: SnapshotId) {
        let d = &self.data;
        let Some(split) = d.split(from, to) else { return };
        let lines = split.rows.iter().filter(|r| r.change.is_some()).map(|r| {
            let p = d.paid_pair(r.account, from, to);
            let typed = if p.bills == 0 { p.amount } else { None };
            Line { account: r.account, draft: AmountDraft::grouped(typed), adjustment: p.adjustment }
        }).collect();
        self.networth.choose = None;
        self.networth.saved = Some(SavedForm { from, to, lines, adjust: None });
    }

    /// Set {n} blanks to $0.
    pub fn zero_saved_blanks(&mut self) {
        let Some(f) = &mut self.networth.saved else { return };
        let (from, to) = (f.from, f.to);
        for l in &mut f.lines {
            let linked = self.data.paid_pair(l.account, from, to).bills > 0;
            if !linked && l.draft.edit.text.trim().is_empty() {
                l.draft = AmountDraft::grouped(Some(Money::ZERO));
            }
        }
    }

    /// Save amounts: every line at once, or the errors under their fields.
    pub fn save_saved_amounts(&mut self) {
        let sym = self.currency_symbol().to_owned();
        let Some(f) = &mut self.networth.saved else { return };
        let (from, to) = (f.from, f.to);
        let mut entries = Vec::new();
        let mut bad = false;
        for l in &mut f.lines {
            let linked = self.data.paid_pair(l.account, from, to).bills > 0;
            if linked {
                entries.push((l.account, None, l.adjustment));
            } else if l.draft.edit.text.trim().is_empty() {
                l.draft.error = None;
                entries.push((l.account, None, None));
            } else {
                match l.draft.validate(&sym, true) {
                    Some(m) => entries.push((l.account, Some(m), None)),
                    None => bad = true,
                }
            }
        }
        if bad {
            return;
        }
        self.networth.saved = None;
        self.edit(|d| for (a, amount, adj) in entries { d.set_paid_in(a, from, to, amount, adj) });
        self.prune_change_state();
    }

    /// {account} payments: the adjustment draft for a debt's linked bills.
    pub fn open_saved_payments(&mut self, account: AccountId) {
        let Some(f) = &mut self.networth.saved else { return };
        let adj = f.lines.iter().find(|l| l.account == account).and_then(|l| l.adjustment);
        let mut draft = AmountDraft::grouped(adj);
        if adj.is_none() {
            draft.set_text("");
        }
        f.adjust = Some(Adjust { account, draft });
    }

    /// Apply: stages the adjustment (blank clears it) and returns to the form.
    pub fn apply_saved_adjustment(&mut self) {
        let sym = self.currency_symbol().to_owned();
        let Some(f) = &mut self.networth.saved else { return };
        let Some(a) = &mut f.adjust else { return };
        let value = if a.draft.edit.text.trim().is_empty() { None } else {
            match a.draft.validate(&sym, true) {
                Some(m) => Some(m),
                None => return,
            }
        };
        let account = a.account;
        if let Some(l) = f.lines.iter_mut().find(|l| l.account == account) {
            l.adjustment = value;
        }
        f.adjust = None;
    }
}

pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    choose_dialog(s, k, layer);
    let Some(f) = &s.networth.saved else { return };
    match &f.adjust {
        Some(a) => payments_dialog(s, k, layer, f, a),
        None => amounts_dialog(s, k, layer, f),
    }
}

fn amounts_dialog(s: &App, k: &Kit, layer: &mut Vec<El>, f: &SavedForm) {
    let d = &s.data;
    let sym = s.money_fmt();
    let (Some(e), Some(l)) = (d.snapshot(f.from), d.snapshot(f.to)) else { return };
    let (a, b) = super::saved::dates(e.date, l.date);
    // In the 667-point dialog the Net paid in track is about 118 points: the fields are laid
    // out for that width (`AmountField::column`).
    let tracks = [1.25, 1.25, 0.94, 0.93];
    let cell = |i: usize, child: El, end: bool| {
        let c = row().grow(tracks[i]).w(0.0).min_w(0.0).items_center();
        (if end { c.justify_end() } else { c }).child(child)
    };
    let head = |w: &str, end: bool| { let t = text(w.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line(); if end { t.align(Align::End).w_full() } else { t } };
    let mut table = col().key("networth/saved-form/rows").w_full().radius(k.radius.lg).border(1.0, k.c.border_weak).clip_rounded(k.radius.lg)
        .child(row().w_full().h(32.0).gap(16.0).px(12.0).items_center().fill(theme::tint(k))
            .child(cell(0, head("Account", false), false)).child(cell(1, head("What to enter", false), false))
            .child(cell(2, head("Net paid in", true), true)).child(cell(3, head("Growth & costs", true), true)));
    let mut blanks = 0;
    let mut any_linked = false;
    // Worked out once for the dialog, not once per account (Gemini 19).
    let split = d.split(f.from, f.to);
    for (i, ln) in f.lines.iter().enumerate() {
        let Some(acc) = d.account(ln.account) else { continue };
        let p = d.paid_pair(ln.account, f.from, f.to);
        let change = split.as_ref().and_then(|x| x.rows.iter().find(|r| r.account == ln.account)).and_then(|r| r.change);
        let (what_el, paid_el, paid): (El, El, Option<Money>) = if p.bills > 0 {
            any_linked = true;
            let bills_sum = p.amount.map(|m| m - p.adjustment.unwrap_or_default()).unwrap_or_default();
            let total = bills_sum + ln.adjustment.unwrap_or_default();
            let words = match (p.bills, ln.adjustment.is_some()) {
                (1, false) => "From 1 bill".to_owned(),
                (n, false) => format!("From {n} bills"),
                (1, true) => "1 bill + adjustment".to_owned(),
                (n, true) => format!("{n} bills + adjustment"),
            };
            let account = ln.account;
            let label = if p.bills == 1 { format!("Review 1 linked bill for {}, net paid in {}", acc.name, total.format_signed(sym)) } else { format!("Review {} linked bills for {}, net paid in {}", p.bills, acc.name, total.format_signed(sym)) };
            (crate::ui::buttons::row_edit(words).on_press(move |s: &mut App, _: &mut Tx| s.open_saved_payments(account)).build(k)
                .label(label).key(format!("networth/saved-form/bills-{}", acc.id)),
             text(total.format_signed(sym)).font(theme::tabular(k.ty.ui)).color(k.c.text_base).single_line(), Some(total))
        } else {
            let parsed = ln.draft.parse(sym.currency_symbol(), true).ok().filter(|_| !ln.draft.edit.text.trim().is_empty());
            if ln.draft.edit.text.trim().is_empty() { blanks += 1; }
            let field = AmountField::new(&ln.draft, sym).bare().placeholder("Unknown").label(format!("Net paid in to {}", acc.name))
                .column(118.0, 28.0).key(format!("networth/saved-form/amount-{}", acc.id));
            let field = if i == 0 { field.autofocus().select_all_on_focus() } else { field.select_all_on_focus() };
            // A loan with no bill in the pair: Link a bill (an existing bill, never retyped), or
            // a net figure typed when there is none (B4, point 2).
            let what_el = if d.payable_debts().iter().any(|x| x.id == acc.id) {
                let (debt, first, next) = (acc.id, e.date, l.date);
                crate::ui::buttons::row_edit("Link a bill").on_press(move |s: &mut App, _: &mut Tx| s.open_link_bill_span(debt, first, next)).build(k)
                    .append_control_description(format!("Link an existing bill for {} instead of entering an amount.", acc.name))
                    .key(format!("networth/saved-form/link-{}", acc.id))
            } else {
                text(what(acc.category)).font(k.ty.ui).color(k.c.text_muted).single_line()
            };
            (what_el, field.build(k, move |s: &mut App| &mut line(s, i).draft), parsed)
        };
        let growth = change.zip(paid).map(|(c, p)| c - p);
        let mut r = row().w_full().h(36.0).gap(16.0).px(12.0).items_center().border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
            .child(cell(0, row().gap(8.0).items_center().min_w(0.0).child(badges::account(k, acc.category, &acc.name).glyph(16.0))
                .child(text(acc.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0)), false))
            .child(cell(1, what_el, false))
            .child(cell(2, paid_el, true))
            .child(cell(3, growth.map_or_else(|| text("\u{2014}").font(k.ty.ui).color(k.c.text_muted), |g| crate::ui::MoneyText::new(g, sym).change().style(theme::tabular(k.ty.ui)).build(k)), true));
        if let Some(err) = &ln.draft.error {
            r = r.h(52.0).child(el());
            table = table.child(r).child(row().w_full().px(12.0).pb(4.0).justify_end().child(text(err.clone()).font(k.ty.small).color(k.c.danger.fg).role("alert")));
        } else {
            table = table.child(r);
        }
    }
    let zero = Money::ZERO.format_whole(sym);
    let mut helper = row().w_full().gap(12.0).items_center()
        .child(text("A blank means unknown. Enter 0 for none.").font(k.ty.small).color(k.c.text_muted).grow(1.0).w(0.0));
    if blanks > 0 {
        let words = if blanks == 1 { format!("Set 1 blank to {zero}") } else { format!("Set {blanks} blanks to {zero}") };
        helper = helper.child(crate::ui::buttons::row_edit(words).on_press(|s: &mut App, _: &mut Tx| s.zero_saved_blanks()).build(k).key("networth/saved-form/zero"));
    }
    let note = if any_linked { "Loan amounts come from linked bills. Select the bill count to adjust for borrowing. Enter both sides of a transfer and use a minus sign for withdrawals." } else { "Enter both sides of a transfer and use a minus sign for withdrawals." };
    FormDialog::new("networth/saved-form", "Money in and out").in_book(s, k).width(667.0).open(true)
        .privacy(crate::ui::privacy::dialog_notice(s, k, "networth/saved-form"))
        .description(format!("From the start of {a} to the start of {b}."))
        .field(table)
        .field(col().w_full().gap(12.0).child(helper).child(text(note).font(k.ty.small).color(k.c.text_muted).wrap()))
        .submit("Save amounts", |s: &mut App, _: &mut Tx| s.save_saved_amounts())
        .on_cancel(|s: &mut App, _: &mut Tx| s.networth.saved = None)
        .build(k, layer);
}

fn payments_dialog(s: &App, k: &Kit, layer: &mut Vec<El>, f: &SavedForm, a: &Adjust) {
    let d = &s.data;
    let sym = s.money_fmt();
    let (Some(e), Some(l), Some(acc)) = (d.snapshot(f.from), d.snapshot(f.to), d.account(a.account)) else { return };
    let last = l.date.add_days(-1);
    let span = crate::model::periods::range_words(crate::model::expenses::Period { from: e.date, to: last }).replace(" \u{2013} ", " through ");
    let bills = d.linked_between(a.account, e.date, l.date);
    let sum: Money = bills.iter().map(|b| b.amount).sum();
    let (debt, first, next) = (a.account, e.date, l.date);
    let mut list = col().key("networth/saved-payments/bills").w_full()
        .child(row().w_full().h(32.0).gap(8.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(row().grow(1.0).w(0.0).child(text("Date").font(k.ty.small).color(k.c.text_muted)))
            .child(row().grow(1.24).w(0.0).child(text("Payee").font(k.ty.small).color(k.c.text_muted)))
            .child(row().grow(0.83).w(0.0).justify_end().child(text("Amount").font(k.ty.small).color(k.c.text_muted)))
            .child(el().w(12.0)));
    for b in bills.iter().rev() {
        let id = b.id;
        // Inside the list's scroll: the ring is drawn within the row.
        list = list.child(k.focus_ring(row().key(format!("networth/saved-payments/bill-{id}")).w_full().h(44.0).gap(8.0).items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak).role("button").focusable(true).press_on_return().cursor(rune::Cursor::Pointer).hover_fill(k.c.hover)
            .label(format!("Edit {} bill on {}, {}", b.payee, b.date.short(), b.amount.format(sym)))
            .on_press(move |s: &mut App, _: &mut Tx| s.open_edit_bill(id))
            .child(row().grow(1.0).w(0.0).child(text(b.date.short()).font(k.ty.ui).color(k.c.text_base)))
            .child(row().grow(1.24).w(0.0).min_w(0.0).child(text(b.payee.clone()).font(k.ty.ui).color(k.c.text_base).single_line().truncate()))
            .child(row().grow(0.83).w(0.0).justify_end().child(text(b.amount.format(sym)).font(theme::tabular(k.ty.ui)).color(k.c.text_base)))
            .child(row().w(12.0).child(rune::icon(&crate::ui::icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted))), 2.0, -2.0));
    }
    let parsed = if a.draft.edit.text.trim().is_empty() { Some(Money::ZERO) } else { a.draft.parse(sym.currency_symbol(), true).ok() };
    let preview = parsed.map_or_else(|| "\u{2014}".to_owned(), |adj| (sum + adj).format_signed(sym));
    let field = AmountField::new(&a.draft, sym).label(format!("Adjustment for {}", acc.name)).placeholder("0.00")
        .help("Enter new borrowing as a negative amount. Leave blank to use the bills as logged.")
        .autofocus().select_all_on_focus().key("networth/saved-payments/adjustment")
        .build(k, |s: &mut App| &mut form(s).adjust.get_or_insert_with(Adjust::default).draft);
    FormDialog::new("networth/saved-payments", format!("{} payments", acc.name)).in_book(s, k).width(490.0).open(true)
        .privacy(crate::ui::privacy::dialog_notice(s, k, "networth/saved-payments"))
        .description(span)
        .field(col().w_full().gap(4.0)
            .child(row().w_full().items_center()
                .child(text("Linked bills").font(k.ty.ui_medium).color(k.c.text_base).grow(1.0))
                .child(crate::ui::buttons::row_edit("Link a bill").on_press(move |s: &mut App, _: &mut Tx| s.open_link_bill_span(debt, first, next)).build(k).key("networth/saved-payments/link")))
            .child(rune::el().w_full().h(32.0 + 44.0 * bills.len().min(5) as f32).scroll(rune::ScrollSpec::default()).child(list)))
        .field(field)
        .field(row().w_full().py(12.0).px(12.0).radius(k.radius.md).fill(theme::tint(k)).role("status")
            .child(text("Net paid in").font(k.ty.ui).color(k.c.text_base).grow(1.0))
            .child(text(preview).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base)))
        .field(text("An adjustment changes only this comparison. Edit the bill itself to correct what you paid.").font(k.ty.small).color(k.c.text_muted).wrap())
        .submit("Apply", |s: &mut App, _: &mut Tx| s.apply_saved_adjustment())
        .on_cancel(|s: &mut App, _: &mut Tx| if let Some(f) = &mut s.networth.saved { f.adjust = None; })
        .build(k, layer);
}

fn choose_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(c) = &s.networth.choose else { return };
    let d = &s.data;
    let options: Vec<SelectOption> = c.pairs.iter().enumerate().filter_map(|(i, (a, b))| {
        let (a, b) = (d.snapshot(*a)?, d.snapshot(*b)?);
        let (x, y) = super::saved::dates(a.date, b.date);
        Some(SelectOption::new(i.to_string(), format!("{x} \u{2013} {y}")))
    }).collect();
    let current = c.chosen.to_string();
    FormDialog::new("networth/saved-choose", "Choose an interval").in_book(s, k).width(440.0).open(true)
        .description("Amounts belong to consecutive snapshots. Choose the pair to edit.")
        .field(Select::options("networth/saved-choose/pair", &options).appearance(rune_kit::SelectAppearance::Field).fill().label("Interval")
            .current(Some(&current))
            .open_state(&c.menu, |s: &mut App| &mut s.networth.choose.get_or_insert_with(Choose::default).menu)
            .on_choose(|s: &mut App, id: &str, _: &mut Tx| if let Some(c) = &mut s.networth.choose { c.chosen = id.parse().unwrap_or(0); })
            .build(k, layer))
        .submit("Enter amounts", |s: &mut App, _: &mut Tx| {
            let pair = s.networth.choose.as_ref().and_then(|c| c.pairs.get(c.chosen).copied());
            if let Some((a, b)) = pair { s.open_saved_pair(a, b); }
        })
        .on_cancel(|s: &mut App, _: &mut Tx| s.networth.choose = None)
        .build(k, layer);
}
