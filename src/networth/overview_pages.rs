//! Drill-down pages under Net worth › Overview:
//! - Tier detail (Liquid / Investable / Total net worth)
//! - Asset class detail (contributors and fixed-split reconciliation)
//! - Review accounts ("Where accounts count")

use rune::{Align, Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::overview::{class_color, missing_notice};
use super::{OverviewPage, OverviewTip};
use crate::app::App;
use crate::model::tiers::{AssetClass, ClassContributor, OverviewReport, Tier, format_bps};
use crate::model::{AccountCategory, Money};
use crate::ui::graphics::split_bar;
use crate::ui::info::info_tip;
use crate::ui::theme::{self, book_ink, tabular};
use crate::ui::{MoneyText, Screen, TopBar, badges, buttons, icons, page};

const ABOUT_ACCOUNT_CHOICES: &str = "An account in Liquid counts in all three figures. Investable includes the accounts you can use now and the ones you set aside for later. Total includes every recorded balance.";

/// Renders the currently open Overview sub-page.
pub fn view(s: &App, cx: &mut rune::Cx<App>, k: &Kit, page_kind: OverviewPage, layer: &mut Vec<El>) -> Screen {
    let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
    let width = crate::ui::page_width(cx.window_size().0, sidebar);
    let compact = width < 720.0;
    let Some(report) = s.data.net_worth_overview() else {
        return back_bar(s, k, "Overview").over(page(k, "networth", []));
    };
    match page_kind {
        OverviewPage::Tier(tier) => tier_page(s, k, &report, tier, compact),
        OverviewPage::Class(class) => class_page(s, k, &report, class, compact),
        OverviewPage::Review => review_page(s, k, &report, layer, compact),
    }
}

fn back_bar(s: &App, k: &Kit, title: impl Into<String>) -> TopBar {
    let mut link = k.clone();
    link.c.text_base = book_ink(k, s.book_color());
    link.c.icon_base = link.c.text_base;
    let back = buttons::back("Overview")
        .control_size(rune_kit::ControlSize::Regular)
        .help("Back to Net worth overview")
        .on_press(crate::instant::switching(|s: &mut App, _: &mut Tx| {
            s.networth.overview_tip = None;
            s.networth.overview_page = None;
        }))
        .build(&link)
        .ml(-16.0)
        .mr(-5.0)
        .label("Back to Net worth overview")
        .key("networth/overview/back");
    let mut bar = TopBar::new(title).back(back);
    if !s.data.snapshots.is_empty() {
        bar = bar.fixed_row(super::view_row(s, k));
    }
    bar
}

fn account_lead(k: &Kit, cat: AccountCategory, name: &str, place: &str, extra_meta: &[&str], archived: bool, carried: bool) -> El {
    let mut r = row()
        .grow(1.0)
        .w(0.0)
        .min_w(0.0)
        .gap(8.0)
        .items_center()
        .child(badges::account(k, cat, name).glyph(16.0))
        .child(
            text(name.to_owned())
                .font(k.ty.ui_medium)
                .color(if archived { k.c.text_muted } else { k.c.text_base })
                .single_line()
                .truncate()
                .shrink()
                .min_w(0.0),
        );
    let mut meta: Vec<&str> = Vec::new();
    if !place.is_empty() {
        meta.push(place);
    }
    for m in extra_meta {
        if !m.is_empty() {
            meta.push(m);
        }
    }
    if !meta.is_empty() {
        r = r.child(text(meta.join(" \u{b7} ")).font(k.ty.small).color(k.c.text_muted).single_line().truncate().shrink_by(3.0).min_w(0.0));
    }
    if carried {
        r = r.child(pill_badge(k, "Carried forward"));
    }
    if archived {
        r = r.child(pill_badge(k, "Archived"));
    }
    r
}

fn pill_badge(k: &Kit, label: &str) -> El {
    row()
        .px(7.0)
        .py(2.0)
        .radius(6.0)
        .fill(theme::group(k))
        .child(text(label.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line())
}

fn tier_page(s: &App, k: &Kit, report: &OverviewReport, tier: Tier, compact: bool) -> Screen {
    let sym = s.symbol();
    let tr = report.tier(tier);
    let review_link = buttons::link(
        k,
        "networth/overview/review",
        "Review accounts".into(),
        crate::instant::switching(|s: &mut App, _: &mut Tx| {
            s.networth.overview_tip = None;
            s.networth.overview_page = Some(OverviewPage::Review);
        }),
    );
    let head = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(
            row()
                .grow(1.0)
                .gap(8.0)
                .items_center()
                .child(text("Latest snapshot").font(k.ty.ui_medium).color(k.c.text_base))
                .child(text(report.date.short()).font(k.ty.ui).color(k.c.text_muted)),
        )
        .child(review_link);

    // Equation row: Assets - Debts = Net (or + Credit when net debt < 0).
    let assets_title = match tier {
        Tier::Liquid => "Liquid assets",
        Tier::Investable => "Investable assets",
        Tier::Total => "All assets",
    };
    let net_credit = tr.debts.is_negative();
    let debt_title = if net_credit {
        if tr.debt_entries.len() == 1 && tr.debt_entries[0].category == AccountCategory::CreditCard {
            "Card balance"
        } else {
            "Debts in credit"
        }
    } else {
        "Debts"
    };
    let op_style = theme::body(if compact { 18.0 } else { 22.0 }, 400.0, 26.0);
    let term_style = theme::body(if compact { 19.0 } else { 24.0 }, 620.0, 28.0);
    let result_style = theme::body(if compact { 22.0 } else { 28.0 }, 660.0, 32.0);
    let op = |sym: &str| text(sym.to_owned()).font(op_style).color(k.c.text_muted).pt(18.0);

    let eq = row()
        .key("networth/overview/equation")
        .w_full()
        .gap(if compact { 14.0 } else { 24.0 })
        .items_start()
        .flex_wrap()
        .child(
            col().gap(4.0)
                .child(text(assets_title).font(k.ty.small).color(k.c.text_muted))
                .child(MoneyText::new(tr.assets, sym).compact_if_huge().align_start().style(term_style).build(k).help(tr.assets.format(sym))),
        )
        .child(op(if net_credit { "+" } else { "\u{2212}" }))
        .child(
            col().gap(4.0)
                .child(text(debt_title).font(k.ty.small).color(k.c.text_muted))
                .child(MoneyText::new(tr.debts, sym).owed().compact_if_huge().align_start().style(term_style).build(k).help(crate::ui::owed_words(tr.debts, sym))),
        )
        .child(op("="))
        .child(
            col().gap(4.0)
                .child(text(tier.title()).font(k.ty.small).color(k.c.text_muted))
                .child(MoneyText::new(tr.net, sym).compact_if_huge().align_start().style(result_style).build(k).help(tr.net.format(sym))),
        );

    let statement = match tier {
        Tier::Liquid => "Cash and assets you can sell now, less the debts you count against them.",
        Tier::Investable => "Liquid assets and longer-term investments, less the debts you count against them.",
        Tier::Total => "Every asset less every debt in this snapshot.",
    };

    // Assets + Debts table.
    let mut table = col().key("networth/overview/tier-table").w_full().role("table").label(tier.title());
    let group_bar = |title: &str, sub: &str, amount: Money, owed: bool| {
        let amt = MoneyText::new(amount, sym).compact_if_huge().style(k.ty.ui_medium);
        let amt = if owed { amt.owed() } else { amt };
        row()
            .w_full()
            .h(32.0)
            .px(12.0)
            .gap(12.0)
            .radius(8.0)
            .fill(theme::group(k))
            .items_center()
            .child(text(title.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).grow(1.45).w(0.0))
            .child(text(sub.to_owned()).font(k.ty.small).color(k.c.text_muted).grow(1.0).w(0.0))
            .child(amt.build(k).w(170.0).help(if owed { crate::ui::owed_words(amount, sym) } else { amount.format(sym) }))
    };

    table = table.child(group_bar("Assets", "Asset class", tr.assets, false));
    if tr.asset_entries.is_empty() {
        table = table.child(row().w_full().h(34.0).px(12.0).items_center().child(text("No assets counted").font(k.ty.ui).color(k.c.text_muted)));
    } else {
        for e in &tr.asset_entries {
            let split_tag = if e.split.is_some() && e.place.is_empty() { "Fixed split" } else { "" };
            let r = row()
                .key(format!("networth/overview/tier-asset-{}", e.account))
                .w_full()
                .min_h(34.0)
                .px(12.0)
                .py(5.0)
                .gap(12.0)
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
                .child(account_lead(k, e.category, &e.name, &e.place, &[split_tag], e.archived, e.carried).grow(1.45))
                .child(text(e.class_label()).font(k.ty.ui).color(k.c.text_muted).grow(1.0).w(0.0).single_line().truncate())
                .child(MoneyText::new(e.amount, sym).compact_if_huge().build(k).w(170.0).help(e.amount.format(sym)));
            table = table.child(r);
        }
    }

    let debt_sub = if net_credit { "Credit added" } else { "Amounts owed" };
    table = table.child(group_bar("Debts", debt_sub, tr.debts, true).mt(4.0));
    if tr.debt_entries.is_empty() {
        table = table.child(row().w_full().h(34.0).px(12.0).items_center().child(text("No debts counted").font(k.ty.ui).color(k.c.text_muted)));
    } else {
        for e in &tr.debt_entries {
            let r = row()
                .key(format!("networth/overview/tier-debt-{}", e.account))
                .w_full()
                .min_h(34.0)
                .px(12.0)
                .py(5.0)
                .gap(12.0)
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
                .child(account_lead(k, e.category, &e.name, &e.place, &[], e.archived, e.carried).grow(1.45))
                .child(text(e.category.label()).font(k.ty.ui).color(k.c.text_muted).grow(1.0).w(0.0).single_line().truncate())
                .child(MoneyText::new(e.amount, sym).owed().compact_if_huge().build(k).w(170.0).help(crate::ui::owed_words(e.amount, sym)));
            table = table.child(r);
        }
    }

    // Final total row.
    table = table.child(
        row()
            .key("networth/overview/tier-total")
            .w_full()
            .h(36.0)
            .px(12.0)
            .mt(4.0)
            .radius(8.0)
            .fill(theme::selected(k))
            .items_center()
            .child(text(tier.title()).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0).w(0.0))
            .child(MoneyText::new(tr.net, sym).compact_if_huge().style(k.ty.ui_medium).build(k).w(170.0).help(tr.net.format(sym))),
    );

    let aside = tier_footnote(s, report, tier, sym);
    let mut body = col().key("networth/overview/tier-page").w_full().gap(16.0).child(head);
    if let Some(w) = missing_notice(s, k, report) {
        body = body.child(w);
    }
    body = body
        .child(col().w_full().gap(10.0).child(eq).child(text(statement).font(k.ty.ui).color(k.c.text_muted).wrap()))
        .child(table);
    if !aside.is_empty() && !(compact && tier == Tier::Total) {
        body = body.child(
            row()
                .w_full()
                .gap(7.0)
                .items_start()
                .child(icon(&icons::INFO, 14.0).color(k.c.icon_muted).mt(2.0).a11y_hidden())
                .child(text(aside).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0)),
        );
    }
    back_bar(s, k, tier.title()).over(page(k, "networth", [body]))
}

