//! Cash flow By month (19, 22, 67, 68, 70): the figures, the loan notes, the months table,
//! the month detail (78) and the Choose dates dialog.

use rune::{Align, El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::expenses::period::DatesForm;
use crate::model::expenses::Period;
use crate::model::income::{Flow, rate_words};
use crate::model::loans::Gap;
use crate::model::periods::Choice;

use crate::model::{Date, Money};
use crate::ui::{DateDraft, DateInput, EmptyState, FormDialog, MoneyText, icons, theme};

/// One month row: its dates, its flow, and the loans missing their payment in it.
pub struct MonthRow {
    pub span: Period,
    pub flow: Flow,
    pub gaps: Vec<Gap>,
}

/// The months of the period through today, newest first.
#[cfg(test)]
pub fn rows(s: &App) -> Vec<MonthRow> {
    let span = s.cashflow_span();
    let gaps = s.data.loan_gaps(span, s.today);
    let (monthly, _) = s.data.monthly_flows(span);
    rows_from(monthly, &gaps)
}

fn rows_from(monthly: Vec<(Period, Flow)>, gaps: &[Gap]) -> Vec<MonthRow> {
    let mut v: Vec<MonthRow> = monthly
        .into_iter()
        .map(|(span, flow)| MonthRow {
            span,
            flow,
            gaps: gaps.iter().copied().filter(|g| g.month == span.from.first_of_month()).collect(),
        })
        .collect();
    v.reverse();
    v
}

/// A month's name in the table: `October`, `Nov 1 – 20`, with a year when the period spans
/// two.
pub fn month_words(p: Period, years: bool) -> String {
    let whole = p.from.day() == 1 && p.to == p.to.last_of_month();
    match (whole, years) {
        (true, false) => p.from.month_long().to_owned(),
        (true, true) => p.from.month_year(),
        (false, false) => format!("{} {} \u{2013} {}", p.from.month_short(), p.from.day(), p.to.day()),
        (false, true) => format!("{} {} \u{2013} {}, {}", p.from.month_short(), p.from.day(), p.to.day(), p.to.year()),
    }
}

/// The page.
pub fn page(s: &App, k: &Kit, layout: crate::ui::Layout, compact: bool) -> Vec<El> {
    let sym = s.money_fmt();
    let span = s.cashflow_span();
    if span.from > s.today {
        return vec![future(k)];
    }
    let (monthly, total) = s.data.monthly_flows(span);
    let gaps = s.data.loan_gaps(span, s.today);
    let months = rows_from(monthly, &gaps);
    let unlinked = s.data.unlinked_loans(s.today);
    let unsure = s.data.loan_notes(span, s.today).iter().any(crate::model::loans::Note::qualifies);
    if total.receipts == 0 && total.bills == 0 {
        return vec![EmptyState::new("No income or bills yet", "Record what arrived and log a bill to compare them.")
            .icon(&icons::COINS)
            .before_edit_action("cashflow/blank-bill", "Add bill", |s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
            .action_icon(&icons::PLUS)
            .action("cashflow/blank-income", "Add income", |s: &mut App, tx: &mut Tx| s.open_receipt_form(tx))
            .build(k).key("cashflow/blank")];
    }
    if total.receipts == 0 {
        return super::income::no_income(s, k, span, &total, &gaps);
    }
    let totals = strip(s, k, &total, !gaps.is_empty(), !unlinked.is_empty() || unsure, layout, compact);
    let mut out = Vec::new();
    out.extend(super::loans::notes(s, k, &gaps, &unlinked, compact));
    if months.iter().any(|m| m.flow.receipts == 0 && m.flow.bills > 0) {
        out.push(note(k, "Some months have no recorded income. The total includes their bills."));
    }
    if total.bills == 0 {
        out.push(row().w_full().gap(8.0).items_center()
            .child(note(k, "No bills logged for this period. The rate uses recorded bills only.").grow(1.0).w(0.0))
            .child(crate::ui::buttons::row_edit("Add bill").on_press(|s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx)).build(k).key("cashflow/no-bills-add")));
    }
    let table = table(s, k, &months, &total, !gaps.is_empty(), layout, compact);
    let words = if compact {
        "All logged bills count once, including full loan payments. Card payments are transfers.".to_owned()
    } else if total.linked_bills > 0 {
        format!("Spent counts every logged bill once. That includes {} in full payments linked to loans. Card payments are transfers.", total.linked.format(sym))
    } else {
        "Spent counts every logged bill once. Card payments are transfers.".to_owned()
    };
    out.push(col().w_full().gap(12.0).child(table).child(note(k, &words)));
    if layout.wide() {
        let detail = col().gap(layout.gap()).children(out);
        return vec![layout.columns(totals, totals_width(layout), detail)];
    }
    out.insert(0, totals);
    out
}

/// Dates that haven't arrived yet (B2): By month and Income alike.
pub fn future(k: &Kit) -> El {
    EmptyState::new("These dates haven\u{2019}t arrived yet", "Choose a period through today.")
        .icon(&icons::CALENDAR).before_action("cashflow/future-choose", "Choose dates", |s: &mut App, _: &mut Tx| s.open_cashflow_dates())
        .build(k).key("cashflow/future")
}

/// A quiet line with the "i".
pub fn note(k: &Kit, words: &str) -> El {
    row().w_full().gap(8.0).items_start()
        .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
        .child(text(words.to_owned()).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0))
}

