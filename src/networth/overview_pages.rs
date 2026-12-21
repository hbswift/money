//! Drill-down pages under Net worth › Overview:
//! - Tier detail (Liquid / Investable / Total net worth)
//! - Dispatches to `overview_class.rs` (asset class detail) and `overview_review.rs` (Review accounts)

use std::rc::Rc;

use rune::{El, ScrollSpec, Tx, col, icon, row, text};
use rune_kit::Kit;

use super::overview::missing_notice;
use super::overview_class::class_page;
use super::overview_review::review_page;
use super::OverviewPage;
use crate::app::App;
use crate::model::tiers::{ClassContributor, OverviewReport, Tier, TierEntry};
use crate::model::{AccountCategory, Money};
use crate::ui::theme::{self, book_ink};
use crate::ui::{MoneyText, Screen, TopBar, badges, buttons, icons, page};

/// Threshold above which a section's rows switch to `virtual_rows`.
const VIRTUAL_THRESHOLD: usize = 24;

/// Renders the currently open Overview sub-page.
pub fn view(s: &App, cx: &mut rune::Cx<App>, k: &Kit, page_kind: OverviewPage, contributors: Option<Vec<ClassContributor>>, layer: &mut Vec<El>) -> Screen {
    let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
    let width = crate::ui::page_width(cx.window_size().0, sidebar);
    let Some(report) = s.data.net_worth_overview() else {
        return back_bar(s, k, "Overview").over(page(k, "networth", []));
    };
    match page_kind {
        OverviewPage::Tier(tier) => tier_page(s, k, &report, tier, width),
        OverviewPage::Class(class) => {
            let list = contributors.unwrap_or_else(|| s.data.class_contributors(class));
            class_page(s, k, &report, class, &list, width)
        }
        OverviewPage::Review => review_page(s, k, &report, layer, width),
    }
}

