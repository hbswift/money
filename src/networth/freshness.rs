//! Balance dates: when each account's balance was last meaningfully set and how it was
//! obtained in a snapshot. Shown under Net worth › Accounts via the `Compare | Balance dates`
//! switch in the view row.
//!
//! Arithmetic lives in `model::freshness`; this view only formats and lays out.
//!
//! Keys: `networth/accounts-mode`, `networth/freshness`, `networth/freshness/summary`,
//! `networth/freshness/review`, `networth/freshness/snap-trigger`,
//! `networth/freshness/filter`, `networth/freshness/account-{id}`.

use rune::{Align, Color, Cursor, El, Tx, col, el, row, text};
use rune_kit::{Kit, SegmentedControl, Select};

use crate::app::App;
use crate::instant::PickNow;
use crate::model::freshness::{AccountFreshness, BalanceOrigin, FreshnessCounts, MeaningfulBy};
use crate::model::{BookColor, SnapshotId};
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
    /// Balances carried forward, kept unchanged, or not recorded in this snapshot.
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

/// Colour for each balance origin (paired with words everywhere it appears).
pub(super) fn origin_color(k: &Kit, status: BalanceOrigin) -> Color {
    match status {
        BalanceOrigin::Typed => theme::blue(k),
        BalanceOrigin::Priced => theme::teal(k),
        BalanceOrigin::Carried => theme::amber(k),
        BalanceOrigin::Kept => theme::book_ink(k, BookColor::Slate),
        BalanceOrigin::Missing => k.c.text_faint,
    }
}

/// Small 8-point status marker matching [`origin_color`]; hollow ring for Missing.
pub(super) fn dot(k: &Kit, status: BalanceOrigin) -> El {
    let c = origin_color(k, status);
    let base = el().size(8.0, 8.0).radius(4.0).a11y_hidden();
    if status == BalanceOrigin::Missing {
        base.border(1.5, c)
    } else {
        base.fill(c)
    }
}

/// Short label for the attention filter and Update balances review toggle.
pub(super) fn attention_label(c: FreshnessCounts) -> &'static str {
    let att = c.attention();
    if att > 0 && c.carried == att {
        "Carried forward"
    } else if att > 0 && c.kept == att {
        "Kept unchanged"
    } else if att > 0 && c.missing == att {
        "Not recorded"
    } else {
        "To review"
    }
}

/// Plain-language summary for one account's freshness (used on the account page and in Update
/// balances). Never claims confirmation for a `Kept` or `Carried` balance.
pub(super) fn provenance_line(r: &AccountFreshness) -> String {
    match r.status {
        BalanceOrigin::Typed => {
            if r.confirmed_unchanged {
                format!("Typed unchanged on {}", r.snapshot_date.short())
            } else {
                format!("Typed on {}", r.snapshot_date.short())
            }
        }
        BalanceOrigin::Priced => match r.last_typed {
            Some(t) if t != r.snapshot_date => {
                format!("Prices refreshed on {} \u{b7} last typed {}", r.snapshot_date.short(), t.short())
            }
            _ => format!("Prices refreshed on {}", r.snapshot_date.short()),
        },
        BalanceOrigin::Carried => match (r.meaningful_date, r.meaningful_by) {
            (Some(d), Some(MeaningfulBy::Priced)) => {
                format!("Carried forward in {} snapshot \u{b7} prices refreshed {}", r.snapshot_date.short(), d.short())
            }
            (Some(d), _) => {
                format!("Carried forward in {} snapshot \u{b7} typed {}", r.snapshot_date.short(), d.short())
            }
            (None, _) => format!("Carried forward in {} snapshot \u{b7} earlier date unknown", r.snapshot_date.short()),
        },
        BalanceOrigin::Kept => match (r.meaningful_date, r.meaningful_by) {
            (Some(d), Some(MeaningfulBy::Priced)) => {
                format!("Kept unchanged in {} snapshot \u{b7} prices refreshed {}", r.snapshot_date.short(), d.short())
            }
            (Some(d), _) => {
                format!("Kept unchanged in {} snapshot \u{b7} typed {}", r.snapshot_date.short(), d.short())
            }
            (None, _) => format!("Kept unchanged in {} snapshot \u{b7} earlier date unknown", r.snapshot_date.short()),
        },
        BalanceOrigin::Missing => match r.last_typed {
            Some(t) => format!("Not recorded in {} snapshot \u{b7} last typed {}", r.snapshot_date.short(), t.short()),
            None => "No balance recorded yet".to_owned(),
        },
    }
}

/// The snapshot Balance dates currently inspects (follows the later compared snapshot,
/// defaulting to the latest).
pub(super) fn inspected_snapshot(s: &App) -> Option<SnapshotId> {
    super::table::picked(s).map(|(_, to)| to)
}

