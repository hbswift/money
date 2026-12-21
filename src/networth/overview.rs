//! Net worth › Overview tab: liquid, investable and total net worth on the latest snapshot,
//! plus two rings and one shared table comparing all positive assets with liquid assets.

use rune::{Align, Color, Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::{OverviewPage, OverviewTip, Tab};
use crate::app::App;
use crate::model::tiers::{AssetClass, ClassRow, OverviewReport, Tier, format_bps};
use crate::model::{Date, Money};
use crate::ui::graphics::ring;
use crate::ui::info::info_tip;
use crate::ui::theme::{self, book_ink, tabular};
use crate::ui::{EmptyState, MoneyText, buttons, headline, icons, series_color};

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

const ABOUT_CLASSES: &str = "Each column uses its own total. Only positive asset balances get a slice.\nTaxable is the starting label for Investment accounts. You can change the label or split a balance between two classes.\nClasses don\u{2019}t affect taxes, holdings or net worth.";

/// The Overview tab's body (rendered below `summary::block`).
pub fn view(s: &App, k: &Kit, layer: &mut Vec<El>, width: f32) -> El {
    let Some(report) = s.data.net_worth_overview() else { return col() };
    let sym = s.symbol();
    let compact = width < 760.0;

    // A snapshot with no known-account balances at all: never fabricate a zero report.
    if report.recorded_count == 0 {
        let mut empty = EmptyState::new(
            format!("No balances recorded on {}", report.date.short()),
            "Edit this snapshot to record balances for your accounts.",
        )
        .icon(&icons::NET_WORTH);
        if !s.read_only() {
            let sid = report.snapshot_id;
            empty = empty.action("networth/overview/edit-empty-snap", "Edit snapshot\u{2026}", move |s: &mut App, _: &mut Tx| {
                s.open_update_balances(Some(sid));
            });
        }
        return empty.build(k).key("networth/overview");
    }

    let picked_to = super::table::picked(s).map(|(_, to)| to);
    let is_latest = picked_to.is_none_or(|to| to == report.snapshot_id);
    let mut sections = col().key("networth/overview").w_full().gap(if compact { 8.0 } else { 9.0 });

    // Missing active balances warning first, then archived recorded balance notice.
    if let Some(w) = missing_notice(s, k, &report) {
        sections = sections.child(w);
    }
    if let Some(n) = archived_notice(s, k, &report) {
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
            crate::instant::switching(|s: &mut App, _: &mut Tx| {
                s.networth.overview_tip = None;
                s.networth.overview_page = Some(OverviewPage::Review);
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

    // Three-column tier strip.
    sections = sections.child(tier_strip(s, k, layer, &report, width, !is_latest));

    // Debt rule + customized count.
    let debt_line = report.debt_summary(sym);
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

    // Divider rule.
    sections = sections.child(el().w_full().h(1.0).fill(k.c.border_weak).a11y_hidden());

    // Asset class breakdown (or empty state when no positive assets).
    sections = sections.child(asset_breakdown(s, k, layer, &report, width, compact));

    sections
}

pub(super) fn missing_notice(s: &App, k: &Kit, report: &OverviewReport) -> Option<El> {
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
        .py(9.0)
        .px(13.0)
        .radius(10.0)
        .fill(k.c.warning.bg)
        .border(1.0, k.c.warning.border)
        .role("status")
        .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg).a11y_hidden())
        .child(text(msg).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0).min_w(160.0));
    if !s.read_only() {
        let sid = report.snapshot_id;
        strip = strip.child(
            buttons::section_action("Edit snapshot\u{2026}")
                .on_press(move |s: &mut App, _: &mut Tx| s.open_update_balances(Some(sid)))
                .build(k)
                .key("networth/overview/edit-snapshot"),
        );
    }
    Some(strip)
}

fn archived_notice(s: &App, k: &Kit, report: &OverviewReport) -> Option<El> {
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
            .py(9.0)
            .px(13.0)
            .radius(10.0)
            .fill(theme::tint(k))
            .border(1.0, k.c.border_weak)
            .role("status")
            .child(icon(&icons::INFO, 15.0).color(k.c.icon_muted).a11y_hidden())
            .child(text(msg).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0)),
    )
}

