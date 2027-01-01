//! Asset-class breakdown section (two rings + shared table + empty state) for Net worth › Overview.

use rune::{Align, Color, Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::overview::class_color;
use super::{OverviewPage, OverviewTip, Tab};
use crate::app::App;
use crate::model::Money;
use crate::model::tiers::{ClassRow, OverviewReport, Tier, format_bps, format_bps_plain};
use crate::ui::graphics::ring;
use crate::ui::info::info_tip;
use crate::ui::theme::{self, book_ink, tabular};
use crate::ui::{EmptyState, MoneyText, buttons, headline, icons};

const ABOUT_CLASSES: &str = "Each column uses its own total. Only positive asset balances get a slice.\nTaxable is the starting label for Investment accounts. You can change the label or split a balance between two classes.\nClasses don\u{2019}t affect taxes, holdings or net worth.";

pub(super) fn asset_breakdown(s: &App, k: &Kit, layer: &mut Vec<El>, report: &OverviewReport, layout: crate::ui::Layout, compact: bool) -> El {
    let width = layout.width;
    let sym = s.money_fmt();
    let all_pos = report.tier(Tier::Total).positive_assets;
    let liq_pos = report.tier(Tier::Liquid).positive_assets;

    if !all_pos.is_positive() {
        return no_positive_assets_empty(s, k, report);
    }

    let has_split_or_overdraft = (!sym.is_hidden() && !report.overdrawn_assets.is_empty()) || !report.active_splits.is_empty();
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
    let mut head = row()
        .key("networth/overview/classes-head")
        .w_full()
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .child(
            row()
                .gap(8.0)
                .items_center()
                .child(text(heading_title).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").single_line())
                .child(info),
        )
        .child(el().grow(1.0))
        .children(has_split_or_overdraft.then(|| text(breakdown_note(report, sym, compact)).font(k.ty.small).color(k.c.text_muted).wrap()));

    if layout.wide() {
        let pad = layout.gap();
        let table_w = width - super::summary::column(layout) - 3.0 * pad;
        // With one asset class both rings are the same unbroken circle: enough to say so, not
        // the card's main picture.
        let size = if report.classes.len() == 1 {
            layout.size(176.0, 208.0)
        } else {
            layout.size(224.0, if s.data.snapshots.len() == 1 { 410.0 } else { 325.0 })
        }.min(table_w * 0.41);
        let liquid = if sym.is_hidden() || liq_pos.is_positive() { wide_ring(s, k, report, true, size) } else { no_liquid_box(k, size) };
        let rings = row().key("networth/overview/comparison").w_full().items_center()
            .child(col().grow(1.0).w(0.0).items_center().child(wide_ring(s, k, report, false, size)))
            .child(col().grow(1.0).w(0.0).items_center().child(liquid));
        return crate::ui::card(k).key("networth/overview/breakdown").padding(pad).gap(pad)
            .child(head).child(rings)
            .child(classes_table(s, k, report, table_w, false, layout.size(0.0, 16.0)));
    }

    // Measure widest formatted amount to decide wide (flanked rings + table) vs stacked layout.
    let widest_amt = report
        .classes
        .iter()
        .map(|r| {
            let t = if r.all.abs() >= Money::from_cents(1_000_000_000_000) {
                r.all.format_compact(sym)
            } else {
                r.all.format(sym)
            };
            rune::text::measure(&t, &[], tabular(k.ty.ui), None).0
        })
        .fold(0.0f32, f32::max);
    let wide_table_w = (width - 432.0).max(0.0);
    let wide_amt_col = ((wide_table_w - 52.0) / 3.45).max(0.0);
    let stacked = compact || (!sym.is_hidden() && all_pos.abs() >= Money::from_units(100_000_000)) || widest_amt + 12.0 > wide_amt_col;

    let body = if stacked {
        if !has_split_or_overdraft {
            head = head.child(text("Before debts").font(k.ty.small).color(k.c.text_muted));
        }
        let narrow_rings = width < 480.0;
        let rings = if narrow_rings {
            col()
                .key("networth/overview/compact-rings")
                .w_full()
                .gap(8.0)
                .child(compact_ring_card(s, k, report, false, width))
                .child(compact_ring_card(s, k, report, true, width))
        } else {
            let half = (width - 16.0) * 0.5;
            row()
                .key("networth/overview/compact-rings")
                .w_full()
                .gap(16.0)
                .items_center()
                .child(compact_ring_card(s, k, report, false, half).grow(1.0).w(0.0))
                .child(compact_ring_card(s, k, report, true, half).grow(1.0).w(0.0))
        };
        let first_class_key = report.classes.first().map(|c| format!("networth/overview/class-{}", c.class.id()));
        let jump = row()
            .key("networth/overview/amounts-and-shares")
            .gap(4.0)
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
            .gap(if compact { 4.0 } else { 8.0 })
            .child(rings)
            .child(row().w_full().justify_center().child(k.focus_ring(jump, 2.0, 2.0)))
            .child(classes_table(s, k, report, width, true, 0.0))
    } else {
        let all_ring = wide_ring(s, k, report, false, 192.0);
        let liq_ring = if sym.is_hidden() || liq_pos.is_positive() {
            wide_ring(s, k, report, true, 192.0)
        } else {
            no_liquid_box(k, 192.0)
        };
        row()
            .key("networth/overview/comparison")
            .w_full()
            .gap(24.0)
            .items_center()
            .child(all_ring)
            .child(classes_table(s, k, report, wide_table_w, false, 0.0).grow(1.0).w(0.0))
            .child(liq_ring)
    };

    col().key("networth/overview/breakdown").w_full().gap(if compact { 4.0 } else { 8.0 }).child(head).child(body)
}

fn breakdown_note(report: &OverviewReport, sym: crate::model::MoneyFmt<'_>, compact: bool) -> String {
    let mut parts = Vec::new();
    if !sym.is_hidden() && !report.overdrawn_assets.is_empty() {
        let n = report.overdrawn_assets.len();
        let sum: Money = report.overdrawn_assets.iter().map(|(_, _, m, _)| m.abs()).sum();
        if compact {
            if n == 1 {
                parts.push(format!("Positive balances only \u{b7} {} overdraft excluded", sum.format(sym)));
            } else {
                parts.push(format!("Positive balances only \u{b7} {n} overdrafts ({}) excluded", sum.format(sym)));
            }
        } else if n == 1 {
            parts.push(format!("{} is {} below zero. It reduces net worth and has no slice.", report.overdrawn_assets[0].1, sum.format(sym)));
        } else {
            parts.push(format!("{n} accounts are {} below zero. They reduce net worth and have no slice.", sum.format(sym)));
        }
    }
    match report.active_splits.as_slice() {
        [] => {}
        [(_, name, primary, sp)] => {
            if compact {
                parts.push(format!("{name} \u{b7} fixed {}/{} split", format_bps_plain(sp.primary_bps()), format_bps_plain(sp.share_bps)));
            } else {
                parts.push(format!(
                    "{name} uses a fixed split of {} {} and {} {}.",
                    format_bps(sp.primary_bps()),
                    primary.label(),
                    format_bps(sp.share_bps),
                    sp.second_class.label()
                ));
            }
        }
        many => {
            if compact {
                parts.push(format!("{} accounts use fixed splits", many.len()));
            } else {
                parts.push(format!("{} accounts use fixed splits. Review accounts to change them.", many.len()));
            }
        }
    }
    parts.join(if compact { " \u{b7} " } else { " " })
}

fn ring_slices(s: &App, k: &Kit, report: &OverviewReport, liquid: bool) -> (Vec<(f64, Color)>, Vec<String>, Option<&'static str>) {
    let total = if liquid { report.tier(Tier::Liquid).positive_assets } else { report.tier(Tier::Total).positive_assets };
    let total_f = total.cents() as f64;
    let active: Vec<&ClassRow> = report.classes.iter().filter(|r| if liquid { r.liquid.is_some() } else { true }).collect();
    let single_only = if active.len() == 1 && report.classes.len() > 1 { Some(active[0].class.label()) } else { None };
    let mut parts = Vec::with_capacity(active.len());
    let mut desc = Vec::with_capacity(active.len());
    let sym = s.money_fmt();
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

fn wide_ring(s: &App, k: &Kit, report: &OverviewReport, liquid: bool, size: f32) -> El {
    let sym = s.money_fmt();
    let title = if liquid { "Liquid assets" } else { "All assets" };
    if sym.is_hidden() { return crate::ui::privacy::chart_hidden_sized(k, if liquid { "networth/overview/ring-liquid" } else { "networth/overview/ring-all" }, title, size, size); }
    let total = if liquid { report.tier(Tier::Liquid).positive_assets } else { report.tier(Tier::Total).positive_assets };
    let (parts, desc, single_only) = ring_slices(s, k, report, liquid);
    let a11y_title = match single_only {
        Some(only) => format!("{title} \u{b7} {only} only, {}", total.format(sym)),
        None => format!("{title}, {}", total.format(sym)),
    };
    let inside = (size * 0.7).floor();
    let mut center = col()
        .center()
        .max_w(inside)
        .child(headline(k, total, sym, inside, (size * 0.115).round()).color(k.c.text_base))
        .child(text(title).font(k.ty.small).color(k.c.text_muted).mt(4.0).single_line());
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
        .children((!parts.is_empty()).then(|| ring(&parts, size, (size * 0.115).round()).absolute(0.0, 0.0)))
        .child(center)
}

fn compact_ring_card(s: &App, k: &Kit, report: &OverviewReport, liquid: bool, card_w: f32) -> El {
    let sym = s.money_fmt();
    if sym.is_hidden() { return crate::ui::privacy::chart_hidden(k, if liquid { "networth/overview/ring-liquid" } else { "networth/overview/ring-all" }, if liquid { "Liquid assets" } else { "All assets" }, 60.0); }
    let total = if liquid { report.tier(Tier::Liquid).positive_assets } else { report.tier(Tier::Total).positive_assets };
    if liquid && !total.is_positive() {
        return col()
            .key("networth/overview/ring-liquid-empty")
            .min_h(60.0)
            .px(12.0)
            .py(4.0)
            .center()
            .radius(k.radius.md)
            .fill(theme::tint(k))
            .gap(4.0)
            .child(text("No liquid assets").font(k.ty.ui_medium).color(k.c.text_base))
            .child(text("Review accounts to see what counts.").font(k.ty.small).color(k.c.text_muted).wrap());
    }
    let (parts, desc, single_only) = ring_slices(s, k, report, liquid);
    let title = match (liquid, single_only) {
        (true, Some(only)) => format!("Liquid assets \u{b7} {only} only"),
        (true, None) => "Liquid assets".to_owned(),
        (false, _) => "All assets".to_owned(),
    };
    let size = 60.0;
    let amt_w = (card_w - size - 12.0).max(96.0);
    row()
        .key(if liquid { "networth/overview/ring-liquid" } else { "networth/overview/ring-all" })
        .gap(12.0)
        .items_center()
        .role("img")
        .label(format!("{title}, {}", total.format(sym)))
        .description(desc.join("; "))
        .child(el().size(size, size).children((!parts.is_empty()).then(|| ring(&parts, size, 8.5).absolute(0.0, 0.0))))
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .gap(4.0)
                .child(text(title).font(k.ty.small).color(k.c.text_muted).single_line().truncate())
                .child(MoneyText::new(total, sym).compact_if_huge().align_start().style(theme::SECTION_TITLE).column(k, amt_w).help(total.format(sym))),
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
        .gap(4.0)
        .child(text("No liquid assets").font(k.ty.ui_medium).color(k.c.text_base).align(Align::Center))
        .child(text("Review accounts to see what counts.").font(k.ty.small).color(k.c.text_muted).align(Align::Center).wrap())
}

fn classes_table(s: &App, k: &Kit, report: &OverviewReport, table_w: f32, stacked: bool, extra: f32) -> El {
    let sym = s.money_fmt();
    let small = |t: &str, end: bool| {
        let e = text(t.to_owned()).font(k.ty.small_medium).color(k.c.text_muted).single_line();
        if end { e.align(Align::End) } else { e }
    };
    let mut table = col().key("networth/overview/classes-table").w_full().role("table").label("Assets by class");
    // Stacked with enough width (>= 500pt) uses the 5-column layout; below 500pt (Largest text size)
    // or in wide flanked layout, stack amount + share per column so Asset class never collapses.
    let five_col = stacked && table_w >= 500.0;
    if five_col {
        let amt_w = ((table_w - 160.0) * 0.30).clamp(100.0, 168.0);
        let header = row()
            .w_full()
            .h(28.0)
            .gap(8.0)
            .px(4.0)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(small("Asset class", false).grow(1.0).w(0.0))
            .child(small("All assets", true).w(amt_w))
            .child(small("Share", true).w(50.0))
            .child(small("Liquid assets", true).w(amt_w))
            .child(small("Share", true).w(50.0))
            .child(el().w(12.0));
        table = table.child(header);
        for (i, r) in report.classes.iter().enumerate() {
            let dot = el().size(8.0, 8.0).radius(4.0).fill(class_color(s, k, report, r.class)).a11y_hidden();
            let class = r.class;
            let liq_amt = match r.liquid {
                Some(m) => MoneyText::new(m, sym).compact_if_huge().style(k.ty.ui).column(k, amt_w).help(m.format(sym)),
                None => text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w(amt_w),
            };
            let all_sh = sym.mask_text(&r.all_share);
            let liq_sh_str = r.liquid_share.as_deref().map_or_else(|| "\u{2014}".to_owned(), |sh| sym.mask_text(sh));
            let liq_sh = text(liq_sh_str.clone())
                .font(tabular(k.ty.small))
                .color(if r.liquid.is_some() { k.c.text_muted } else { k.c.text_faint })
                .align(Align::End)
                .w(50.0)
                .single_line();
            let row_label = format!(
                "{}, All assets {} ({all_sh}), Liquid assets {}",
                class.label(),
                r.all.format(sym),
                r.liquid.map_or_else(|| "none".to_owned(), |m| format!("{} ({liq_sh_str})", m.format(sym)))
            );
            let btn = row()
                .key(format!("networth/overview/class-{}", class.id()))
                .w_full()
                .h(36.0)
                .gap(8.0)
                .px(4.0)
                .items_center()
                .hover_fill(k.c.hover)
                .cursor(Cursor::Pointer)
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(row_label)
                .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| {
                    s.networth.overview_tip = None;
                    s.networth.overview_page = Some(OverviewPage::Class(class));
                    tx.scroll_to_instant("networth-class/page", 0.0, 0.0);
                }))
                .child(row().grow(1.0).w(0.0).min_w(0.0).gap(8.0).items_center().child(dot).child(text(class.label()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate()))
                .child(MoneyText::new(r.all, sym).compact_if_huge().style(k.ty.ui).column(k, amt_w).help(r.all.format(sym)))
                .child(text(all_sh).font(tabular(k.ty.small)).color(k.c.text_muted).align(Align::End).w(50.0).single_line())
                .child(liq_amt)
                .child(liq_sh)
                .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted).a11y_hidden());
            table = table.child(theme::row_rule(k, k.focus_ring(btn, 2.0, 1.0), i + 1 == report.classes.len()));
        }
        return table;
    }

    // Two-line amount+share columns: wide flanked table OR ultra-narrow (<500pt) stacked table.
    let amt_w = if stacked {
        ((table_w - 44.0) * 0.28).clamp(84.0, 124.0)
    } else {
        ((table_w - 52.0) / 3.45).clamp(108.0, 156.0 + 9.0 * extra)
    };
    let header = row()
        .w_full()
        .h(28.0)
        .gap(8.0)
        .px(if stacked { 4.0 } else { 8.0 })
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(small("Asset class", false).grow(1.0).w(0.0))
        .child(small("All assets", true).w(amt_w))
        .child(small("Liquid assets", true).w(amt_w))
        .child(el().w(12.0));
    table = table.child(header);
    for (i, r) in report.classes.iter().enumerate() {
        let dot = el().size(8.0, 8.0).radius(4.0).fill(class_color(s, k, report, r.class)).a11y_hidden();
        let class = r.class;
        let pair = |amt: Money, share: &str| {
            col()
                .w(amt_w)
                .items_end()
                .child(MoneyText::new(amt, sym).compact_if_huge().style(k.ty.ui).column(k, amt_w).help(amt.format(sym)))
                .child(text(sym.mask_text(share)).font(tabular(k.ty.small)).color(k.c.text_muted).single_line())
        };
        let liq_cell = match (r.liquid, r.liquid_share.as_deref()) {
            (Some(m), Some(sh)) => pair(m, sh),
            _ => row().w(amt_w).justify_end().child(text("\u{2014}").font(k.ty.ui).color(k.c.text_faint)),
        };
        let row_label = format!(
            "{}, All assets {} ({}), Liquid assets {}",
            class.label(),
            r.all.format(sym),
            sym.mask_text(&r.all_share),
            r.liquid.map_or_else(|| "none".to_owned(), |m| format!("{} ({})", m.format(sym), sym.mask_text(r.liquid_share.as_deref().unwrap_or(""))))
        );
        let btn = row()
            .key(format!("networth/overview/class-{}", class.id()))
            .w_full()
            .h(40.0 + extra)
            .gap(8.0)
            .px(if stacked { 4.0 } else { 8.0 })
            .items_center()
            .hover_fill(k.c.hover)
            .cursor(Cursor::Pointer)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(row_label)
            .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| {
                s.networth.overview_tip = None;
                s.networth.overview_page = Some(OverviewPage::Class(class));
                tx.scroll_to_instant("networth-class/page", 0.0, 0.0);
            }))
            .child(row().grow(1.0).w(0.0).min_w(0.0).gap(8.0).items_center().child(dot).child(text(class.label()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate()))
            .child(pair(r.all, &r.all_share))
            .child(liq_cell)
            .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted).a11y_hidden());
        table = table.child(theme::row_rule(k, k.focus_ring(btn, 2.0, 1.0), i + 1 == report.classes.len()));
    }

    if !stacked {
        // Sum row ("Before debts") in wide layout only.
        let all_pos = report.tier(Tier::Total).positive_assets;
        let liq_pos = report.tier(Tier::Liquid).positive_assets;
        let sum_row = row()
            .key("networth/overview/classes-total")
            .w_full()
            .h(32.0 + extra)
            .gap(8.0)
            .px(8.0)
            .radius(8.0)
            .fill(theme::tint(k))
            .items_center()
            .child(text("Before debts").font(k.ty.ui_medium).color(k.c.text_base).grow(1.0).w(0.0))
            .child(MoneyText::new(all_pos, sym).compact_if_huge().style(k.ty.ui_medium).column(k, amt_w).help(all_pos.format(sym)))
            .child(MoneyText::new(liq_pos, sym).compact_if_huge().style(k.ty.ui_medium).column(k, amt_w).help(liq_pos.format(sym)))
            .child(el().w(12.0));
        table = table.child(sum_row);
    }
    table
}

