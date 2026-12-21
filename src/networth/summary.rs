//! The block always on screen: net worth on the later of the two compared snapshots with its
//! change since the earlier, assets and liabilities, and the history chart marking the two.
//! Before the first snapshot, a prompt stands in for it.

use rune::{Cursor, El, Tx, col, icon, row, text};
use rune_kit::{Kit, SegmentedControl};

use super::table::picked;
use crate::instant::PickNow;
use crate::app::App;
use crate::model::tiers::{OverviewReport, Tier};
use crate::model::{Date, Money};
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
    let sym = s.symbol();
    let Some((from, to)) = picked(s) else { return col() };
    let (Some(to_snap), from_snap) = (d.snapshot(to), from.and_then(|f| d.snapshot(f))) else { return col() };
    let now = to_snap.totals(&d.accounts);
    let mut change = row().w_full().gap(7.0).items_center().flex_wrap().min_h(21.0);
    if let Some(first) = from_snap {
        let old = first.totals(&d.accounts).net_worth;
        change = change
            .child(ChangeText::new(now.net_worth - old, old.change_ratio(now.net_worth), sym).build(k))
            .child(text(format!("since {}", brief(first.date, to_snap.date))).font(k.ty.ui).color(k.c.text_muted).single_line());
    } else {
        change = change.child(text("First snapshot").font(k.ty.ui).color(k.c.text_muted));
    }
    let width = layout.width;
    let beside = layout.wide() && s.networth.tab != super::Tab::Overview;
    let stacked = width < 555.0 || beside;
    let left_w = if layout.wide() { column(layout) } else if stacked { width } else { (width * 0.28).clamp(234.0, 320.0) };
    let gap = if layout.wide() { layout.gap() } else if width < 795.0 { 22.0 } else { 46.0 };
    let part = |title: &str, value: Money, debt: bool, key: &str| {
        let full = if debt { crate::ui::owed_words_whole(value, sym) } else { value.format_whole(sym) };
        let amount = MoneyText::new(value, sym).whole().compact_if_huge().align_start().style(theme::body(layout.size(16.0, 24.0), 620.0, layout.size(22.0, 32.0)));
        let amount = if debt { amount.owed() } else { amount };
        let weight = if debt { 1.25 } else { 1.0 };
        // Leave room for the 1pt separator and its 22pt trailing margin.
        let column = (left_w - 23.0) * weight / 2.25;
        col().key(key.to_owned()).gap(2.0).grow(weight).w(0.0).min_w(0.0)
            .child(text(title.to_owned()).font(theme::TOOLBAR_SUBTITLE).color(k.c.text_muted))
            .child(amount.column(k, column).help(full))
    };
    let is_latest = d.latest_snapshot().is_some_and(|last| last.id == to_snap.id);
    let latest_overview = overview_rep.filter(|r| s.networth.tab == super::Tab::Overview && is_latest && r.recorded_count > 0);
    let total_button = latest_overview.is_some();
    let heading_text = if total_button {
        format!("Total net worth on {}", to_snap.date.short())
    } else {
        format!("Net worth on {}", to_snap.date.short())
    };
    let heading_row = if total_button {
        row().gap(5.0).items_center()
            .child(text(heading_text.clone()).font(theme::body(13.5, 500.0, 19.0)).color(k.c.text_muted))
            .child(icon(&icons::CHEVRON_RIGHT, 13.0).color(k.c.text_faint).a11y_hidden())
    } else {
        row().child(text(heading_text.clone()).font(theme::body(13.5, 500.0, 19.0)).color(k.c.text_muted))
    };
    let figure = headline(k, now.net_worth, sym, left_w, layout.size(41.0, 68.0))
        .color(if now.net_worth.is_negative_whole() { theme::loss(k) } else { k.c.text_base })
        .key("networth/headline")
        .mt(layout.size(3.0, 10.0));
    let top_head = if let Some(rep) = latest_overview {
        let debt_line = rep.debt_summary(sym);
        let membership = rep.tier_membership_summary(Tier::Total);
        let desc = format!(
            "Total net worth on {}: {}. All assets less all debts. {membership} {debt_line}",
            to_snap.date.short(),
            now.net_worth.format(sym),
        );
        k.focus_ring(
            col()
                .key("networth/overview/total")
                .w_full()
                .radius(10.0)
                .px(6.0).mx(-6.0)
                .py(3.0).my(-3.0)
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
    let mut left = col().w(left_w)
        .child(top_head)
        .child(change.mt(1.0))
        .child(row().w_full().items_center().mt(layout.size(11.0, 32.0))
            .child(part("Assets", now.assets, false, "networth/headline-assets"))
            .child(rune::el().w(1.0).h(39.0).fill(k.c.border_weak).mr(22.0).a11y_hidden())
            .child(part("Liabilities", now.liabilities, true, "networth/headline-liabilities")));
    if total_button {
        left = left.child(text("All assets less all debts").font(k.ty.small).color(k.c.text_muted).mt(8.0));
    }
    let narrow = if beside { left_w < 409.0 } else { !stacked && width - left_w - gap < 409.0 };
    let height = layout.size(88.0, if beside { 335.0 } else { 242.0 });
    let right = if layout.wide() && d.snapshots.len() == 1 {
        col().w_full().gap(2.0).child(chart_head(s, k, false))
            .child(text(FIRST_CHART).font(k.ty.ui).color(k.c.text_muted).wrap())
    } else {
        col().min_w(0.0).gap(6.0).child(chart_head(s, k, narrow))
            .child(chart(s, k, from, to, narrow, height))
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
    let mut block = block.key("networth/summary").w_full().mt(-5.0).mb(2.0);
    if let Some(last) = d.latest_snapshot() {
        let n = d.snapshots.len();
        block = block.description(format!("Latest balances as of {} · {n} snapshot{}", last.date.short(), if n == 1 { "" } else { "s" }));
    }
    block
}

const FIRST_CHART: &str = "The chart starts with your second snapshot.";

fn chart_head(s: &App, k: &Kit, narrow: bool) -> El {
    let snaps = &s.data.snapshots;
    let mut head = row().w_full().gap(8.0).items_center().justify_end().min_h(27.0);
    if !narrow && let (Some(first), Some(last)) = (snaps.first(), snaps.last()) {
        let title = if first.id == last.id { "1 snapshot".to_owned() } else { plot::period(first.date, last.date) };
        head = head.child(text(title).font(theme::TOOLBAR_SUBTITLE).color(k.c.text_muted).grow(1.0).shrink().min_w(0.0).single_line().truncate());
    }
    if snaps.len() < 2 { return head; }
    let mut kit = theme::segments(k);
    if let Some(m) = &mut kit.metrics.segmented { m.height = 27.0; m.padding_x = 8.0; }
    let toggle = SegmentedControl::new(&["Net worth", "Assets & liabilities"], Some(usize::from(s.networth.breakdown)))
        .label("Chart lines")
        .width(Some(207.0))
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| s.networth.breakdown = i == 1)
        .build(&kit)
        .key("networth/chart-lines");
    head.child(toggle)
}

fn chart(s: &App, k: &Kit, from: Option<crate::model::SnapshotId>, to: crate::model::SnapshotId, narrow: bool, height: f32) -> El {
    let history = s.data.history();
    if history.len() < 2 {
        return col()
            .w_full()
            .h(112.0)
            .center()
            .child(text(FIRST_CHART).font(k.ty.ui).color(k.c.text_muted));
    }
    let dates: Vec<Date> = history.iter().map(|h| h.date).collect();
    let at = |id| history.iter().position(|h| h.id == id);
    let marks: Vec<usize> = [from.and_then(at), at(to)].into_iter().flatten().collect();
    let mut p = Plot::new("networth/chart", s.symbol())
        .label("Net worth over time")
        .labels(dates.iter().map(|d| d.short()))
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
    .action("networth/first-update", "Update balances\u{2026}", |s: &mut App, _: &mut Tx| s.open_update_balances(None))
    .build(k)
}