pub(super) fn back_bar(s: &App, k: &Kit, title: impl Into<String>) -> TopBar {
    let mut link = k.clone();
    link.c.text_base = book_ink(k, s.book_color());
    link.c.icon_base = link.c.text_base;
    let back = buttons::back("Overview")
        .control_size(rune_kit::ControlSize::Regular)
        .press_on_return(true)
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

pub(super) fn account_lead(k: &Kit, cat: AccountCategory, name: &str, place: &str, extra_meta: &[&str], archived: bool, carried: bool) -> El {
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

fn tier_entry_row(k: &Kit, sym: &str, e: &TierEntry, is_debt: bool, narrow: bool, amt_w: f32) -> El {
    let class_str = if is_debt { e.category.label().to_owned() } else { e.class_label() };
    let split_tag = if !is_debt && e.split.is_some() && e.place.is_empty() { "Fixed split" } else { "" };
    let extra: Vec<&str> = if narrow {
        if split_tag.is_empty() { vec![class_str.as_str()] } else { vec![class_str.as_str(), split_tag] }
    } else if split_tag.is_empty() {
        Vec::new()
    } else {
        vec![split_tag]
    };
    let key = if is_debt {
        format!("networth/overview/tier-debt-{}", e.account)
    } else {
        format!("networth/overview/tier-asset-{}", e.account)
    };
    let amt = MoneyText::new(e.amount, sym).compact_if_huge();
    let amt = if is_debt { amt.owed() } else { amt };
    let help = if is_debt { crate::ui::owed_words(e.amount, sym) } else { e.amount.format(sym) };
    let mut r = row()
        .key(key)
        .w_full()
        .h(34.0)
        .px(if narrow { 8.0 } else { 12.0 })
        .gap(if narrow { 8.0 } else { 12.0 })
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(account_lead(k, e.category, &e.name, &e.place, &extra, e.archived, e.carried).grow(1.45));
    if !narrow {
        r = r.child(text(class_str).font(k.ty.ui).color(k.c.text_muted).grow(1.0).w(0.0).single_line().truncate());
    }
    r.child(amt.column(k, amt_w).help(help))
}

fn tier_section_rows(k: &Kit, sym: &str, entries: &[TierEntry], is_debt: bool, narrow: bool, amt_w: f32) -> El {
    let prefix = if is_debt { "debt" } else { "asset" };
    if entries.len() <= VIRTUAL_THRESHOLD {
        let mut c = col().w_full();
        for e in entries {
            c = c.child(tier_entry_row(k, sym, e, is_debt, narrow, amt_w));
        }
        return c;
    }
    let row_h = 34.0;
    let items: Rc<Vec<TierEntry>> = Rc::new(entries.to_vec());
    let (keys, kit, sym_rc) = (items.clone(), k.clone(), Rc::new(sym.to_owned()));
    let rows = col()
        .key(format!("networth/overview/tier-{prefix}-rows"))
        .w_full()
        .growth(rune::GrowthSpec::default())
        .virtual_rows(
            items.len(),
            row_h,
            move |_: &App, i| {
                keys.get(i)
                    .map_or_else(|| format!("networth/overview/tier-{prefix}-r-{i}"), |e| format!("networth/overview/tier-{prefix}-{}", e.account))
                    .into()
            },
            move |_: &App, i| match items.get(i) {
                Some(e) => tier_entry_row(&kit, &sym_rc, e, is_debt, narrow, amt_w),
                None => rune::el().h(row_h),
            },
        );
    k.scroll_bar(
        col()
            .key(format!("networth/overview/tier-{prefix}-scroll"))
            .w_full()
            .h(row_h * 14.0)
            .scroll(ScrollSpec::default())
            .child(rows),
    )
}

fn tier_page(s: &App, k: &Kit, report: &OverviewReport, tier: Tier, width: f32) -> Screen {
    let sym = s.symbol();
    let compact = width < 720.0;
    let narrow = width < 520.0;
    let amt_w = if narrow { 116.0 } else if compact { 142.0 } else { 170.0 };
    let tr = report.tier(tier);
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
    let head = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .flex_wrap()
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
        let mut r = row()
            .w_full()
            .h(32.0)
            .px(if narrow { 8.0 } else { 12.0 })
            .gap(if narrow { 8.0 } else { 12.0 })
            .radius(8.0)
            .fill(theme::group(k))
            .items_center()
            .child(text(title.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).grow(1.45).w(0.0));
        if !narrow {
            r = r.child(text(sub.to_owned()).font(k.ty.small).color(k.c.text_muted).grow(1.0).w(0.0));
        }
        r.child(amt.column(k, amt_w).help(if owed { crate::ui::owed_words(amount, sym) } else { amount.format(sym) }))
    };

    table = table.child(group_bar("Assets", "Asset class", tr.assets, false));
    if tr.asset_entries.is_empty() {
        table = table.child(row().w_full().h(34.0).px(12.0).items_center().child(text("No assets counted").font(k.ty.ui).color(k.c.text_muted)));
    } else {
        table = table.child(tier_section_rows(k, sym, &tr.asset_entries, false, narrow, amt_w));
    }

    let debt_sub = if net_credit { "Credit added" } else { "Amounts owed" };
    table = table.child(group_bar("Debts", debt_sub, tr.debts, true).mt(4.0));
    if tr.debt_entries.is_empty() {
        table = table.child(row().w_full().h(34.0).px(12.0).items_center().child(text("No debts counted").font(k.ty.ui).color(k.c.text_muted)));
    } else {
        table = table.child(tier_section_rows(k, sym, &tr.debt_entries, true, narrow, amt_w));
    }

    // Final total row.
    table = table.child(
        row()
            .key("networth/overview/tier-total")
            .w_full()
            .h(36.0)
            .px(if narrow { 8.0 } else { 12.0 })
            .mt(4.0)
            .radius(8.0)
            .fill(theme::selected(k))
            .items_center()
            .child(text(tier.title()).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0).w(0.0))
            .child(MoneyText::new(tr.net, sym).compact_if_huge().style(k.ty.ui_medium).column(k, amt_w).help(tr.net.format(sym))),
    );

    let aside = tier_footnote(report, tier, sym, compact);
    let mut body = col().key("networth/overview/tier-page").w_full().gap(16.0).child(head);
    if let Some(w) = missing_notice(s, k, report, compact) {
        body = body.child(w);
    }
    body = body
        .child(col().w_full().gap(10.0).child(eq).child(text(statement).font(k.ty.ui).color(k.c.text_muted).wrap()))
        .child(table);
    if !aside.is_empty() {
        body = body.child(
            row()
                .key("networth/overview/tier-footnote")
                .w_full()
                .gap(7.0)
                .items_start()
                .child(icon(&icons::INFO, 14.0).color(k.c.icon_muted).mt(2.0).a11y_hidden())
                .child(text(aside).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0)),
        );
    }
    back_bar(s, k, tier.title()).over(page(k, "networth-tier", crate::prices::banner(s, k).into_iter().chain([body])))
}

