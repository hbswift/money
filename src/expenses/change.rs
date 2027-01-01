//! Expenses › What changed? (issue #24): explains which categories and payees drove the
//! difference in spending between the current and prior comparison windows.
//!
//! Uses Spending's exact period, comparison rules, utility scope, and tag filter via
//! `model::spending::BillSelection` and `Data::spending_changes`. The derived report is cached
//! in `expenses::summary::Caches::changes` so selection, hover, and unit toggles never rescan
//! bills.

use rune::{Cx, El, Tx, col, el, row, text};
use rune_kit::Kit;

use super::change_actions::resolve_group;
use super::change_chart::category_chart;
use super::change_detail::detail_card;
use crate::app::App;
use crate::model::expenses::Scope;
use crate::model::periods::range_words;
use crate::model::spending::BillSelection;
use crate::model::spending_change::{PercentChange, SpendingChanges, format_unsigned_percent};
use crate::model::Money;
use crate::ui::{EmptyState, Screen, TopBar, headline_label, icons, page, page_gapped, theme};

pub use super::change_actions::State;

/// Renders the Expenses › What changed? screen.
pub fn view(
    s: &App,
    cx: &mut Cx<App>,
    k: &Kit,
    layer: &mut Vec<El>,
    add: El,
    view_row: impl FnOnce(Option<El>) -> El,
) -> Screen {
    let ui = &s.expenses;
    let choice = ui.choice(s.today);
    super::period::dates_dialog(s, k, layer);
    let layout = crate::ui::Layout::new(s, cx);

    let manage = crate::ui::buttons::secondary("Categories")
        .icon(&icons::SLIDERS)
        .on_press(|s: &mut App, _: &mut Tx| s.open_categories())
        .build(k)
        .key("expenses/manage-categories");
    let mut header = TopBar::new("Expenses");
    let scope = (!s.data.bills.is_empty()).then(|| super::scope_switch(s, k));
    if !s.data.bills.is_empty() {
        header = header.context(super::period::picker(s, k, layer));
    }
    let header = header.action(manage).action(add).fixed_row(view_row(scope));

    if s.data.bills.is_empty() {
        let empty = EmptyState::new(
            "No bills yet",
            "Enter a date, category and amount, or import bills from a CSV file.",
        )
        .icon(&icons::EXPENSES)
        .before_edit_action("expenses/import-csv", "Import CSV", |s: &mut App, _: &mut Tx| {
            s.open_csv_import(false);
        })
        .action("expenses/empty-add", "Add bill", |s: &mut App, tx: &mut Tx| {
            s.open_add_bill_focused(tx);
        })
        .build(k);
        return header.over(page(k, layout, "expenses", vec![empty]));
    }

    let report = ui.caches.changes.get_or_compute(
        (s.data_revision, s.today, choice, ui.scope, ui.tags.clone()),
        || s.data.spending_changes(choice, s.today, &BillSelection::new(ui.scope, ui.tags.clone())),
    );
    let w = &report.window;
    let page_w = layout.width;
    let compact = page_w < 682.0;

    let mut sections: Vec<El> = Vec::new();
    if let Some(st) = s.expenses.status.as_ref().filter(|st| !st.skipped) {
        sections.push(super::recurring::status_line(k, st));
    }
    sections.extend(super::period::outside_line(s, k));

    if !w.choice.is_calendar() && (report.full_count > 0 || report.has_prior) {
        sections.push(super::period::date_line(s, k, layer, w, compact));
    }
    if let Some(menu) = super::tags::menu(s, k, layer, w) {
        let noun = if ui.scope == Scope::Utilities { "utility bill" } else { "bill" };
        let within = w.in_words();
        let filter_note = if ui.tags.is_active() {
            let of = s.data.bills_in(w.full, ui.scope).count();
            format!("{} of {} {within}", report.full_count, super::plural(of, noun))
        } else {
            String::new()
        };
        let mut bar = row().key("expenses/change/filters").w_full().gap(8.0).items_center().child(menu);
        if !filter_note.is_empty() {
            bar = bar.child(text(filter_note).font(k.ty.ui).color(k.c.text_muted).shrink().wrap());
        }
        sections.push(bar);
    }

    // Empty states only when the full period (same scope as Spending) and prior window are both empty.
    if report.full_count == 0 && !report.has_prior {
        if ui.tags.is_active() {
            if ui.scope == Scope::Utilities {
                sections.push(nothing_tagged_utilities(s, k, w));
            } else {
                sections.push(super::tags::nothing_tagged(s, k, w));
            }
        } else if !w.choice.is_calendar() {
            if ui.scope == Scope::Utilities {
                sections.push(no_utility_bills_for_dates(s, k, w));
            } else {
                sections.push(super::period::no_bills(s, k, w));
            }
        } else {
            sections.push(super::period::no_bills_in_year(s, k, w.year().unwrap_or(s.today.year())));
        }
        return header.over(page_gapped(k, layout, "expenses", 16.0, sections));
    }

    // No earlier period to compare against (same rule as Spending's `has_last`).
    if !report.has_prior {
        sections.push(no_prior_strip(s, k, &report, layout));
        sections.push(no_prior_empty(s, k, &report));
        let gap = if compact { 16.0 } else { theme::SECTION_GAP };
        return header.over(page_gapped(k, layout, "expenses", gap, sections));
    }

    sections.push(headline_strip(s, k, &report, layout));

    if w.choice.is_calendar()
        && let (Some(_), Some(first)) = (w.since, report.first_bill)
    {
        let msg = if ui.tags.is_active() {
            format!(
                "The first matching bill is dated {}, so both years are compared from {} on.",
                first.short(),
                w.this.from.month_long(),
            )
        } else {
            format!(
                "Your bills start on {}, so both years are compared from {} on.",
                first.short(),
                w.this.from.month_long(),
            )
        };
        sections.push(
            text(msg)
                .key("expenses/change/clipped-note")
                .font(k.ty.small)
                .color(k.c.text_muted)
                .wrap(),
        );
    }

    let unit = ui.what_changed.unit;
    let ordered = report.category_order(unit);
    let (selected, fell_back) = resolve_group(&report, &ordered, ui.what_changed.selected_group);

    let side_by_side = page_w >= 760.0;
    let gap = if layout.wide() { layout.gap() } else { 24.0 };
    let (left_w, right_w) = if side_by_side {
        let lw = ((page_w - gap) * 0.58).round();
        (lw, (page_w - gap - lw).max(260.0))
    } else {
        (page_w, page_w)
    };

    let left = category_chart(s, k, &report, &ordered, selected, !side_by_side, left_w, layout);
    let right = selected
        .and_then(|g| report.categories.iter().position(|c| c.group == g))
        .map(|cat_idx| detail_card(s, k, &report, cat_idx, fell_back, choice, right_w, layout));

    let body = if layout.wide() {
        layout.columns(left, left_w, right.unwrap_or_else(col))
    } else if side_by_side {
        row()
            .key("expenses/change/body")
            .w_full()
            .gap(gap)
            .items_start()
            .child(col().w(left_w).min_w(0.0).child(left))
            .children(right.map(|card| col().grow(1.0).w(0.0).min_w(0.0).child(card)))
    } else {
        col()
            .key("expenses/change/body")
            .w_full()
            .gap(24.0)
            .child(left)
            .children(right)
    };
    sections.push(body);

    let page_gap = if compact || !w.choice.is_calendar() { 16.0 } else { theme::SECTION_GAP };
    if layout.wide() {
        header.over(layout.page(k, "expenses", layout.gap(), sections))
    } else {
        header.over(page_gapped(k, layout, "expenses", page_gap, sections))
    }
}

