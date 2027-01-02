//! Overview's month section (windows 28, 29, 76): this month's reminder, budget overrun, cash
//! flow and nearest dated goal, each only when it applies (`model::month`). Two columns of
//! two at full width, one list when narrow; nothing at all when there is nothing to say.

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use crate::app::{App, Route};
use crate::model::month::Signal;
use crate::ui::badges::Mark;
use crate::ui::{buttons, icons, theme};

/// What a row's trailing end holds.
enum End {
    Button(El),
    Value(String, rune::Color),
    Meter(i64),
}

/// What pressing a row or its button does.
type Action = Box<dyn Fn(&mut App, &mut Tx)>;

struct Line {
    key: String,
    mark: El,
    title: String,
    under: String,
    end: End,
    said: String,
    open: Option<fn(&mut App, &mut Tx)>,
    then: Option<Action>,
}

fn line(s: &App, k: &Kit, sig: &Signal) -> Option<Line> {
    let sym = s.money_fmt();
    let d = &s.data;
    let small = |button: rune_kit::Button, key: &'static str, f: Action| {
        button.on_press(move |s: &mut App, tx: &mut Tx| { f(s, tx); s.land_switch(tx); }).build(k).key(key)
    };
    Some(match sig.clone() {
        Signal::Reminder { id, occurrence, matches, .. } => {
            let r = d.reminder(id)?;
            let category = crate::expenses::category_name(d, r.category);
            let (action, said) = if matches > 0 {
                (buttons::row_edit("Review"), format!("Review a possible match for {}", r.payee))
            } else {
                (buttons::section_add("Log bill"), format!("Log {} bill", r.payee))
            };
            let button = small(action, "overview/month/reminder-action", Box::new(move |s, tx| s.log_reminder_bill(id, occurrence, tx)));
            Line { key: "overview/month/reminder".into(), mark: crate::ui::badges::bill(k, &category, &r.payee).disc(super::MARK), title: r.payee.clone(), under: "Usually logged by now".into(), end: End::Button(button), said, open: None, then: None }
        }
        Signal::Reminders(n) => {
            let button = { let _looking = crate::ui::edits::looking(); buttons::secondary("View reminders") }.control_size(rune_kit::ControlSize::Small).on_press(crate::instant::switching(open_reminders)).build(k).key("overview/month/reminders-action");
            Line { key: "overview/month/reminders".into(), mark: Mark(&icons::CALENDAR, k.c.icon_muted).disc(super::MARK), title: format!("{n} reminders to review"), under: "Usually logged by now".into(), end: End::Button(button), said: format!("{n} reminders to review"), open: None, then: None }
        }
        Signal::Budget { category, spent, limit } => {
            if sym.is_hidden() {
                return None;
            }
            let name = crate::expenses::category_name(d, category);
            let over = spent - limit;
            let (end_val, ink, under, said) = (
                format!("{} over", over.format(sym)),
                crate::ui::loss(k),
                format!("{} spent of {}", spent.format(sym), crate::model::budgets::limit_words(limit, sym)),
                format!("{name} budget, {} over", over.format(sym)),
            );
            let open: Action = Box::new(move |s, tx| open_budget(s, category, tx));
            Line { key: "overview/month/budget".into(), mark: crate::ui::badges::bill(k, &name, "").disc(super::MARK), title: format!("{name} budget"), under, end: End::Value(end_val, ink), said, open: None, then: Some(open) }
        }
        Signal::Cash { flow, logged_only } => {
            let kept = flow.kept()?;
            let rate = sym.mask_text(crate::model::income::rate_words(flow.rate_tenths()?));
            let (value, ink, said) = if sym.is_hidden() {
                (crate::model::MASK.to_owned(), k.c.text_base, format!("Cash flow, {}", crate::model::MASK))
            } else if kept.is_negative() {
                (format!("{} short", kept.abs().format(sym)), crate::ui::loss(k), format!("Cash flow, {rate} savings rate, {} short", kept.abs().format(sym)))
            } else {
                (format!("{} kept", kept.format(sym)), k.c.text_base, format!("Cash flow, {rate} savings rate, {} kept", kept.format(sym)))
            };
            let under = if logged_only { format!("{rate} \u{b7} Logged bills only") } else { format!("{rate} savings rate so far") };
            Line { key: "overview/month/cash".into(), mark: cash_mark(k), title: "Cash flow".into(), under, end: End::Value(value, ink), said, open: Some(open_cash), then: None }
        }
        Signal::Gap { debt, month } => {
            let name = d.debt_label(debt);
            let button = small(buttons::section_add("Log bill"), "overview/month/gap-action", Box::new(move |s, tx| s.log_loan_bill(debt, month, tx)));
            Line { key: "overview/month/cash".into(), mark: cash_mark(k), title: "Cash flow".into(), under: format!("No bill linked to {name}"), end: End::Button(button), said: format!("Cash flow, no bill linked to {name}"), open: Some(open_cash), then: None }
        }
        Signal::Gaps { count, month } => {
            let label = format!("Review {}", month.month_long());
            // The review only looks (its rows' actions follow the book's own lock).
            let _looking = crate::ui::edits::looking();
            let button = buttons::secondary(label).control_size(rune_kit::ControlSize::Small)
                .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| {
                    // This month's review, over dates that hold it (not a period chosen earlier).
                    s.navigate(Route::CashFlow);
                    s.cashflow.drill = None;
                    s.cashflow.period = None;
                    s.cashflow.review = Some(month);
                })).build(k).key("overview/month/gaps-action");
            Line { key: "overview/month/cash".into(), mark: cash_mark(k), title: "Cash flow".into(), under: format!("No bills linked to {count} loans"), end: End::Button(button), said: format!("Cash flow, no bills linked to {count} loans"), open: Some(open_cash), then: None }
        }
        Signal::Goal { id, balance, target, tenths, as_of } => {
            if sym.is_hidden() {
                return None;
            }
            let g = d.goal(id)?;
            let first = g.accounts.first().and_then(|a| d.account(*a));
            let mark = first.map_or_else(|| Mark(&icons::BOOK_STAR, k.c.icon_muted).disc(super::MARK), |a| crate::ui::badges::account(k, a.category, &a.name).disc(super::MARK));
            let open: Action = Box::new(move |s, _| { s.navigate(Route::Projections); s.projections.view = crate::projections::View::Goals; s.projections.goals.open = Some(id); });
            Line { key: "overview/month/goal".into(), mark, title: g.name.clone(), under: format!("As of {} {}  \u{b7}  {} of {}", as_of.month_short(), as_of.day(), balance.format_whole(sym), target.format_whole(sym)), end: End::Meter(tenths), said: format!("{}, {} of {}", g.name, balance.format(sym), target.format_whole(sym)), open: None, then: Some(open) }
        }
    })
}