/// The four figures: income received, spent, kept, savings rate.
fn strip(s: &App, k: &Kit, total: &Flow, gap: bool, unlinked: bool, layout: crate::ui::Layout, compact: bool) -> El {
    let sym = s.money_fmt();
    let through = s.cashflow_span().to;
    let kept = total.kept();
    let rate = total.rate_tenths();
    let (width, rule) = totals_metrics(k, layout, compact, 4);
    let size = if compact { 24.0 } else { layout.size(32.0, 48.0) };
    let label = |w: &str| text(w.to_owned()).font(k.ty.ui_medium).color(k.c.text_muted).single_line().truncate();
    let under = |w: String| text(w).font(k.ty.small).color(k.c.text_muted).single_line().truncate();
    let figure = |e: El| row().h(if compact { 32.0 } else { layout.size(40.0, 60.0) }).items_center().child(e);
    let money = |m: Money, ink| crate::ui::headline(k, m.abs(), sym, width, size).color(ink);
    // A figure below zero keeps its minus (the headline draws the amount without one).
    // One that rounds to nothing as shown is `$0`, never `−$0`.
    let signed = |m: Money, ink| if !sym.is_hidden() && m.is_negative_whole() { row().items_center().child(text("\u{2212}").font(theme::display(size)).color(ink)).child(money(m, ink)) } else { money(m, ink) };
    let dash = || text("\u{2014}").font(theme::display(size)).color(k.c.text_muted);
    let cell = |a: El, b: El, c: El, name: String| (if layout.wide() { col().w_full() } else { col().grow(1.0).w(0.0) }).min_w(0.0).gap(4.0).label(name).child(a).child(figure(b)).child(c);
    let kept_cell = match (gap, kept) {
        (false, Some(m)) => {
            let ink = if !sym.is_hidden() && m.is_negative_whole() { crate::ui::loss(k) } else { k.c.text_base };
            let fig = signed(m, ink);
            cell(label("Kept"), fig, under("Income less bills".into()), format!("Kept: {}", m.format(sym)))
        }
        _ => cell(label("Kept"), dash(), under("Check bills".into()), "Kept: incomplete".into()),
    };
    let rate_cell = match (gap, rate) {
        (false, Some(t)) => {
            let words = sym.mask_text(rate_words(t));
            let ink = if !sym.is_hidden() && t < 0 { crate::ui::loss(k) } else { k.c.text_base };
            cell(label("Savings rate"), text(words.clone()).font(theme::display(size)).color(ink),
                under(if unlinked { "Logged bills only".into() } else { "Kept \u{f7} income".into() }), format!("Savings rate: {words}"))
        }
        _ => cell(label("Savings rate"), dash(), under("Incomplete".into()), "Savings rate: incomplete".into()),
    };
    let income = cell(label("Income received"), money(total.income, k.c.text_base), under(format!("Through {} {}", through.month_short(), through.day())), format!("Income received: {}", total.income.format(sym)));
    let spent = cell(label(if gap { "Spent so far" } else { "Spent" }), signed(total.spent, if !sym.is_hidden() && total.spent.is_negative_whole() { crate::ui::gain(k) } else { k.c.text_base }), under(crate::model::book::plural(total.bills, "bill")), format!("Spent: {}", total.spent.format(sym)));
    if layout.wide() {
        return totals_column(k, layout, "cashflow/figures", [income, spent, kept_cell, rate_cell]);
    }
    row().key("cashflow/figures").w_full().items_stretch()
        .child(income).child(rule()).child(spent).child(rule())
        .child(kept_cell)
        .child(rule())
        .child(rate_cell)
}