fn tier_strip(s: &App, k: &Kit, layer: &mut Vec<El>, report: &OverviewReport, width: f32, include_total: bool) -> El {
    let sym = s.symbol();
    let debt_line = report.debt_summary(sym);
    let col_w = ((width - 42.0) / 3.0).max(120.0);
    let compact = width < 760.0;
    let fig_size = if compact { 24.0 } else { 28.0 };

    let tile = |tier: Tier, key: &str| {
        let tr = report.tier(tier);
        let neg = tr.net.is_negative_whole();
        let explain = match tier {
            Tier::Liquid => if neg { "Short after debts" } else { "Ready to use or sell now" },
            Tier::Investable => if neg { "Investments less debts" } else { "Adds long-term investments" },
            Tier::Total => "All assets less all debts",
        };
        let desc = format!(
            "{} on {}: {}. {explain}. {debt_line}",
            tier.title(),
            report.date.short(),
            tr.net.format(sym),
        );
        let btn = col()
            .key(key.to_owned())
            .grow(1.0)
            .w(0.0)
            .min_w(0.0)
            .gap(3.0)
            .radius(10.0)
            .px(6.0)
            .py(4.0)
            .hover_fill(k.c.hover)
            .cursor(Cursor::Pointer)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(format!("{}, {}", tier.title(), tr.net.format_whole(sym)))
            .description(desc)
            .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| {
                s.networth.overview_tip = None;
                s.networth.overview_page = Some(OverviewPage::Tier(tier));
            }))
            .child(
                row()
                    .gap(5.0)
                    .items_center()
                    .child(text(tier.title()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                    .child(icon(&icons::CHEVRON_RIGHT, 13.0).color(k.c.text_faint).a11y_hidden()),
            )
            .child(
                headline(k, tr.net, sym, col_w - 12.0, fig_size)
                    .color(if neg { theme::loss(k) } else { k.c.text_base }),
            )
            .child(text(explain).font(k.ty.small).color(k.c.text_muted).single_line().truncate());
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
            crate::instant::switching(|s: &mut App, _: &mut Tx| {
                s.networth.overview_tip = None;
                s.networth.overview_page = Some(OverviewPage::Review);
            }),
        );
        col()
            .key("networth/overview/meta")
            .grow(1.0)
            .w(0.0)
            .min_w(0.0)
            .gap(4.0)
            .py(4.0)
            .child(
                row()
                    .gap(6.0)
                    .items_center()
                    .child(text("Latest snapshot").font(k.ty.ui_medium).color(k.c.text_base).single_line())
                    .child(info),
            )
            .child(text(report.date.short()).font(k.ty.ui).color(k.c.text_muted).single_line())
            .child(row().w_full().justify_end().mt(4.0).child(review))
    };

    let vsep = || el().w(1.0).h(if compact { 52.0 } else { 62.0 }).fill(k.c.border_weak).a11y_hidden();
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