fn cash_mark(k: &Kit) -> El {
    Mark(&icons::COINS, k.c.icon_muted).disc(super::MARK)
}

pub(super) fn open_reminders(s: &mut App, _: &mut Tx) {
    s.navigate(Route::Expenses);
    s.set_expenses_view(crate::expenses::View::Recurring);
    s.set_recurring_page(crate::expenses::RecurringPage::Reminders);
}

fn open_cash(s: &mut App, _: &mut Tx) {
    s.navigate(Route::CashFlow);
    s.cashflow.view = crate::cashflow::View::Months;
    s.cashflow.drill = None;
    s.cashflow.period = None;
    s.cashflow.month = Some(s.today.first_of_month());
}

fn open_budget(s: &mut App, category: crate::model::CategoryId, tx: &mut Tx) {
    s.navigate(Route::Expenses);
    s.expenses.budget_place = Some(crate::expenses::budgets::Place { year: s.today.year(), month: s.today.month(), grid_end: s.today.month() });
    s.expenses.budget_view = crate::expenses::budgets::BudgetView::Month;
    s.set_expenses_view(crate::expenses::View::Budgets);
    // The budget the row named, in view on arrival (Budgets selects no row).
    tx.scroll_center_in_instant("expenses/page", format!("expenses/budget-monthly-{category}"));
}

