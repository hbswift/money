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
use crate::ui::theme::{row_rule, tabular, tint};
use crate::ui::{MoneyText, buttons, section};

const W: f32 = 108.0;

fn head_cell(k: &Kit, t: &str, w: f32) -> El {
    text(t.to_owned()).font(k.ty.small).color(k.c.text_muted).w(w).align(Align::End).single_line()
}

/// "10% of salary · every year", "$5,000.00 · in 2026".
pub fn bonus_words(b: &Bonus, sym: crate::model::MoneyFmt<'_>) -> String {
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

pub fn bonuses(s: &App, k: &Kit, p: &Person, width: f32, layout: crate::ui::Layout) -> El {
    let sym = s.money_fmt();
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
    let mut head = row().w_full().py(4.0).gap(12.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak).child(
        text("Bonus").font(k.ty.small).color(k.c.text_muted).grow(1.0).w(0.0).min_w(0.0),
    );
    if wide {
        head = head.child(head_cell(k, "Withheld", 80.0));
    }
    head = head.child(head_cell(k, &format!("{year}, before"), W)).child(head_cell(k, "after", W));
    // Once any bonus's words don't fit beside its name, every row has them under it (but in the
    // smaller windows).
    let room = crate::ui::section_body_width(width) - 2.0 * (W + 12.0) - if wide { 92.0 } else { 0.0 } - 4.0;
    let measure = |t: &str| crate::ui::layout::text_width(t, k.ty.ui);
    let under = layout.roomy()
        && p.bonuses.iter().any(|b| measure(&b.name) + measure(&format!("\u{b7} {}", bonus_words(b, sym))) > room);
    let rows = p.bonuses.iter().enumerate().map(|(i, b)| {
        let id = b.id;
        let name = text(b.name.clone()).font(k.ty.ui).color(k.c.text_base).single_line().truncate();
        let this = paid.iter().find(|x| x.id == id);
        let amount = |m: Option<Money>| match m {
            Some(m) => MoneyText::new(m, sym).style(tabular(k.ty.ui)).build(k).w(W),
            None => text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w(W).label(format!("Not paid in {year}")),
        };
        let mut r = row()
            .key(format!("pay/bonus-{id}"))
            .w_full()
            .gap(12.0)
            .items_center()
            .hover_fill(k.c.hover)
            .cursor(Cursor::Pointer)
            .role("button")
            .focusable(true).press_on_return()
            .label(format!("{}, {}", b.name, bonus_words(b, sym)))
            .help("Edit bonus")
            .on_press(move |s: &mut App, _: &mut Tx| s.open_edit_bonus(id));
        r = if under {
            r.min_h(32.0).py(4.0).child(crate::ui::layout::words_under(k, name, bonus_words(b, sym)))
        } else {
            r.h(32.0).child(
                row()
                    .grow(1.0)
                    .w(0.0)
                    .min_w(0.0)
                    .gap(4.0)
                    .child(name.shrink().min_w(0.0))
                    .child(text(format!("\u{b7} {}", bonus_words(b, sym))).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().shrink_by(4.0).min_w(0.0)),
            )
        };
        if wide {
            r = r.child(text(pct(b.withholding_bp)).font(tabular(k.ty.ui)).color(k.c.text_muted).align(Align::End).w(80.0));
        }
        let r = crate::ui::describe_row(r.child(amount(this.map(|x| x.gross))).child(amount(this.map(|x| x.net))));
        k.focus_ring(row_rule(k, r, i + 1 == p.bonuses.len()), 2.0, 1.0)
    });
    section(k, "pay/bonuses", "Bonuses", Some(add), col().w_full().child(head).children(rows))
}

/// This year at today's salary and the years after it, each raised from the one before.
pub fn years(s: &App, k: &Kit, p: &Person, width: f32, layout: crate::ui::Layout) -> El {
    let sym = s.money_fmt();
    let rows = s.data.pay_outlook(p, s.today, YEARS_AHEAD);
    let raise = width >= 560.0;
    let bonuses = rows.iter().any(|y| !y.bonus_net.is_zero());
    let whole = |m: Money, strong: bool| MoneyText::new(m, sym).whole().compact_if_huge().style(tabular(if strong { k.ty.ui_medium } else { k.ty.ui }));
    let each = |y: &crate::model::pay::YearPay| MoneyText::new(p.per_period(y.take_home), sym).style(tabular(k.ty.ui));
    // The amounts: salary, bonuses, take-home, each payday. In a large window the table has half
    // the page: with too little room for four full columns, each takes what its figures need,
    // so the bonuses still show.
    const HEADS: [&str; 4] = ["Salary", "Bonuses, after", "Take-home", "Each payday"];
    let mut cols = [W; 4];
    let mut bonus = bonuses && width >= 700.0;
    if bonuses && raise && !bonus && layout.wide() {
        let widest = |of: &dyn Fn(&crate::model::pay::YearPay) -> MoneyText| crate::ui::layout::widest_figure(rows.iter().map(|y| of(y).shown()), k.ty.ui_medium);
        let needs = [widest(&|y| whole(y.salary, false)), widest(&|y| whole(y.bonus_net, false)), widest(&|y| whole(y.total(), true)), widest(&each)];
        let room = crate::ui::section_body_width(width) - 48.0 - 64.0 - 5.0 * 12.0;
        let needs: Vec<f32> = needs.iter().zip(HEADS).map(|(n, head)| n.max(crate::ui::layout::text_width(head, k.ty.small))).collect();
        if needs.iter().sum::<f32>() <= room {
            bonus = true;
            // What is left over is shared out.
            let spare = (room - needs.iter().sum::<f32>()) / 4.0;
            cols.iter_mut().zip(&needs).for_each(|(c, n)| *c = (n + spare).min(W));
        }
    }
    let mut head = row().w_full().py(4.0).gap(12.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak).child(
        text("Year").font(k.ty.small).color(k.c.text_muted).grow(1.0).w(0.0).min_w(48.0),
    );
    if raise {
        head = head.child(head_cell(k, "Raise", 64.0));
    }
    head = head.child(head_cell(k, HEADS[0], cols[0]));
    if bonus {
        head = head.child(head_cell(k, HEADS[1], cols[1]));
    }
    head = head.child(head_cell(k, HEADS[2], cols[2])).child(head_cell(k, HEADS[3], cols[3]));
    let n = rows.len();
    let lines = rows.iter().enumerate().map(|(i, y)| {
        let mut r = row()
            .key(format!("pay/year-{}", y.year))
            .w_full()
            .h(32.0)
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
            r = r.child(text(words).key(format!("pay/year-{}/raise", y.year)).font(tabular(k.ty.ui)).color(if own { k.c.text_base } else { k.c.text_muted }).align(Align::End).w(64.0));
        }
        r = r.child(whole(y.salary, false).build(k).w(cols[0]));
        if bonus {
            r = r.child(whole(y.bonus_net, false).build(k).w(cols[1]));
        }
        r = r.child(whole(y.total(), true).build(k).w(cols[2])).child(each(y).build(k).w(cols[3]));
        if i == 0 {
            r = r.fill(tint(k));
        }
        row_rule(k, r, i + 1 == n)
    });
    let edit = buttons::row_edit("Raises").on_press(|s: &mut App, _: &mut Tx| s.open_raises()).build(k).key("pay/years/edit");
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
    let body = col().w_full().gap(8.0).child(col().w_full().child(head).children(lines)).child(notes);
    section(k, "pay/years", "The coming years", Some(edit), body)
}

/// Every salary so far, newest first, with the date it took effect.
pub fn past(s: &App, k: &Kit, p: &Person) -> El {
    let sym = s.money_fmt();
    let current = p.salary_on(s.today).map(|x| x.from);
    let only = p.salaries.len() == 1;
    let mut before: Option<Money> = None;
    let mut rows: Vec<El> = Vec::new();
    for x in &p.salaries {
        let from = x.from;
        let change = before.and_then(|b| b.change_ratio(x.annual)).map(|r| {
            if sym.is_hidden() {
                crate::model::MASK.to_owned()
            } else {
                format!("{}{}", if r >= 0.0 { "+" } else { "\u{2212}" }, crate::ui::percent(r.abs(), sym))
            }
        });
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
        // Salary changes need the older salary first. That row is shown last.
        rows.push(row_rule(k, r, rows.is_empty()));
    }
    rows.reverse();
    section(k, "pay/past", "Salaries so far", None, col().w_full().children(rows))
}
