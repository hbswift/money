//! Net worth › Saved vs grew › Breakdown (issue #28): explains how net deposits and
//! withdrawals, debt payments, growth and costs, and any missing inputs lead from the earlier
//! snapshot's net worth to the later snapshot's net worth.
//!
//! Arithmetic lives in `model::saved_change`; this view only formats and lays out.
//!
//! Keys: `networth/saved-mode`, `networth/change`, `networth/change/from-trigger`,
//! `networth/change/to-trigger`, `networth/change/headline`, `networth/change/waterfall`,
//! `networth/change/missing-banner`, `networth/change/edit-amounts`,
//! `networth/change/part-{kind}`, `networth/change/total`.

use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Kit, SegmentedControl, Select};

use super::change_chart::waterfall;
use super::change_rows::what_changed;
use crate::app::App;
use crate::instant::PickNow;
use crate::model::saved_change::ChangeBreakdown;
use crate::ui::theme::{self, book_ink};
use crate::ui::{Banner, EmptyState, buttons, headline_label, icons};

/// Which subview Net worth › Saved vs grew shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SavedView {
    /// Waterfall and expandable breakdown of how net worth moved between the two dates.
    #[default]
    Breakdown,
    /// Per-account Saved vs grew table (B4).
    ByAccount,
}

/// The `Breakdown | By account` switch at the trailing edge of Net worth's view row.
pub(super) fn mode_switch(s: &App, k: &Kit) -> El {
    let labels = ["Breakdown", "By account"];
    let current = match s.networth.saved_view {
        SavedView::Breakdown => 0,
        SavedView::ByAccount => 1,
    };
    SegmentedControl::new(&labels, Some(current))
        .width(Some(theme::segments_width(k, &labels)))
        .label("Saved vs grew view")
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| {
            s.networth.saved_view = if i == 1 { SavedView::ByAccount } else { SavedView::Breakdown };
            s.networth.change_hover = None;
        })
        .build(&theme::segments(k))
        .key("networth/saved-mode")
}

/// Whether at least one currently visible breakdown part is expanded (used by Escape).
pub(crate) fn has_open_parts(s: &App) -> bool {
    if s.networth.tab != super::Tab::Saved
        || s.networth.saved_view != SavedView::Breakdown
        || s.networth.change_open.is_empty()
        || s.data.snapshots.len() < 2
    {
        return false;
    }
    let Some((from, to)) = super::saved::pair(s) else { return false };
    if from == to {
        return false;
    }
    s.data
        .change_breakdown(from, to)
        .is_some_and(|b| s.networth.change_open.iter().any(|k| b.has_part(*k)))
}

/// Snapshot date pickers shared with Compare and By account.
fn date_pickers(s: &App, k: &Kit, layer: &mut Vec<El>, from: crate::model::Date, to: crate::model::Date) -> El {
    let labels: Vec<String> = s.data.snapshots.iter().rev().map(|x| x.date.short()).collect();
    let mut look = k.clone();
    look.c.text_base = book_ink(k, s.book_color());
    look.c.icon_muted = look.c.text_base;
    look.ty.ui_medium = k.ty.ui_medium;
    let mut pick = |key: &str, label: &str, current: String, earlier: bool| {
        let menu = if earlier { &s.networth.compare.from_menu } else { &s.networth.compare.to_menu };
        Select::new(key.to_owned(), &labels)
            .label(label)
            .current(Some(&current))
            .open_state(menu, move |s: &mut App| {
                if earlier { &mut s.networth.compare.from_menu } else { &mut s.networth.compare.to_menu }
            })
            .on_choose(move |s: &mut App, chosen: &str, _: &mut Tx| {
                if let Some(id) = s.data.snapshots.iter().find(|x| x.date.short() == chosen).map(|x| x.id) {
                    super::table::choose(s, earlier, id);
                }
            })
            .build(&look, layer)
    };
    row()
        .key("networth/change/pickers")
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .child(pick("networth/change/from", "Earlier snapshot", from.short(), true))
        .child(text("to").font(k.ty.ui).color(k.c.text_muted).single_line())
        .child(pick("networth/change/to", "Later snapshot", to.short(), false))
}