pub(super) fn tier_footnote(report: &OverviewReport, tier: Tier, sym: &str, compact: bool) -> String {
    let tr = report.tier(tier);
    let mut bits = Vec::new();
    if tr.debts.is_negative() {
        if tr.debt_entries.len() == 1 {
            bits.push(format!("{} is in credit. The amount the lender owes you raises net worth.", tr.debt_entries[0].name));
        } else {
            bits.push("Debts in this figure are in net credit. The amount owed to you raises net worth.".to_owned());
        }
    }
    if tr.overdrafts.is_negative() {
        let ods: Vec<_> = report.overdrawn_assets.iter().filter(|(_, _, _, t)| tier.includes(*t)).collect();
        if ods.len() == 1 {
            bits.push(format!("{} reduces assets. Only positive balances appear in the charts.", ods[0].1));
        } else if ods.len() > 1 {
            let sum: Money = ods.iter().map(|(_, _, m, _)| m.abs()).sum();
            bits.push(format!("{} overdrawn accounts totaling {} reduce assets. Only positive balances appear in the charts.", ods.len(), sum.format(sym)));
        }
    }
    if !report.archived_recorded.is_empty() {
        let arch_in_tier: Vec<_> = tr.asset_entries.iter().chain(&tr.debt_entries).filter(|e| e.archived).collect();
        if arch_in_tier.len() == 1 {
            bits.push(format!("{} is archived. Its recorded balance still counts.", arch_in_tier[0].name));
        } else if arch_in_tier.len() > 1 {
            bits.push(format!("{} archived accounts still count in this figure.", arch_in_tier.len()));
        }
    }
    if tr.asset_entries.is_empty() && !tr.debt_entries.is_empty() {
        let name = if tr.debt_entries.len() == 1 { tr.debt_entries[0].name.as_str() } else { "Debts" };
        let verb = if tr.debt_entries.len() == 1 { "counts" } else { "count" };
        bits.push(format!("No {} assets. {name} still {verb}.", tier.name().to_lowercase()));
    }
    if tr.net.is_negative() && tr.debt_entries.len() == 1 && tr.assets.is_positive() {
        bits.push(format!("{} exceeds your assets by {}.", tr.debt_entries[0].name, tr.net.abs().format(sym)));
    }
    match tier {
        Tier::Total => {
            if bits.is_empty() && !compact {
                bits.push("This is the same net worth shown on the sidebar\u{2019}s Overview screen.".to_owned());
            }
        }
        Tier::Liquid | Tier::Investable => {
            let all_debts = &report.tier(Tier::Total).debt_entries;
            let all_assets = &report.tier(Tier::Total).asset_entries;
            let excluded_assets: Vec<_> = all_assets.iter().filter(|e| !tier.includes(e.starts_at)).collect();
            let excluded_debts: Vec<_> = all_debts.iter().filter(|e| !tier.includes(e.starts_at)).collect();

            // Customized debts included in this tier (e.g. a loan moved to Investable or Liquid).
            let custom_inc: Vec<&TierEntry> = match tier {
                Tier::Investable => tr.debt_entries.iter().filter(|d| d.starts_at == Tier::Investable).collect(),
                Tier::Liquid => tr.debt_entries.iter().filter(|d| d.starts_at != Tier::default_for(d.category)).collect(),
                Tier::Total => Vec::new(),
            };
            let scope = if tier == Tier::Investable { "investable and total" } else { "all three figures" };
            let (inc_credit, inc_owed): (Vec<&TierEntry>, Vec<&TierEntry>) = custom_inc.into_iter().partition(|d| d.amount.is_negative());
            if !inc_owed.is_empty() {
                bits.push(named_debts_sentence(&inc_owed, "customized debts", "reduce", scope));
            }
            if !inc_credit.is_empty() {
                bits.push(named_debts_sentence(&inc_credit, "customized credits", "add to", scope));
            }
            let has_custom_inc = !inc_owed.is_empty() || !inc_credit.is_empty();

            // Debts excluded from this tier, grouped accurately by their resolved starts_at.
            let inv_only: Vec<&TierEntry> = excluded_debts.iter().copied().filter(|d| d.starts_at == Tier::Investable).collect();
            let tot_only: Vec<&TierEntry> = excluded_debts.iter().copied().filter(|d| d.starts_at == Tier::Total).collect();
            if !inv_only.is_empty() {
                bits.push(named_debts_sentence(&inv_only, "excluded debts", "count toward", "investable and total"));
            }
            if !tot_only.is_empty() {
                let verb = if has_custom_inc && tot_only.iter().all(|d| !d.amount.is_negative()) { "reduce" } else { "count toward" };
                bits.push(total_only_debts_sentence(all_debts, &tot_only, verb));
            }

            let excl_ret: Vec<&TierEntry> = excluded_assets.iter().copied().filter(|a| a.category == AccountCategory::Retirement).collect();
            let all_ret_excluded = !excl_ret.is_empty()
                && all_assets.iter().filter(|a| a.category == AccountCategory::Retirement).all(|a| !tier.includes(a.starts_at));
            if tier == Tier::Liquid && !excl_ret.is_empty() {
                if all_ret_excluded {
                    bits.push("Retirement accounts are outside liquid net worth.".to_owned());
                } else if excl_ret.len() == 1 {
                    bits.push(format!("{} is outside liquid net worth.", excl_ret[0].name));
                } else if excl_ret.len() == 2 {
                    bits.push(format!("{} and {} are outside liquid net worth.", excl_ret[0].name, excl_ret[1].name));
                } else {
                    bits.push(format!("{} retirement accounts are outside liquid net worth.", excl_ret.len()));
                }
            } else if !excluded_assets.is_empty() && bits.is_empty() {
                let n = excluded_assets.len();
                let all_tot = excluded_assets.iter().all(|a| a.starts_at == Tier::Total);
                let all_inv = excluded_assets.iter().all(|a| a.starts_at == Tier::Investable);
                let target = if all_tot {
                    "total net worth"
                } else if all_inv {
                    "investable and total net worth"
                } else {
                    "later figures"
                };
                bits.push(format!("{n} other asset{} {} toward {target}.", plural_s(n), count_verb(n)));
            }
        }
    }
    bits.join(" ")
}

