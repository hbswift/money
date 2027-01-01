//! Balance dates: when each account's balance was last meaningfully set and how it was
//! obtained in a snapshot. Shown under Net worth › Accounts via the `Compare | Balance dates`
//! switch in the view row.
//!
//! Arithmetic lives in `model::freshness`; this view only formats and lays out.
//!
//! Keys: `networth/accounts-mode`, `networth/freshness`, `networth/freshness/summary`,
//! `networth/freshness/review`, `networth/freshness/snap-trigger`,
//! `networth/freshness/filter`, `networth/freshness/account-{id}`.

use rune::{Align, Color, Cursor, El, Tx, col, row, text};
use rune_kit::{Kit, SegmentedControl, Select};

use super::freshness_copy::{dot, origin_color, review_filter_label, summary_copy};
use crate::app::App;
use crate::instant::PickNow;
use crate::model::freshness::{AccountFreshness, BalanceOrigin, FreshnessCounts, ReviewCounts, SnapshotFreshness};
use crate::model::SnapshotId;
use crate::ui::graphics::split_bar;
use crate::ui::theme::{self, tabular};
use crate::ui::{MoneyText, badges, buttons};

const PAD: f32 = 12.0;

/// Which subview Net worth › Accounts shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccountsView {
    #[default]
    Compare,
    /// Balance dates and how each balance was obtained.
    Freshness,
}

/// Which accounts Balance dates lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FreshnessFilter {
    #[default]
    All,
    /// Active accounts needing review today (older than 30 days, missing, or unknown date).
    Attention,
}

/// The `Compare | Balance dates` switch at the trailing edge of Net worth's view row.
pub(super) fn mode_switch(s: &App, k: &Kit) -> El {
    let labels = ["Compare", "Balance dates"];
    let current = match s.networth.accounts_view {
        AccountsView::Compare => 0,
        AccountsView::Freshness => 1,
    };
    SegmentedControl::new(&labels, Some(current))
        .width(Some(theme::segments_width(k, &labels)))
        .label("Accounts view")
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| {
            s.networth.accounts_view = if i == 1 { AccountsView::Freshness } else { AccountsView::Compare };
        })
        .build(&theme::segments(k))
        .key("networth/accounts-mode")
}

/// The snapshot Balance dates currently inspects (default: latest). Kept separate from
/// Compare so choosing any snapshot — including the oldest — never rewrites Compare's pair.
pub(super) fn inspected_snapshot(s: &App) -> Option<SnapshotId> {
    s.networth
        .freshness_snapshot
        .filter(|id| s.data.snapshot(*id).is_some())
        .or_else(|| s.data.latest_snapshot().map(|x| x.id))
}

/// The `(previous, inspected)` snapshot pair for Net worth's summary block while viewing
/// Balance dates.
pub(super) fn inspected_pair(s: &App) -> Option<(Option<SnapshotId>, SnapshotId)> {
    let to = inspected_snapshot(s)?;
    let from = s.data.snapshot_before(to).map(|x| x.id);
    Some((from, to))
}

/// Whether the review filter is visibly active on Balance dates (used by Escape).
pub(crate) fn filter_shown(s: &App) -> bool {
    if s.networth.tab != super::Tab::Accounts
        || s.networth.accounts_view != AccountsView::Freshness
        || s.networth.freshness_filter != FreshnessFilter::Attention
    {
        return false;
    }
    inspected_snapshot(s)
        .and_then(|id| s.data.snapshot_freshness(id, s.today))
        .is_some_and(|r| r.has_review_filter())
}

#[derive(Clone, Copy)]
struct Cols {
    status: f32,
    date: f32,
    last_typed: bool,
    balance: f32,
    row_extra: f32,
}

impl Cols {
    fn for_width(w: f32, layout: crate::ui::Layout) -> Self {
        let row_extra = layout.size(0.0, 12.0);
        let status = if w >= 760.0 { 156.0 } else { 136.0 };
        let date = if layout.roomy() { 120.0 } else if w >= 760.0 { 108.0 } else { 96.0 };
        let balance = (if w >= 890.0 { 133.0 } else if w >= 555.0 { 116.0 } else { 108.0 }) + layout.size(0.0, 17.0);
        Self { status, date, last_typed: w >= 660.0, balance, row_extra }
    }
}

pub fn view(s: &App, k: &Kit, layer: &mut Vec<El>, width: f32, layout: crate::ui::Layout) -> El {
    let Some(snap_id) = inspected_snapshot(s) else { return col() };
    let Some(report) = s.data.snapshot_freshness(snap_id, s.today) else { return col() };
    let counts = report.counts;
    let active_filter = if report.has_review_filter() { s.networth.freshness_filter } else { FreshnessFilter::All };
    let cols = Cols::for_width(width, layout);

    let summary_block = summary(s, k, &report);
    let list_head = table_head(s, k, layer, report.date, report.review, counts.total(), report.has_review_filter(), active_filter);
    let table_rows = table(s, k, &report, active_filter, cols);
    let footer = footer_note(k, counts);

    col()
        .key("networth/freshness")
        .w_full()
        .gap(theme::SECTION_GAP)
        .child(summary_block)
        .child(col().key("networth/freshness/list").w_full().gap(8.0).child(list_head).child(table_rows).child(footer))
}

