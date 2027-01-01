//! Budgets (B1): Expenses' second view. A year's targets per category, monthly or yearly,
//! against all the year's bills: this month, this year so far, or a grid of months. The
//! arithmetic is `model::budgets`; the editor is `budget_editor.rs`.
//!
//! Budgets read every bill of the year, whatever Spending's filters say.

use rune::{Align, Cx, El, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, Menu, MenuItem, SegmentedControl, Select, SelectOption};

use super::summary::category_label;
use crate::instant::PickNow;
use crate::app::App;
use crate::model::budgets::{Cadence, Line, limit_words, remaining_words};
use crate::model::expenses::Period;
use crate::model::{CategoryId, Date, Money};
use crate::ui::{EmptyState, Screen, TopBar, badges, buttons, icons, page_gapped, theme};

/// Which budget view shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BudgetView {
    #[default]
    Month,
    Year,
    Grid,
}

/// Budgets' place: the year and month chosen, and the grid's last visible month.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub year: i32,
    pub month: u32,
    pub grid_end: u32,
}

/// The last month a year has to show on `today`: December for a past year, today's month
/// for this one (January for a future one).
fn last_month(year: i32, today: Date) -> u32 {
    match year.cmp(&today.year()) {
        std::cmp::Ordering::Less => 12,
        std::cmp::Ordering::Equal => today.month(),
        std::cmp::Ordering::Greater => 1,
    }
}

impl App {
    /// Where Budgets opens: the month of Spending's last eligible day (today's for a period
    /// still running or in the future), or what was chosen before.
    pub fn budget_place(&self) -> Place {
        if let Some(p) = self.expenses.budget_place {
            return p;
        }
        let end = self.expenses.choice(self.today).resolve(self.today).to.min(self.today);
        Place { year: end.year(), month: end.month(), grid_end: end.month() }
    }

    fn set_budget_place(&mut self, f: impl FnOnce(&mut Place)) {
        let mut p = self.budget_place();
        f(&mut p);
        self.expenses.budget_place = Some(p);
    }

    /// A category's bills for a budget's span: Spending's bill list on those dates with the
    /// category chosen; the Budgets segment comes back to the same place.
    pub fn show_budget_bills(&mut self, category: CategoryId, span: Period) {
        let p = self.budget_place();
        self.expenses.budget_place = Some(p);
        self.start_drill(Some(category), span);
    }
}

/// The same trip to Spending and back from a budget row or a single month in the grid.
pub(super) fn bill_link(k: &Kit, cell: El, key: String, category: CategoryId, span: Period) -> El {
    cell.key(key.clone()).role("button").focusable(true).press_on_return()
        .cursor(rune::Cursor::Pointer).hover_fill(k.c.hover).press_fill(k.c.pressed)
        .on_press(crate::instant::switching(move |s, tx| {
            s.show_budget_bills(category, span);
            if let Some(drill) = &mut s.expenses.drill {
                drill.budget_origin = Some((key.clone(), tx.by_keys()));
            }
            super::bills::reveal_list(tx);
        }))
}

/// The year beside the title: the same menu button as Spending's period
/// (`period::trigger`), so the title, the divider and the year stay put when the view
/// changes.
fn year_select(s: &App, k: &Kit, layer: &mut Vec<El>, year: i32) -> El {
    let label = year.to_string();
    let trigger = super::period::trigger(k, &label, |s: &mut App, _: &mut Tx| s.expenses.budget_year_menu = !s.expenses.budget_year_menu)
        .key("expenses/budget-year-button")
        .label(format!("Budget year, {label}"));
    let mut m = Menu::new("expenses/budget-year")
        .trigger(trigger)
        .open(s.expenses.budget_year_menu)
        .min_width(217.0)
        .max_width(217.0)
        .focus_return("expenses/budget-year-button")
        .on_close(|s: &mut App| s.expenses.budget_year_menu = false);
    if s.expenses.budget_year_menu {
        let mut years: Vec<i32> = s.data.bill_years(s.today);
        years.extend(s.data.budgets.iter().map(|t| t.year).filter(|y| *y <= s.today.year() + 1));
        years.sort_unstable_by(|a, b| b.cmp(a));
        years.dedup();
        m = m.group_label("Budget years");
        for y in years {
            m = m.item(MenuItem::new(y.to_string()).key(format!("expenses/budget-year-{y}")).checked(y == year)
                .on_select(move |s: &mut App| {
                    s.expenses.budget_year_menu = false;
                    let today = s.today;
                    s.set_budget_place(|p| {
                        p.year = y;
                        p.month = last_month(y, today);
                        p.grid_end = p.month;
                    });
                }));
        }
    }
    m.build(k, layer)
}

