//! Net worth › Overview tab: liquid, investable and total net worth on the latest snapshot,
//! plus two rings and one shared table comparing all positive assets with liquid assets.

use rune::{Color, Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::overview_breakdown::asset_breakdown;
use super::{OverviewPage, OverviewTip};
use crate::app::App;
use crate::model::Date;
use crate::model::tiers::{AssetClass, OverviewReport, Tier};
use crate::ui::info::info_tip;
use crate::ui::theme::{self, book_ink};
use crate::ui::{EmptyState, buttons, headline, icons, series_color};

/// Brief date: `Nov 1` in `today`'s year, else `Nov 1, 2025`.
pub(super) fn brief_date(d: Date, today: Date) -> String {
    if d.year() == today.year() { format!("{} {}", d.month_short(), d.day()) } else { d.short() }
}

/// Color assigned to class `c` in `report` (ordered by descending all-asset cents).
pub(super) fn class_color(s: &App, k: &Kit, report: &OverviewReport, c: AssetClass) -> Color {
    if report.classes.len() <= 1 {
        return book_ink(k, s.book_color());
    }
    let idx = report.classes.iter().position(|r| r.class == c).unwrap_or(0);
    series_color(k, idx)
}

const ABOUT_NET_WORTH: &str = "Liquid means money you can use or sell now. Investable also includes money set aside for later, such as retirement savings.\nTotal includes every recorded balance. The figures overlap, so don\u{2019}t add them together.\nMoney uses the latest snapshot, before taxes or selling costs.";

/// The Overview tab's body (rendered below `summary::block`).
pub fn view(s: &App, k: &Kit, layer: &mut Vec<El>, layout: crate::ui::Layout, report: &OverviewReport, summary: &mut Option<El>) -> El {
    let width = layout.width;
    let sym = s.symbol();
    let compact = width < 760.0;

    // A snapshot with no known-account balances at all: never fabricate a zero report.
    if report.recorded_count == 0 {
        let mut empty = EmptyState::new(
            format!("No balances recorded on {}", report.date.short()),
            "Edit this snapshot to record balances for your accounts.",
        )
        .icon(&icons::NET_WORTH)
        .press_on_return();
        if !s.read_only() {
            let sid = report.snapshot_id;
            empty = empty.action("networth/overview/edit-empty-snap", "Edit snapshot", move |s: &mut App, _: &mut Tx| {
                s.open_update_balances(Some(sid));
            });
        }
        return empty.build(k).key("networth/overview");
    }

    let picked_to = super::table::picked(s).map(|(_, to)| to);
    let is_latest = picked_to.is_none_or(|to| to == report.snapshot_id);
    let mut sections = col().key("networth/overview").w_full().gap(if compact { 5.0 } else { 9.0 });

    // Missing active balances warning first, then archived recorded balance notice.
    if let Some(w) = missing_notice(s, k, report, compact) {
        sections = sections.child(w);
    }
    if let Some(n) = archived_notice(s, k, report, compact) {
        sections = sections.child(n);
    }

    // Earlier-comparison heading when the top chart is comparing two older dates (window 170).
    if !is_latest {
        let info = info_tip(
            k,
            layer,
            "networth/overview/info-definitions",
            "About net worth",
            ABOUT_NET_WORTH,
            s.networth.overview_tip == Some(OverviewTip::Definitions),
            |s: &mut App, open| s.networth.overview_tip = open.then_some(OverviewTip::Definitions),
        );
        let review = buttons::link(
            k,
            "networth/overview/review",
            "Review accounts".into(),
            crate::instant::switching(|s: &mut App, tx: &mut Tx| {
                s.networth.overview_tip = None;
                s.networth.overview_page = Some(OverviewPage::Review);
                tx.scroll_to_instant("networth-review/page", 0.0, 0.0);
            }),
        );
        let head = row()
            .key("networth/overview/asof")
            .w_full()
            .gap(8.0)
            .items_center()
            .flex_wrap()
            .child(
                row()
                    .grow(1.0)
                    .gap(8.0)
                    .items_center()
                    .child(text("Latest snapshot").font(k.ty.ui_medium).color(k.c.text_base).single_line())
                    .child(text(report.date.short()).font(k.ty.ui).color(k.c.text_muted).single_line())
                    .child(info),
            )
            .child(review);
        sections = sections.child(head);
    }

    let debt_line = report.debt_summary(sym);

    let rule = || el().w_full().h(1.0).fill(k.c.border_weak).a11y_hidden();
    let credit = super::credit::band(s, k, layout, report.date);

    let tiers = tier_strip(s, k, layer, report, layout, !is_latest, &debt_line);
    if layout.wide() {
        let left_w = super::summary::column(layout);
        let mut figures = col().w_full().gap(layout.gap());
        if s.data.snapshots.len() == 1 {
            figures = figures.children(summary.take());
        }
        let policy = col().key("networth/overview/policy").gap(6.0)
            .child(text(debt_line).font(k.ty.ui).color(k.c.text_base).wrap())
            .child(text(report.customized_label()).font(k.ty.small).color(k.c.text_muted));
        let left = figures.child(tiers).child(policy)
            .children(credit.map(|band| col().w_full().gap(layout.gap()).child(rule()).child(band)));
        let right = asset_breakdown(s, k, layer, report, layout, compact);
        return sections.gap(layout.gap()).child(layout.columns(left, left_w, right));
    }
    sections = sections.child(tiers);

    // Debt rule + customized count.
    let mut policy_row = row()
        .key("networth/overview/policy")
        .w_full()
        .gap(12.0)
        .items_center()
        .child(text(debt_line).font(k.ty.small).color(k.c.text_base).wrap().grow(1.0).w(0.0).min_w(0.0));
    if !compact {
        policy_row = policy_row.child(text(report.customized_label()).font(k.ty.small).color(k.c.text_muted).single_line());
    }
    sections = sections.child(policy_row);

    sections = sections.child(rule());
    if let Some(band) = credit {
        sections = sections.child(band.py(if compact { 5.0 } else { 6.0 })).child(rule());
    }

    // Asset class breakdown (or empty state when no positive assets).
    sections = sections.child(asset_breakdown(s, k, layer, report, layout, compact));

    sections
}

pub(super) fn missing_notice(s: &App, k: &Kit, report: &OverviewReport, compact: bool) -> Option<El> {
    if report.missing_active.is_empty() {
        return None;
    }
    let msg = if report.missing_active.len() == 1 {
        let name = s.data.account(report.missing_active[0]).map(|a| a.name.as_str()).unwrap_or("An account");
        format!("{name} has no balance on {}. All three figures leave it out.", brief_date(report.date, s.today))
    } else {
        format!("{} accounts have no balance on {}. All three figures leave them out.", report.missing_active.len(), report.date.short())
    };
    let mut strip = row()
        .key("networth/overview/missing-notice")
        .w_full()
        .gap(9.0)
        .items_center()
        .flex_wrap()
        .py(if compact { 4.0 } else { 9.0 })
        .px(12.0)
        .radius(10.0)
        .fill(k.c.warning.bg)
        .border(1.0, k.c.warning.border)
        .role("status")
        .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg).a11y_hidden())
        .child(text(msg).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0).min_w(160.0));
    if !s.read_only() {
        let sid = report.snapshot_id;
        strip = strip.child(
            buttons::section_action("Edit snapshot")
                .press_on_return(true)
                .on_press(move |s: &mut App, _: &mut Tx| s.open_update_balances(Some(sid)))
                .build(k)
                .key("networth/overview/edit-snapshot"),
        );
    }
    Some(strip)
}