/// The months table with its total.
fn table(s: &App, k: &Kit, months: &[MonthRow], total: &Flow, gap: bool, layout: crate::ui::Layout, compact: bool) -> El {
    let sym = s.money_fmt();
    let span = s.cashflow_span();
    let years = span.from.year() != span.to.year();
    let teal = theme::teal(k);
    let blue = theme::blue(k).alpha(0.86);
    let mut head = row().w_full().min_h(28.0).gap(16.0).items_center()
        .child(text(crate::model::periods::range_words(span)).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0));
    // Compact: six months a page, newest first.
    let per = if compact { 6 } else { months.len().max(1) };
    let pages = months.len().div_ceil(per).max(1);
    let page = s.cashflow.page.min(pages - 1);
    let shown: Vec<&MonthRow> = months.iter().skip(page * per).take(per).collect();
    if compact {
        let short = |m: &MonthRow| if years { format!("{} \u{2019}{:02}", m.span.from.month_short(), m.span.from.year().rem_euclid(100)) } else { m.span.from.month_short().to_owned() };
        let first = shown.last().map(|m| short(m)).unwrap_or_default();
        let last = shown.first().map(|m| short(m)).unwrap_or_default();
        head = head
            .child(crate::expenses::budgets::page_button(k, "cashflow/previous", "Previous months", &icons::CHEVRON_LEFT, page + 1 < pages, |s: &mut App, _: &mut Tx| s.cashflow.page += 1))
            .child(text(format!("{first} \u{2013} {last}")).font(k.ty.ui).color(k.c.text_muted).single_line())
            .child(crate::expenses::budgets::page_button(k, "cashflow/next", "Next months", &icons::CHEVRON_RIGHT, page > 0, |s: &mut App, _: &mut Tx| s.cashflow.page = s.cashflow.page.saturating_sub(1)));
    } else {
        head = head.child(crate::ui::month_bars::legend_item(k, teal, "Spent", false)).child(crate::ui::month_bars::legend_item(k, blue, "Kept", false));
    }
    let tracks: &[f32] = if compact { &[1.1, 1.05, 1.0, 1.05, 1.0] } else { &[1.0, 1.0, 1.0, 1.7, 1.0, 0.91] };
    let row_h = if compact { 36.0 } else if gap { layout.size(32.0, 60.0) } else { layout.size(36.0, 64.0) };
    let small = |w: &str| text(w.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line();
    // The amounts take what they need, first from the bars.
    let widths = layout.roomy().then(|| {
        use crate::ui::layout::{text_width, tracks as fit, widest_figure};
        let amounts = |of: &dyn Fn(&Flow) -> Option<Money>| widest_figure(
            months.iter().map(|m| &m.flow).chain([total]).filter_map(of).map(|m| MoneyText::new(m, sym).shown()), k.ty.ui_medium);
        let name = months.iter().map(|m| text_width(&month_words(m.span, years), k.ty.ui_medium)).fold(0.0, f32::max);
        let rate = widest_figure(months.iter().map(|m| &m.flow).chain([total]).filter_map(|f| f.rate_tenths()).map(rate_words), k.ty.ui_medium);
        let needs = [60.0, name, amounts(&|f| Some(f.income)), amounts(&|f| Some(f.spent)), amounts(&|f| f.kept()), rate.max(text_width("Savings rate", k.ty.small))];
        let beside = if layout.wide() { totals_width(layout) + layout.gap() } else { 0.0 };
        let room = layout.width - beside - 2.0 * 16.0 - 6.0 * 8.0 - 12.0;
        let t = fit(room, &[tracks[3], tracks[0], tracks[1], tracks[2], tracks[4], tracks[5]], &needs);
        [t[1], t[2], t[3], t[0], t[4], t[5]]
    });
    let cell = |i: usize, e: El, end: bool| {
        let c = match &widths {
            Some(w) => row().w(w[i]),
            None => row().grow(tracks[i]).w(0.0),
        }.min_w(0.0).items_center();
        (if end { c.justify_end() } else { c }).child(e)
    };
    let (kept_i, rate_i) = if compact { (3, 4) } else { (4, 5) };
    let mut header = row().w_full().h(32.0).gap(8.0).px(16.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(cell(0, small("Month"), false)).child(cell(1, small("Income"), true)).child(cell(2, small("Spent"), true));
    if !compact {
        header = header.child(cell(3, el(), false));
    }
    header = header.child(cell(kept_i, small("Kept"), true)).child(cell(rate_i, small("Savings rate"), true)).child(el().w(12.0));
    let peak = months.iter().filter(|m| m.flow.income.is_positive()).map(|m| m.flow.income).max().unwrap_or(Money::ZERO);
    let figure = |m: Option<Money>| -> El {
        match m {
            Some(m) => MoneyText::new(m, sym).style(theme::tabular(k.ty.ui_medium)).build(k),
            None => text("\u{2014}").font(k.ty.ui).color(k.c.text_muted),
        }
    };
    let rate_el = |t: Option<i64>| -> El {
        match t {
            Some(t) => text(sym.mask_text(rate_words(t))).font(theme::tabular(k.ty.ui_medium)).color(if !sym.is_hidden() && t < 0 { crate::ui::loss(k) } else { k.c.text_base }).align(Align::End),
            None => text("\u{2014}").font(k.ty.ui).color(k.c.text_muted),
        }
    };
    let mut body = col().key("cashflow/months").w_full().role("table").label("By month").child(header);
    for m in &shown {
        let f = &m.flow;
        let gap_here = !m.gaps.is_empty();
        let income = (f.receipts > 0).then_some(f.income);
        let kept = if gap_here { None } else { f.kept() };
        let rate = if gap_here { None } else { f.rate_tenths() };
        let name = month_words(m.span, years);
        let first = m.span.from;
        let what = match (income, kept) {
            (None, _) if f.spent_shown().is_none() => "No income or bills recorded".to_owned(),
            (None, _) => "No income recorded".to_owned(),
            (_, None) => "Kept and savings rate incomplete".to_owned(),
            (Some(i), Some(kp)) => format!("{} received, {} spent, {} kept, savings rate {}", i.format(sym), f.spent.format(sym), kp.format(sym), rate.map_or_else(|| "\u{2014}".into(), |t| sym.mask_text(rate_words(t)))),
        };
        let mut line = row().key(format!("cashflow/month-{}", first.iso())).w_full().h(row_h).gap(8.0).px(16.0).items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .role("button").focusable(true).press_on_return().cursor(rune::Cursor::Pointer).hover_fill(k.c.hover).press_fill(k.c.pressed)
            .label(format!("Show cash flow for {}, {what}", first.month_year()))
            .on_press(move |s: &mut App, _: &mut Tx| s.cashflow.month = Some(first))
            .child(cell(0, text(name).font(k.ty.ui_medium).color(k.c.text_base).single_line(), false))
            .child(cell(1, figure(income), true))
            .child(cell(2, figure(f.spent_shown()), true));
        if !compact {
            let bar = match (income, kept) {
                (Some(i), Some(kp)) if sym.is_hidden() && i.is_positive() && !f.spent.is_negative() && !kp.is_negative() && peak.is_positive() => {
                    crate::ui::privacy::neutral_bar(k, layout.size(8.0, 12.0))
                }
                (Some(i), Some(kp)) if i.is_positive() && !f.spent.is_negative() && !kp.is_negative() && peak.is_positive() => {
                    let w = (i.to_units_f64() / peak.to_units_f64()) as f32;
                    let spent_share = (f.spent.to_units_f64() / i.to_units_f64()) as f32;
                    row().w_frac(w).h(layout.size(8.0, 12.0)).a11y_hidden()
                        .child(el().grow(spent_share.max(0.001)).w(0.0).h_full().corners([4.0, 0.0, 0.0, 4.0]).fill(teal))
                        .child(el().grow((1.0 - spent_share).max(0.001)).w(0.0).h_full().corners([0.0, 4.0, 4.0, 0.0]).fill(blue))
                }
                _ => el(),
            };
            line = line.child(cell(3, bar.pl(8.0), false));
        }
        line = line.child(cell(kept_i, if gap_here { text("\u{2014}").font(k.ty.ui).color(k.c.text_muted) } else { figure(kept) }, true))
            .child(cell(rate_i, rate_el(rate), true))
            .child(row().w(12.0).justify_end().child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted)));
        body = body.child(k.focus_ring(crate::ui::describe_row(line), 2.0, -2.0));
    }
    let closed = span.to < s.today || !matches!(s.cashflow.choice(s.today), Choice::Year(y) if y == s.today.year());
    let total_name = if compact && pages > 1 { crate::model::periods::range_no_year(span) } else if closed { "Total".to_owned() } else { "To date".to_owned() };
    let total_kept = if gap { None } else { total.kept() };
    let total_rate = if gap { None } else { total.rate_tenths() };
    let mut tot = row().key("cashflow/total").w_full().h(row_h).gap(8.0).px(16.0).items_center().fill(theme::tint(k)).radius(8.0)
        .child(cell(0, text(total_name).font(k.ty.ui_medium).color(k.c.text_base).single_line(), false))
        .child(cell(1, figure(Some(total.income)), true))
        .child(cell(2, MoneyText::new(total.spent, sym).style(theme::tabular(k.ty.ui_medium)).build(k), true));
    if !compact {
        tot = tot.child(cell(3, el(), false));
    }
    tot = tot.child(cell(kept_i, figure(total_kept), true)).child(cell(rate_i, rate_el(total_rate), true)).child(el().w(12.0));
    col().w_full().gap(8.0).child(head).child(body.child(tot))
}

