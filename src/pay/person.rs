//! One person's pay now: the summary (salary, take-home a year and a payday), the lines as a
//! small payslip from gross to take-home, and "what if my salary were".
//!
//! Keys: `pay/person`, `pay/salary`, `pay/take-home`, `pay/paycheck`, `pay/edit-person`,
//! `pay/change-salary`; `pay/lines`, rows `pay/line-{id}` (press: edit), `pay/gross`,
//! `pay/taxable`, `pay/net`, and the rows worked out from the tax tables `pay/worked-federal`,
//! `pay/worked-state` (not lines: nothing to press); `pay/what-if` (the field),
//! `pay/what-if-result`, `pay/what-if-tax`.

use rune::{Align, Cursor, El, Tx, col, row, text};
use rune_kit::Kit;

use super::{figure, rule, tax};
use crate::app::App;
use crate::model::Money;
use crate::model::pay::{Breakdown, LineKind, PayLine, Person, Value};
use crate::model::pay_tax::{Level, Worked};
use crate::model::projection::format_rate;
use crate::ui::theme::{tabular, tint};
use crate::ui::{AmountField, MoneyText, buttons, card, percent, section};

const RATE_W: f32 = 130.0;
const AMOUNT_W: f32 = 112.0;

/// `6.2%`.
pub fn pct(bp: i32) -> String {
    format!("{}%", format_rate(bp))
}

pub fn summary(s: &App, k: &Kit, p: &Person, _width: f32) -> El {
    let sym = s.symbol();
    let Some(salary) = p.salary_on(s.today) else { return card(k) };
    let b = p.breakdown(salary.annual, s.today.year());
    let n = p.frequency.per_year();
    let kept = if salary.annual.is_positive() { percent(b.take_home.to_units_f64() / salary.annual.to_units_f64()) } else { "0%".to_owned() };
    let id = p.id;
    let mut paid = format!("\u{b7} paid {}", p.frequency.words());
    if let Some(setup) = tax::setup_words(p) {
        paid.push_str(&format!(" \u{b7} {setup}"));
    }
    let head = row()
        .w_full()
        .px(24.0)
        .pt(14.0)
        .gap(8.0)
        .items_center()
        .child(text(p.name.clone()).font(crate::ui::theme::SECTION_TITLE).color(k.c.text_base).role("heading").single_line().truncate().shrink().min_w(0.0))
        .child(text(paid).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().grow(1.0).shrink().min_w(0.0))
        .child(buttons::section_action("Change salary\u{2026}").on_press(|s: &mut App, _: &mut Tx| s.open_change_salary()).build(k).key("pay/change-salary"))
        .child(buttons::section_action("Edit\u{2026}").on_press(move |s: &mut App, _: &mut Tx| s.open_edit_person(id)).build(k).label(format!("Edit {}", p.name)).key("pay/edit-person"));
    let strip = row()
        .w_full()
        .pt(10.0)
        .pb(16.0)
        .items_center()
        .child(figure(k, sym, "pay/salary", "Salary", salary.annual, format!("a year, since {}", salary.from.short())))
        .child(rule(k))
        .child(figure(k, sym, "pay/take-home", "Take-home a year", b.take_home, format!("{kept} of the salary")))
        .child(rule(k))
        .child(figure(k, sym, "pay/paycheck", "Each payday", p.per_period(b.take_home), format!("{n} a year, of {} gross", p.per_period(salary.annual).format_whole(sym))));
    card(k).key("pay/person").child(head).child(strip)
}

/// How a line is written: `6.2% of taxable pay`, or `$85.00 a payday`.
pub fn line_rate(l: &PayLine, sym: &str) -> String {
    match l.value {
        Value::Percent(bp) => format!("{} {}", pct(bp), l.kind.base()),
        Value::Amount(m) => format!("{} a payday", m.format(sym)),
    }
}