fn tier_footnote(s: &App, report: &OverviewReport, tier: Tier, sym: &str) -> String {
    let tr = report.tier(tier);
    if tr.debts.is_negative() && tr.debt_entries.len() == 1 {
        return format!("{} is in credit. The amount the lender owes you raises net worth.", tr.debt_entries[0].name);
    }
    if tr.overdrafts.is_negative() {
        let names: Vec<_> = report.overdrawn_assets.iter().filter(|(_, _, _, t)| tier.includes(*t)).map(|(_, n, _, _)| n.as_str()).collect();
        if names.len() == 1 {
            return format!("{} reduces assets. Only positive balances appear in the charts.", names[0]);
        } else if names.len() > 1 {
            return format!("{} overdrawn accounts reduce assets. Only positive balances appear in the charts.", names.len());
        }
    }
    if !report.archived_recorded.is_empty() {
        let arch_in_tier: Vec<_> = tr.asset_entries.iter().chain(&tr.debt_entries).filter(|e| e.archived).collect();
        if arch_in_tier.len() == 1 {
            return format!("{} is archived. Its recorded balance still counts.", arch_in_tier[0].name);
        } else if arch_in_tier.len() > 1 {
            return format!("{} archived accounts still count in this figure.", arch_in_tier.len());
        }
    }
    if tr.asset_entries.is_empty() && !tr.debt_entries.is_empty() {
        let name = if tr.debt_entries.len() == 1 { tr.debt_entries[0].name.clone() } else { "Debts".to_owned() };
        return format!("No {} assets. {name} still count{}.", tier.name().to_lowercase(), if tr.debt_entries.len() == 1 { "s" } else { "" });
    }
    if tr.net.is_negative() && tr.debt_entries.len() == 1 && tr.assets.is_positive() {
        return format!("{} exceeds your assets by {}.", tr.debt_entries[0].name, tr.net.abs().format(sym));
    }
    match tier {
        Tier::Total => "This is the same net worth shown on the sidebar\u{2019}s Overview screen.".to_owned(),
        Tier::Liquid | Tier::Investable => {
            let excluded_assets: Vec<_> = report.tier(Tier::Total).asset_entries.iter().filter(|e| !tier.includes(e.starts_at)).collect();
            let excluded_debts: Vec<_> = report.tier(Tier::Total).debt_entries.iter().filter(|e| !tier.includes(e.starts_at)).collect();
            let mut bits = Vec::new();
            if !excluded_debts.is_empty() {
                if excluded_debts.iter().all(|d| matches!(d.category, AccountCategory::Loan | AccountCategory::Mortgage)) {
                    bits.push("Loans and mortgages count toward total only.".to_owned());
                } else {
                    bits.push(format!("{} excluded debt{} count toward later figures.", excluded_debts.len(), if excluded_debts.len() == 1 { "" } else { "s" }));
                }
            }
            if tier == Tier::Liquid && excluded_assets.iter().any(|a| a.category == AccountCategory::Retirement) {
                bits.push("Retirement accounts are outside liquid net worth.".to_owned());
            } else if !excluded_assets.is_empty() && bits.is_empty() {
                bits.push(format!("{} other asset{} count toward total net worth.", excluded_assets.len(), if excluded_assets.len() == 1 { "" } else { "s" }));
            }
            let _ = s;
            bits.join(" ")
        }
    }
}