/// The Budgets view.
pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>, add: El, row_of: impl Fn(Option<El>) -> El) -> Screen {
    super::budget_editor::dialog(s, k, layer);
    let layout = crate::ui::Layout::new(s, cx);
    let place = s.budget_place();
    let year = place.year;
    let header = TopBar::new("Expenses").context(year_select(s, k, layer, year));
    if !s.data.has_targets(year) {
        let empty = EmptyState::new("No budgets yet", "Set a limit for one category or several. The bills you already logged count toward each target.")
            .icon(&icons::EXPENSES)
            .action("expenses/budgets-empty-set", "Set budgets", |s: &mut App, _: &mut Tx| s.open_budget_editor())
            .build(k)
            .key("expenses/budgets-empty");
        return header.action(add).fixed_row(row_of(None)).over(page_gapped(k, layout, "expenses", 24.0, [empty]));
    }
    let edit = buttons::primary("Edit budgets")
        .on_press(|s: &mut App, _: &mut Tx| s.open_budget_editor())
        .build(k)
        .key("expenses/edit-budgets");
    let (monthly_now, _) = (s.data.budget_month(year, 1, s.today), ());
    let has_monthly = !monthly_now.is_empty() || s.data.categories.iter().any(|c| s.data.target(c.id, year).is_some_and(|t| t.1 == Cadence::Monthly));
    let current_year = year == s.today.year();
    let labels: Vec<String> = if has_monthly {
        vec![if current_year { "This month" } else { "Month" }.into(), if current_year { "This year" } else { "Year" }.into(), "Grid".into()]
    } else {
        vec![if current_year { "This year" } else { "Year" }.into(), "Grid".into()]
    };
    let view = if !has_monthly && s.expenses.budget_view == BudgetView::Month { BudgetView::Year } else { s.expenses.budget_view };
    let index = match (view, has_monthly) {
        (BudgetView::Month, _) => 0,
        (BudgetView::Year, true) => 1,
        (BudgetView::Year, false) => 0,
        (BudgetView::Grid, true) => 2,
        (BudgetView::Grid, false) => 1,
    };
    let scope = SegmentedControl::new(&labels, Some(index))
        .label("Budget view")
        .width(Some(theme::segments_width(k, &labels.iter().map(String::as_str).collect::<Vec<_>>())))
        .on_pick_now(move |s: &mut App, i: usize, _: &mut Tx| {
            s.expenses.budget_view = match (i, has_monthly) {
                (0, true) => BudgetView::Month,
                (1, true) | (0, false) => BudgetView::Year,
                _ => BudgetView::Grid,
            };
        })
        .build(&theme::segments(k))
        .key("expenses/budget-view");
    let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
    let width = crate::ui::page_width(cx.window_size().0, sidebar);
    let compact = width < 682.0;
    let sections = match view {
        BudgetView::Grid => vec![super::budget_grid::grid(s, k, place, compact)],
        BudgetView::Month | BudgetView::Year => tables(s, k, layer, place, view, width),
    };
    header.action(add).action(edit).fixed_row(row_of(Some(scope))).over(page_gapped(k, layout, "expenses", if compact { 16.0 } else { theme::SECTION_GAP }, sections))
}