/// The lines as a payslip: gross, what comes off before tax, taxable pay, taxes, what comes
/// off after, take-home; each for a payday and for the year.
pub fn lines(s: &App, k: &Kit, p: &Person, width: f32) -> El {
    let sym = s.symbol();
    let Some(salary) = p.salary_on(s.today) else { return card(k) };
    let b = p.breakdown(salary.annual, s.today.year());
    let wide = width >= 620.0;
    let h = |t: &str, w: f32| text(t.to_owned()).font(k.ty.small).color(k.c.text_muted).w(w).align(Align::End).single_line();
    let mut head = row().w_full().py(6.0).gap(12.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak).child(
        text("Line").font(k.ty.small).color(k.c.text_muted).grow(1.0).w(0.0).min_w(0.0),
    );
    if wide {
        head = head.child(h("As entered", RATE_W + 60.0));
    }
    head = head.child(h("A payday", AMOUNT_W)).child(h("A year", AMOUNT_W));
    let amounts = |year: Money, strong: bool, minus: bool| {
        let style = tabular(if strong { k.ty.ui_medium } else { k.ty.ui });
        let show = |m: Money| {
            // What comes off is written with a minus, in the muted ink: a deduction isn't a
            // loss, so it doesn't take the loss colour.
            if minus {
                text(format!("{}{}", crate::model::MINUS, m.format(sym))).font(style).color(k.c.text_muted).align(Align::End).w(AMOUNT_W).single_line()
            } else {
                MoneyText::new(m, sym).style(style).build(k).w(AMOUNT_W)
            }
        };
        [show(p.per_period(year)), show(year)]
    };
    let total = |key: &str, label: &str, note: &str, year: Money, strong: bool| {
        let mut r = row()
            .key(key.to_owned())
            .w_full()
            .h(32.0)
            .gap(12.0)
            .items_center()
            .label(format!("{label}: {} a year", year.format(sym)))
            .child(
                row()
                    .grow(1.0)
                    .w(0.0)
                    .min_w(0.0)
                    .gap(6.0)
                    .child(text(label.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).single_line())
                    .child(text(note.to_owned()).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().shrink().min_w(0.0)),
            );
        if wide {
            r = r.child(rune::el().w(RATE_W + 60.0));
        }
        let r = r.children(amounts(year, true, false));
        if strong { r.fill(tint(k)) } else { r.border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak) }
    };
    let mut table = col().w_full().child(head).child(total("pay/gross", "Gross pay", "the salary", b.gross, false));
    let of_kind = |kind: LineKind| p.lines.iter().filter(move |l| l.kind == kind);
    for l in of_kind(LineKind::BeforeTax) {
        table = table.child(line_row(s, k, l, &b, wide, amounts(b.line(l.id), false, true)));
    }
    // Worked-out income tax starts from taxable pay, so the row shows with it as well.
    let any_before = of_kind(LineKind::BeforeTax).next().is_some();
    if any_before || b.income_tax.is_worked() {
        let note = if any_before { "gross less the before-tax lines" } else { "all of gross: no before-tax lines" };
        table = table.child(total("pay/taxable", "Taxable pay", note, b.taxable, false));
    }
    for w in b.income_tax.lines() {
        table = table.child(worked_row(k, w, sym, wide, amounts(w.tax, false, true)));
    }
    for l in of_kind(LineKind::Tax).chain(of_kind(LineKind::AfterTax)) {
        table = table.child(line_row(s, k, l, &b, wide, amounts(b.line(l.id), false, true)));
    }
    table = table.child(total("pay/net", "Take-home pay", "what reaches the bank", b.take_home, true));
    let mut body = col().w_full().gap(10.0).child(table);
    if p.lines.is_empty() {
        let none = if b.income_tax.is_worked() {
            "Only the income tax worked out from the tables comes off so far. Add the other lines of a payslip: Social Security, Medicare, a 401(k), health insurance."
        } else {
            "No taxes or deductions yet, so all of the salary is taken home. Add each line of a payslip: federal and state tax, Social Security, Medicare, a 401(k), health insurance. Or set a filing status under Edit\u{2026} and federal income tax is worked out from Money's tables, and the state's too with a state that taxes wages."
        };
        body = body.child(text(none).font(k.ty.ui).color(k.c.text_muted).wrap().key("pay/no-lines"));
    }
    if let Some(notes) = tax::notes(s, k, p, &b.income_tax) {
        body = body.child(notes);
    }
    let add = buttons::section_add("Add line").on_press(|s: &mut App, _: &mut Tx| s.open_add_line()).build(k).key("pay/lines/add");
    section(k, "pay/lines", "Taxes and deductions", Some(add), body)
}

fn line_row(s: &App, k: &Kit, l: &PayLine, b: &Breakdown, wide: bool, amounts: [El; 2]) -> El {
    let sym = s.symbol();
    let id = l.id;
    let mut r = row()
        .key(format!("pay/line-{id}"))
        .w_full()
        .h(32.0)
        .gap(12.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .hover_fill(k.c.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true)
        .label(format!("{}, {}, {} a year", l.name, l.kind.label(), b.line(id).format(sym)))
        .help("Edit line")
        .on_press(move |s: &mut App, _: &mut Tx| s.open_edit_line(id))
        .child(
            row()
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .gap(6.0)
                .pl(14.0)
                .child(text(l.name.clone()).font(k.ty.ui).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0))
                .child(text(format!("\u{b7} {}", l.kind.label().to_lowercase())).font(k.ty.ui).color(k.c.text_muted).single_line()),
        );
    if wide {
        r = r.child(text(line_rate(l, sym)).font(tabular(k.ty.ui)).color(k.c.text_muted).w(RATE_W + 60.0).align(Align::End).single_line().truncate());
    }
    r.children(amounts)
}