/// Returns `(current_title, prior_title, than_prior_phrase, in_prior_phrase)`.
fn period_titles(s: &App, report: &SpendingChanges) -> (String, String, String, String) {
    match report.window.year() {
        Some(y) if y == s.today.year() => (
            "This year".into(),
            "Last year".into(),
            "last year".into(),
            "last year".into(),
        ),
        Some(y) => (
            y.to_string(),
            (y - 1).to_string(),
            (y - 1).to_string(),
            format!("in {}", y - 1),
        ),
        None => (
            "This period".into(),
            "Prior period".into(),
            "the prior period".into(),
            "in the prior period".into(),
        ),
    }
}

fn change_caption(report: &SpendingChanges, than_prior: &str, in_prior: &str, sym: crate::model::MoneyFmt<'_>) -> String {
    if sym.is_hidden() {
        return crate::model::MASK.to_owned();
    }
    match report.percent {
        PercentChange::Finite(_) if report.diff.is_zero() => format!("No change from {than_prior}"),
        PercentChange::Unchanged => format!("No change from {than_prior}"),
        PercentChange::Finite(r) => {
            let dir = if report.diff.is_positive() { "more" } else { "less" };
            format!("{} {dir} than {than_prior}", format_unsigned_percent(r))
        }
        PercentChange::New => format!("No spending {in_prior}"),
        PercentChange::NewRefund => format!("Net refund; none {in_prior}"),
        PercentChange::PriorZeroNet => "Prior period netted to zero".into(),
        PercentChange::PriorRefund => "Prior period was a net refund".into(),
    }
}

fn signed_compact(m: Money, sym: crate::model::MoneyFmt<'_>) -> String {
    if sym.is_hidden() {
        return crate::model::MASK.to_owned();
    }
    let body = m.format_compact(sym);
    if m.is_positive() && body != format!("{}0", sym.currency_symbol()) {
        format!("+{body}")
    } else {
        body
    }
}