/// The month detail (78).
pub fn detail_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(first) = s.cashflow.month else { return };
    let span = s.cashflow_span();
    let p = Period { from: first.max(span.from), to: first.last_of_month().min(span.to) };
    let f = s.data.flow(p);
    let gaps: Vec<Gap> = s.data.loan_gaps(p, s.today);
    let sym = s.money_fmt();
    let line = |name: &str, value: String, strong: bool, indent: bool| {
        let ink = if !sym.is_hidden() && value.starts_with('\u{2212}') { crate::ui::loss(k) } else { k.c.text_base };
        row().w_full().h(37.0).items_center().px(12.0).radius(8.0)
            .fill(if strong { theme::tint(k) } else { rune::Color::TRANSPARENT })
            .child(text(name.to_owned()).font(if indent { k.ty.small } else { k.ty.ui }).color(if indent { k.c.text_muted } else { k.c.text_base }).grow(1.0).w(0.0).pl(if indent { 16.0 } else { 0.0 }))
            .child(text(value).font(theme::tabular(if strong { k.ty.ui_medium } else { k.ty.ui })).color(ink))
    };
    let dash = "\u{2014}".to_owned();
    let mut table = col().key("cashflow/month-detail").w_full()
        .child(line("Income received", if f.receipts > 0 { f.income.format(sym) } else { dash.clone() }, false, false))
        .child(line("Spent on all bills", f.spent_shown().map_or(dash.clone(), |m| m.format(sym)), false, false));
    if f.linked_bills > 0 {
        table = table.child(line("Of which, linked loan bills", f.linked.format(sym), false, true));
    }
    let (kept, rate) = if gaps.is_empty() { (f.kept(), f.rate_tenths()) } else { (None, None) };
    table = table.child(theme::divider(k)).child(line("Kept", kept.map_or(dash.clone(), |m| m.format(sym)), true, false))
        .child(line("Savings rate", rate.map_or(dash, |t| sym.mask_text(rate_words(t))), false, false));
    let link = |key: &str, words: String, on: bool, f: fn(&mut App, Period, &mut Tx)| {
        crate::ui::buttons::section_action(words).disabled(!on)
            .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| { s.cashflow.month = None; f(s, p, tx); }))
            .build(k).key(key.to_owned())
    };
    let entries = if f.receipts == 1 { "View 1 income entry".to_owned() } else { format!("View {} income entries", f.receipts) };
    let bills = if f.bills == 1 { "View 1 bill".to_owned() } else { format!("View all {} bills", f.bills) };
    let mut links = col().w_full().gap(8.0).items_start()
        .child(link("cashflow/month-detail/income", entries, f.receipts > 0, |s, p, _| s.show_receipts_for(p)))
        .child(link("cashflow/month-detail/bills", bills, f.bills > 0, |s, p, tx| s.show_bills_for(p, false, tx)));
    if f.linked_bills > 0 {
        let words = if f.linked_bills == 1 { "View 1 linked loan bill".to_owned() } else { format!("View {} linked loan bills", f.linked_bills) };
        links = links.child(link("cashflow/month-detail/linked", words, true, |s, p, tx| s.show_bills_for(p, true, tx)));
    }
    let mut dialog = FormDialog::new("cashflow/month", format!("{} {}", first.month_long(), first.year()))
        .in_book(s, k).width(466.0).open(true).only_looks()
        .privacy(crate::ui::privacy::dialog_notice(s, k, "cashflow/month"))
        .description(month_words(p, false))
        .field(table);
    if f.receipts == 0 {
        dialog = dialog.field(note(k, "No income recorded for these dates. Record income to see Kept and the savings rate.").key("cashflow/month/no-income"));
    }
    for g in &gaps {
        dialog = dialog.field(super::loans::gap_note(s, k, g.debt, g.month, true));
    }
    // What can't be told about a loan this month (B2, Loan gaps), said plainly.
    // `first` is where the month starts in the chosen dates (mid-month for a period that
    // starts mid-month); a note is about the whole calendar month.
    for n in s.data.loan_notes(span, s.today).iter().filter(|n| n.month == first.first_of_month()) {
        let name = s.data.debt_label(n.debt);
        let words = match n.why {
            crate::model::loans::Unsure::Skipped | crate::model::loans::Unsure::Elsewhere | crate::model::loans::Unsure::Paused => format!("No payment recorded in {} for {name}.", first.month_long()),
            crate::model::loans::Unsure::NotYet => format!("No bill linked to {name} yet this month."),
            crate::model::loans::Unsure::Outside => format!("{name} bill outside these dates."),
        };
        let rate = if n.qualifies() { " The rate counts logged bills only." } else { "" };
        dialog = dialog.field(text(format!("{words}{rate}")).font(k.ty.small).color(k.c.text_muted).wrap().role("status").key(format!("cashflow/month/note-{}", n.debt)));
    }
    dialog.field(links)
        // The month waits behind the form and comes back when it closes.
        .secondary("Add income", |s: &mut App, tx: &mut Tx| s.open_receipt_form(tx))
        .submit("Done", |s: &mut App, _: &mut Tx| s.cashflow.month = None)
        .on_cancel(|s: &mut App, _: &mut Tx| s.cashflow.month = None)
        .build(k, layer);
}