/// The strip and the two tables of the month and year views.
fn tables(s: &App, k: &Kit, layer: &mut Vec<El>, place: Place, view: BudgetView, width: f32) -> Vec<El> {
    let compact = width < 682.0;
    let sym = s.money_fmt();
    let year = place.year;
    // This year's comparison runs to the current month (December for a past year), whatever
    // month was last chosen under This month (Astra 13); that choice is This month's.
    let month = match view {
        BudgetView::Month => place.month,
        _ if year == s.today.year() => s.today.month(),
        _ if year < s.today.year() => 12,
        _ => place.month,
    };
    let (year_monthly, yearly) = s.data.budget_year(year, month, s.today);
    let monthly = if view == BudgetView::Month { s.data.budget_month(year, month, s.today) } else { year_monthly };
    let first = s.data.first_budget_month(year, s.today).unwrap_or(1);
    let month_name = Date::new(year, month, 1).map_or_else(String::new, |d| d.month_long().to_owned());
    let this_month = year == s.today.year() && month == s.today.month();
    let cutoff = Date::new(year, month, 1).map_or(s.today, |d| d.last_of_month().min(s.today));
    let mut out = Vec::new();
    // The strip: monthly targets when there are any, else the yearly ones.
    let lines: &[Line] = if monthly.is_empty() { &yearly } else { &monthly };
    let spent: Money = lines.iter().map(|l| l.spent).sum();
    let target: Money = lines.iter().map(|l| l.target).sum();
    let left = target - spent;
    let worst = lines.iter().filter(|l| l.remaining().is_negative()).min_by_key(|l| l.remaining());
    let months_span = |from: u32, to: u32| -> String {
        let a = crate::model::month_short(from);
        if from == to { format!("{a} {year}") } else { format!("{a} \u{2013} {} {year}", crate::model::month_short(to)) }
    };
    let (mut titles, through) = if monthly.is_empty() {
        (["Spent on yearly budgets".to_owned(), format!("Budget for {year}"), if left.is_negative() { "Over budget".to_owned() } else { "Left this year".to_owned() }], cutoff)
    } else if view == BudgetView::Month {
        let third = if left.is_negative() { "Over budget".to_owned() } else if left.is_zero() { "At budget".to_owned() } else if this_month { "Left this month".to_owned() } else if cutoff < s.today { "Under budget".to_owned() } else { format!("Left in {month_name}") };
        (["Spent on monthly budgets".to_owned(), format!("Budget for {month_name}"), third], cutoff)
    } else {
        let third = if left.is_negative() { "Over budget" } else if left.is_zero() { "At budget" } else { "Under budget" };
        let span = if first == month { crate::model::month_short(month).to_owned() } else { format!("{} \u{2013} {}", crate::model::month_short(first), crate::model::month_short(month)) };
        (["Monthly budgets to date".to_owned(), format!("Budget for {span}"), third.to_owned()], cutoff)
    };
    if sym.is_hidden() {
        titles[2] = "Remaining".to_owned();
    }
    let caption = |words: String, ink| text(words).font(k.ty.small).color(ink).single_line().truncate();
    let worst_el = if sym.is_hidden() {
        row().child(caption(crate::model::MASK.to_owned(), k.c.text_muted))
    } else {
        match worst {
            Some(l) => row().gap(4.0).items_center()
                .child(caption(category_label(&s.data, l.category), crate::ui::loss(k)))
                .child(caption(format!("{} over", (-l.remaining()).format(sym)), crate::ui::loss(k))),
            None => row().child(caption("No categories over budget".into(), k.c.text_muted)),
        }
    };
    let since = (first > 1 && s.data.first_elapsed_bill(s.today).is_some_and(|d| d.year() == year)).then(|| format!(" \u{b7} Since {}", Date::new(year, first, 1).map_or_else(String::new, |d| d.month_year())));
    // With no bill logged yet the spent amounts are nothing recorded, never a saving (B1).
    let spent_caption = if s.data.first_elapsed_bill(s.today).is_none() {
        "No bills logged yet".to_owned()
    } else {
        format!("Through {} {}{}", through.month_short(), through.day(), since.unwrap_or_default())
    };
    let cells = [
        (titles[0].clone(), spent, caption(spent_caption, k.c.text_muted), k.c.text_base),
        (titles[1].clone(), target, caption(if lines.len() == 1 { "1 category".to_owned() } else { format!("{} categories", lines.len()) }, k.c.text_muted), k.c.text_base),
        (titles[2].clone(), left.abs(), worst_el, if !sym.is_hidden() && left.is_negative() { crate::ui::loss(k) } else { k.c.text_base }),
    ];
    let mut strip = row().key("expenses/budget-figures").w_full().items_stretch();
    let padding = if compact { 12.0 } else { 24.0 };
    let column = (width - 2.0 * (2.0 * padding + 1.0)) / 3.0;
    for (i, (title, amount, under, ink)) in cells.into_iter().enumerate() {
        if i > 0 {
            strip = strip.child(el().w(1.0).mx(padding).fill(k.c.border_weak).a11y_hidden());
        }
        let size = if compact { 24.0 } else { 32.0 };
        strip = strip.child(col().grow(1.0).w(0.0).min_w(0.0).gap(4.0).label(format!("{title}: {}", amount.format(sym)))
            .child(text(title).font(if compact { k.ty.small_medium } else { k.ty.ui_medium }).color(k.c.text_muted).single_line().truncate())
            .child(row().h(if compact { 32.0 } else { 40.0 }).items_center().child(super::summary::figure(s, k, &format!("expenses/budget-figure-{i}"), amount, column, size).color(ink)))
            .child(under));
    }
    out.push(strip);
    if !monthly.is_empty() {
        let trailing = if view == BudgetView::Month {
            month_select(s, k, layer, place)
        } else {
            let covered = month + 1 - first.min(month);
            text(format!("{} \u{b7} {}", months_span(first.min(month), month), if covered == 1 { "1 monthly target".to_owned() } else { format!("{covered} monthly targets") }))
                .font(k.ty.ui).color(k.c.text_muted).single_line()
        };
        let closed_year = view == BudgetView::Year;
        let target_head = if view == BudgetView::Month { "Monthly target".to_owned() } else { { let n = month + 1 - first.min(month); if n == 1 { "1 month".to_owned() } else { format!("{n} months") } } };
        let result_head = if closed_year { "Over or under" } else { "Remaining" };
        // A month that hasn't begun opens on its first day, as the grid's cells and the yearly
        // lines do: never dates that end before they start.
        let from = Date::new(year, if view == BudgetView::Month { month } else { first.min(month) }, 1).unwrap_or(s.today);
        let span = Period { from, to: cutoff.max(from) };
        let closed = closed_year || cutoff < s.today && cutoff == cutoff.last_of_month();
        out.push(table(s, k, "monthly", "Monthly budgets", trailing, &target_head, result_head, &monthly, span, closed, compact));
    }
    if !yearly.is_empty() {
        let trailing = text(format!("Jan \u{2013} Dec {year}")).font(k.ty.ui).color(k.c.text_muted).single_line();
        let span = Period { from: Date::new(year, 1, 1).unwrap_or(s.today), to: Date::new(year, 12, 31).unwrap_or(s.today).min(s.today.max(Date::new(year, 1, 1).unwrap_or(s.today))) };
        out.push(table(s, k, "yearly", "Yearly budgets", trailing, "Yearly target", "Remaining", &yearly, span, false, compact));
    }
    let note = match (monthly.is_empty(), yearly.is_empty()) {
        (false, false) => "Only categories with targets are shown. Yearly budgets use the full year. Select a category to see its bills.",
        (false, true) => "Only categories with targets are shown. Select a category to see its bills.",
        _ => "Yearly budgets use the full year. Select a category to see its bills.",
    };
    let mut note_words = note.to_owned();
    if s.expenses.tags.is_active() || s.expenses.scope == crate::model::expenses::Scope::Utilities || s.expenses.category.is_some() {
        note_words = format!("{note_words} Budgets use all bills, including bills outside your filters.");
    }
    out.push(row().w_full().gap(8.0).items_start()
        .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
        .child(text(note_words).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0)));
    out
}