fn class_page(s: &App, k: &Kit, report: &OverviewReport, class: AssetClass, compact: bool) -> Screen {
    let sym = s.symbol();
    let row_data = report.classes.iter().find(|r| r.class == class);
    let contributors = s.data.class_contributors(class);
    let review_link = buttons::link(
        k,
        "networth/overview/review",
        "Review accounts".into(),
        crate::instant::switching(|s: &mut App, _: &mut Tx| {
            s.networth.overview_tip = None;
            s.networth.overview_page = Some(OverviewPage::Review);
        }),
    );
    let lead = row()
        .w_full()
        .gap(10.0)
        .items_center()
        .child(
            row()
                .grow(1.0)
                .gap(9.0)
                .items_center()
                .child(el().size(10.0, 10.0).radius(5.0).fill(class_color(s, k, report, class)).a11y_hidden())
                .child(text(class.label()).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
                .child(text(format!("\u{b7}  {}", report.date.short())).font(k.ty.ui).color(k.c.text_muted)),
        )
        .child(review_link);

    let fig_block = |label: &str, amt: Option<Money>, share: Option<&str>| {
        let val = match amt {
            Some(m) => row()
                .gap(12.0)
                .items_end()
                .child(MoneyText::new(m, sym).compact_if_huge().align_start().style(theme::body(if compact { 22.0 } else { 28.0 }, 660.0, 32.0)).build(k).help(m.format(sym)))
                .children(share.map(|sh| text(sh.to_owned()).font(tabular(k.ty.ui)).color(k.c.text_muted).pb(3.0))),
            None => row().child(text("\u{2014}").font(theme::body(26.0, 500.0, 30.0)).color(k.c.text_faint)),
        };
        col().grow(1.0).w(0.0).gap(4.0).child(text(label.to_owned()).font(k.ty.small).color(k.c.text_muted)).child(val)
    };
    let figs = row()
        .key("networth/overview/class-figs")
        .w_full()
        .gap(24.0)
        .items_start()
        .child(fig_block("Of all assets", row_data.map(|r| r.all), row_data.map(|r| r.all_share.as_str())))
        .child(el().w(1.0).h(54.0).fill(k.c.border_weak).a11y_hidden())
        .child(fig_block("Of liquid assets", row_data.and_then(|r| r.liquid), row_data.and_then(|r| r.liquid_share.as_deref())));

    // Contributors table.
    let small = |t: &str, end: bool| {
        let e = text(t.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line();
        if end { e.align(Align::End) } else { e }
    };
    let ro = s.read_only();
    let mut head_row = row()
        .w_full()
        .h(28.0)
        .gap(12.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(small("Account", false).grow(1.0).w(0.0))
        .child(small("Share used", true).w(84.0))
        .child(small("All assets", true).w(if compact { 112.0 } else { 142.0 }))
        .child(small("Liquid assets", true).w(if compact { 112.0 } else { 142.0 }));
    if !ro {
        head_row = head_row.child(el().w(84.0));
    }
    let mut table = col().key("networth/overview/class-contributors").w_full().role("table").label(format!("{} accounts", class.label())).child(head_row);
    for c in &contributors {
        let cat = s.data.account(c.account).map(|a| a.category).unwrap_or(AccountCategory::OtherAsset);
        let liq_el = match c.liquid_part {
            Some(m) => MoneyText::new(m, sym).compact_if_huge().build(k).w(if compact { 112.0 } else { 142.0 }).help(m.format(sym)),
            None => text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w(if compact { 112.0 } else { 142.0 }),
        };
        let mut r = row()
            .key(format!("networth/overview/class-row-{}", c.account))
            .w_full()
            .min_h(44.0)
            .py(6.0)
            .gap(12.0)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(account_lead(k, cat, &c.name, &c.place, &[], c.archived, c.carried))
            .child(text(format_bps(c.share_bps)).font(tabular(k.ty.ui)).color(k.c.text_base).align(Align::End).w(84.0))
            .child(MoneyText::new(c.all_part, sym).compact_if_huge().build(k).w(if compact { 112.0 } else { 142.0 }).help(c.all_part.format(sym)))
            .child(liq_el);
        if !ro {
            let aid = c.account;
            let ret_key = format!("networth/overview/class-change-{aid}");
            r = r.child(
                row().w(84.0).justify_end().child(
                    buttons::row_edit("Change\u{2026}")
                        .on_press(move |s: &mut App, _: &mut Tx| s.open_choices_direct(aid, Some(ret_key.clone())))
                        .build(k)
                        .key(format!("networth/overview/class-change-{aid}")),
                ),
            );
        }
        table = table.child(r);
    }

    let mut body = col().key("networth/overview/class-page").w_full().gap(18.0).child(lead);
    if let Some(w) = missing_notice(s, k, report) {
        body = body.child(w);
    }
    body = body.child(figs).child(table);

    // Split reconciliation blocks for split contributors.
    let splits: Vec<&ClassContributor> = contributors.iter().filter(|c| c.split.is_some()).collect();
    for c in &splits {
        if let Some(sp) = c.split {
            body = body.child(split_reconciliation(s, k, report, c, sp));
        }
    }
    if splits.is_empty() {
        let note = if class == AssetClass::Retirement {
            "Retirement accounts count toward investable and total net worth."
        } else {
            "Changing an account\u{2019}s asset class only changes the charts. Net worth totals stay the same."
        };
        body = body.child(
            row()
                .w_full()
                .gap(7.0)
                .items_start()
                .child(icon(&icons::INFO, 14.0).color(k.c.icon_muted).mt(2.0).a11y_hidden())
                .child(text(note).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0)),
        );
    }

    back_bar(s, k, class.label()).over(page(k, "networth", [body]))
}

fn split_reconciliation(s: &App, k: &Kit, report: &OverviewReport, c: &ClassContributor, sp: crate::model::tiers::ClassSplit) -> El {
    let sym = s.symbol();
    let p_col = class_color(s, k, report, c.primary_class);
    let s_col = class_color(s, k, report, sp.second_class);
    let p_ratio = f64::from(sp.primary_bps()) / 10_000.0;
    let s_ratio = f64::from(sp.share_bps) / 10_000.0;
    let part_row = |color: rune::Color, name: &str, bps: u16, amt: Money| {
        row()
            .w_full()
            .h(34.0)
            .gap(14.0)
            .items_center()
            .child(row().grow(1.0).gap(9.0).items_center().child(el().size(9.0, 9.0).radius(4.5).fill(color).a11y_hidden()).child(text(name.to_owned()).font(k.ty.ui).color(k.c.text_base)))
            .child(text(format_bps(bps)).font(tabular(k.ty.ui)).color(k.c.text_muted))
            .child(MoneyText::new(amt, sym).compact_if_huge().build(k).w(140.0).help(amt.format(sym)))
    };
    col()
        .key(format!("networth/overview/reconcile-{}", c.account))
        .w_full()
        .gap(10.0)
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
        .child(el().w_full().h(1.0).fill(k.c.border_weak).a11y_hidden())
        .child(part_row(s_col, sp.second_class.label(), sp.share_bps, c.second_part))
        .child(
            row()
                .w_full()
                .h(36.0)
                .px(12.0)
                .radius(8.0)
                .fill(theme::tint(k))
                .items_center()
                .child(text("Account balance").font(k.ty.ui_medium).color(k.c.text_base).grow(1.0))
                .child(MoneyText::new(c.balance, sym).compact_if_huge().style(k.ty.ui_medium).build(k).help(c.balance.format(sym))),
        )
        .child(
            row()
                .w_full()
                .gap(7.0)
                .items_start()
                .child(icon(&icons::INFO, 14.0).color(k.c.icon_muted).mt(2.0).a11y_hidden())
                .child(
                    text(format!("This split stays at {} until you change it. Holdings and prices don\u{2019}t set the percentages.", format_bps(sp.share_bps)))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .wrap()
                        .grow(1.0)
                        .w(0.0),
                ),
        )
}

fn review_page(s: &App, k: &Kit, report: &OverviewReport, layer: &mut Vec<El>, compact: bool) -> Screen {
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