fn summary(s: &App, k: &Kit, report: &SnapshotFreshness) -> El {
    let counts = report.counts;
    let review = report.review;
    let rev = review.total();
    let has_active = report.rows.iter().any(|r| !r.archived);
    let has_archived = report.rows.iter().any(|r| r.archived);
    let (headline, subtitle) = summary_copy(report.is_latest, report.date, review, counts, has_active, has_archived);
    let title = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(text(headline).font(theme::TOOLBAR_TITLE).color(k.c.text_base).role("heading").wrap())
        .child(text(subtitle).font(k.ty.ui).color(k.c.text_muted).wrap());
    let review_btn = (report.is_latest && rev > 0 && !s.read_only()).then(|| {
        let label = format!("Review {rev} {}", if rev == 1 { "balance" } else { "balances" });
        let review_ids = report.review_ids();
        let filter_name = review_filter_label(review);
        buttons::secondary(label)
            .on_press(move |s: &mut App, _: &mut Tx| {
                s.open_update_balances_review(review_ids.clone(), filter_name);
            })
            .build(k)
            .key("networth/freshness/review")
    });
    let top = row().w_full().gap(12.0).items_start().flex_wrap().child(title).children(review_btn);

    let total = counts.total().max(1) as f64;
    let bar_items = [
        (counts.typed, BalanceOrigin::Typed, "typed"),
        (counts.priced, BalanceOrigin::Priced, "refreshed from prices"),
        (counts.carried, BalanceOrigin::Carried, "carried forward"),
        (counts.kept, BalanceOrigin::Kept, "kept unchanged"),
        (counts.missing, BalanceOrigin::Missing, "not recorded"),
    ];
    let parts: Vec<(f64, Color)> = bar_items
        .iter()
        .filter(|(n, ..)| *n > 0)
        .map(|(n, status, _)| {
            let color = if *status == BalanceOrigin::Missing { k.c.border_strong } else { origin_color(k, *status) };
            (*n as f64 / total, color)
        })
        .collect();
    let mut legend = row().w_full().gaps(4.0, 16.0).items_center().flex_wrap();
    for (n, status, words) in bar_items {
        if n == 0 {
            continue;
        }
        legend = legend.child(
            row()
                .gap(8.0)
                .items_center()
                .child(dot(k, status))
                .child(text(format!("{n} {words}")).font(k.ty.small).color(k.c.text_muted).single_line()),
        );
    }
    let mut block = col().key("networth/freshness/summary").w_full().gap(12.0).child(top);
    if !parts.is_empty() {
        block = block.child(split_bar(&parts, 8.0)).child(legend);
    }
    block
}

#[allow(clippy::too_many_arguments)]
fn table_head(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    date: crate::model::Date,
    review: ReviewCounts,
    total: usize,
    show_filter: bool,
    active_filter: FreshnessFilter,
) -> El {
    let mut left = row()
        .grow(1.0)
        .min_w(0.0)
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .child(text("Account balances").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").single_line());
    if s.data.snapshots.len() > 1 {
        let labels: Vec<String> = s.data.snapshots.iter().rev().map(|x| x.date.short()).collect();
        let mut look = k.clone();
        look.c.text_base = theme::book_ink(k, s.book_color());
        look.c.icon_muted = look.c.text_base;
        look.ty.ui_medium = k.ty.small_medium;
        let picker = Select::new("networth/freshness/snap".to_owned(), &labels)
            .label("Snapshot")
            .current(Some(&date.short()))
            .open_state(&s.networth.freshness_snap_menu, |s: &mut App| &mut s.networth.freshness_snap_menu)
            .on_choose(|s: &mut App, chosen: &str, _: &mut Tx| {
                if let Some(id) = s.data.snapshots.iter().find(|x| x.date.short() == chosen).map(|x| x.id) {
                    s.networth.freshness_snapshot = Some(id);
                    s.networth.freshness_filter = FreshnessFilter::All;
                }
            })
            .build(&look, layer)
            .key("networth/freshness/snap-trigger");
        left = left.child(picker);
    } else {
        left = left.child(text(date.short()).font(k.ty.small).color(k.c.text_muted).single_line());
    }

    let rev = review.total();
    let filter = show_filter.then(|| {
        let all_label = format!("All \u{b7} {total}");
        let rev_label = format!("{} \u{b7} {rev}", review_filter_label(review));
        let labels = [all_label.as_str(), rev_label.as_str()];
        let current = match active_filter {
            FreshnessFilter::All => 0,
            FreshnessFilter::Attention => 1,
        };
        SegmentedControl::new(&labels, Some(current))
            .width(Some(theme::segments_width(k, &labels)))
            .label("Filter accounts")
            .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| {
                s.networth.freshness_filter = if i == 1 { FreshnessFilter::Attention } else { FreshnessFilter::All };
            })
            .build(&theme::segments(k))
            .key("networth/freshness/filter")
    });

    row().w_full().min_h(32.0).gap(8.0).items_center().justify_end().flex_wrap().child(left).children(filter)
}