/// Three-column headline strip: Spending change, current total with dates, prior total with dates.
fn headline_strip(s: &App, k: &Kit, report: &SpendingChanges, layout: crate::ui::Layout) -> El {
    let width = layout.width;
    let sym = s.money_fmt();
    let compact = width < 785.0;
    let padding = if compact { 12.0 } else { 24.0 };
    let weights = if compact { [1.0, 1.0, 1.0] } else { [1.14, 1.0, 1.0] };
    let col_unit = (width - 2.0 * (2.0 * padding + 1.0)) / weights.iter().sum::<f32>();
    let fig_size = if compact { 28.0 } else { layout.size(40.0, 52.0) };
    let fig_h = if compact { 36.0 } else { layout.size(48.0, 64.0) };

    let (cur_title, pri_title, than_prior, in_prior) = period_titles(s, report);
    let change_title = if s.expenses.scope == Scope::Utilities { "Utilities change" } else { "Spending change" };

    let change_ink = if sym.is_hidden() {
        k.c.text_base
    } else if report.diff.is_positive() {
        crate::ui::loss(k)
    } else if report.diff.is_negative() {
        crate::ui::gain(k)
    } else {
        k.c.text_base
    };
    let change_full = report.diff.format_signed(sym);
    let change_short = signed_compact(report.diff, sym);
    let change_fig = headline_label(k, Some(report.diff), &change_full, &change_short, col_unit * weights[0], fig_size)
        .color(change_ink);

    let plain_fig = |m: Money, w: f32| {
        let el = headline_label(k, Some(m), &m.format(sym), &m.format_compact(sym), w, fig_size);
        if !sym.is_hidden() && m.is_negative() { el.color(crate::ui::loss(k)) } else { el }
    };

    let stat = |key: &str, title: String, fig: El, caption: String, exact: String, weight: f32| {
        col()
            .key(key.to_owned())
            .label(format!("{title}: {exact}, {caption}"))
            .grow(weight)
            .w(0.0)
            .min_w(0.0)
            .gap(4.0)
            .child(text(title).font(k.ty.ui_medium).color(k.c.text_muted).single_line().truncate())
            .child(row().w_full().h(fig_h).items_center().child(fig))
            .child(text(caption).font(k.ty.small).color(k.c.text_muted).wrap().shrink().min_w(0.0))
    };
    let rule = || el().w(1.0).mx(padding).fill(k.c.border_weak).a11y_hidden();

    let cur_dates = range_words(report.window.this);
    let pri_dates = report.window.last.map(range_words).unwrap_or_default();

    row()
        .key("expenses/change/figures")
        .w_full()
        .items_stretch()
        .child(stat(
            "expenses/change/total",
            change_title.into(),
            change_fig,
            change_caption(report, &than_prior, &in_prior, sym),
            change_full,
            weights[0],
        ))
        .child(rule())
        .child(stat(
            "expenses/change/current",
            cur_title,
            plain_fig(report.current, col_unit * weights[1]),
            cur_dates,
            report.current.format(sym),
            weights[1],
        ))
        .child(rule())
        .child(stat(
            "expenses/change/prior",
            pri_title,
            plain_fig(report.prior, col_unit * weights[2]),
            pri_dates,
            report.prior.format(sym),
            weights[2],
        ))
}

fn no_prior_strip(s: &App, k: &Kit, report: &SpendingChanges, layout: crate::ui::Layout) -> El {
    let width = layout.width;
    let sym = s.money_fmt();
    let compact = width < 785.0;
    let padding = if compact { 12.0 } else { 24.0 };
    let col_w = (width - (2.0 * padding + 1.0)) * 0.5;
    let fig_size = if compact { 28.0 } else { layout.size(40.0, 52.0) };
    let fig_h = if compact { 36.0 } else { layout.size(48.0, 64.0) };
    let (cur_title, pri_title, _, _) = period_titles(s, report);
    let cur_fig = headline_label(k, Some(report.current), &report.current.format(sym), &report.current.format_compact(sym), col_w, fig_size);
    let cur_fig = if !sym.is_hidden() && report.current.is_negative() { cur_fig.color(crate::ui::loss(k)) } else { cur_fig };
    let cur_dates = range_words(report.window.this);
    let pri_dates = report.window.last.map_or_else(
        || {
            if s.expenses.tags.is_active() {
                "Before first matching bill".to_owned()
            } else {
                "Before tracking began".to_owned()
            }
        },
        range_words,
    );

    row()
        .key("expenses/change/figures")
        .w_full()
        .items_stretch()
        .child(
            col()
                .key("expenses/change/current")
                .label(format!("{cur_title}: {}, {cur_dates}", report.current.format(sym)))
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .gap(4.0)
                .child(text(cur_title).font(k.ty.ui_medium).color(k.c.text_muted).single_line())
                .child(row().w_full().h(fig_h).items_center().child(cur_fig))
                .child(text(cur_dates).font(k.ty.small).color(k.c.text_muted).wrap()),
        )
        .child(el().w(1.0).mx(padding).fill(k.c.border_weak).a11y_hidden())
        .child(
            col()
                .key("expenses/change/prior")
                .label(format!("{pri_title}: no earlier bills, {pri_dates}"))
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .gap(4.0)
                .child(text(pri_title).font(k.ty.ui_medium).color(k.c.text_muted).single_line())
                .child(row().w_full().h(fig_h).items_center().child(text("\u{2014}").font(theme::display(fig_size)).color(k.c.text_muted)))
                .child(text(pri_dates).font(k.ty.small).color(k.c.text_muted).wrap()),
        )
}

