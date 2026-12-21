//! Review accounts page (`Where accounts count`) under Net worth › Overview.

use rune::{Align, Cursor, El, Tx, col, el, row, text};
use rune_kit::Kit;

use super::OverviewTip;
use super::overview::missing_notice;
use super::overview_pages::{account_lead, back_bar};
use crate::app::App;
use crate::model::tiers::OverviewReport;
use crate::ui::info::info_tip;
use crate::ui::{MoneyText, Screen, buttons, page, theme};

const ABOUT_ACCOUNT_CHOICES: &str = "An account in Liquid counts in all three figures. Investable includes the accounts you can use now and the ones you set aside for later. Total includes every recorded balance.";

pub(super) fn review_page(s: &App, k: &Kit, report: &OverviewReport, layer: &mut Vec<El>, compact: bool) -> Screen {
    let sym = s.symbol();
    let ro = s.read_only();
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
        .gap(4.0)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .items_center()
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
        let rows: Vec<_> = report.review.iter().filter(|r| r.is_liability == is_debt).collect();
        if rows.is_empty() {
            continue;
        }
        let mut grp = row()
            .w_full()
            .h(32.0)
            .px(10.0)
            .gap(10.0)
            .radius(8.0)
            .fill(theme::group(k))
            .items_center()
            .child(text(if is_debt { "Debts" } else { "Assets" }).font(k.ty.ui_medium).color(k.c.text_base).grow(1.5).w(0.0));
        if !compact {
            grp = grp.child(text(if is_debt { "Category" } else { "Asset class" }).font(k.ty.small).color(k.c.text_muted).grow(1.05).w(0.0));
        }
        grp = grp
            .child(text(if is_debt { "Deduct from" } else { "Include in" }).font(k.ty.small).color(k.c.text_muted).grow(1.05).w(0.0))
            .child(text(report.date.short()).font(k.ty.small).color(k.c.text_muted).align(Align::End).w(if compact { 104.0 } else { 132.0 }));
        if !ro {
            grp = grp.child(el().w(84.0));
        }
        table = table.child(if is_debt { grp.mt(6.0) } else { grp });

        for r in rows {
            let aid = r.account;
            let mut tags: Vec<&str> = Vec::new();
            if r.custom {
                tags.push("Changed");
            }
            if r.balance.is_none() {
                tags.push("No balance");
            }
            let lead_inner = account_lead(k, r.category, &r.name, &r.place, &tags, r.archived, r.carried);
            let source = if r.custom { "Customized" } else { "Category default" };
            let place_desc = if r.place.is_empty() { String::new() } else { format!(", held at {}", r.place) };
            let acc_desc = format!("{}{place_desc}. {}, {}. {source}.", r.name, r.class_label(), r.starts_at.scope_label());
            let name_cell = if ro {
                lead_inner.grow(1.5).description(acc_desc)
            } else {
                k.focus_ring(
                    lead_inner
                        .grow(1.5)
                        .key(format!("networth/overview/review-edit-{aid}"))
                        .radius(6.0)
                        .py(3.0)
                        .hover_fill(k.c.hover)
                        .cursor(Cursor::Pointer)
                        .role("button")
                        .focusable(true)
                        .press_on_return()
                        .label(format!("Edit {}\u{2026}", r.name))
                        .description(acc_desc.clone())
                        .help(acc_desc)
                        .on_press(move |s: &mut App, _: &mut Tx| s.open_edit_account(aid)),
                    2.0,
                    1.0,
                )
            };
            let bal_el = match r.balance {
                Some(m) => {
                    let mt = MoneyText::new(m, sym).compact_if_huge();
                    let mt = if is_debt { mt.owed() } else { mt };
                    mt.build(k).w(if compact { 104.0 } else { 132.0 }).help(if is_debt { crate::ui::owed_words(m, sym) } else { m.format(sym) })
                }
                None => text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w(if compact { 104.0 } else { 132.0 }).label("No balance"),
            };
            let mut line = row()
                .key(format!("networth/overview/review-row-{aid}"))
                .w_full()
                .min_h(38.0)
                .px(10.0)
                .py(4.0)
                .gap(10.0)
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
                .child(name_cell);
            if !compact {
                line = line.child(text(r.class_label()).font(k.ty.ui).color(k.c.text_muted).grow(1.05).w(0.0).single_line().truncate());
            }
            line = line
                .child(text(r.starts_at.short_scope()).font(k.ty.ui).color(k.c.text_base).grow(1.05).w(0.0).single_line().truncate())
                .child(bal_el);
            if !ro {
                let ret_key = format!("networth/overview/review-change-{aid}");
                line = line.child(
                    row().w(84.0).justify_end().child(
                        buttons::row_edit("Change\u{2026}")
                            .on_press(move |s: &mut App, _: &mut Tx| s.open_choices_direct(aid, Some(ret_key.clone())))
                            .build(k)
                            .label(format!("Change {} choices\u{2026}", r.name))
                            .key(format!("networth/overview/review-change-{aid}")),
                    ),
                );
            }
            table = table.child(line);
        }
    }

    let mut body = col().key("networth/overview/review-page").w_full().gap(16.0).child(lead);
    if let Some(w) = missing_notice(s, k, report) {
        body = body.child(w);
    }
    body = body.child(table);
    back_bar(s, k, "Review accounts").over(page(k, "networth", [body]))
}