/// Renders Net worth › Saved vs grew › Breakdown.
pub fn view(s: &App, k: &Kit, layer: &mut Vec<El>, width: f32, layout: crate::ui::Layout) -> El {
    let d = &s.data;
    if d.snapshots.len() < 2 {
        return EmptyState::new(
            "Choose two different snapshots",
            "A second date is needed to explain a net worth change.",
        )
        .icon(&icons::CALENDAR)
        .short()
        .build(k)
        .key("networth/change/one");
    }
    let Some((from, to)) = super::saved::pair(s) else { return col() };
    let (Some(e), Some(l)) = (d.snapshot(from), d.snapshot(to)) else { return col() };
    if from == to {
        let head = row()
            .w_full()
            .gap(12.0)
            .items_center()
            .justify_end()
            .flex_wrap()
            .child(
                text("Change in net worth")
                    .font(theme::SECTION_TITLE)
                    .color(k.c.text_base)
                    .role("heading")
                    .grow(1.0),
            )
            .child(date_pickers(s, k, layer, e.date, l.date));
        let empty = EmptyState::new(
            "Choose two different snapshots",
            "A second date is needed to explain a net worth change.",
        )
        .icon(&icons::CALENDAR)
        .short()
        .build(k)
        .key("networth/change/same");
        return col().key("networth/change").w_full().gap(16.0).child(head).child(empty);
    }
    let Some(b) = d.change_breakdown(from, to) else { return col() };
    if b.total_accounts == 0 {
        let head = header_block(s, k, layer, &b, width, layout);
        let mut empty = EmptyState::new(
            "No balances recorded",
            "Neither snapshot has a recorded account balance to compare.",
        )
        .icon(&icons::NET_WORTH)
        .short();
        if !s.read_only() {
            empty = empty.action("networth/change/empty-update", "Update balances", |s: &mut App, _: &mut Tx| {
                s.open_update_balances(None);
            });
        }
        return col()
            .key("networth/change")
            .w_full()
            .gap(16.0)
            .child(head)
            .child(empty.build(k).key("networth/change/empty"));
    }

    if layout.wide() {
        let left_w = (width * 0.44).round();
        let right_w = width - left_w - layout.gap();
        let left = col()
            .w_full()
            .gap(24.0)
            .child(header_block(s, k, layer, &b, left_w, layout))
            .child(waterfall(s, k, &b, left_w, 232.0))
            .child(footer_note(s, k, &b));
        let mut right = col().w_full().gap(16.0);
        if let Some(banner) = missing_banner(s, k, &b, right_w < 680.0) {
            right = right.child(banner);
        }
        right = right.child(what_changed(s, k, &b, right_w, layout));
        return col()
            .key("networth/change")
            .w_full()
            .child(layout.columns(left, left_w, right));
    }

    let compact = width < 682.0;
    let mut out = col()
        .key("networth/change")
        .w_full()
        .gap(24.0)
        .child(header_block(s, k, layer, &b, width, layout))
        .child(waterfall(s, k, &b, width, if compact { 168.0 } else { 192.0 }));
    if let Some(banner) = missing_banner(s, k, &b, compact) {
        out = out.child(banner);
    }
    out.child(what_changed(s, k, &b, width, layout))
        .child(footer_note(s, k, &b))
}

fn header_block(s: &App, k: &Kit, layer: &mut Vec<El>, b: &ChangeBreakdown, width: f32, layout: crate::ui::Layout) -> El {
    let sym = s.symbol();
    let full = b.change.format_signed(sym);
    let compact_str = {
        let body = b.change.format_compact(sym);
        if b.change.is_positive() && body != format!("{sym}0") {
            format!("+{body}")
        } else {
            body
        }
    };
    let head_w = (width - if width >= 640.0 { 296.0 } else { 0.0 }).max(200.0);
    let figure = headline_label(
        k,
        Some(b.change),
        &full,
        &compact_str,
        head_w,
        layout.size(theme::HEADLINE.size, 44.0),
    )
    .key("networth/change/headline");

    let mut summary_bits = vec![format!(
        "{} ({}) to {} ({})",
        b.from_date.short(),
        b.start.format(sym),
        b.to_date.short(),
        b.end.format(sym),
    )];
    if b.explained_count > 0 {
        let mut eq = format!(
            "Net payments & contributions {} \u{b7} Growth & costs {}",
            b.net_paid.format_signed(sym),
            b.growth_total.format_signed(sym),
        );
        if b.unexplained_count > 0 {
            eq.push_str(&format!(" \u{b7} Missing inputs {}", b.unexplained_total.format_signed(sym)));
        }
        summary_bits.push(eq);
    }

    let left = col()
        .grow(1.0)
        .min_w(200.0)
        .gap(4.0)
        .child(text("Change in net worth").font(theme::CARD_LABEL).color(k.c.text_muted).single_line())
        .child(figure);

    let top = row()
        .w_full()
        .gap(12.0)
        .items_start()
        .justify_end()
        .flex_wrap()
        .child(left)
        .child(date_pickers(s, k, layer, b.from_date, b.to_date));

    let mut sub = col().w_full().gap(4.0);
    for (idx, line) in summary_bits.into_iter().enumerate() {
        sub = sub.child(
            text(line)
                .font(if idx == 0 { k.ty.ui } else { k.ty.small })
                .color(k.c.text_muted)
                .wrap(),
        );
    }

    col().key("networth/change/header").w_full().gap(8.0).child(top).child(sub)
}