fn no_prior_empty(s: &App, k: &Kit, report: &SpendingChanges) -> El {
    let w = &report.window;
    let util = s.expenses.scope == Scope::Utilities;
    let tags = s.expenses.tags.is_active();
    let what = match (util, tags) {
        (true, true) => "matching utility bills",
        (true, false) => "utility bills",
        (false, true) => "matching bills",
        (false, false) => "bills",
    };
    let tail = if s.read_only() {
        "Choose another period."
    } else {
        "Choose another period or log earlier bills."
    };
    let lead = if report.current_count == 0 && report.full_count > 0 {
        let noun = if util { "utility bill" } else { "bill" };
        let verb = if report.full_count == 1 { "falls" } else { "fall" };
        format!(
            "Your {} {} {verb} outside {}. ",
            super::plural(report.full_count, noun),
            w.in_words(),
            range_words(w.this),
        )
    } else {
        String::new()
    };
    let body = match (w.year(), w.last) {
        (Some(year), Some(last)) if w.to_date || w.since.is_some() => format!(
            "There are no {what} from {} to compare {year} with. {tail}",
            range_words(last),
        ),
        (Some(year), _) => format!("There are no {what} in {} to compare {year} with. {tail}", year - 1),
        (None, Some(last)) => format!("There are no {what} from {} to compare with. {tail}", range_words(last)),
        (None, None) => format!("There are no earlier {what} to compare with. Choose another period."),
    };
    let _looking = crate::ui::edits::looking();
    EmptyState::new("No earlier period to compare", format!("{lead}{body}"))
        .icon(&icons::CALENDAR)
        .short()
        .before_action("expenses/change/choose-dates", "Choose dates", |s: &mut App, _: &mut Tx| {
            s.open_choose_dates();
        })
        .build(k)
        .key("expenses/change/no-prior")
}

fn no_utility_bills_for_dates(s: &App, k: &Kit, w: &crate::model::spending::Window) -> El {
    let tail = if s.read_only() {
        "Switch to All spending or choose another period."
    } else {
        "Switch to All spending, choose another period, or log a bill."
    };
    let message = format!("{} has no utility bills {}. {tail}", s.book_name(), w.in_words());
    EmptyState::new("No utility bills for these dates", message)
        .icon(&icons::CALENDAR)
        .before_action("expenses/period-empty-choose", "Choose dates", |s: &mut App, _: &mut Tx| {
            s.open_choose_dates();
        })
        .before_edit_action("expenses/import-csv", "Import CSV", |s: &mut App, _: &mut Tx| {
            s.open_csv_import(false);
        })
        .action_icon(&icons::PLUS)
        .action("expenses/period-empty-add", "Add bill", |s: &mut App, tx: &mut Tx| {
            s.open_add_bill_focused(tx);
        })
        .build(k)
        .key("expenses/period-empty")
}

fn nothing_tagged_utilities(s: &App, k: &Kit, w: &crate::model::spending::Window) -> El {
    let within = w.in_words();
    let ui = &s.expenses;
    let mut message = match w.year() {
        Some(year) => format!("No utility bill dated {year} is tagged {}.", ui.tags.words()),
        None => format!("No utility bill {within} is tagged {}.", ui.tags.words()),
    };
    if let Some(tag) = ui.tags.single() {
        let all = s.data.tag_total(tag, Scope::Utilities);
        if all.bills > 0 {
            message = format!(
                "{message} Across all years it has {} \u{b7} {}.",
                super::plural(all.bills, "utility bill"),
                all.total.format_whole(s.money_fmt()),
            );
        }
    }
    let _looking = crate::ui::edits::looking();
    EmptyState::new(format!("Nothing tagged {within}"), message)
        .icon(&icons::EXPENSES)
        .action(
            "expenses/tags-empty-clear",
            "Show all bills",
            crate::instant::switching(|s: &mut App, _: &mut Tx| s.clear_tag_filter()),
        )
        .build(k)
        .key("expenses/tags-empty")
}

#[cfg(test)]
#[path = "change_tests.rs"]
mod tests;
