//! The block always on screen: net worth on the later of the two compared snapshots with its
//! change since the earlier, assets and liabilities, and the history chart marking the two.
//! Before the first snapshot, a prompt stands in for it.

use rune::{Cursor, El, Tx, col, icon, row, text};
use rune_kit::{Kit, SegmentedControl};

use super::table::picked;
use crate::instant::PickNow;
use crate::app::App;
use crate::model::tiers::{OverviewReport, Tier};
use crate::model::{Date, Money, SnapshotId};
use crate::ui::plot::{self, Plot};
use crate::ui::theme::{self, book_ink};
use crate::ui::{ChangeText, EmptyState, MoneyText, headline, icons};

/// `Oct 1` in `latest`'s year, else `Oct 1, 2025`.
fn brief(d: Date, latest: Date) -> String {
    if d.year() == latest.year() { format!("{} {}", d.month_short(), d.day()) } else { d.short() }
}

/// Match the balance column with the figures below it. On the other tabs
/// the whole summary, including the chart, sits beside the ledger.
pub fn column(layout: crate::ui::Layout) -> f32 {
    (layout.width * 0.34).round()
}

pub fn block(s: &App, k: &Kit, layout: crate::ui::Layout, overview_rep: Option<&OverviewReport>) -> El {
    let d = &s.data;
    let sym = s.money_fmt();
    let pair = if s.networth.tab == super::Tab::Accounts
        && s.networth.accounts_view == super::AccountsView::Freshness
    {
        super::freshness::inspected_pair(s)
    } else {
        picked(s)
    };
    let Some((from, to)) = pair else { return col() };
    let history = s.networth.history_cache.get_or_compute(super::data_stamp(s), || d.history());
    let Some(to_entry) = history.iter().find(|h| h.id == to) else { return col() };
    let from_entry = from.and_then(|f| history.iter().find(|h| h.id == f));
    let now = to_entry.totals;
    let mut change = row().w_full().gap(8.0).items_center().flex_wrap().min_h(20.0);
    if let Some(first) = from_entry {
        let old = first.totals.net_worth;
        let delta = now.net_worth - old;
        let ratio = old.change_ratio(now.net_worth);
        let since = format!("since {}", brief(first.date, to_entry.date));
        if first.id != to_entry.id {
            let (from_id, to_id) = (first.id, to_entry.id);
            let btn = row()
                .key("networth/explain-change")
                .gap(8.0)
                .items_center()
                .flex_wrap()
                .min_h(24.0)
                .px(4.0)
                .mx(-4.0)
                .radius(k.radius.sm)
                .hover_fill(k.c.hover)
                .cursor(Cursor::Pointer)
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(format!("Explain net worth change: {} {since}", delta.format_signed(sym)))
                .help("Explain what drove this change")
                .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| {
                    s.open_change_breakdown(from_id, to_id, tx);
                }))
                .child(ChangeText::new(delta, ratio, sym).build(k))
                .child(text(since).font(k.ty.ui).color(k.c.text_muted).single_line())
                .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted).a11y_hidden());
            change = change.child(k.focus_ring(crate::ui::describe_row(btn), 2.0, 2.0));
        } else {
            change = change
                .child(ChangeText::new(delta, ratio, sym).build(k))
                .child(text(since).font(k.ty.ui).color(k.c.text_muted).single_line());
        }
    } else {
        change = change.child(text("First snapshot").font(k.ty.ui).color(k.c.text_muted));
    }
    let width = layout.width;
    let beside = layout.wide() && s.networth.tab != super::Tab::Overview;
    let stacked = width < 555.0 || beside;
    let left_w = if layout.wide() { column(layout) } else if stacked { width } else { (width * 0.28).clamp(234.0, 320.0) };
    let gap = if layout.wide() { layout.gap() } else if width < 795.0 { 24.0 } else { 48.0 };
    let divider_gap = 16.0;
    let part = |title: &str, value: Money, debt: bool, key: &str| {
        let full = if debt { crate::ui::owed_words_whole(value, sym) } else { value.format_whole(sym) };
        let amount = MoneyText::new(value, sym).whole().compact_if_huge().align_start().style(theme::display(layout.size(16.0, 24.0)));
        let amount = if debt { amount.owed() } else { amount };
        let weight = if debt { 1.25 } else { 1.0 };
        let column = (left_w - 1.0 - 2.0 * divider_gap) * weight / 2.25;
        col().key(key.to_owned()).gap(4.0).grow(weight).w(0.0).min_w(0.0)
            .child(text(title.to_owned()).font(theme::TOOLBAR_SUBTITLE).color(k.c.text_muted))
            .child(amount.column(k, column).help(full))
    };
    let is_latest = d.latest_snapshot().is_some_and(|last| last.id == to_entry.id);
    let latest_overview = overview_rep.filter(|r| s.networth.tab == super::Tab::Overview && is_latest && r.recorded_count > 0);
    let total_button = latest_overview.is_some();
    let heading_text = if total_button {
        format!("Total net worth on {}", to_entry.date.short())
    } else {
        format!("Net worth on {}", to_entry.date.short())
    };
    let heading_row = row().gap(4.0).items_center()
        .child(text(heading_text).font(theme::CARD_LABEL).color(k.c.text_muted))
        .children(total_button.then(|| icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted).a11y_hidden()));
    let figure = headline(k, now.net_worth, sym, left_w, layout.size(theme::HEADLINE.size, 64.0))
        .color(if !sym.is_hidden() && now.net_worth.is_negative_whole() { theme::loss(k) } else { k.c.text_base })
        .key("networth/headline")
        .mt(if layout.wide() { 8.0 } else { 4.0 });
    let top_head = if let Some(rep) = latest_overview {
        let debt_line = rep.debt_summary(sym);
        let membership = rep.tier_membership_summary(Tier::Total, sym);
        let desc = format!(
            "Total net worth on {}: {}. All assets less all debts. {membership} {debt_line}",
            to_entry.date.short(),
            now.net_worth.format(sym),
        );
        k.focus_ring(
            col()
                .key("networth/overview/total")
                .w_full()
                .radius(k.radius.md)
                .px(4.0).mx(-4.0)
                .py(4.0).my(-4.0)
                .hover_fill(k.c.hover)
                .cursor(Cursor::Pointer)
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(format!("Total net worth, {}", now.net_worth.format_whole(sym)))
                .description(desc)
                .on_press(crate::instant::switching(|s: &mut App, tx: &mut Tx| {
                    s.networth.overview_tip = None;
                    s.networth.overview_page = Some(super::OverviewPage::Tier(Tier::Total));
                    tx.scroll_to_instant("networth-tier/page", 0.0, 0.0);
                }))
                .child(heading_row)
                .child(figure),
            2.0,
            2.0,
        )
    } else {
        col().w_full().child(heading_row).child(figure)
    };
    let left = col().w(left_w)
        .child(top_head)
        .child(change)
        .child(row().w_full().gap(divider_gap).items_center().mt(if layout.wide() { layout.gap() } else { 12.0 })
            .child(part("Assets", now.assets, false, "networth/headline-assets"))
            .child(rune::el().w(1.0).h(40.0).fill(k.c.border_weak).a11y_hidden())
            .child(part("Liabilities", now.liabilities, true, "networth/headline-liabilities")));
    let narrow = if beside { left_w < 409.0 } else { !stacked && width - left_w - gap < 409.0 };
    let chart_w = if beside { left_w } else if stacked { width } else { width - left_w - gap };
    let height = layout.size(88.0, if beside { 335.0 } else { 242.0 });
    let right = if layout.wide() && d.snapshots.len() == 1 {
        text(FIRST_CHART).font(k.ty.ui).color(k.c.text_muted).wrap()
    } else {
        col().min_w(0.0).gap(4.0).children((d.snapshots.len() > 1).then(|| chart_head(s, k, chart_w)))
            .child(chart(s, k, &history, (from, to), narrow, chart_w, height))
    };
    let block = if layout.wide() && d.snapshots.len() == 1 {
        // No empty plot on the right. Keep the explanation with the balance.
        left.child(right.mt(layout.gap()))
    } else if beside {
        col().gap(layout.gap()).child(left).child(right.w_full())
    } else if stacked {
        col().gap(16.0).child(left).child(right.w_full())
    } else {
        row().gap(gap).items_start().child(left).child(right.grow(1.0).w(0.0))
    };
    let mut block = block.key("networth/summary").w_full();
    if let Some(last) = d.latest_snapshot() {
        let n = d.snapshots.len();
        block = block.description(format!("Latest balances as of {} · {n} snapshot{}", last.date.short(), if n == 1 { "" } else { "s" }));
    }
    block
}

