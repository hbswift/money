//! The payslip, from gross to net. Pay items that come from the book
//! open their editor. Calculated rows name the year of the table used.

use rune::{Align, Cursor, El, Tx, col, icon, row, text};
use rune_kit::Kit;

use super::tax;
use crate::app::App;
use crate::model::Money;
use crate::model::pay::{Breakdown, LineKind, PayLine, Person, Value};
use crate::model::pay_tax::{Level, Worked};
use crate::model::projection::format_rate;
use crate::model::tax_tables::Filing;
use crate::ui::theme::{self, tabular};
use crate::ui::icons;

const AMOUNT_W: f32 = 112.0;

/// `6.2%`.
pub fn pct(bp: i32) -> String {
    format!("{}%", format_rate(bp))
}

pub fn line_rate(l: &PayLine, sym: crate::model::MoneyFmt<'_>) -> String {
    match l.value {
        Value::Percent(bp) => format!("{} {}", pct(bp), l.kind.base()),
        Value::Amount(m) => format!("{} a payday", m.format(sym)),
    }
}

enum PayRow { Total, Editable, Calculated }

fn line(k: &Kit, name: &str, note: &str, kind: PayRow) -> El {
    let total = matches!(kind, PayRow::Total);
    let ink = if matches!(kind, PayRow::Editable) { k.c.text_accent } else { k.c.text_base };
    let style = if total { k.ty.ui_medium } else { k.ty.ui };
    let mut lead = row().w(0.0).min_w(0.0).grow(1.0).gap(8.0).items_center()
        .child(text(name.to_owned()).font(style).color(ink).shrink().min_w(0.0)
            .single_line().truncate().help_when_truncated(name.to_owned()));
    if !note.is_empty() {
        lead = lead.child(text(note.to_owned()).font(k.ty.small).color(k.c.text_muted)
            .single_line().shrink_by(3.0).min_w(0.0).truncate().help_when_truncated(note.to_owned()));
    }
    let r = row().w_full().px(12.0).gap(12.0).items_center().child(lead);
    if total { r.h(36.0).radius(8.0) } else { r.h(32.0).border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak) }
}

/// A row's two figures: its payday share (`model::payday`: the column adds up to the
/// take-home) and its year.
fn amounts(k: &Kit, sym: crate::model::MoneyFmt<'_>, payday: Money, year: Money, deduction: bool) -> [El; 2] {
    let style = tabular(if deduction { k.ty.ui } else { k.ty.ui_medium });
    let show = |m: Money| {
        let signed = if deduction { -m } else { m };
        let color = if deduction { k.c.text_muted } else if !sym.is_hidden() && m.is_negative() { theme::loss(k) } else { k.c.text_base };
        let full = signed.format(sym);
        let shown = if rune::text::measure(&full, &[], style, None).0 > AMOUNT_W - 1.0 { signed.format_compact(sym) } else { full.clone() };
        text(shown).font(style).color(color).align(Align::End).w(AMOUNT_W).single_line().truncate().help(full)
    };
    [show(payday), show(year)]
}

