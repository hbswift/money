//! Plain-English debt-rule and membership summaries derived from [`OverviewReport`].

use super::report::{OverviewReport, TierEntry};
use super::{AssetClass, Tier};
use crate::model::accounts::AccountCategory;

impl OverviewReport {
    /// Generates the one-line debt rule from actual recorded liabilities (and overdrafts)
    /// and their resolved tiers.
    pub fn debt_summary(&self, sym: crate::model::MoneyFmt<'_>) -> String {
        let debts = &self.tier(Tier::Total).debt_entries;
        let overdrafts = &self.overdrawn_assets;
        if debts.is_empty() && (overdrafts.is_empty() || sym.is_hidden()) {
            let assets = &self.tier(Tier::Total).asset_entries;
            if !sym.is_hidden()
                && assets.len() >= 2
                && assets.iter().all(|a| {
                    a.amount.is_positive()
                        && a.primary_class == Some(AssetClass::Cash)
                        && a.split.is_none()
                        && a.starts_at == Tier::Liquid
                })
            {
                return "No debts recorded. All of your cash counts in each figure.".to_owned();
            }
            return "No debts recorded.".to_owned();
        }
        if !overdrafts.is_empty() && !sym.is_hidden() {
            if overdrafts.len() == 1
                && debts.len() == 1
                && overdrafts[0].3 == Tier::Liquid
                && debts[0].starts_at == Tier::Liquid
                && !debts[0].amount.is_negative()
            {
                return format!("Your overdraft and {} reduce all three figures.", debts[0].name);
            }
            let od_sum: crate::model::Money = overdrafts.iter().map(|(_, _, m, _)| m.abs()).sum();
            let od_sentence = if overdrafts.len() == 1 {
                let scope = match overdrafts[0].3 {
                    Tier::Liquid => "all three figures",
                    Tier::Investable => "investable and total",
                    Tier::Total => "total net worth only",
                };
                if debts.is_empty() {
                    format!("Your {} overdraft reduces {scope}.", overdrafts[0].1)
                } else {
                    format!("Your {} overdraft ({}) also reduces {scope}.", overdrafts[0].1, od_sum.format(sym))
                }
            } else if debts.is_empty() {
                format!("{} overdrawn accounts totaling {} reduce net worth.", overdrafts.len(), od_sum.format(sym))
            } else {
                format!("{} overdrawn accounts totaling {} also reduce net worth.", overdrafts.len(), od_sum.format(sym))
            };
            if debts.is_empty() {
                return od_sentence;
            }
            let base = self.liabilities_summary(debts, sym);
            let sep = if base.ends_with('.') { " " } else { ". " };
            return format!("{base}{sep}{od_sentence}");
        }
        self.liabilities_summary(debts, sym)
    }

    fn liabilities_summary(&self, debts: &[TierEntry], sym: crate::model::MoneyFmt<'_>) -> String {
        if debts.len() == 1 {
            let d = &debts[0];
            let scope = match d.starts_at {
                Tier::Liquid => "all three figures",
                Tier::Investable => "investable and total",
                Tier::Total => "total net worth only",
            };
            if sym.is_hidden() {
                return format!("{} is included in {scope}.", d.name);
            }
            if d.amount.is_negative() {
                return format!("Your {} credit adds to {scope}.", d.name);
            }
            if d.category == AccountCategory::Mortgage && d.starts_at == Tier::Total && d.name.eq_ignore_ascii_case("mortgage") {
                return "The mortgage reduces total net worth only.".to_owned();
            }
            return format!("{} reduces {scope}.", d.name);
        }
        // Multiple debts: if any individual debt is in credit, use exact per-tier figures.
        if !sym.is_hidden() && debts.iter().any(|d| d.amount.is_negative()) {
            return self.fallback_debt_summary(sym);
        }
        let all_default = debts.iter().all(|d| d.starts_at == Tier::default_for(d.category));
        if all_default {
            return default_debts_sentence(debts);
        }
        // Exceptions present: try a concise naming sentence, else exact per-tier fallback.
        if let Some(named) = exception_debts_sentence(debts) {
            return named;
        }
        self.fallback_debt_summary(sym)
    }

    /// Concise accessible summary of which assets and debts participate in `tier`.
    pub fn tier_membership_summary(&self, tier: Tier, sym: crate::model::MoneyFmt<'_>) -> String {
        let tr = self.tier(tier);
        let assets = summarize_entries(&tr.asset_entries, "asset", "assets");
        let (owed_list, credit_list): (Vec<TierEntry>, Vec<TierEntry>) = if sym.is_hidden() {
            (tr.debt_entries.clone(), Vec::new())
        } else {
            (
                tr.debt_entries.iter().filter(|d| !d.amount.is_negative()).cloned().collect(),
                tr.debt_entries.iter().filter(|d| d.amount.is_negative()).cloned().collect(),
            )
        };
        let owed = summarize_entries(&owed_list, "debt", "debts");
        let credit = summarize_entries(&credit_list, "credit", "credits");
        let mut parts = Vec::new();
        match assets {
            Some(a) => parts.push(format!("Includes {a}")),
            None if owed.is_some() || credit.is_some() => parts.push("No assets".to_owned()),
            None => return "No recorded accounts.".to_owned(),
        }
        if let Some(d) = owed {
            parts.push(if sym.is_hidden() { format!("and {d}") } else { format!("less {d}") });
        }
        if let Some(c) = credit {
            if credit_list.len() <= 3 {
                parts.push(format!("plus {c} credit"));
            } else {
                parts.push(format!("plus {c}"));
            }
        }
        if parts.len() == 1 {
            parts.push("no debts".to_owned());
        }
        format!("{}.", parts.join(", "))
    }

