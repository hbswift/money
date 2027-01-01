//! Asset-class detail page and fixed-split reconciliation under Net worth › Overview.

use std::rc::Rc;

use rune::{Align, El, ScrollSpec, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::overview::{class_color, missing_notice};
use super::overview_pages::{account_lead, back_bar};
use super::OverviewPage;
use crate::app::App;
use crate::model::Money;
use crate::model::tiers::{AssetClass, ClassContributor, OverviewReport, Tier, format_bps};
use crate::ui::graphics::split_bar;
use crate::ui::theme::{self, tabular};
use crate::ui::{MoneyText, Screen, buttons, icons, page};

const VIRTUAL_THRESHOLD: usize = 24;

pub(super) fn class_page(
    s: &App,
    k: &Kit,
    report: &OverviewReport,
    class: AssetClass,
    contributors: &[ClassContributor],
    width: f32,
    layout: crate::ui::Layout,
) -> Screen {
    let sym = s.money_fmt();
    let compact = width < 720.0;
    let narrow = width < 520.0;
    let row_data = report.classes.iter().find(|r| r.class == class);
    let review_link = buttons::link(
        k,
        "networth/overview/review",
        "Review accounts".into(),
        crate::instant::switching(|s: &mut App, tx: &mut Tx| {
            s.networth.overview_tip = None;
            s.networth.overview_page = Some(OverviewPage::Review);
            tx.scroll_to_instant("networth-review/page", 0.0, 0.0);
        }),
    );
    let lead = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .child(
            row()
                .grow(1.0)
                .gap(8.0)
                .items_center()
                .child(el().size(8.0, 8.0).radius(4.0).fill(class_color(s, k, report, class)).a11y_hidden())
                .child(text(class.label()).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
                .child(text(format!("\u{b7}  {}", report.date.short())).font(k.ty.ui).color(k.c.text_muted)),
        )
        .child(review_link);

    let fig_block = |label: &str, amt: Option<Money>, share: Option<&str>| {
        let val = match amt {
            Some(m) => row()
                .gap(12.0)
                .items_end()
                .child(MoneyText::new(m, sym).compact_if_huge().align_start().style(if compact { theme::display(20.0) } else { theme::TILE_FIGURE }).build(k).help(m.format(sym)))
                .children(share.map(|sh| text(sym.mask_text(sh)).font(tabular(k.ty.ui)).color(k.c.text_muted).pb(4.0))),
            None => row().child(text("\u{2014}").font(theme::FIGURE).color(k.c.text_faint)),
        };
        let block = col().gap(4.0).child(text(label.to_owned()).font(k.ty.small).color(k.c.text_muted)).child(val);
        if narrow { block.w_full() } else { block.grow(1.0).w(0.0) }
    };
    let figs = if narrow {
        col()
            .key("networth/overview/class-figs")
            .w_full()
            .gap(8.0)
            .child(fig_block("Of all assets", row_data.map(|r| r.all), row_data.map(|r| r.all_share.as_str())))
            .child(el().w_full().h(1.0).fill(k.c.border_weak).a11y_hidden())
            .child(fig_block("Of liquid assets", row_data.and_then(|r| r.liquid), row_data.and_then(|r| r.liquid_share.as_deref())))
    } else {
        row()
            .key("networth/overview/class-figs")
            .w_full()
            .gap(24.0)
            .items_start()
            .child(fig_block("Of all assets", row_data.map(|r| r.all), row_data.map(|r| r.all_share.as_str())))
            .child(el().w(1.0).h(56.0).fill(k.c.border_weak).a11y_hidden())
            .child(fig_block("Of liquid assets", row_data.and_then(|r| r.liquid), row_data.and_then(|r| r.liquid_share.as_deref())))
    };

    // Contributors table.
    let small = |t: &str, end: bool| {
        let e = text(t.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line();
        if end { e.align(Align::End) } else { e }
    };
    let ro = s.read_only();
    let mut table = col().key("networth/overview/class-contributors").w_full().role("table").label(format!("{} accounts", class.label()));
    if !narrow {
        let amt_w = if compact { 112.0 } else { 142.0 };
        let mut head_row = row()
            .w_full()
            .h(28.0)
            .gap(12.0)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(small("Account", false).grow(1.0).w(0.0))
            .child(small("Share used", true).w(84.0))
            .child(small("All assets", true).w(amt_w))
            .child(small("Liquid assets", true).w(amt_w));
        if !ro {
            head_row = head_row.child(el().w(84.0));
        }
        table = table.child(head_row);
    }
    let amt_w = if narrow { ((width - 24.0) * 0.42).clamp(96.0, 140.0) } else if compact { 112.0 } else { 142.0 };
    if contributors.len() <= VIRTUAL_THRESHOLD {
        for c in contributors {
            table = table.child(contributor_row(k, sym, c, ro, narrow, amt_w));
        }
    } else {
        let row_h = if narrow { 84.0 } else { 44.0 };
        let items: Rc<Vec<ClassContributor>> = Rc::new(contributors.to_vec());
        let (keys, kit, sym_rc) = (items.clone(), k.clone(), Rc::new(sym.to_owned()));
        let vrows = col()
            .key("networth/overview/class-rows")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                items.len(),
                row_h,
                move |_: &App, i| {
                    keys.get(i)
                        .map_or_else(|| format!("networth/overview/class-r-{i}"), |c| format!("networth/overview/class-row-{}", c.account))
                        .into()
                },
                move |_: &App, i| match items.get(i) {
                    Some(c) => contributor_row(&kit, sym_rc.as_fmt(), c, ro, narrow, amt_w),
                    None => el().h(row_h),
                },
            );
        let visible = if compact { 8 } else { 12 };
        table = table.child(
            k.scroll_bar(
                col()
                    .key("networth/overview/class-scroll")
                    .w_full()
                    .h(row_h * visible as f32)
                    .scroll(ScrollSpec::default())
                    .child(vrows),
            ),
        );
    }

    let mut body = col().key("networth/overview/class-page").w_full().gap(16.0).child(lead);
    if let Some(w) = missing_notice(s, k, report, compact) {
        body = body.child(w);
    }
    body = body.child(figs).child(table);

    // Split reconciliation blocks for split contributors (virtualized when many).
    let splits: Vec<ClassContributor> = contributors.iter().filter(|c| c.split.is_some()).cloned().collect();
    if splits.len() <= VIRTUAL_THRESHOLD {
        for c in &splits {
            if let Some(sp) = c.split {
                body = body.child(split_reconciliation(s, k, report, c, sp, narrow));
            }
        }
    } else {
        // Measure-verified card slot height (219-248 pt card + 16 pt gap between cards).
        let card_h = if narrow { 284.0 } else { 264.0 };
        let items = Rc::new(splits.clone());
        let (keys, kit, sym_rc) = (items.clone(), k.clone(), Rc::new(sym.to_owned()));
        let colors: Rc<Vec<(rune::Color, rune::Color)>> = Rc::new(
            items
                .iter()
                .map(|c| {
                    let p = class_color(s, k, report, c.primary_class);
                    let sc = c.split.map_or(p, |sp| class_color(s, k, report, sp.second_class));
                    (p, sc)
                })
                .collect(),
        );
        let vcards = col()
            .key("networth/overview/reconcile-rows")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                items.len(),
                card_h,
                move |_: &App, i| {
                    keys.get(i)
                        .map_or_else(|| format!("networth/overview/reconcile-r-{i}"), |c| format!("networth/overview/reconcile-slot-{}", c.account))
                        .into()
                },
                move |_: &App, i| match (items.get(i), colors.get(i)) {
                    (Some(c), Some(&(p_col, s_col))) => match c.split {
                        Some(sp) => col()
                            .w_full()
                            .h(card_h)
                            .pb(16.0)
                            .child(split_reconciliation_colored(&kit, sym_rc.as_fmt(), c, sp, p_col, s_col, narrow)),
                        None => el().h(card_h),
                    },
                    _ => el().h(card_h),
                },
            );
        let box_h = if compact { 320.0 } else { card_h * 2.0 };
        body = body.child(
            k.scroll_bar(
                col()
                    .key("networth/overview/reconcile-scroll")
                    .w_full()
                    .h(box_h)
                    .scroll(ScrollSpec::default())
                    .child(vcards),
            ),
        );
    }
    if splits.is_empty() {
        let all_retirement_investable = class == AssetClass::Retirement
            && !contributors.is_empty()
            && contributors.iter().all(|c| c.starts_at == Tier::Investable);
        let note = if all_retirement_investable {
            "Retirement accounts count toward investable and total net worth."
        } else {
            "Changing an account\u{2019}s asset class only changes the charts. Net worth totals stay the same."
        };
        body = body.child(
            row()
                .key("networth/overview/class-footnote")
                .w_full()
                .gap(8.0)
                .items_start()
                .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
                .child(text(note).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0)),
        );
    }

    back_bar(s, k, class.label()).over(page(k, layout, "networth-class", crate::prices::banner(s, k).into_iter().chain([body])))
}