pub fn lines(s: &App, k: &Kit, p: &Person, b: &Breakdown, layout: crate::ui::Layout) -> El {
    let sym = s.money_fmt();
    let id = p.id;
    let edit = crate::ui::buttons::link(k, "pay/edit-person", format!("Edit {}", p.name), move |s: &mut App, _| s.open_edit_person(id));
    let head = row().w_full().items_center().gap(8.0)
        .child(text("Taxes and deductions").font(theme::SECTION_TITLE).color(k.c.text_base)
            .grow(1.0).shrink().min_w(0.0).single_line().truncate().role("heading")).child(edit);
    let mut body = col().key("pay/lines").gap(4.0).child(head);
    if let Some(setup) = tax::setup_words(p) {
        let name = match setup.chars().next() {
            Some(ch) => format!("{}{}", ch.to_uppercase(), &setup[ch.len_utf8()..]),
            None => String::new(),
        };
        body = body.child(text(name).font(k.ty.small).color(k.c.text_muted)
            .label(format!("Filing as {setup}")).wrap());
    }
    let h = |t| text(t).font(k.ty.small_medium).color(k.c.text_muted).w(AMOUNT_W).align(Align::End).single_line();
    let labels = row().w_full().h(28.0).px(12.0).gap(12.0).items_center()
        .child(text("Pay item").font(k.ty.small_medium).color(k.c.text_muted).grow(1.0))
        .child(h("Each payday")).child(h("Annual"));
    let day = p.payday(b);
    let total = |key: &str, title: &str, payday: Money, year: Money, net: bool| {
        line(k, title, "", PayRow::Total).key(key.to_owned())
            .label(format!("{title}: {} a year", year.format(sym)))
            .fill(if net { theme::group(k) } else { theme::tint(k) })
            .children(amounts(k, sym, payday, year, false))
    };
    let mut table = col().w_full().pt(8.0).gap(if layout.wide() { 8.0 } else { 0.0 }).child(labels)
        .child(total("pay/gross", "Gross pay", day.gross, b.gross, false));
    let of_kind = |kind: LineKind| p.lines.iter().filter(move |l| l.kind == kind);
    for l in of_kind(LineKind::BeforeTax) {
        table = table.child(line_row(k, l, b, day.line(l.id), sym));
    }
    if of_kind(LineKind::BeforeTax).next().is_some() || b.income_tax.is_worked() {
        table = table.child(total("pay/taxable", "Taxable pay", day.taxable, b.taxable, false));
    }
    for (w, share) in b.income_tax.lines().zip(day.worked.iter().copied()) {
        table = table.child(worked_row(k, p, w, share, sym));
    }
    for l in of_kind(LineKind::Tax).chain(of_kind(LineKind::AfterTax)) {
        table = table.child(line_row(k, l, b, day.line(l.id), sym));
    }
    table = table.child(total("pay/net", "Take-home pay", day.take_home, b.take_home, true));
    body = body.child(table);
    if p.lines.is_empty() {
        let none = if b.income_tax.is_worked() {
            "Only the income tax worked out from the tables comes off so far. Add the other lines from your payslip."
        } else {
            "No taxes or deductions yet. Add lines from your payslip or edit your filing status to use Money’s tax tables."
        };
        body = body.child(text(none).font(k.ty.ui).color(k.c.text_muted).wrap().key("pay/no-lines").pt(8.0));
    }
    body.child(disclosure(s, k, p, b))
}

fn line_row(k: &Kit, l: &PayLine, b: &Breakdown, payday: Money, sym: crate::model::MoneyFmt<'_>) -> El {
    let id = l.id;
    let note = match (l.value, l.kind) {
        (Value::Percent(bp), LineKind::Tax) => pct(bp),
        (Value::Percent(bp), kind) => format!("{} {}", pct(bp), kind.label().to_lowercase()),
        (Value::Amount(_), kind) => kind.label().to_owned(),
    };
    let r = line(k, &l.name, &note, PayRow::Editable).key(format!("pay/line-{id}")).children(amounts(k, sym, payday, b.line(id), true))
        .hover_fill(k.c.hover).cursor(Cursor::Pointer).role("button").focusable(true).press_on_return()
        .label(format!("{}, {}, {} a year", l.name, l.kind.label(), b.line(id).format(sym)))
        .help(format!("Edit {} · {}", l.name, line_rate(l, sym)))
        .on_press(move |s: &mut App, _: &mut Tx| s.open_edit_line(id));
    k.focus_ring(crate::ui::describe_row(r), 2.0, 1.0)
}