fn build_line(s: &App, k: &Kit, l: Line, rule: bool) -> El {
    let pressable = l.open.is_some() || l.then.is_some();
    let chevron = pressable && !matches!(l.end, End::Button(_));
    let end = match l.end {
        End::Button(b) => b,
        End::Value(v, ink) => text(v).font(theme::tabular(k.ty.ui_medium)).color(ink).single_line(),
        End::Meter(t) => row().gap(8.0).items_center()
            .child(crate::projections::goals::meter(s, k, t, Some(60.0), 6.0))
            .child(text(crate::projections::goals::percent_words(t, s.money_fmt())).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base)),
    };
    let mut r = row().key(l.key).w_full().min_h(48.0).gap(super::MARK_GAP).items_center()
        .child(l.mark)
        .child(col().grow(1.0).w(0.0).min_w(0.0)
            .child(text(l.title).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
            .child(text(l.under).font(k.ty.small).color(k.c.text_muted).wrap()))
        .child(end);
    if pressable {
        r = r.role("button").label(l.said).focusable(true).press_on_return().cursor(rune::Cursor::Pointer).radius(k.radius.md).hover_fill(k.c.hover).press_fill(k.c.pressed);
        if chevron {
            r = r.child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted));
        }
        if let Some(f) = l.open {
            r = r.on_press(crate::instant::switching(f));
        } else if let Some(f) = l.then {
            r = r.on_press(move |s: &mut App, tx: &mut Tx| { f(s, tx); s.land_switch(tx); });
        }
    } else {
        r = r.label(l.said);
    }
    let r = if pressable { k.focus_ring(crate::ui::describe_row(r), 2.0, 2.0) } else { r };
    if rule { col().w_full().child(r).child(row().w_full().pl(super::MARK + super::MARK_GAP).child(theme::divider(k))) } else { r }
}

const TWO_COLUMNS: f32 = 700.0;

/// The section, or nothing.
pub fn view(s: &App, k: &Kit, page_w: f32) -> Option<El> {
    let signals = s.data.month_signals(s.today, s.projections.horizon);
    let lines: Vec<Line> = signals.iter().filter_map(|x| line(s, k, x)).collect();
    if lines.is_empty() {
        return None;
    }
    let head = row().gap(8.0).items_center()
        .child(text(s.today.month_long()).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
        .child(text(format!("through {} {}", s.today.month_short(), s.today.day())).font(k.ty.small).color(k.c.text_muted));
    let n = lines.len();
    let body = if page_w < TWO_COLUMNS || n == 1 {
        let mut c = col().w_full();
        for (i, l) in lines.into_iter().enumerate() {
            c = c.child(build_line(s, k, l, i + 1 < n));
        }
        if n == 1 && page_w >= TWO_COLUMNS { row().w_full().gap(super::LIST_GAP).child(c.grow(1.0).w(0.0)).child(el().grow(1.0).w(0.0)) } else { c }
    } else {
        let split = if n == 2 { 1 } else { 2 };
        let (mut left, mut right) = (col().grow(1.0).w(0.0), col().grow(1.0).w(0.0));
        for (i, l) in lines.into_iter().enumerate() {
            if i < split { left = left.child(build_line(s, k, l, i + 1 < split)); } else { right = right.child(build_line(s, k, l, i + 1 < n)); }
        }
        row().w_full().gap(super::LIST_GAP).items_start().child(left).child(right)
    };
    Some(col().key("overview/month").w_full().gap(8.0).child(head).child(body))
}