    fn fallback_debt_summary(&self, sym: crate::model::MoneyFmt<'_>) -> String {
        let fmt = |t: Tier| {
            if sym.is_hidden() {
                return crate::model::MASK.to_owned();
            }
            let d = self.tier(t).debts;
            if d.is_negative() {
                format!("{} credit", d.abs().format(sym))
            } else {
                d.format(sym)
            }
        };
        let head = if sym.is_hidden() { "Debts" } else { "Debts deducted" };
        format!(
            "{head} \u{b7} Liquid {} \u{b7} Investable {} \u{b7} Total {}",
            fmt(Tier::Liquid),
            fmt(Tier::Investable),
            fmt(Tier::Total)
        )
    }
}

fn summarize_entries(entries: &[TierEntry], singular: &str, plural: &str) -> Option<String> {
    match entries.len() {
        0 => None,
        1..=3 => {
            let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
            Some(join_words(&names))
        }
        n => {
            let mut cats: Vec<&str> = Vec::new();
            for e in entries {
                let lbl = e.category.label();
                if !cats.contains(&lbl) {
                    cats.push(lbl);
                }
            }
            let noun = if n == 1 { singular } else { plural };
            Some(format!("{n} {noun} ({})", cats.join(", ")))
        }
    }
}

fn default_debts_sentence(debts: &[TierEntry]) -> String {
    let cards: Vec<_> = debts.iter().filter(|d| d.category == AccountCategory::CreditCard).collect();
    let loans = debts.iter().filter(|d| d.category == AccountCategory::Loan).count();
    let mortgages = debts.iter().filter(|d| d.category == AccountCategory::Mortgage).count();
    let others = debts.iter().filter(|d| d.category == AccountCategory::OtherLiability).count();
    let mut parts = Vec::new();
    if !cards.is_empty() {
        parts.push("Credit cards reduce all three figures.".to_owned());
    }
    let mut total_kinds = Vec::new();
    if loans > 0 {
        total_kinds.push(if loans == 1 && mortgages == 0 && others == 0 { "The loan" } else { "loans" });
    }
    if mortgages > 0 {
        total_kinds.push(if mortgages == 1 && loans == 0 && others == 0 { "The mortgage" } else { "mortgages" });
    }
    if others > 0 {
        total_kinds.push("other debts");
    }
    if !total_kinds.is_empty() {
        let joined = join_words(&total_kinds);
        let cap = capitalize(&joined);
        let verb = if total_kinds.len() == 1 && joined.starts_with("The ") { "reduces" } else { "reduce" };
        let only = if cards.is_empty() { "total net worth only" } else { "total only" };
        parts.push(format!("{cap} {verb} {only}."));
    }
    parts.join(" ")
}

fn exception_debts_sentence(debts: &[TierEntry]) -> Option<String> {
    // If two debts share a name across different tiers (e.g. an archived card and a new active
    // card with the same name), naming them would read ambiguously — fall back to exact amounts.
    for (i, a) in debts.iter().enumerate() {
        for b in &debts[i + 1..] {
            if a.starts_at != b.starts_at && a.name.eq_ignore_ascii_case(&b.name) {
                return None;
            }
        }
    }
    let liq: Vec<_> = debts.iter().filter(|d| d.starts_at == Tier::Liquid).collect();
    let inv: Vec<_> = debts.iter().filter(|d| d.starts_at == Tier::Investable).collect();
    let tot: Vec<_> = debts.iter().filter(|d| d.starts_at == Tier::Total).collect();
    let mut parts = Vec::new();
    let describe = |list: &[&TierEntry], default_group: Option<&str>, scope: &str| -> Option<String> {
        if list.is_empty() {
            return None;
        }
        let all_def = list.iter().all(|d| d.starts_at == Tier::default_for(d.category));
        if let Some(group) = default_group
            && all_def
            && list.len() >= 2
        {
            return Some(format!("{group} reduce {scope}."));
        }
        if list.len() > 2 {
            return None;
        }
        let names: Vec<&str> = list.iter().map(|d| d.name.as_str()).collect();
        let verb = if list.len() == 1 { "reduces" } else { "reduce" };
        Some(format!("{} {verb} {scope}.", join_words(&names)))
    };
    if !liq.is_empty() {
        let group = liq.iter().all(|d| d.category == AccountCategory::CreditCard).then_some("Credit cards");
        parts.push(describe(&liq, group, "all three")?);
    }
    if !inv.is_empty() {
        parts.push(describe(&inv, None, "investable and total")?);
    }
    if !tot.is_empty() {
        let group = (!inv.is_empty() || !liq.is_empty()).then_some("Other debts");
        parts.push(describe(&tot, group, "total only")?);
    }
    let out = parts.join(" ");
    (out.len() <= 135).then_some(out)
}

pub(crate) fn join_words(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [a] => (*a).to_owned(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

pub(crate) fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
    }
}