fn worked_row(k: &Kit, p: &Person, w: &Worked, payday: Money, sym: crate::model::MoneyFmt<'_>) -> El {
    let (key, tables) = match w.level {
        Level::Federal => ("pay/worked-federal", "tables"),
        Level::State => ("pay/worked-state", "table"),
    };
    let from = format!("from the {} {tables}", w.table_year);
    // A couple's one return: this row is this person's share of the couple's tax, and says so.
    let (note, said) = match &w.joint {
        Some(j) => {
            let share = sym.mask_text(crate::model::income::rate_words(j.tenths));
            (
                format!("{} table \u{b7} joint, {share}", w.table_year),
                format!("{}, worked out {from}, {}'s {share} share of the joint return's {} with {}, {} a year", w.name, p.name, j.total.format(sym), j.partner, w.tax.format(sym)),
            )
        }
        None => (format!("{} table", w.table_year), format!("{}, worked out {from}, {} a year", w.name, w.tax.format(sym))),
    };
    line(k, &w.name, &note, PayRow::Calculated)
        .key(key).label(said)
        .help(format!("{} · {}", w.name, w.allowances(sym))).children(amounts(k, sym, payday, w.tax, true))
}

/// Leave the most important limitation next to the payslip. The link
/// takes the reader straight to the full assumptions and sources below.
fn disclosure(s: &App, k: &Kit, p: &Person, b: &Breakdown) -> El {
    let joint = b.income_tax.federal.as_ref().and_then(|w| w.joint.as_ref());
    // A state on this person's pay alone (the partner's state differs, or isn't set) isn't on
    // the joint return: say so rather than call all of the income tax joint.
    let alone = match &b.income_tax.state {
        crate::model::pay_tax::StateLine::Tax(w) if w.joint.is_none() => Some(w.name.clone()),
        _ => None,
    };
    let message = if let (Some(j), Some(state)) = (joint, &alone) {
        format!("Money works out federal income tax on {}’s and {}’s pay together, as one joint return, and shows {0}’s share of it; {state} is on {0}’s pay alone. Other deductions use the amounts you entered.", p.name, j.partner)
    } else if let Some(j) = joint {
        format!("Money works out income tax on {}’s and {}’s pay together, as one joint return, and shows {0}’s share of it. Other deductions use the amounts you entered.", p.name, j.partner)
    } else if b.income_tax.filing == Some(Filing::MarriedJoint) && b.income_tax.is_worked() {
        format!("Money estimates withholding using {}’s pay alone. With two incomes, this can underestimate the household’s tax.", p.name)
    } else if b.income_tax.is_worked() {
        format!("Money estimates income tax using {}’s pay alone. Other deductions use the amounts you entered.", p.name)
    } else {
        "This estimate uses the lines you entered. Changes to salary may change your actual rates.".to_owned()
    };
    let link = "How it works";
    let style = k.ty.small_medium;
    let action = row().key("pay/how-it-works").role("link").label(link).focusable(true)
        .press_on_return().cursor(Cursor::Pointer).radius(4.0).hover_fill(k.c.hover)
        .on_press(|_: &mut App, tx: &mut Tx| {
            tx.scroll_center_in_instant("pay/page", "pay/explanation");
            tx.focus("pay/explanation", true);
        })
        .child(text(link).font(style).color(k.c.text_accent).single_line());
    let slot = rune::InlineBox::new(rune::text::measure(link, &[], style, None).0.ceil() + 1.0, style.line_height)
        .align(rune::InlineAlign::TextCenter);
    let message = format!("{message} ");
    let end = message.len();
    let mut note = col().w(0.0).grow(1.0).min_w(0.0).gap(4.0)
        .child(text(message).font(k.ty.small).color(k.c.text_muted).wrap()
            .inline(end, slot, k.focus_ring(action, 2.0, 2.0)));
    if let Some(alerts) = tax::notes(s, k, p, &b.income_tax, true) { note = note.child(alerts); }
    row().w_full().items_start().gap(8.0).pt(8.0)
        .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted))
        .child(note)
}

pub fn explanation(s: &App, k: &Kit, p: &Person, b: &Breakdown) -> El {
    let mut body = col().key("pay/explanation").w_full().gap(8.0).pb(8.0).focusable(true).tab_index(-1)
        .role("group").label("How it works")
        .child(text("How it works").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"));
    body = body.children(tax::notes(s, k, p, &b.income_tax, false));
    for w in b.income_tax.lines() {
        body = body.child(text(format!("{} · {}", w.name, w.allowances(s.money_fmt()))).font(k.ty.ui).color(k.c.text_muted).wrap());
    }
    body.child(tax::about(k, p, &b.income_tax))
}
