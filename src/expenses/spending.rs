//! Spending, Expenses' first view: the period, the figures, the charts and the bills under them.

use rune::{Cx, El, Tx, row};
use rune_kit::{Kit, SegmentedControl};

use super::{Lower, bills, flow, period, plural, recurring, summary, tables, tags, unusual, view_row};
use crate::app::App;
use crate::instant::PickNow;
use crate::model::expenses::Scope;
use crate::ui::{EmptyState, Screen, TopBar, buttons, icons, page};

pub(super) fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>, add: El) -> Screen {
    let ui = &s.expenses;
    let choice = ui.choice(s.today);
    // Under a tag filter every figure, chart, table and the list are computed from the bills
    // it lets through (`Data::tagged`); the period and the scope then apply as always.
    let tagged = ui.tags.is_active().then(|| s.data.tagged(&ui.tags));
    let d = tagged.as_ref().unwrap_or(&s.data);
    period::dates_dialog(s, k, layer);
    let layout = crate::ui::Layout::new(s, cx);
    let bundle = ui.caches.bundle.get_or_compute(
        (s.data_revision, s.today, choice, ui.scope, ui.tags.clone()),
        || s.data.spending_bundle_for(choice, s.today, &crate::model::spending::BillSelection::new(ui.scope, ui.tags.clone())),
    );
    let w = &bundle.window;
    let manage = buttons::secondary("Categories").icon(&icons::SLIDERS)
        .on_press(|s: &mut App, _: &mut Tx| s.open_categories())
        .build(k)
        .key("expenses/manage-categories");
    let count = bundle.count;
    let noun = if ui.scope == Scope::Utilities { "utility bill" } else { "bill" };
    let within = w.in_words();
    let subtitle = if ui.tags.is_active() {
        let of = s.data.bills_in(w.full, ui.scope).count();
        format!("{count} of {} {within}", plural(of, noun))
    } else {
        format!("{} {within}", plural(count, noun))
    };
    let mut header = TopBar::new("Expenses");
    let scope = (!s.data.bills.is_empty()).then(|| {
        row().key("expenses/view-end").gap(ROW_GAP).items_center().children(unusual::in_view_row(k, layout.width).then(|| unusual::open_button(k, unusual::ASK))).child(scope_switch(s, k))
    });
    if !s.data.bills.is_empty() {
        header = header.context(period::picker(s, k, layer));
    }
    let header = header.action(manage).action(add).fixed_row(view_row(s, k, scope));
    if s.data.bills.is_empty()
        && let Some(drill) = &ui.drill
    {
        let mut sections = vec![bills::budget_line(s, &s.data, k, drill, &[])];
        sections.extend(crate::import::draft_strip(s, k));
        sections.push(period::no_bills(s, k, w));
        return header.over(crate::ui::page_gapped(k, layout, "expenses", 16.0, sections));
    }
    if s.data.bills.is_empty() {
        let empty = EmptyState::new(
            "No bills yet",
            "Enter a date, category and amount, or import bills from a CSV file.",
        )
        .icon(&icons::EXPENSES)
        .before_edit_action("expenses/import-csv", "Import CSV", |s: &mut App, _: &mut Tx| s.open_csv_import(false))
        .action("expenses/empty-add", "Add bill", |s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
        .build(k);
        let items: Vec<El> = crate::import::post_banner(s, k).into_iter().chain(crate::import::draft_strip(s, k)).chain([empty]).collect();
        return header.over(page(k, layout, "expenses", items));
    }
    let page_w = layout.width;
    let compact = page_w < 682.0;
    let mut sections = Vec::new();
    if let Some(st) = s.expenses.status.as_ref().filter(|st| !st.skipped) {
        sections.push(recurring::status_line(k, st));
    }
    sections.extend(crate::import::post_banner(s, k));
    sections.extend(period::outside_line(s, k));
    let has = bundle.has_bills;
    if !has {
        sections.extend(crate::import::draft_strip(s, k));
        // The period has bills the filters leave out, and the review checks them all.
        let hidden = s.data.bills_in(w.full, Scope::All).next().is_some();
        sections.extend(unusual::narrow_button(k, layout).filter(|_| hidden).map(|b| row().w_full().justify_end().child(b)));
    }
    if (ui.tags.is_active() && ui.lower != Lower::Receipts || !has)
        && let Some(menu) = tags::menu(s, k, layer, w)
    {
        sections.push(row().w_full().gap(8.0).items_center().child(menu)
            .child(rune::text(subtitle.clone()).font(k.ty.ui).color(k.c.text_muted).shrink().wrap()));
    }
    if ui.lower == Lower::Receipts && has {
        sections.push(bills::lower(s, d, k, layer, &bundle, page_w, layout));
        return header.over(layout.page(k, "expenses", layout.gap(), sections));
    }
    if ui.flow.on {
        if has {
            sections.push(flow::section(s, d, k, w, layout));
            sections.push(bills::lower(s, d, k, layer, &bundle, page_w, layout));
        } else {
            sections.push(flow::header(s, k));
            if !w.choice.is_calendar() && !ui.tags.is_active() {
                if let Some(drill) = &ui.drill { sections.push(bills::budget_line(s, d, k, drill, &[])); }
                sections.push(period::no_bills(s, k, w));
            } else if ui.tags.is_active() {
                sections.push(tags::nothing_tagged(s, k, w));
            } else {
                sections.push(period::no_bills_in_year(s, k, w.year().unwrap_or(s.today.year())));
            }
        }
        let gap = if compact { 16.0 } else { crate::ui::theme::SECTION_GAP };
        return header.over(if layout.wide() { layout.page(k, "expenses", layout.gap(), sections) } else { crate::ui::page_gapped(k, layout, "expenses", gap, sections) });
    }
    if !w.choice.is_calendar() && !has && !ui.tags.is_active() {
        if let Some(drill) = &ui.drill {
            sections.push(bills::budget_line(s, d, k, drill, &[]));
        }
        sections.push(period::no_bills(s, k, w));
        return header.over(crate::ui::page_gapped(k, layout, "expenses", 16.0, sections));
    }
    if !w.choice.is_calendar() && has {
        sections.push(period::date_line(s, k, layer, w, compact));
    }
    sections.push(summary::strip(s, k, &bundle, layout).description(subtitle));
    if has {
        let room = if layout.wide() { (page_w * 0.415).round() }
            else if page_w >= 833.0 { (page_w - 32.0) * 1.42 / 2.42 } else { page_w };
        let side_by_side = !layout.wide() && page_w >= 833.0;
        let monthly = summary::monthly(s, d, k, &bundle, room, layout.size(145.0, 330.0), side_by_side);
        let yoy = tables::year_over_year(s, d, k, layer, &bundle, layout);
        if layout.wide() {
            let charts = rune::col().key("expenses/charts").gap(layout.gap()).child(monthly.w_full()).child(yoy.w_full());
            let list = bills::lower(s, d, k, layer, &bundle, page_w - room - layout.gap(), layout);
            sections.push(layout.columns(charts, room, list));
            return header.over(layout.page(k, "expenses", layout.gap(), sections));
        }
        sections.push(if page_w >= 833.0 {
            row().key("expenses/charts").w_full().gap(32.0).items_start()
                .child(monthly.grow(1.42).w(0.0)).child(yoy.grow(1.0).w(0.0))
        } else {
            rune::col().key("expenses/charts").w_full().gap(24.0).child(monthly.w_full()).child(yoy.w_full())
        });
        sections.push(bills::lower(s, d, k, layer, &bundle, page_w, layout));
    } else if ui.tags.is_active() {
        sections.push(tags::nothing_tagged(s, k, w));
    } else {
        sections.push(period::no_bills_in_year(s, k, w.year().unwrap_or(s.today.year())));
    }
    let gap = if compact || !w.choice.is_calendar() { 16.0 } else { crate::ui::theme::SECTION_GAP };
    header.over(crate::ui::page_gapped(k, layout, "expenses", gap, sections))
}

pub(super) const SCOPES: [&str; 2] = ["All spending", "Utilities only"];
/// Between the view row's controls.
pub(super) const ROW_GAP: f32 = 12.0;

/// All spending / Utilities only, at the trailing end of the view row: it sets what
/// everything below shows.
pub(super) fn scope_switch(s: &App, k: &Kit) -> El {
    SegmentedControl::new(&SCOPES, Some(usize::from(s.expenses.scope == Scope::Utilities)))
        .label("Show")
        .width(Some(crate::ui::theme::segments_width(k, &SCOPES)))
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| {
            s.set_expense_scope(if i == 1 { Scope::Utilities } else { Scope::All });
        })
        .build(&crate::ui::theme::segments(k))
        .key("expenses/scope")
}