fn asset_breakdown(s: &App, k: &Kit, layer: &mut Vec<El>, report: &OverviewReport, width: f32, compact: bool) -> El {
    let sym = s.symbol();
    let all_pos = report.tier(Tier::Total).positive_assets;
    let liq_pos = report.tier(Tier::Liquid).positive_assets;

    if !all_pos.is_positive() {
        return no_positive_assets_empty(s, k, report);
    }

    let has_split_or_overdraft = !report.overdrawn_assets.is_empty() || !report.active_splits.is_empty();
    let heading_title = if has_split_or_overdraft { "Assets before debts" } else { "Assets by class" };
    let info = info_tip(
        k,
        layer,
        "networth/overview/info-classes",
        "About asset classes",
        ABOUT_CLASSES,
        s.networth.overview_tip == Some(OverviewTip::Classes),
        |s: &mut App, open| s.networth.overview_tip = open.then_some(OverviewTip::Classes),
    );
    let trail_note = breakdown_note(report, sym, compact);
    let head = row()
        .key("networth/overview/classes-head")
        .w_full()
        .gap(9.0)
        .items_center()
        .flex_wrap()
        .child(
            row()
                .gap(7.0)
                .items_center()
                .child(text(heading_title).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").single_line())
                .child(info),
        )
        .child(el().grow(1.0))
        .child(text(trail_note).font(k.ty.small).color(k.c.text_muted).wrap());

    // Decide wide (flanked rings + table) vs compact (rings above table).
    let huge_val = all_pos.abs() >= Money::from_cents(1_000_000_000_000);
    let stacked = compact || (huge_val && width < 880.0);

    let body = if stacked {
        let rings = row()
            .key("networth/overview/compact-rings")
            .w_full()
            .gap(16.0)
            .items_center()
            .child(compact_ring_card(s, k, report, false).grow(1.0).w(0.0))
            .child(compact_ring_card(s, k, report, true).grow(1.0).w(0.0));
        let first_class_key = report.classes.first().map(|c| format!("networth/overview/class-{}", c.class.id()));
        let jump = row()
            .key("networth/overview/amounts-and-shares")
            .gap(5.0)
            .items_center()
            .px(8.0)
            .py(4.0)
            .radius(8.0)
            .hover_fill(k.c.hover)
            .cursor(Cursor::Pointer)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label("Amounts and shares")
            .on_press(move |_: &mut App, tx: &mut Tx| {
                tx.scroll_center_in_instant("networth/page", "networth/overview/classes-table");
                if let Some(fk) = &first_class_key {
                    tx.focus(fk.clone(), true);
                }
            })
            .child(text("Amounts and shares").font(k.ty.ui_medium).color(k.c.text_accent).single_line())
            .child(icon(&icons::CHEVRON_DOWN, 12.0).color(k.c.text_accent).a11y_hidden());
        col()
            .w_full()
            .gap(8.0)
            .child(rings)
            .child(row().w_full().justify_center().child(k.focus_ring(jump, 2.0, 2.0)))
            .child(classes_table(s, k, report, true))
    } else {
        let all_ring = wide_ring(s, k, report, false);
        let liq_ring = if liq_pos.is_positive() {
            wide_ring(s, k, report, true)
        } else {
            no_liquid_box(k, 192.0)
        };
        row()
            .key("networth/overview/comparison")
            .w_full()
            .gap(24.0)
            .items_center()
            .child(all_ring)
            .child(classes_table(s, k, report, false).grow(1.0).w(0.0))
            .child(liq_ring)
    };

    col().key("networth/overview/breakdown").w_full().gap(8.0).child(head).child(body)
}

fn breakdown_note(report: &OverviewReport, sym: &str, compact: bool) -> String {
    if !report.overdrawn_assets.is_empty() {
        let sum: Money = report.overdrawn_assets.iter().map(|(_, _, m, _)| m.abs()).sum();
        if compact {
            return format!("Positive balances only \u{b7} {} overdraft excluded", sum.format(sym));
        }
        if report.overdrawn_assets.len() == 1 {
            return format!("{} is {} below zero. It reduces net worth and has no slice.", report.overdrawn_assets[0].1, sum.format(sym));
        }
        return format!("{} accounts are {} below zero. They reduce net worth and have no slice.", report.overdrawn_assets.len(), sum.format(sym));
    }
    match report.active_splits.as_slice() {
        [] => "Before debts".to_owned(),
        [(_, name, primary, sp)] => {
            if compact {
                format!("{name} \u{b7} fixed {}/{} split", crate::model::tiers::format_bps_plain(sp.primary_bps()), crate::model::tiers::format_bps_plain(sp.share_bps))
            } else {
                format!(
                    "{name} uses a fixed split of {} {} and {} {}.",
                    format_bps(sp.primary_bps()),
                    primary.label(),
                    format_bps(sp.share_bps),
                    sp.second_class.label()
                )
            }
        }
        many => format!("{} accounts use fixed splits. Review accounts to change them.", many.len()),
    }
}

fn ring_slices(s: &App, k: &Kit, report: &OverviewReport, liquid: bool) -> (Vec<(f64, Color)>, Vec<String>, Option<&'static str>) {
    let total = if liquid { report.tier(Tier::Liquid).positive_assets } else { report.tier(Tier::Total).positive_assets };
    let total_f = total.cents() as f64;
    let active: Vec<&ClassRow> = report.classes.iter().filter(|r| if liquid { r.liquid.is_some() } else { true }).collect();
    let single_only = if active.len() == 1 && report.classes.len() > 1 { Some(active[0].class.label()) } else { None };
    let mut parts = Vec::with_capacity(active.len());
    let mut desc = Vec::with_capacity(active.len());
    let sym = s.symbol();
    for r in &active {
        let amt = if liquid { r.liquid.unwrap_or(Money::ZERO) } else { r.all };
        let share = if liquid { r.liquid_share.as_deref().unwrap_or("\u{2014}") } else { r.all_share.as_str() };
        let color = if active.len() == 1 { book_ink(k, s.book_color()) } else { class_color(s, k, report, r.class) };
        if total_f > 0.0 && amt.is_positive() {
            parts.push((amt.cents() as f64 / total_f, color));
            desc.push(format!("{}, {}, {share}", r.class.label(), amt.format(sym)));
        }
    }
    (parts, desc, single_only)
}

fn wide_ring(s: &App, k: &Kit, report: &OverviewReport, liquid: bool) -> El {
    let sym = s.symbol();
    let total = if liquid { report.tier(Tier::Liquid).positive_assets } else { report.tier(Tier::Total).positive_assets };
    let (parts, desc, single_only) = ring_slices(s, k, report, liquid);
    let title = if liquid { "Liquid assets" } else { "All assets" };
    let a11y_title = match single_only {
        Some(only) => format!("{title} \u{b7} {only} only, {}", total.format(sym)),
        None => format!("{title}, {}", total.format(sym)),
    };
    let size = 192.0;
    let mut center = col()
        .center()
        .max_w(134.0)
        .child(headline(k, total, sym, 134.0, 22.0).color(k.c.text_base))
        .child(text(title).font(k.ty.small).color(k.c.text_muted).mt(2.0).single_line());
    if let Some(only) = single_only {
        center = center.child(text(format!("{only} only")).font(k.ty.small).color(k.c.text_muted).single_line());
    }
    col()
        .key(if liquid { "networth/overview/ring-liquid" } else { "networth/overview/ring-all" })
        .w(size)
        .h(size)
        .center()
        .role("img")
        .label(a11y_title)
        .description(desc.join("; "))
        .children((!parts.is_empty()).then(|| ring(&parts, size, 22.0).absolute(0.0, 0.0)))
        .child(center)
}

fn compact_ring_card(s: &App, k: &Kit, report: &OverviewReport, liquid: bool) -> El {
    let sym = s.symbol();
    let total = if liquid { report.tier(Tier::Liquid).positive_assets } else { report.tier(Tier::Total).positive_assets };
    if liquid && !total.is_positive() {
        return col()
            .key("networth/overview/ring-liquid-empty")
            .min_h(76.0)
            .px(12.0)
            .py(10.0)
            .center()
            .radius(k.radius.md)
            .fill(theme::tint(k))
            .gap(3.0)
            .child(text("No liquid assets").font(k.ty.ui_medium).color(k.c.text_base))
            .child(text("Review accounts to see what counts.").font(k.ty.small).color(k.c.text_muted).wrap());
    }
    let (parts, desc, single_only) = ring_slices(s, k, report, liquid);
    let title = match (liquid, single_only) {
        (true, Some(only)) => format!("Liquid assets \u{b7} {only} only"),
        (true, None) => "Liquid assets".to_owned(),
        (false, _) => "All assets".to_owned(),
    };
    let size = 76.0;
    row()
        .key(if liquid { "networth/overview/ring-liquid" } else { "networth/overview/ring-all" })
        .gap(14.0)
        .items_center()
        .role("img")
        .label(format!("{title}, {}", total.format(sym)))
        .description(desc.join("; "))
        .child(el().size(size, size).children((!parts.is_empty()).then(|| ring(&parts, size, 10.0).absolute(0.0, 0.0))))
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(title).font(k.ty.small).color(k.c.text_muted).single_line().truncate())
                .child(MoneyText::new(total, sym).compact_if_huge().align_start().style(theme::body(18.0, 640.0, 23.0)).build(k).help(total.format(sym))),
        )
}