impl App {
    /// The receipts of `p` on the Income list: a temporary date chip over every source; its
    /// removal puts Cash flow's own period and source back (B2 workflow 2).
    pub fn show_receipts_for(&mut self, p: Period) {
        let (period, source) = match self.cashflow.drill.take() {
            Some(d) => (d.period, d.source),
            None => (self.cashflow.period, self.cashflow.source.take()),
        };
        self.cashflow.drill = Some(super::IncomeDrill { span: p, period, source });
        self.cashflow.source = None;
        self.cashflow.view = super::View::Income;
        self.cashflow.page = 0;
    }

    /// Ends a month's drill into the Income list: its own period and source come back.
    pub fn end_income_drill(&mut self) {
        if let Some(d) = self.cashflow.drill.take() {
            self.cashflow.period = d.period;
            self.cashflow.source = d.source;
        }
    }

    /// The bills of `p` on Expenses (only the linked loan bills when `linked`).
    pub fn show_bills_for(&mut self, p: Period, linked: bool, tx: &mut Tx) {
        // A temporary month over Spending's own period, with the filters that could hide its
        // bills set aside (B2 workflow 2): removing its chip puts them back.
        self.navigate(crate::app::Route::Expenses);
        self.start_drill(None, p);
        self.expenses.linked_only = linked;
        crate::expenses::reveal_list(tx);
    }

