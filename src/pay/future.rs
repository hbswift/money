//! One person's pay ahead and behind: bonuses, the coming years under their raise, and past
//! salaries with the date each took effect.
//!
//! Keys: `pay/bonuses` (rows `pay/bonus-{id}`, `pay/bonuses/add`), `pay/years` (rows
//! `pay/year-{year}`, `pay/years/edit`, `pay/years/said`, `pay/years/tables`), `pay/past`
//! (rows `pay/salary-{iso date}`, `…/remove`).

use rune::{Align, Cursor, El, Tx, col, row, text};
use rune_kit::Kit;

use super::YEARS_AHEAD;
use super::person::pct;
use crate::app::App;
use crate::model::Money;
use crate::model::pay::{Bonus, Person, Value};
use crate::model::pay_tax::{IncomeTax, stand_ins};
use crate::ui::theme::{tabular, tint};
use crate::ui::{MoneyText, buttons, section};

const W: f32 = 108.0;

fn head_cell(k: &Kit, t: &str, w: f32) -> El {
    text(t.to_owned()).font(k.ty.small).color(k.c.text_muted).w(w).align(Align::End).single_line()
}

/// "10% of salary · every year", "$5,000.00 · in 2026".
pub fn bonus_words(b: &Bonus, sym: &str) -> String {
    let what = match b.value {
        Value::Percent(bp) => format!("{} of salary", pct(bp)),
        Value::Amount(m) => m.format(sym),
    };
    let when = match b.year {
        Some(y) => format!("in {y}"),
        None => "every year".to_owned(),
    };
    format!("{what} \u{b7} {when}")
}

pub fn bonuses(s: &App, k: &Kit, p: &Person, width: f32) -> El {
    let sym = s.symbol();
    let add = buttons::section_add("Add bonus").on_press(|s: &mut App, _: &mut Tx| s.open_add_bonus()).build(k).key("pay/bonuses/add");
    if p.bonuses.is_empty() {
        let none = text("No bonuses. Add one as an amount or a percentage of salary, every year or once, with what is withheld from it.")
            .font(k.ty.ui)
            .color(k.c.text_muted)
            .wrap();
        return section(k, "pay/bonuses", "Bonuses", Some(add), none);
    }
    let year = s.today.year();
    let salary = p.salary_on(s.today).map(|x| x.annual).unwrap_or_default();
    let paid = p.bonuses_in(year, salary);
    let wide = width >= 620.0;
    let mut head = row().w_full().py(6.0).gap(12.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak).child(
        text("Bonus").font(k.ty.small).color(k.c.text_muted).grow(1.0).w(0.0).min_w(0.0),
    );
    if wide {
        head = head.child(head_cell(k, "Withheld", 80.0));
    }
    head = head.child(head_cell(k, &format!("{year}, before"), W)).child(head_cell(k, "after", W));
    let rows = p.bonuses.iter().map(|b| {
        let id = b.id;
        let this = paid.iter().find(|x| x.id == id);
        let amount = |m: Option<Money>| match m {
            Some(m) => MoneyText::new(m, sym).style(tabular(k.ty.ui)).build(k).w(W),
            None => text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w(W).label(format!("Not paid in {year}")),
        };
        let mut r = row()
            .key(format!("pay/bonus-{id}"))
            .w_full()
            .h(32.0)
            .gap(12.0)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .hover_fill(k.c.hover)
            .cursor(Cursor::Pointer)
            .role("button")
            .focusable(true).press_on_return()
            .label(format!("{}, {}", b.name, bonus_words(b, sym)))
            .help("Edit bonus")
            .on_press(move |s: &mut App, _: &mut Tx| s.open_edit_bonus(id))
            .child(
                row()
                    .grow(1.0)
                    .w(0.0)
                    .min_w(0.0)
                    .gap(6.0)
                    .child(text(b.name.clone()).font(k.ty.ui).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0))
                    .child(text(format!("\u{b7} {}", bonus_words(b, sym))).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().shrink_by(4.0).min_w(0.0)),
            );
        if wide {
            r = r.child(text(pct(b.withholding_bp)).font(tabular(k.ty.ui)).color(k.c.text_muted).align(Align::End).w(80.0));
        }
        r.child(amount(this.map(|x| x.gross))).child(amount(this.map(|x| x.net)))
    });
    section(k, "pay/bonuses", "Bonuses", Some(add), col().w_full().child(head).children(rows))
}