/// The month picker over the monthly table.
fn month_select(s: &App, k: &Kit, layer: &mut Vec<El>, place: Place) -> El {
    let first = s.data.first_budget_month(place.year, s.today).unwrap_or(1);
    let last = last_month(place.year, s.today);
    let options: Vec<SelectOption> = (first..=last.max(first))
        .filter_map(|m| Date::new(place.year, m, 1).map(|d| SelectOption::new(m.to_string(), d.month_long())))
        .collect();
    let current = place.month.to_string();
    let mut look = k.clone();
    look.c.text_base = k.c.text_accent;
    Select::options("expenses/budget-month", &options)
        .label("Budget month")
        .current(Some(&current))
        .open_state(&s.expenses.budget_month_menu, |s: &mut App| &mut s.expenses.budget_month_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            if let Ok(m) = id.parse::<u32>() {
                s.set_budget_place(|p| {
                    p.month = m;
                    p.grid_end = m;
                });
            }
        })
        .build(&look, layer)
        .mr(-4.0)
}

/// A budget meter: a 7-point pill filled to `spent ÷ target` (clamped), in the book's ink, or
/// the loss colour when over.
pub fn meter(k: &Kit, s: &App, spent: Money, target: Money, height: f32) -> El {
    if s.hide_amounts {
        return crate::ui::privacy::neutral_bar(k, height);
    }
    let ratio = if target.is_positive() { (spent.to_units_f64() / target.to_units_f64()).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let ink = if spent > target { crate::ui::loss(k) } else { theme::book_ink(k, s.book_color()) };
    let mut track = row().w_full().h(height).radius(height / 2.0).fill(k.c.layer_03).clip_rounded(height / 2.0);
    if ratio > 0.0 {
        track = track.child(el().w_frac(ratio).h_full().radius(height / 2.0).fill(ink));
    }
    track
}

#[allow(clippy::too_many_arguments)]
fn table(s: &App, k: &Kit, key: &str, title: &str, trailing: El, target_head: &str, result_head: &str, lines: &[Line], span: Period, closed: bool, compact: bool) -> El {
    let sym = s.money_fmt();
    let tracks: [f32; 5] = if compact { [1.11, 0.77, 0.63, 0.76, 0.98] } else { [1.03, 0.66, 1.20, 0.70, 0.84] };
    let gap = if compact { 8.0 } else { 24.0 };
    let (head_h, row_h) = if compact { (24.0, 32.0) } else { (32.0, 44.0) };
    let chevron = 12.0;
    let cell = |i: usize, child: El, end: bool| {
        let c = row().grow(tracks[i]).w(0.0).min_w(0.0).items_center();
        (if end { c.justify_end() } else { c }).child(child)
    };
    let head_text = |w: &str| text(w.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line();
    let head = row().w_full().h(head_h).gap(gap).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(cell(0, head_text("Category"), false))
        .child(cell(1, head_text(target_head), true))
        .child(cell(2, el(), false))
        .child(cell(3, head_text("Spent"), true))
        .child(cell(4, head_text(result_head), true))
        .child(el().w(chevron));
    let period_words = crate::model::periods::range_words(span);
    let mut body = col().key(format!("expenses/budget-{key}")).w_full().role("table").label(title.to_owned()).child(head);
    for (i, l) in lines.iter().enumerate() {
        let name = category_label(&s.data, l.category);
        let r = l.remaining();
        let result = remaining_words(r, sym, closed);
        let ink = if sym.is_hidden() { k.c.text_base } else if r.is_negative() { crate::ui::loss(k) } else { k.c.text_base };
        let words = format!("{name}, {} spent of {}, {result}", l.spent.format(sym), l.target.format(sym));
        let meter_el = meter(k, s, l.spent, l.target, 8.0)
            .role("progressbar").label(format!("{name} budget for {period_words}"))
            .help(words.clone());
        let line = bill_link(k, row(), format!("expenses/budget-{key}-{}", l.category), l.category, span)
            .w_full().h(row_h).gap(gap).items_center()
            .label(format!("Show {name} bills for {period_words}")).help(format!("{name} \u{b7} {} of {} \u{b7} {result}", l.spent.format(sym), l.target.format(sym)))
            .child(cell(0, row().w_full().gap(8.0).items_center().min_w(0.0)
                .child(badges::bill(k, &name, "").disc(24.0))
                .child(text(name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0)), false))
            .child(cell(1, text(limit_words(l.target, sym)).font(theme::tabular(k.ty.ui)).color(k.c.text_muted).single_line(), true))
            .child(cell(2, meter_el, false))
            .child(cell(3, text(l.spent.format(sym)).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base).single_line(), true))
            .child(cell(4, text(result).font(theme::tabular(k.ty.ui_medium)).color(ink).single_line().align(Align::End), true))
            .child(row().w(chevron).justify_end().child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted)));
        body = body.child(theme::row_rule(k, k.focus_ring(line, 2.0, -2.0), i + 1 == lines.len()));
    }
    col().w_full().gap(8.0)
        .child(row().w_full().min_h(28.0).gap(8.0).items_center()
            .child(text(title.to_owned()).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
            .child(trailing))
        .child(body)
}

/// The grid's previous / next page buttons.
pub fn page_button(k: &Kit, key: &str, label: &str, glyph: &'static rune::Icon, enabled: bool, f: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    Button::new("").icon(glyph).variant(ButtonVariant::Neutral).control_size(ControlSize::Small)
        .disabled(!enabled).on_press(f).build(k).label(label.to_owned()).key(key.to_owned())
}

/// Moves the grid's last visible month by `by` (clamped to the year's covered months).
pub fn move_grid(s: &mut App, end: u32, by: i32) {
    let today = s.today;
    let first = s.data.first_budget_month(s.budget_place().year, today).unwrap_or(1);
    s.set_budget_place(|p| {
        let last = last_month(p.year, today);
        p.grid_end = (end as i32 + by).clamp(first as i32, last as i32) as u32;
    });
}

/// The last month the year shows (for the grid).
pub fn last_shown(s: &App, year: i32) -> u32 {
    last_month(year, s.today)
}
