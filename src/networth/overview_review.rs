//! Review accounts page (`Where accounts count`) under Net worth › Overview.

use std::rc::Rc;

use rune::{Align, Cursor, El, ScrollSpec, Tx, col, el, row, text};
use rune_kit::Kit;

use super::OverviewTip;
use super::overview::missing_notice;
use super::overview_pages::{account_lead, back_bar};
use crate::app::App;
use crate::model::tiers::{OverviewReport, ReviewAccount};
use crate::ui::info::info_tip;
use crate::ui::{MoneyText, Screen, buttons, page, theme};

const ABOUT_ACCOUNT_CHOICES: &str = "An account in Liquid counts in all three figures. Investable includes the accounts you can use now and the ones you set aside for later. Total includes every recorded balance.";

/// Threshold above which a section's rows switch to `virtual_rows`.
const VIRTUAL_THRESHOLD: usize = 24;

#[derive(Clone, Copy)]
struct ReviewLayout {
    compact: bool,
    show_class: bool,
    ro: bool,
    row_h: f32,
    bal_w: f32,
    btn_w: f32,
    pad_x: f32,
    gap: f32,
}

fn review_row(k: &Kit, sym: &str, r: &ReviewAccount, lay: ReviewLayout) -> El {
    let aid = r.account;
    let is_debt = r.is_liability;
    let cls_label = r.class_label();
    let mut tags: Vec<&str> = Vec::new();
    if !lay.show_class {
        tags.push(cls_label.as_str());
    }
    if r.custom {
        tags.push("Changed");
    }
    if r.balance.is_none() {
        tags.push("No balance");
    }
    let lead_inner = account_lead(k, r.category, &r.name, &r.place, &tags, r.archived, r.carried);
    let source = if r.custom { "Customized" } else { "Category default" };
    let place_desc = if r.place.is_empty() { String::new() } else { format!(", held at {}", r.place) };
    let acc_desc = format!("{}{place_desc}. {cls_label}, {}. {source}.", r.name, r.starts_at.scope_label());
    let name_cell = if lay.ro {
        lead_inner.grow(1.45).description(acc_desc.clone()).help(acc_desc)
    } else {
        k.focus_ring(
            crate::ui::describe_row(lead_inner
                .grow(1.45)
                .key(format!("networth/overview/review-edit-{aid}"))
                .radius(6.0)
                .py(if lay.compact { 1.0 } else { 3.0 })
                .hover_fill(k.c.hover)
                .cursor(Cursor::Pointer)
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(format!("Edit {}", r.name))
                .description(acc_desc.clone())
                .help(acc_desc)
                .on_press(move |s: &mut App, _: &mut Tx| s.open_edit_account(aid))),
            2.0,
            1.0,
        )
    };
    let bal_el = match r.balance {
        Some(m) => {
            let mt = MoneyText::new(m, sym).compact_if_huge();
            let mt = if is_debt { mt.owed() } else { mt };
            let help = if is_debt { crate::ui::owed_words(m, sym) } else { m.format(sym) };
            mt.column(k, lay.bal_w).help(help)
        }
        None => text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w(lay.bal_w).label("No balance"),
    };
    let mut line = row()
        .key(format!("networth/overview/review-row-{aid}"))
        .w_full()
        .h(lay.row_h)
        .px(lay.pad_x)
        .py(if lay.compact { 1.0 } else { 4.0 })
        .gap(lay.gap)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(name_cell);
    if lay.show_class {
        line = line.child(text(cls_label).font(k.ty.ui).color(k.c.text_muted).grow(0.75).w(0.0).single_line().truncate());
    }
    line = line
        .child(text(r.starts_at.short_scope()).font(k.ty.ui).color(k.c.text_base).grow(1.25).w(0.0).single_line().truncate())
        .child(bal_el);
    if !lay.ro {
        let ret_key = format!("networth/overview/review-change-{aid}");
        line = line.child(
            row().w(lay.btn_w).justify_end().child(
                buttons::row_edit("Change")
                    .press_on_return(true)
                    .on_press(move |s: &mut App, _: &mut Tx| s.open_choices_direct(aid, Some(ret_key.clone())))
                    .build(k)
                    .label(format!("Change {} choices", r.name))
                    .key(format!("networth/overview/review-change-{aid}")),
            ),
        );
    }
    line
}