/// This year at today's salary and the years after it, each raised from the one before.
pub fn years(s: &App, k: &Kit, p: &Person, width: f32) -> El {
    let sym = s.symbol();
    let rows = s.data.pay_outlook(p, s.today, YEARS_AHEAD);
    let (raise, bonus) = (width >= 560.0, width >= 700.0 && rows.iter().any(|y| !y.bonus_net.is_zero()));
    let mut head = row().w_full().py(6.0).gap(12.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak).child(
        text("Year").font(k.ty.small).color(k.c.text_muted).grow(1.0).w(0.0).min_w(48.0),
    );
    if raise {
        head = head.child(head_cell(k, "Raise", 64.0));
    }
    head = head.child(head_cell(k, "Salary", W));
    if bonus {
        head = head.child(head_cell(k, "Bonuses, after", W));
    }
    head = head.child(head_cell(k, "Take-home", W)).child(head_cell(k, "Each payday", W));
    let n = rows.len();
    let lines = rows.iter().enumerate().map(|(i, y)| {
        let money = |m: Money, strong: bool| MoneyText::new(m, sym).whole().compact_if_huge().style(tabular(if strong { k.ty.ui_medium } else { k.ty.ui })).build(k).w(W);
        let mut r = row()
            .key(format!("pay/year-{}", y.year))
            .w_full()
            .h(31.0)
            .gap(12.0)
            .items_center()
            .label(format!("{}: salary {}, take-home {}", y.year, y.salary.format(sym), y.total().format(sym)))
            .child(text(y.year.to_string()).font(tabular(k.ty.ui)).color(k.c.text_base).grow(1.0).w(0.0).min_w(48.0));
        if raise {
            let words = match y.raise_bp {
                Some(bp) => pct(bp),
                None => "now".to_owned(),
            };
            let own = y.raise_bp.is_some() && p.raises.iter().any(|r| r.year == y.year);
            r = r.child(text(words).font(tabular(k.ty.ui)).color(if own { k.c.text_base } else { k.c.text_muted }).align(Align::End).w(64.0));
        }
        r = r.child(money(y.salary, false));
        if bonus {
            r = r.child(money(y.bonus_net, false));
        }
        r = r.child(money(y.total(), true)).child(MoneyText::new(p.per_period(y.take_home), sym).style(tabular(k.ty.ui)).build(k).w(W));
        if i == 0 {
            r = r.fill(tint(k));
        }
        if i + 1 != n {
            r = r.border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak);
        }
        r
    });
    let edit = buttons::row_edit("Raises\u{2026}").on_press(|s: &mut App, _: &mut Tx| s.open_raises()).build(k).key("pay/years/edit");
    let own = rows.iter().skip(1).filter(|y| p.raises.iter().any(|r| r.year == y.year)).count();
    let mut said = format!("A raise of {} at the start of each year", pct(p.raise_bp));
    if own > 0 {
        said.push_str(&format!(", with {own} year{} set on {} own", if own == 1 { "" } else { "s" }, if own == 1 { "its" } else { "their" }));
    }
    said.push_str(". Take-home includes bonuses after withholding; a payday's share doesn't. Percentages scale with the salary; fixed amounts stay.");
    let mut notes = col().w_full().gap(4.0).child(text(said).font(k.ty.small).color(k.c.text_muted).wrap().key("pay/years/said"));
    // Worked-out income tax: each year's own tables, and where another year's stood in.
    if rows.iter().any(|y| y.income_tax.is_worked()) {
        let taxes: Vec<IncomeTax> = rows.iter().map(|y| y.income_tax.clone()).collect();
        let mut tables = "Income tax follows each year's tables; a bonus keeps its own withholding.".to_owned();
        let used = super::tax::stand_in_words(&stand_ins(&taxes));
        if !used.is_empty() {
            tables = format!("Income tax follows each year's tables where there are any: {}. Brackets are never guessed ahead; a bonus keeps its own withholding.", used.join("; "));
        }
        notes = notes.child(text(tables).font(k.ty.small).color(k.c.text_muted).wrap().key("pay/years/tables"));
    }
    let body = col().w_full().gap(10.0).child(col().w_full().child(head).children(lines)).child(notes);
    section(k, "pay/years", "The coming years", Some(edit), body)
}

/// Every salary so far, newest first, with the date it took effect.
pub fn past(s: &App, k: &Kit, p: &Person) -> El {
    let sym = s.symbol();
    let current = p.salary_on(s.today).map(|x| x.from);
    let only = p.salaries.len() == 1;
    let mut before: Option<Money> = None;
    let mut rows: Vec<El> = Vec::new();
    for x in &p.salaries {
        let from = x.from;
        let change = before.and_then(|b| b.change_ratio(x.annual)).map(|r| format!("{}{}", if r >= 0.0 { "+" } else { "\u{2212}" }, crate::ui::percent(r.abs())));
        before = Some(x.annual);
        let mut note = format!("from {}", from.short());
        if Some(from) == current {
            note.push_str(" \u{b7} now");
        } else if from > s.today {
            note.push_str(" \u{b7} to come");
        }
        let mut r = row()
            .key(format!("pay/salary-{}", from.iso()))
            .w_full()
            .h(36.0)
            .gap(12.0)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .label(format!("{} a year {note}", x.annual.format(sym)))
            .child(MoneyText::new(x.annual, sym).whole().style(tabular(k.ty.ui_medium)).align_start().build(k).w(110.0))
            .child(text(note).font(k.ty.ui).color(k.c.text_muted).grow(1.0).shrink().min_w(0.0).single_line().truncate())
            .child(text(change.unwrap_or_default()).font(tabular(k.ty.ui)).color(k.c.text_muted).w(64.0).align(Align::End));
        if !only {
            r = r.child(
                buttons::build_danger(
                    buttons::row_danger("Remove").on_press(move |s: &mut App, _: &mut Tx| s.remove_salary(from)),
                    k,
                )
                .label(format!("Remove the salary from {}", from.short()))
                .key(format!("pay/salary-{}/remove", from.iso())),
            );
        }
        rows.push(r);
    }
    rows.reverse();
    section(k, "pay/past", "Salaries so far", None, col().w_full().children(rows))
}