fn contributor_row(k: &Kit, sym: crate::model::MoneyFmt<'_>, c: &ClassContributor, ro: bool, narrow: bool, amt_w: f32) -> El {
    let small = |t: &str| text(t.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line();
    if narrow {
        let mut top = row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(account_lead(k, c.category, &c.name, &c.place, &[], c.archived, c.carried));
        if !ro {
            let aid = c.account;
            let ret_key = format!("networth/overview/class-change-{aid}");
            top = top.child(
                buttons::row_edit("Change")
                    .press_on_return(true)
                    .on_press(move |s: &mut App, _: &mut Tx| s.open_choices_direct(aid, Some(ret_key.clone())))
                    .build(k)
                    .label(format!("Change {} choices", c.name))
                    .key(format!("networth/overview/class-change-{aid}")),
            );
        }
        let liq_el = match c.liquid_part {
            Some(m) => MoneyText::new(m, sym).compact_if_huge().align_start().column(k, amt_w).help(m.format(sym)),
            None => text("\u{2014}").font(k.ty.ui).color(k.c.text_faint),
        };
        let stats = row()
            .w_full()
            .gap(12.0)
            .items_center()
            .flex_wrap()
            .child(col().gap(4.0).child(small("Share used")).child(text(format_bps(c.share_bps)).font(tabular(k.ty.ui)).color(k.c.text_base)))
            .child(col().gap(4.0).child(small("All assets")).child(MoneyText::new(c.all_part, sym).compact_if_huge().align_start().column(k, amt_w).help(c.all_part.format(sym))))
            .child(col().gap(4.0).child(small("Liquid assets")).child(liq_el));
        return col()
            .key(format!("networth/overview/class-row-{}", c.account))
            .w_full()
            .py(8.0)
            .gap(4.0)
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(top)
            .child(stats);
    }
    let liq_el = match c.liquid_part {
        Some(m) => MoneyText::new(m, sym).compact_if_huge().column(k, amt_w).help(m.format(sym)),
        None => text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w(amt_w),
    };
    let mut r = row()
        .key(format!("networth/overview/class-row-{}", c.account))
        .w_full()
        .min_h(44.0)
        .py(4.0)
        .gap(12.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(account_lead(k, c.category, &c.name, &c.place, &[], c.archived, c.carried))
        .child(text(format_bps(c.share_bps)).font(tabular(k.ty.ui)).color(k.c.text_base).align(Align::End).w(84.0))
        .child(MoneyText::new(c.all_part, sym).compact_if_huge().column(k, amt_w).help(c.all_part.format(sym)))
        .child(liq_el);
    if !ro {
        let aid = c.account;
        let ret_key = format!("networth/overview/class-change-{aid}");
        r = r.child(
            row().w(84.0).justify_end().child(
                buttons::row_edit("Change")
                    .press_on_return(true)
                    .on_press(move |s: &mut App, _: &mut Tx| s.open_choices_direct(aid, Some(ret_key.clone())))
                    .build(k)
                    .label(format!("Change {} choices", c.name))
                    .key(format!("networth/overview/class-change-{aid}")),
            ),
        );
    }
    r
}

fn split_reconciliation(s: &App, k: &Kit, report: &OverviewReport, c: &ClassContributor, sp: crate::model::tiers::ClassSplit, narrow: bool) -> El {
    let p_col = class_color(s, k, report, c.primary_class);
    let s_col = class_color(s, k, report, sp.second_class);
    split_reconciliation_colored(k, s.money_fmt(), c, sp, p_col, s_col, narrow)
}

fn split_reconciliation_colored(k: &Kit, sym: crate::model::MoneyFmt<'_>, c: &ClassContributor, sp: crate::model::tiers::ClassSplit, p_col: rune::Color, s_col: rune::Color, narrow: bool) -> El {
    let p_ratio = f64::from(sp.primary_bps()) / 10_000.0;
    let s_ratio = f64::from(sp.share_bps) / 10_000.0;
    let amt_w = if narrow { 116.0 } else { 140.0 };
    let line = |height| row().w_full().h(height).px(12.0).items_center();
    let part_row = |color: rune::Color, name: &str, bps: u16, amt: Money| {
        line(36.0)
            .gap(12.0)
            .child(row().grow(1.0).gap(8.0).items_center().child(el().size(8.0, 8.0).radius(4.0).fill(color).a11y_hidden()).child(text(name.to_owned()).font(k.ty.ui).color(k.c.text_base)))
            .child(text(format_bps(bps)).font(tabular(k.ty.ui)).color(k.c.text_muted))
            .child(MoneyText::new(amt, sym).compact_if_huge().column(k, amt_w).help(amt.format(sym)))
    };
    let split_note = if sp.primary_bps() == sp.share_bps {
        format!("This split stays at {} until you change it. Holdings and prices don\u{2019}t set the percentages.", format_bps(sp.share_bps))
    } else {
        format!(
            "This split stays at {} {} and {} {} until you change it. Holdings and prices don\u{2019}t set the percentages.",
            format_bps(sp.primary_bps()),
            c.primary_class.label(),
            format_bps(sp.share_bps),
            sp.second_class.label(),
        )
    };
    col()
        .key(format!("networth/overview/reconcile-{}", c.account))
        .w_full()
        .gap(8.0)
        .pt(8.0)
        .child(
            row()
                .w_full()
                .items_center()
                .child(text(format!("How {} is split", c.name)).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
                .child(text("Fixed percentages").font(k.ty.small).color(k.c.text_muted)),
        )
        .child(split_bar(&[(p_ratio, p_col), (s_ratio, s_col)], 8.0))
        .child(part_row(p_col, c.primary_class.label(), sp.primary_bps(), c.primary_part))
        .child(theme::divider(k))
        .child(part_row(s_col, sp.second_class.label(), sp.share_bps, c.second_part))
        .child(
            line(36.0)
                .radius(8.0)
                .fill(theme::tint(k))
                .child(text("Account balance").font(k.ty.ui_medium).color(k.c.text_base).grow(1.0))
                .child(MoneyText::new(c.balance, sym).compact_if_huge().style(k.ty.ui_medium).build(k).help(c.balance.format(sym))),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_start()
                .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
                .child(text(split_note).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0)),
        )
}