/// Whether the attention filter is visibly active on Balance dates (used by Escape).
pub(crate) fn filter_shown(s: &App) -> bool {
    if s.networth.tab != super::Tab::Accounts
        || s.networth.accounts_view != AccountsView::Freshness
        || s.networth.freshness_filter != FreshnessFilter::Attention
    {
        return false;
    }
    inspected_snapshot(s)
        .and_then(|id| s.data.snapshot_freshness(id))
        .is_some_and(|r| r.counts.attention() > 0)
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
    let Some(report) = s.data.snapshot_freshness(snap_id) else { return col() };
    let counts = report.counts;
    let att = counts.attention();
    let active_filter = if att > 0 { s.networth.freshness_filter } else { FreshnessFilter::All };
    let cols = Cols::for_width(width, layout);

    let summary_block = summary(s, k, counts, report.attention_ids());
    let list_head = table_head(s, k, layer, report.date, counts, active_filter);
    let table_rows = table(s, k, &report.rows, active_filter, cols);
    let footer = footer_note(k, counts);

    col()
        .key("networth/freshness")
        .w_full()
        .gap(theme::SECTION_GAP)
        .child(summary_block)
        .child(col().key("networth/freshness/list").w_full().gap(8.0).child(list_head).child(table_rows).child(footer))
}

fn summary(s: &App, k: &Kit, counts: FreshnessCounts, attention_ids: Vec<crate::model::AccountId>) -> El {
    let att = counts.attention();
    let (headline, subtitle) = summary_copy(counts);
    let title = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(text(headline).font(theme::TOOLBAR_TITLE).color(k.c.text_base).role("heading").wrap())
        .child(text(subtitle).font(k.ty.ui).color(k.c.text_muted).wrap());
    let review = (att > 0 && !s.read_only()).then(|| {
        let label = format!("Review {att} {}", if att == 1 { "balance" } else { "balances" });
        let filter_name = attention_label(counts);
        buttons::secondary(label)
            .on_press(move |s: &mut App, _: &mut Tx| {
                s.open_update_balances_review(attention_ids.clone(), filter_name);
            })
            .build(k)
            .key("networth/freshness/review")
    });
    let top = row().w_full().gap(12.0).items_start().flex_wrap().child(title).children(review);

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

fn summary_copy(c: FreshnessCounts) -> (String, &'static str) {
    let att = c.attention();
    if att == 0 {
        if c.priced > 0 {
            (
                "No balances carried forward".to_owned(),
                "Every account in this snapshot was typed or refreshed from prices.",
            )
        } else {
            let title = if c.typed == 1 {
                "1 balance typed".to_owned()
            } else {
                format!("All {} balances typed", c.typed)
            };
            (title, "Every account in this snapshot was entered by hand.")
        }
    } else if c.carried == att {
        let title = format!("{att} {} carried forward", if att == 1 { "balance" } else { "balances" });
        let sub = if att == 1 {
            "This account kept a balance from an earlier snapshot."
        } else {
            "These accounts kept a balance from an earlier snapshot."
        };
        (title, sub)
    } else if c.kept == att {
        let title = format!("{att} {} kept unchanged", if att == 1 { "balance" } else { "balances" });
        (title, "Left at the prefilled amount in Update balances without re-entering.")
    } else if c.missing == att {
        let title = format!("{att} {} not recorded", if att == 1 { "account" } else { "accounts" });
        (title, "No balance was recorded for these accounts in this snapshot.")
    } else {
        let title = format!("{att} {} to review", if att == 1 { "balance" } else { "balances" });
        (title, "Carried forward, kept unchanged, or not recorded in this snapshot.")
    }
}

fn table_head(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    date: crate::model::Date,
    counts: FreshnessCounts,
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
                    s.networth.compare.to = Some(id);
                    s.networth.compare.from = s.data.snapshot_before(id).map(|x| x.id);
                }
            })
            .build(&look, layer)
            .key("networth/freshness/snap-trigger");
        left = left.child(picker);
    } else {
        left = left.child(text(date.short()).font(k.ty.small).color(k.c.text_muted).single_line());
    }

    let att = counts.attention();
    let filter = (att > 0).then(|| {
        let all_label = format!("All \u{b7} {}", counts.total());
        let att_label = format!("{} \u{b7} {att}", attention_label(counts));
        let labels = [all_label.as_str(), att_label.as_str()];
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

fn table(s: &App, k: &Kit, rows: &[AccountFreshness], filter: FreshnessFilter, c: Cols) -> El {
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

    let shown: Vec<&AccountFreshness> = rows
        .iter()
        .filter(|r| filter == FreshnessFilter::All || r.needs_attention())
        .collect();
    let mut body = col().w_full().child(header);
    let last_i = shown.len().saturating_sub(1);
    for (i, r) in shown.into_iter().enumerate() {
        body = body.child(account_row(s, k, r, c, i == last_i));
    }
    body
}

fn account_row(s: &App, k: &Kit, r: &AccountFreshness, c: Cols, last: bool) -> El {
    let sym = s.symbol();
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
        None => "never typed".to_owned(),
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
            None => text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).w(c.date).label("Never typed"),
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