fn no_positive_assets_empty(s: &App, k: &Kit, report: &OverviewReport) -> El {
    let sym = s.money_fmt();
    if sym.is_hidden() {
        return col().key("networth/overview/breakdown").w_full().gap(8.0)
            .child(text("Assets by class").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").single_line())
            .child(crate::ui::privacy::chart_hidden(k, "networth/overview/breakdown-hidden", "Assets by class", 200.0));
    }
    let has_active_assets = s.data.active_accounts().any(|a| !a.is_liability());
    let has_archived_assets = s.data.accounts.iter().any(|a| a.archived && !a.is_liability());
    let only_debts = report.tier(Tier::Total).asset_entries.is_empty();
    let msg = if !sym.is_hidden() && !report.overdrawn_assets.is_empty() {
        let n = report.overdrawn_assets.len();
        let sum: Money = report.overdrawn_assets.iter().map(|(_, _, m, _)| m.abs()).sum();
        if n == 1 {
            format!("{} is {} below zero and has no slice. Record a balance above zero to see the asset breakdown.", report.overdrawn_assets[0].1, sum.format(sym))
        } else {
            format!("{n} overdrawn accounts totaling {} reduce net worth and have no slice. Record a balance above zero to see the asset breakdown.", sum.format(sym))
        }
    } else if only_debts {
        "Debts still count above. Record a positive asset balance to see its share.".to_owned()
    } else {
        "Record a balance above zero to see the asset breakdown.".to_owned()
    };
    let mut empty = EmptyState::new("No positive asset balances", msg).icon(&icons::NET_WORTH).press_on_return();
    if !s.read_only() {
        if has_active_assets {
            empty = empty.action("networth/overview/empty-update", "Update balances", |s: &mut App, _: &mut Tx| {
                s.open_update_balances(None);
            });
        } else {
            empty = empty.action_icon(&icons::PLUS).action("networth/overview/empty-add", "Add account", |s: &mut App, _: &mut Tx| {
                s.open_add_account();
            });
        }
    }
    let mut out = col().key("networth/overview/empty-assets").w_full().gap(8.0).child(empty.build(k));
    if !has_active_assets && has_archived_assets && !s.read_only() {
        out = out.child(row().w_full().justify_center().child(buttons::link(
            k, "networth/overview/restore-accounts", "View archived accounts".into(),
            crate::instant::switching(|s: &mut App, _: &mut Tx| {
                s.networth.tab = Tab::Accounts;
                s.networth.accounts_view = super::AccountsView::Compare;
                s.networth.show_archived = true;
            }),
        )));
    }
    out
}