fn missing_banner(s: &App, k: &Kit, b: &ChangeBreakdown, compact: bool) -> Option<El> {
    if b.unexplained_count == 0 {
        return None;
    }
    let sym = s.symbol();
    let msg = match (b.explained_count, b.missing_entry_count, b.missing_balance_count) {
        (0, e, 0) if e > 0 => format!(
            "No Money in and out amounts are recorded for this span ({e} {}). Enter amounts to separate contributions and debt payments from growth and costs.",
            plural(e, "account", "accounts"),
        ),
        (0, e, mb) if e > 0 => format!(
            "{e} {} need Money in and out entries and {mb} {} missing a balance on one of these dates. Enter amounts to explain the accounts recorded on both dates.",
            plural(e, "account", "accounts"),
            if mb == 1 { "is" } else { "are" },
        ),
        (_, e, 0) if e > 0 => format!(
            "{e} {} {} no Money in and out entry ({}). Missing inputs are kept separate from explained changes.",
            plural(e, "account", "accounts"),
            if e == 1 { "has" } else { "have" },
            b.unexplained_total.format_signed(sym),
        ),
        (_, e, mb) if e > 0 => format!(
            "{e} {} {} no Money in and out entry and {mb} {} missing a balance on one of these dates ({} combined). Missing inputs are kept separate from explained changes.",
            plural(e, "account", "accounts"),
            if e == 1 { "has" } else { "have" },
            if mb == 1 { "is" } else { "are" },
            b.unexplained_total.format_signed(sym),
        ),
        (_, 0, mb) => format!(
            "{mb} {} {} missing a balance on one of these dates ({}). Accounts without balances at both dates can\u{2019}t be split into contributions and growth.",
            plural(mb, "account", "accounts"),
            if mb == 1 { "is" } else { "are" },
            b.unexplained_total.format_signed(sym),
        ),
        _ => return None,
    };
    let action = (!s.read_only() && b.missing_entry_count > 0).then(|| {
        let label = if b.explained_count == 0 { "Enter amounts" } else { "Edit amounts" };
        buttons::section_action(label)
            .on_press(|s: &mut App, _: &mut Tx| s.open_saved_amounts())
            .build(k)
            .key("networth/change/banner-edit")
    });
    Some(
        Banner::Warning
            .row(k, compact)
            .key("networth/change/missing-banner")
            .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
            .child(text(msg).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0).min_w(0.0))
            .children(action),
    )
}

fn footer_note(s: &App, k: &Kit, b: &ChangeBreakdown) -> El {
    let sym = s.symbol();
    let mut words = format!(
        "Balances from {} to {} (this span can differ from Cash flow\u{2019}s calendar month).",
        b.from_date.short(),
        b.to_date.short(),
    );
    if b.debt_payments.is_some() {
        words.push_str(" A lower debt balance raises net worth, and each linked debt payment counts once.");
        if b.linked_bill_count > 0 {
            words.push_str(&format!(
                " Linked debt bills in this span total {} across {} {}.",
                b.linked_bill_total.format(sym),
                b.linked_bill_count,
                plural(b.linked_bill_count, "bill", "bills"),
            ));
        }
    }
    row()
        .key("networth/change/footer")
        .w_full()
        .gap(8.0)
        .items_start()
        .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
        .child(text(words).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0).min_w(0.0))
}

pub(super) fn plural(n: usize, one: &'static str, many: &'static str) -> &'static str {
    if n == 1 { one } else { many }
}