fn archived_notice(s: &App, k: &Kit, report: &OverviewReport, compact: bool) -> Option<El> {
    if report.archived_recorded.is_empty() {
        return None;
    }
    let msg = if report.archived_recorded.len() == 1 {
        let name = s.data.account(report.archived_recorded[0]).map(|a| a.name.as_str()).unwrap_or("An account");
        format!("{name} is archived. Its {} balance still counts.", brief_date(report.date, s.today))
    } else {
        format!("{} archived accounts still count on {}.", report.archived_recorded.len(), report.date.short())
    };
    Some(
        row()
            .key("networth/overview/archived-notice")
            .w_full()
            .gap(9.0)
            .items_center()
            .py(if compact { 6.0 } else { 9.0 })
            .px(12.0)
            .radius(10.0)
            .fill(theme::tint(k))
            .border(1.0, k.c.border_weak)
            .role("status")
            .child(icon(&icons::INFO, 15.0).color(k.c.icon_muted).a11y_hidden())
            .child(text(msg).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0)),
    )
}

fn tier_strip(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    report: &OverviewReport,
    layout: crate::ui::Layout,
    include_total: bool,
    debt_line: &str,
) -> El {
    let sym = s.symbol();
    let width = if layout.wide() { super::summary::column(layout) } else { layout.width };
    let stacked = layout.wide() || width < 500.0;
    let compact = layout.width < 760.0;
    let col_w = if stacked { width } else { ((width - 42.0) / 3.0).max(120.0) };
    let fig_size = if compact { 24.0 } else { layout.size(28.0, 44.0) };

    let tile = |tier: Tier, key: &str| {
        let tr = report.tier(tier);
        let neg = tr.net.is_negative_whole();
        let explain = match tier {
            Tier::Liquid => if neg { "Short after debts" } else { "Ready to use or sell now" },
            Tier::Investable => if neg { "Investments less debts" } else { "Adds long-term investments" },
            Tier::Total => "All assets less all debts",
        };
        let membership = report.tier_membership_summary(tier);
        let desc = format!(
            "{} on {}: {}. {explain}. {membership} {debt_line}",
            tier.title(),
            report.date.short(),
            tr.net.format(sym),
        );
        let mut btn = col()
            .key(key.to_owned())
            .gap(if compact { 2.0 } else { layout.size(3.0, 8.0) })
            .radius(10.0)
            .px(6.0)
            .py(if compact { 2.0 } else { 4.0 })
            .hover_fill(k.c.hover)
            .cursor(Cursor::Pointer)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(format!("{}, {}", tier.title(), tr.net.format_whole(sym)))
            .description(desc)
            .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| {
                s.networth.overview_tip = None;
                s.networth.overview_page = Some(OverviewPage::Tier(tier));
                tx.scroll_to_instant("networth-tier/page", 0.0, 0.0);
            }))
            .child(
                row()
                    .gap(5.0)
                    .items_center()
                    .child(text(tier.title()).font(if layout.wide() { theme::SECTION_TITLE } else { k.ty.ui_medium }).color(k.c.text_base).single_line().truncate())
                    .child(icon(&icons::CHEVRON_RIGHT, 13.0).color(k.c.text_faint).a11y_hidden()),
            )
            .child(
                headline(k, tr.net, sym, (col_w - 12.0).max(80.0), fig_size)
                    .color(if neg { theme::loss(k) } else { k.c.text_base }),
            )
            .child(text(explain).font(if layout.wide() { k.ty.ui } else { k.ty.small }).color(k.c.text_muted).single_line().truncate());
        btn = if stacked { btn.w_full() } else { btn.grow(1.0).w(0.0).min_w(0.0) };
        k.focus_ring(btn, 2.0, 2.0)
    };

    let third = if include_total {
        tile(Tier::Total, "networth/overview/total")
    } else {
        let info = info_tip(
            k,
            layer,
            "networth/overview/info-definitions",
            "About net worth",
            ABOUT_NET_WORTH,
            s.networth.overview_tip == Some(OverviewTip::Definitions),
            |s: &mut App, open| s.networth.overview_tip = open.then_some(OverviewTip::Definitions),
        );
        let review = buttons::link(
            k,
            "networth/overview/review",
            "Review accounts".into(),
            crate::instant::switching(|s: &mut App, tx: &mut Tx| {
                s.networth.overview_tip = None;
                s.networth.overview_page = Some(OverviewPage::Review);
                tx.scroll_to_instant("networth-review/page", 0.0, 0.0);
            }),
        );
        if stacked {
            row()
                .key("networth/overview/meta")
                .w_full()
                .gap(8.0)
                .items_center()
                .flex_wrap()
                .py(2.0)
                .child(
                    row()
                        .grow(1.0)
                        .gap(6.0)
                        .items_center()
                        .child(text("Latest snapshot").font(k.ty.ui_medium).color(k.c.text_base).single_line())
                        .child(text(report.date.short()).font(k.ty.ui).color(k.c.text_muted).single_line())
                        .child(info),
                )
                .child(review)
        } else {
            col()
                .key("networth/overview/meta")
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .gap(if compact { 2.0 } else { 4.0 })
                .py(if compact { 2.0 } else { 4.0 })
                .child(
                    row()
                        .gap(6.0)
                        .items_center()
                        .child(text("Latest snapshot").font(k.ty.ui_medium).color(k.c.text_base).single_line())
                        .child(info),
                )
                .child(text(report.date.short()).font(k.ty.ui).color(k.c.text_muted).single_line())
                .child(row().w_full().justify_end().mt(if compact { 2.0 } else { 4.0 }).child(review))
        }
    };

    if stacked {
        let hsep = || el().w_full().h(1.0).fill(k.c.border_weak).a11y_hidden();
        return col()
            .key("networth/overview/tiers")
            .w_full()
            .gap(layout.size(6.0, 27.0))
            .child(tile(Tier::Liquid, "networth/overview/liquid"))
            .child(hsep())
            .child(tile(Tier::Investable, "networth/overview/investable"))
            .child(hsep())
            .child(third);
    }

    let vsep = || el().w(1.0).h(if compact { 48.0 } else { 62.0 }).fill(k.c.border_weak).a11y_hidden();
    row()
        .key("networth/overview/tiers")
        .w_full()
        .gap(14.0)
        .items_center()
        .child(tile(Tier::Liquid, "networth/overview/liquid"))
        .child(vsep())
        .child(tile(Tier::Investable, "networth/overview/investable"))
        .child(vsep())
        .child(third)
}