const FIRST_CHART: &str = "The chart starts with your second snapshot.";

/// The dates go, and the button's words are fewer, where all of it wouldn't fit in `width`.
fn chart_head(s: &App, k: &Kit, width: f32) -> El {
    let snaps = &s.data.snapshots;
    let mut head = row().w_full().gap(8.0).items_center().justify_end().min_h(32.0);
    let labels = ["Net worth", "Assets & liabilities"];
    let lines_w = theme::segments_width(k, &labels);
    let (few, add_w) = if width < 472.0 { (true, 90.0) } else { (false, 115.0) };
    let add = super::milestones::chart_action(s, k, few);
    if let (Some(first), Some(last)) = (snaps.first(), snaps.last()) {
        let title = plot::period(first.date, last.date);
        // The button's room is kept on the one view without it, so the dates don't come and go.
        if rune::text::measure(&title, &[], theme::TOOLBAR_SUBTITLE, None).0 <= width - lines_w - add_w - 16.0 {
            head = head.child(text(title).font(theme::TOOLBAR_SUBTITLE).color(k.c.text_muted).grow(1.0).shrink().min_w(0.0).single_line().truncate());
        }
    }
    let toggle = SegmentedControl::new(&labels, Some(usize::from(s.networth.breakdown)))
        .label("Chart lines")
        .width(Some(lines_w))
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| s.networth.breakdown = i == 1)
        .build(&theme::segments(k))
        .key("networth/chart-lines");
    head.children(add).child(toggle)
}