fn table(s: &App, k: &Kit, report: &SnapshotFreshness, filter: FreshnessFilter, c: Cols) -> El {
    let head = |label: &str| text(label.to_owned()).font(k.ty.small_medium).color(k.c.text_muted).single_line();
    let mut header = row()
        .w_full()
        .px(PAD)
        .h(32.0)
        .gap(12.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(head("Account").grow(1.0).w(0.0).min_w(0.0))
        .child(head("In this snapshot").w(c.status))
        .child(head("Balance as of").w(c.date));
    if c.last_typed {
        header = header.child(head("Last typed").w(c.date));
    }
    header = header.child(head("Balance").w(c.balance).align(Align::End));

    let shown: Vec<&AccountFreshness> = report
        .rows
        .iter()
        .filter(|r| filter == FreshnessFilter::All || report.row_needs_review(r))
        .collect();
    let mut body = col().w_full().child(header);
    let last_i = shown.len().saturating_sub(1);
    for (i, r) in shown.into_iter().enumerate() {
        body = body.child(account_row(s, k, r, c, i == last_i));
    }
    body
}

fn account_row(s: &App, k: &Kit, r: &AccountFreshness, c: Cols, last: bool) -> El {
    let sym = s.money_fmt();
    let id = r.account;
    let status_words = if r.status == BalanceOrigin::Typed && r.confirmed_unchanged {
        "Typed \u{b7} unchanged"
    } else {
        r.status.label()
    };

    let mut name = row()
        .grow(1.0)
        .w(0.0)
        .min_w(0.0)
        .gap(8.0)
        .items_center()
        .child(badges::account(k, r.category, &r.name).glyph(16.0))
        .child(
            text(r.name.clone())
                .font(k.ty.ui_medium)
                .color(if r.archived { k.c.text_muted } else { k.c.text_base })
                .single_line()
                .truncate()
                .shrink()
                .min_w(0.0)
                .help_when_truncated(r.name.clone()),
        );
    if r.archived {
        name = name.child(text("archived").font(k.ty.small).color(k.c.text_muted).single_line());
    }

    let status_cell = row()
        .w(c.status)
        .gap(8.0)
        .items_center()
        .child(dot(k, r.status))
        .child(
            text(status_words)
                .font(k.ty.ui)
                .color(if r.status == BalanceOrigin::Missing { k.c.text_muted } else { k.c.text_base })
                .single_line()
                .truncate()
                .shrink()
                .min_w(0.0),
        );

    let as_of_cell = match r.meaningful_date {
        Some(d) => text(d.short()).font(k.ty.ui).color(k.c.text_base).w(c.date).single_line(),
        None => {
            let reason = if r.status == BalanceOrigin::Missing { "Not recorded" } else { "Earlier date unknown" };
            text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).w(c.date).label(reason).help(reason)
        }
    };

    let balance_cell = match r.balance {
        Some(m) => {
            let t = MoneyText::new(m, sym).compact_if_huge().style(tabular(k.ty.ui));
            let t = if r.is_liability() { t.owed() } else { t };
            t.column(k, c.balance)
        }
        None => text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w(c.balance).label("Not recorded"),
    };

    let balance_words = match r.balance {
        Some(m) if r.is_liability() => crate::ui::owed_words(m, sym),
        Some(m) => m.format(sym),
        None => "not recorded".to_owned(),
    };
    let as_of_words = r.meaningful_date.map(|d| format!("as of {}", d.short())).unwrap_or_else(|| {
        if r.status == BalanceOrigin::Missing { "not recorded".into() } else { "earlier date unknown".into() }
    });
    let typed_words = match r.last_typed {
        Some(d) => format!("last typed {}", d.short()),
        None => "no typed date on record".to_owned(),
    };
    let mut line = row()
        .key(format!("networth/freshness/account-{id}"))
        .w_full()
        .px(PAD)
        .h(36.0 + c.row_extra)
        .gap(12.0)
        .items_center()
        .hover_fill(k.c.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(format!("{}, {status_words}, {balance_words}", r.name))
        .help(format!("Open {} \u{b7} {as_of_words} \u{b7} {typed_words}", r.name))
        .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| s.open_account(id)))
        .child(name)
        .child(status_cell)
        .child(as_of_cell);
    if c.last_typed {
        let last_typed_cell = match r.last_typed {
            Some(d) => text(d.short()).font(k.ty.ui).color(k.c.text_muted).w(c.date).single_line(),
            None => text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).w(c.date).label("No typed date on record"),
        };
        line = line.child(last_typed_cell);
    }
    line = theme::row_rule(k, line.child(balance_cell), last);
    k.focus_ring(crate::ui::describe_row(line), 2.0, 1.0)
}

fn footer_note(k: &Kit, counts: FreshnessCounts) -> El {
    let mut words = "Refreshing prices updates the value of holdings. The last typed date stays the same.".to_owned();
    if counts.kept > 0 {
        words.push_str(" Leaving a prefilled amount untouched in Update balances keeps its earlier date.");
    }
    text(words).font(k.ty.small).color(k.c.text_muted).wrap().pt(4.0)
}