fn plural_s(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn count_verb(n: usize) -> &'static str {
    if n == 1 { "counts" } else { "count" }
}

fn debt_display_name(d: &TierEntry, first: bool) -> &str {
    if d.category == AccountCategory::Mortgage && d.name.eq_ignore_ascii_case("mortgage") {
        if first { "The mortgage" } else { "the mortgage" }
    } else {
        d.name.as_str()
    }
}

fn named_debts_sentence(list: &[&TierEntry], many_noun: &str, verb_plural: &str, scope: &str) -> String {
    let verb = if list.len() == 1 {
        match verb_plural {
            "reduce" => "reduces",
            "add to" => "adds to",
            _ => "counts toward",
        }
    } else {
        verb_plural
    };
    if list.len() <= 2 {
        let names: Vec<&str> = list.iter().enumerate().map(|(i, d)| debt_display_name(d, i == 0)).collect();
        let joined = match names.as_slice() {
            [a] => (*a).to_owned(),
            [a, b] => format!("{a} and {b}"),
            _ => String::new(),
        };
        format!("{joined} {verb} {scope}.")
    } else {
        let n = list.len();
        format!("{n} {many_noun} {verb_plural} {scope}.")
    }
}

fn total_only_debts_sentence(all_debts: &[TierEntry], tot_only: &[&TierEntry], verb_plural: &str) -> String {
    let all_loans_tot = all_debts.iter().filter(|d| d.category == AccountCategory::Loan).all(|d| d.starts_at == Tier::Total);
    let all_mortgages_tot = all_debts.iter().filter(|d| d.category == AccountCategory::Mortgage).all(|d| d.starts_at == Tier::Total);
    let all_other_tot = all_debts.iter().filter(|d| d.category == AccountCategory::OtherLiability).all(|d| d.starts_at == Tier::Total);
    let all_default_tot = tot_only.iter().all(|d| d.starts_at == Tier::default_for(d.category));
    if all_default_tot && all_loans_tot && all_mortgages_tot && all_other_tot {
        let loans = tot_only.iter().filter(|d| d.category == AccountCategory::Loan).count();
        let mortgages = tot_only.iter().filter(|d| d.category == AccountCategory::Mortgage).count();
        let others = tot_only.iter().filter(|d| d.category == AccountCategory::OtherLiability).count();
        let v1 = if verb_plural == "reduce" { "reduces" } else { "counts toward" };
        if loans > 0 && mortgages > 0 && others == 0 {
            return format!("Loans and mortgages {verb_plural} total only.");
        }
        if loans == 0 && mortgages == 1 && others == 0 {
            return format!("The mortgage {v1} total only.");
        }
        if loans == 0 && mortgages > 1 && others == 0 {
            return format!("Mortgages {verb_plural} total only.");
        }
        if loans == 1 && mortgages == 0 && others == 0 {
            return format!("The loan {v1} total only.");
        }
        if loans > 1 && mortgages == 0 && others == 0 {
            return format!("Loans {verb_plural} total only.");
        }
    }
    named_debts_sentence(tot_only, "excluded debts", verb_plural, "total only")
}