fn chart(s: &App, k: &Kit, history: &[crate::model::accounts::HistoryEntry], (from, to): (Option<SnapshotId>, SnapshotId), narrow: bool, width: f32, height: f32) -> El {
    if history.len() < 2 {
        return col()
            .w_full()
            .h(112.0)
            .center()
            .child(text(FIRST_CHART).font(k.ty.ui).color(k.c.text_muted));
    }
    let dates: Vec<Date> = history.iter().map(|h| h.date).collect();
    let labels = s.networth.chart_labels_cache.get_or_compute(super::data_stamp(s), || dates.iter().map(|d| d.short()).collect());
    let at = |id| history.iter().position(|h| h.id == id);
    let marks: Vec<usize> = [from.and_then(at), at(to)].into_iter().flatten().collect();
    let mut p = Plot::new("networth/chart", s.money_fmt())
        .label("Net worth over time")
        .shared_labels(labels)
        .line("Net worth", history.iter().map(|h| h.totals.net_worth).collect(), book_ink(k, s.book_color()));
    if s.networth.breakdown {
        // Separate both balances from the net-worth line in every book colour.
        let assets = if s.book_color() == crate::model::BookColor::Amber { theme::teal(k) } else { theme::amber(k) };
        let liabilities = if s.book_color() == crate::model::BookColor::Slate { theme::violet(k) } else { book_ink(k, crate::model::BookColor::Slate) };
        p = p
            .line("Assets", history.iter().map(|h| h.totals.assets).collect(), assets)
            .line("Liabilities", history.iter().map(|h| h.totals.liabilities).collect(), liabilities)
            .owed();
    }
    // A book with milestones keeps the room for their numbers, so hiding them moves nothing.
    if !s.data.milestones.is_empty() {
        let (events, ids) = super::milestones::marked(s, k);
        p = p.events(events, width).on_event("Milestone", move |s: &mut App, numbers: &[usize], tx: &mut Tx| {
            s.show_milestones(numbers.iter().filter_map(|n| ids.get(n - 1)).copied().collect(), tx);
        });
    }
    p.history()
        .readout_below(at(to))
        .marks(marks)
        .x_labels(plot::dates(&dates, narrow))
        .height(height)
        .hovered(s.networth.hover)
        .on_hover(|s: &mut App, i| s.networth.hover = i)
        .build(k)
}

/// Accounts exist but no balances yet: what to do first.
pub fn first_snapshot(k: &Kit) -> El {
    EmptyState::new(
        "Record your first balances",
        "Save a snapshot to see liquid, investable and total net worth in the Overview tab.",
    )
    .icon(&icons::NET_WORTH)
    .action("networth/first-update", "Update balances", |s: &mut App, _: &mut Tx| s.open_update_balances(None))
    .build(k)
}