fn no_liquid_box(k: &Kit, size: f32) -> El {
    col()
        .key("networth/overview/ring-liquid-empty")
        .w(size)
        .min_h(size)
        .px(16.0)
        .py(16.0)
        .center()
        .radius(k.radius.md)
        .fill(theme::tint(k))
        .gap(6.0)
        .child(text("No liquid assets").font(k.ty.ui_medium).color(k.c.text_base).align(Align::Center))
        .child(text("Review accounts to see what counts.").font(k.ty.small).color(k.c.text_muted).align(Align::Center).wrap())
}

fn classes_table(s: &App, k: &Kit, report: &OverviewReport, compact: bool) -> El {
    let sym = s.symbol();
    let small = |t: &str, end: bool| {
        let e = text(t.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line();
        if end { e.align(Align::End) } else { e }
    };
    let mut table = col().key("networth/overview/classes-table").w_full().role("table").label("Assets by class");
    if compact {
        let header = row()
            .w_full()
            .h(26.0)
            .gap(8.0)
            .px(6.0)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(small("Asset class", false).grow(1.4).w(0.0))
            .child(small("All assets", true).grow(1.0).w(0.0))
            .child(small("Share", true).w(50.0))
            .child(small("Liquid assets", true).grow(1.0).w(0.0))
            .child(small("Share", true).w(50.0))
            .child(el().w(12.0));
        table = table.child(header);
        for r in &report.classes {
            let dot = el().size(9.0, 9.0).radius(4.5).fill(class_color(s, k, report, r.class)).a11y_hidden();
            let class = r.class;
            let liq_amt = match r.liquid {
                Some(m) => MoneyText::new(m, sym).compact_if_huge().style(k.ty.ui).build(k).help(m.format(sym)),
                None => text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End),
            };
            let liq_sh = text(r.liquid_share.as_deref().unwrap_or("\u{2014}").to_owned())
                .font(tabular(k.ty.small))
                .color(if r.liquid.is_some() { k.c.text_muted } else { k.c.text_faint })
                .align(Align::End)
                .w(50.0)
                .single_line();
            let row_label = format!(
                "{}, All assets {} ({}), Liquid assets {}",
                class.label(),
                r.all.format(sym),
                r.all_share,
                r.liquid.map_or_else(|| "none".to_owned(), |m| format!("{} ({})", m.format(sym), r.liquid_share.as_deref().unwrap_or("")))
            );
            let btn = row()
                .key(format!("networth/overview/class-{}", class.id()))
                .w_full()
                .h(36.0)
                .gap(8.0)
                .px(6.0)
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
                .hover_fill(k.c.hover)
                .cursor(Cursor::Pointer)
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(row_label)
                .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| {
                    s.networth.overview_tip = None;
                    s.networth.overview_page = Some(OverviewPage::Class(class));
                }))
                .child(row().grow(1.4).w(0.0).min_w(0.0).gap(8.0).items_center().child(dot).child(text(class.label()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate()))
                .child(MoneyText::new(r.all, sym).compact_if_huge().style(k.ty.ui).build(k).grow(1.0).w(0.0).help(r.all.format(sym)))
                .child(text(r.all_share.clone()).font(tabular(k.ty.small)).color(k.c.text_muted).align(Align::End).w(50.0).single_line())
                .child(liq_amt.grow(1.0).w(0.0))
                .child(liq_sh)
                .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted).a11y_hidden());
            table = table.child(k.focus_ring(btn, 2.0, 1.0));
        }
        return table;
    }

    // Wide table: Asset class | All assets (amount + share) | Liquid assets (amount + share) | ›
    let header = row()
        .w_full()
        .h(26.0)
        .gap(10.0)
        .px(7.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(small("Asset class", false).grow(1.45).w(0.0))
        .child(small("All assets", true).grow(1.0).w(0.0))
        .child(small("Liquid assets", true).grow(1.0).w(0.0))
        .child(el().w(12.0));
    table = table.child(header);
    for r in &report.classes {
        let dot = el().size(9.0, 9.0).radius(4.5).fill(class_color(s, k, report, r.class)).a11y_hidden();
        let class = r.class;
        let pair = |amt: Money, share: &str| {
            col()
                .grow(1.0)
                .w(0.0)
                .items_end()
                .gap(1.0)
                .child(MoneyText::new(amt, sym).compact_if_huge().style(k.ty.ui).build(k).help(amt.format(sym)))
                .child(text(share.to_owned()).font(tabular(k.ty.small)).color(k.c.text_muted).single_line())
        };
        let liq_cell = match (r.liquid, r.liquid_share.as_deref()) {
            (Some(m), Some(sh)) => pair(m, sh),
            _ => row().grow(1.0).w(0.0).justify_end().child(text("\u{2014}").font(k.ty.ui).color(k.c.text_faint)),
        };
        let row_label = format!(
            "{}, All assets {} ({}), Liquid assets {}",
            class.label(),
            r.all.format(sym),
            r.all_share,
            r.liquid.map_or_else(|| "none".to_owned(), |m| format!("{} ({})", m.format(sym), r.liquid_share.as_deref().unwrap_or("")))
        );
        let btn = row()
            .key(format!("networth/overview/class-{}", class.id()))
            .w_full()
            .h(38.0)
            .gap(10.0)
            .px(7.0)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .hover_fill(k.c.hover)
            .cursor(Cursor::Pointer)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(row_label)
            .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| {
                s.networth.overview_tip = None;
                s.networth.overview_page = Some(OverviewPage::Class(class));
            }))
            .child(row().grow(1.45).w(0.0).min_w(0.0).gap(9.0).items_center().child(dot).child(text(class.label()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate()))
            .child(pair(r.all, &r.all_share))
            .child(liq_cell)
            .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted).a11y_hidden());
        table = table.child(k.focus_ring(btn, 2.0, 1.0));
    }

    // Sum row ("Before debts") in wide layout only.
    let all_pos = report.tier(Tier::Total).positive_assets;
    let liq_pos = report.tier(Tier::Liquid).positive_assets;
    let sum_row = row()
        .key("networth/overview/classes-total")
        .w_full()
        .h(30.0)
        .gap(10.0)
        .px(7.0)
        .mt(2.0)
        .radius(8.0)
        .fill(theme::tint(k))
        .items_center()
        .child(text("Before debts").font(k.ty.ui_medium).color(k.c.text_base).grow(1.45).w(0.0))
        .child(MoneyText::new(all_pos, sym).compact_if_huge().style(k.ty.ui_medium).build(k).grow(1.0).w(0.0).help(all_pos.format(sym)))
        .child(MoneyText::new(liq_pos, sym).compact_if_huge().style(k.ty.ui_medium).build(k).grow(1.0).w(0.0).help(liq_pos.format(sym)))
        .child(el().w(12.0));
    table.child(sum_row)
}