pub(super) fn review_page(s: &App, k: &Kit, report: &OverviewReport, layer: &mut Vec<El>, width: f32, layout: crate::ui::Layout) -> Screen {
    let sym = s.symbol();
    let ro = s.read_only();
    let compact = width < 720.0;
    let show_class = width >= 520.0;
    let lay = ReviewLayout {
        compact,
        show_class,
        ro,
        row_h: if compact { 29.0 } else { 38.0 },
        bal_w: if !show_class { 94.0 } else if compact { 96.0 } else { 132.0 },
        btn_w: if !show_class { 76.0 } else { 80.0 },
        pad_x: if !show_class { 6.0 } else if compact { 8.0 } else { 10.0 },
        gap: if !show_class { 6.0 } else if compact { 7.0 } else { 10.0 },
    };
    let info = info_tip(
        k,
        layer,
        "networth/overview/info-review",
        "About account choices",
        ABOUT_ACCOUNT_CHOICES,
        s.networth.overview_tip == Some(OverviewTip::Review),
        |s: &mut App, open| s.networth.overview_tip = open.then_some(OverviewTip::Review),
    );
    let subtitle = if ro {
        "These are the choices saved in this book and the defaults for the rest."
    } else {
        "Choose what counts in each figure and how assets appear in the charts."
    };
    let lead = col()
        .w_full()
        .gap(if compact { 2.0 } else { 4.0 })
        .child(
            row()
                .w_full()
                .gap(10.0)
                .items_center()
                .flex_wrap()
                .child(
                    row()
                        .grow(1.0)
                        .gap(7.0)
                        .items_center()
                        .child(text("Where accounts count").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
                        .child(info),
                )
                .child(text(report.customized_label()).font(k.ty.small).color(k.c.text_muted)),
        )
        .child(text(subtitle).font(k.ty.ui).color(k.c.text_muted).wrap());

    let mut table = col().key("networth/overview/review-table").w_full().role("table").label("Review accounts");
    for is_debt in [false, true] {
        let rows: Vec<ReviewAccount> = report.review.iter().filter(|r| r.is_liability == is_debt).cloned().collect();
        if rows.is_empty() {
            continue;
        }
        let mut grp = row()
            .w_full()
            .h(if compact { 25.0 } else { 32.0 })
            .px(lay.pad_x)
            .gap(lay.gap)
            .radius(8.0)
            .fill(theme::group(k))
            .items_center()
            .child(text(if is_debt { "Debts" } else { "Assets" }).font(k.ty.ui_medium).color(k.c.text_base).grow(1.45).w(0.0));
        if lay.show_class {
            grp = grp.child(text(if is_debt { "Category" } else { "Asset class" }).font(k.ty.small).color(k.c.text_muted).grow(0.75).w(0.0));
        }
        grp = grp
            .child(text(if is_debt { "Deduct from" } else { "Include in" }).font(k.ty.small).color(k.c.text_muted).grow(1.25).w(0.0))
            .child(text(report.date.short()).font(k.ty.small).color(k.c.text_muted).align(Align::End).w(lay.bal_w));
        if !lay.ro {
            grp = grp.child(el().w(lay.btn_w));
        }
        table = table.child(if is_debt { grp.mt(if compact { 3.0 } else { 6.0 }) } else { grp });

        if rows.len() <= VIRTUAL_THRESHOLD {
            for r in &rows {
                table = table.child(review_row(k, sym, r, lay));
            }
        } else {
            let prefix = if is_debt { "debts" } else { "assets" };
            let items = Rc::new(rows);
            let (keys, kit, sym_rc) = (items.clone(), k.clone(), Rc::new(sym.to_owned()));
            let rows_el = col()
                .key(format!("networth/overview/review-{prefix}-rows"))
                .w_full()
                .growth(rune::GrowthSpec::default())
                .virtual_rows(
                    items.len(),
                    lay.row_h,
                    move |_: &App, i| {
                        keys.get(i)
                            .map_or_else(|| format!("networth/overview/review-{prefix}-r-{i}"), |r| format!("networth/overview/review-row-{}", r.account))
                            .into()
                    },
                    move |_: &App, i| match items.get(i) {
                        Some(r) => review_row(&kit, &sym_rc, r, lay),
                        None => el().h(lay.row_h),
                    },
                );
            let visible = if compact { 10 } else { 14 };
            table = table.child(k.scroll_bar(
                col()
                    .key(format!("networth/overview/review-{prefix}-scroll"))
                    .w_full()
                    .h(lay.row_h * visible as f32)
                    .scroll(ScrollSpec::default())
                    .child(rows_el),
            ));
        }
    }

    let mut body = col().key("networth/overview/review-page").w_full().gap(if compact { 8.0 } else { 16.0 }).mt(if compact { -4.0 } else { 0.0 }).child(lead);
    if let Some(w) = missing_notice(s, k, report, compact) {
        body = body.child(w);
    }
    body = body.child(table);
    back_bar(s, k, "Review accounts").over(page(k, layout, "networth-review", crate::prices::banner(s, k).into_iter().chain([body])))
}