/// An income tax worked out from the tables: a row like a line's, but nothing to press (it
/// goes when the filing status or the state is cleared), and named with where it comes from.
fn worked_row(k: &Kit, w: &Worked, sym: &str, wide: bool, amounts: [El; 2]) -> El {
    let (key, tables) = match w.level {
        Level::Federal => ("pay/worked-federal", "tables"),
        Level::State => ("pay/worked-state", "table"),
    };
    let from = format!("from the {} {tables}", w.table_year);
    let mut r = row()
        .key(key)
        .w_full()
        .h(32.0)
        .gap(12.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .label(format!("{}, worked out {from}, {} a year", w.name, w.tax.format(sym)))
        .child(
            row()
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .gap(6.0)
                .pl(14.0)
                .child(text(w.name.clone()).font(k.ty.ui).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0))
                .child(text(format!("\u{b7} {from}")).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().shrink_by(4.0).min_w(0.0)),
        );
    if wide {
        r = r.child(text(w.allowances(sym)).font(tabular(k.ty.ui)).color(k.c.text_muted).w(RATE_W + 60.0).align(Align::End).single_line().truncate());
    }
    r.children(amounts)
}

/// "What if my salary were X": the same lines over another salary. Percentages scale, fixed
/// amounts stay, and income tax worked out from the tables follows the brackets.
pub fn what_if(s: &App, k: &Kit, p: &Person) -> El {
    let sym = s.symbol();
    let draft = &s.pay.what_if;
    let field = AmountField::new(draft, sym)
        .label("What if my salary were")
        .placeholder("120,000")
        .key("pay/what-if")
        .bare()
        .build(k, |s: &mut App| &mut s.pay.what_if);
    let year = s.today.year();
    let today = p.salary_on(s.today).map(|x| p.breakdown(x.annual, year)).unwrap_or_default();
    let now = today.take_home;
    let typed = draft.edit.text.trim();
    let mut taxes: Option<El> = None;
    let result: El = if typed.is_empty() {
        let hint = if today.income_tax.is_worked() {
            "Type a salary to see its take-home pay: percentages scale with it, fixed amounts stay as they are, and income tax follows the brackets."
        } else {
            "Type a salary to see its take-home pay: percentages scale with it, fixed amounts stay as they are."
        };
        text(hint).font(k.ty.ui).color(k.c.text_muted).wrap()
    } else {
        match draft.parse(sym, false) {
            Ok(salary) => {
                let b = p.breakdown(salary, year);
                // What the brackets make of it, beside today's figure.
                let each: Vec<String> = b
                    .income_tax
                    .lines()
                    .map(|w| {
                        let was = today.income_tax.lines().find(|x| x.level == w.level).map(|x| x.tax).unwrap_or_default();
                        format!("{} {} a year (now {})", w.name, w.tax.format_whole(sym), was.format_whole(sym))
                    })
                    .collect();
                if !each.is_empty() {
                    taxes = Some(text(format!("{}.", each.join("; "))).font(k.ty.ui).color(k.c.text_muted).wrap().key("pay/what-if-tax"));
                }
                let more = b.take_home - now;
                let words = if more.is_zero() {
                    "the same as now".to_owned()
                } else if more.is_positive() {
                    format!("{} more than now", more.format_whole(sym))
                } else {
                    format!("{} less than now", (-more).format_whole(sym))
                };
                text(format!(
                    "Take-home {} a year, {} a payday: {words}.",
                    b.take_home.format_whole(sym),
                    p.per_period(b.take_home).format(sym)
                ))
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .wrap()
                .label(format!("What if: take-home {} a year, {words}", b.take_home.format(sym)))
            }
            Err(e) => text(e.to_string()).font(k.ty.ui).color(k.c.danger.fg).wrap().role("alert"),
        }
    };
    let body = row()
        .w_full()
        .gap(16.0)
        .items_center()
        .flex_wrap()
        .child(col().w(170.0).child(field))
        .child(col().grow(1.0).w(0.0).min_w(220.0).gap(4.0).child(result.key("pay/what-if-result")).children(taxes));
    section(k, "pay/what-if-block", "What if my salary were", None, body)
}