fn no_positive_assets_empty(s: &App, k: &Kit, report: &OverviewReport) -> El {
    let has_active_assets = s.data.active_accounts().any(|a| !a.is_liability());
    let has_archived_assets = s.data.accounts.iter().any(|a| a.archived && !a.is_liability());
    let only_debts = report.tier(Tier::Total).asset_entries.is_empty();
    let msg = if only_debts {
        "Debts still count above. Record a positive asset balance to see its share."
    } else {
        "Record a balance above zero to see the asset breakdown."
    };
    let mut empty = EmptyState::new("No positive asset balances", msg).icon(&icons::NET_WORTH);
    if !s.read_only() {
        if has_active_assets && !only_debts {
            empty = empty.action("networth/overview/empty-update", "Update balances\u{2026}", |s: &mut App, _: &mut Tx| {
                s.open_update_balances(None);
            });
        } else {
            empty = empty.action_icon(&icons::PLUS).action("networth/overview/empty-add", "Add account\u{2026}", |s: &mut App, _: &mut Tx| {
                s.open_add_account();
            });
        }
    }
    let mut out = col().key("networth/overview/empty-assets").w_full().gap(10.0).child(empty.build(k));
    if !has_active_assets && has_archived_assets && !s.read_only() {
        out = out.child(
            row().w_full().justify_center().child(
                buttons::link(
                    k,
                    "networth/overview/restore-accounts",
                    "View archived accounts".into(),
                    crate::instant::switching(|s: &mut App, _: &mut Tx| {
                        s.networth.tab = Tab::Accounts;
                        s.networth.show_archived = true;
                    }),
                ),
            ),
        );
    }
    out
}