    /// Choose dates for Cash flow.
    pub fn open_cashflow_dates(&mut self) {
        self.cashflow.period_menu = false;
        let p = self.cashflow.last_dates.unwrap_or_else(|| self.cashflow_named_span());
        self.cashflow.dates = Some(DatesForm { from: DateDraft::new(p.from), to: DateDraft::new(p.to) });
    }
}

/// Cash flow's Choose dates dialog: "Show cash flow", previewing entries and bills.
pub fn dates_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(form) = &s.cashflow.dates else { return };
    // Dates only choose what is shown: usable in a book that can't be changed.
    let _looking = crate::ui::edits::looking();
    let blank = |today: Date| DatesForm { from: DateDraft::new(today), to: DateDraft::new(today) };
    let (from, to) = (form.from.date(), form.to.date());
    let fields = row().w_full().gap(16.0).items_start()
        .child(col().grow(1.0).w(0.0).child(DateInput::new(&form.from).label("From").inline(true).key("cashflow/dates/from")
            .build(k, layer, move |s: &mut App| &mut s.cashflow.dates.get_or_insert_with(|| blank(s.today)).from)))
        .child(col().grow(1.0).w(0.0).child(DateInput::new(&form.to).label("Through").inline(true).key("cashflow/dates/to")
            .build(k, layer, move |s: &mut App| &mut s.cashflow.dates.get_or_insert_with(|| blank(s.today)).to)));
    let preview = match (from, to) {
        (Some(a), Some(b)) if b < a => Some(crate::ui::Banner::error_alert(k, &format!("Choose an end date on or after {}.", a.short())).key("cashflow/dates/error")),
        (Some(a), Some(b)) => {
            let p = Period { from: a, to: b.min(s.today) };
            let f = s.data.flow(p);
            let entries = if f.receipts == 1 { "1 income entry".to_owned() } else { format!("{} income entries", f.receipts) };
            let words = format!("{entries}  \u{b7}  {}", crate::model::book::plural(f.bills, "bill"));
            Some(row().key("cashflow/dates/preview").w_full().py(12.0).px(12.0).radius(8.0).fill(theme::tint(k)).role("status")
                .label(words.clone())
                .child(text(words).font(k.ty.ui_medium).color(k.c.text_base)))
        }
        _ => None,
    };
    let ok = matches!((from, to), (Some(a), Some(b)) if a <= b);
    let mut dialog = FormDialog::new("cashflow/dates", "Choose dates").in_book(s, k).width(456.0).open(true)
        .field(fields);
    if let Some(preview) = preview {
        dialog = dialog.field(preview);
    }
    dialog.submit_enabled(ok)
        .submit("Show cash flow", |s: &mut App, _: &mut Tx| {
            let Some(f) = &mut s.cashflow.dates else { return };
            let (Some(a), Some(b)) = (f.from.validate(), f.to.validate()) else { return };
            if b < a { return; }
            let p = Period { from: a, to: b };
            s.cashflow.dates = None;
            s.cashflow.last_dates = Some(p);
            s.set_cashflow_period(Choice::Dates(p));
        })
        .on_cancel(|s: &mut App, _: &mut Tx| s.cashflow.dates = None)
        .build(k, layer);
}

/// Both monthly views place their totals next to the same table area.
pub(super) fn totals_width(layout: crate::ui::Layout) -> f32 {
    (layout.width * 0.28).round()
}

pub(super) fn totals_metrics(k: &Kit, layout: crate::ui::Layout, compact: bool, count: usize) -> (f32, impl Fn() -> El + '_) {
    let padding = if compact { 12.0 } else { 24.0 };
    let rule = move || rune::el().w(1.0).mx(padding).fill(k.c.border_weak).a11y_hidden();
    let width = if layout.wide() {
        totals_width(layout) - 2.0 * layout.gap()
    } else {
        (layout.width - (count - 1) as f32 * (2.0 * padding + 1.0)) / count as f32
    };
    (width, rule)
}

pub(super) fn totals_column(k: &Kit, layout: crate::ui::Layout, key: &str, figures: impl IntoIterator<Item = El>) -> El {
    let mut column = crate::ui::card(k).key(key.to_owned()).padding(layout.gap()).gap(layout.gap());
    for (i, figure) in figures.into_iter().enumerate() {
        if i > 0 {
            column = column.child(crate::ui::theme::divider(k));
        }
        column = column.child(figure);
    }
    column
}
