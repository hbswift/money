//! Budgets' grid (16): six months (three in a narrow window) of each budgeted category, the
//! month's spending over its status for a monthly target, the spending alone for a yearly one.

use rune::{Align, El, Tx, col, el, row, text};
use rune_kit::Kit;

use super::budgets::{Place, last_shown, move_grid, page_button};
use super::summary::category_label;
use crate::app::App;
use crate::model::budgets::{Cadence, limit_words, remaining_words};
use crate::model::expenses::Period;
use crate::model::{Date, Money};
use crate::ui::{badges, icons, theme};

pub fn grid(s: &App, k: &Kit, place: Place, compact: bool) -> El {
    let sym = s.symbol();
    let year = place.year;
    let first = s.data.first_budget_month(year, s.today).unwrap_or(1);
    let last = last_shown(s, year);
    let count = if compact { 3 } else { 6 };
    // Use the first full page even when the month selected was January.
    let end = place.grid_end.max(first + count - 1).min(last.max(first));
    let start = (end + 1).saturating_sub(count).max(first);
    let months: Vec<u32> = (start..=end).collect();
    let span = |m: u32| -> Period {
        let from = Date::new(year, m, 1).unwrap_or(s.today);
        Period { from, to: from.last_of_month().min(s.today.max(from)) }
    };
    let range = if start == end { format!("{} {year}", crate::model::month_short(start)) } else { format!("{} \u{2013} {} {year}", crate::model::month_short(start), crate::model::month_short(end)) };
    let prev = page_button(k, "expenses/budget-grid/previous", "Previous months", &icons::CHEVRON_LEFT, start > first, move |s: &mut App, _: &mut Tx| move_grid(s, end, -(count as i32)));
    let next = page_button(k, "expenses/budget-grid/next", "Next months", &icons::CHEVRON_RIGHT, end < last, move |s: &mut App, _: &mut Tx| move_grid(s, end, count as i32));
    let head = row().w_full().min_h(28.0).gap(10.0).items_center()
        .child(text("Month by category").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
        .child(prev)
        .child(text(range.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line())
        .child(next);
    let gap = 10.0;
    let row_h = if compact { 48.0 } else { 53.0 };
    let name_w = 1.4;
    let header = row().w_full().h(32.0).gap(gap).px(10.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(row().grow(name_w).w(0.0).child(text("Category").font(k.ty.small).color(k.c.text_muted)))
        .children(months.iter().map(|m| {
            let ink = if *m == end { theme::blue(k) } else { k.c.text_muted };
            row().grow(1.0).w(0.0).justify_end().child(text(crate::model::month_short(*m)).font(k.ty.small_medium).color(ink))
        }));
    let mut body = col().key("expenses/budget-grid").w_full().role("table").label(format!("Budgets by month, {range}")).child(header);
    // Monthly targets first, then yearly, each in the editor's order.
    let mut categories: Vec<(crate::model::CategoryId, Money, Cadence)> = s.data.budget_categories(year).into_iter()
        .filter_map(|c| s.data.target(c, year).map(|(m, cad)| (c, m, cad))).collect();
    categories.sort_by_key(|c| c.2 == Cadence::Yearly);
    for (i, &(c, limit, cadence)) in categories.iter().enumerate() {
        let name = category_label(&s.data, c);
        let per = if cadence == Cadence::Monthly { "month" } else { "year" };
        let lead = row().grow(name_w).w(0.0).min_w(0.0).gap(9.0).items_center()
            .child(badges::bill(k, &name, "").disc(24.0))
            .child(col().min_w(0.0).shrink()
                .child(text(name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().help_when_truncated(name.clone()))
                .child(text(format!("{} / {per}", limit_words(limit, sym))).font(k.ty.small).color(k.c.text_muted).single_line()));
        let mut line = row().key(format!("expenses/budget-grid-{c}")).w_full().h(row_h).gap(gap).px(10.0).items_center().child(lead);
        if cadence == Cadence::Yearly {
            line = line.fill(theme::tint(k));
        }
        for m in &months {
            let p = span(*m);
            let counted = s.data.budget_spent(c, p, s.today);
            let has = counted.is_some();
            let spent = counted.unwrap_or_default();
            let open = year == s.today.year() && *m == s.today.month();
            let font = theme::tabular(k.ty.ui_medium);
            let mut cell = col().grow(1.0).w(0.0).items_end().gap(0.0)
                .role("button").focusable(true).press_on_return().cursor(rune::Cursor::Pointer).hover_fill(k.c.hover).radius(6.0)
                .key(format!("expenses/budget-grid-{c}-{m}"))
                .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| s.show_budget_bills(c, p)));
            let dash = "\u{2014}";
            match cadence {
                Cadence::Yearly => {
                    let words = if has { spent.format(sym) } else { dash.to_owned() };
                    cell = cell.label(format!("{name}, {}, {words}", crate::model::month_short(*m)))
                        .child(text(words).font(font).color(if has { k.c.text_base } else { k.c.text_faint }).align(Align::End));
                }
                Cadence::Monthly => {
                    let r = limit - spent;
                    let status = remaining_words(r, sym, !open);
                    let ink = if r < Money::ZERO { crate::ui::loss(k) } else if open { k.c.text_base } else if r > Money::ZERO { crate::ui::gain(k) } else { k.c.text_muted };
                    let top = if has { spent.format(sym) } else { dash.to_owned() };
                    let spoken = if has { format!("{top}, {status}") } else { format!("No bills logged, {} left", limit.format(sym)) };
                    cell = cell.label(format!("{name}, {}, {spoken}", crate::model::month_short(*m)))
                        .child(text(top).font(font).color(if has { k.c.text_base } else { k.c.text_faint }).align(Align::End).single_line())
                        .child(text(if has { status } else { format!("{} left", limit.format(sym)) }).font(theme::tabular(k.ty.small)).color(ink).align(Align::End).single_line());
                }
            }
            line = line.child(cell);
        }
        body = body.child(theme::row_rule(k, line, i + 1 == categories.len()));
    }
    col().w_full().gap(10.0).child(head).child(body)
        .child(row().w_full().gap(8.0).items_start()
            .child(rune::icon(&icons::INFO, 14.0).color(k.c.icon_muted).mt(2.0).a11y_hidden())
            .child(text("Yearly rows show bills by month. The full year\u{2019}s spending counts toward the limit.").font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0)))
        .child(el())
}
