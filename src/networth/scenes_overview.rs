//! Headless scenes for Net worth › Overview (windows 123–170; 171 is the rejected alternative).

use super::{OverviewPage, OverviewTip, Tab};
use crate::app::{App, Route, Scene};
use crate::model::tiers::{AssetClass, Breakdown, ClassSplit, Tier};
use crate::model::{AccountId, Data, Date, LEVEL, Money, household};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(crate::model::demo::today)
}

fn acc(d: &Data, name: &str) -> Option<AccountId> {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id)
}

/// Home with Brokerage split 50% Taxable / 50% Commodities (windows 123–130, 137, 164–170).
pub fn home_split() -> Data {
    let mut d = household::household();
    if let Some(id) = acc(&d, "Brokerage") {
        d.set_breakdown(
            id,
            Some(Breakdown {
                starts_at: None,
                asset_class: None,
                split: Some(ClassSplit { second_class: AssetClass::Commodities, share_bps: 5000 }),
            }),
        );
    }
    d
}

fn keep_accounts(mut d: Data, names: &[&str]) -> Data {
    let ids: Vec<AccountId> = d.accounts.iter().filter(|a| names.contains(&a.name.as_str())).map(|a| a.id).collect();
    d.accounts.retain(|a| ids.contains(&a.id));
    for s in &mut d.snapshots {
        s.balances.retain(|b| ids.contains(&b.account));
    }
    d
}

fn set_latest(d: &mut Data, name: &str, amount: Option<Money>) {
    let Some(id) = acc(d, name) else { return };
    if let Some(last) = d.snapshots.last_mut() {
        last.balances.retain(|b| b.account != id);
        if let Some(amt) = amount {
            last.balances.push(crate::model::Balance { account: id, amount: amt, by: Default::default() });
        }
    }
}

fn overview(s: &mut App, data: Data) {
    *s = App::scene(data, Route::NetWorth);
    s.networth.tab = Tab::Overview;
}

pub const SCENES: &[Scene] = &[
    ("networth-overview", |s| overview(s, home_split())),
    // A first balance in a new book, before there is any history to chart.
    ("networth-overview-one-cash", |s| {
        let mut data = Data::new_file();
        let cash = data.add_account("Checking", crate::model::AccountCategory::Cash);
        data.record_balance(crate::model::demo::today(), cash, Money::from_units(25_000));
        overview(s, data);
    }),
    ("networth-overview-liquid", |s| {
        overview(s, home_split());
        s.networth.overview_page = Some(OverviewPage::Tier(Tier::Liquid));
    }),
    ("networth-overview-investable", |s| {
        overview(s, home_split());
        s.networth.overview_page = Some(OverviewPage::Tier(Tier::Investable));
    }),
    ("networth-overview-total", |s| {
        overview(s, home_split());
        s.networth.overview_page = Some(OverviewPage::Tier(Tier::Total));
    }),
    ("networth-overview-commodities", |s| {
        overview(s, home_split());
        s.networth.overview_page = Some(OverviewPage::Class(AssetClass::Commodities));
    }),
    ("networth-overview-retirement", |s| {
        overview(s, home_split());
        s.networth.overview_page = Some(OverviewPage::Class(AssetClass::Retirement));
    }),
    ("networth-overview-definitions", |s| {
        overview(s, home_split());
        s.networth.overview_tip = Some(OverviewTip::Definitions);
    }),
    ("networth-overview-shares", |s| {
        overview(s, home_split());
        s.networth.overview_tip = Some(OverviewTip::Classes);
    }),
    ("networth-overview-first-look", |s| overview(s, household::household())),
    ("networth-overview-review", |s| {
        overview(s, household::household());
        s.networth.overview_page = Some(OverviewPage::Review);
    }),
    ("networth-overview-brokerage", |s| {
        overview(s, household::household());
        s.networth.overview_page = Some(OverviewPage::Review);
        if let Some(id) = acc(&s.data, "Brokerage") {
            s.open_choices_direct(id, None);
        }
    }),
    ("networth-overview-choices-info", |s| {
        overview(s, household::household());
        s.networth.overview_page = Some(OverviewPage::Review);
        if let Some(id) = acc(&s.data, "Brokerage") {
            s.open_choices_direct(id, None);
            s.networth.overview_tip = Some(OverviewTip::Choices);
        }
    }),
    ("networth-overview-class-picker", |s| {
        overview(s, household::household());
        s.networth.overview_page = Some(OverviewPage::Review);
        if let Some(id) = acc(&s.data, "Brokerage") {
            s.open_choices_direct(id, None);
            if let Some(ed) = &mut s.networth.choices {
                ed.split_on = true;
                ed.second_menu.open();
            }
        }
    }),
    ("networth-overview-split", |s| {
        overview(s, household::household());
        s.networth.overview_page = Some(OverviewPage::Review);
        if let Some(id) = acc(&s.data, "Brokerage") {
            s.open_choices_direct(id, None);
            if let Some(ed) = &mut s.networth.choices {
                ed.split_on = true;
                ed.second_class = Some(AssetClass::Commodities);
                ed.share_edit = rune::TextEdit::new("50");
            }
        }
    }),
    ("networth-overview-invalid", |s| {
        overview(s, household::household());
        s.networth.overview_page = Some(OverviewPage::Review);
        if let Some(id) = acc(&s.data, "Brokerage") {
            s.open_choices_direct(id, None);
            if let Some(ed) = &mut s.networth.choices {
                ed.split_on = true;
                ed.second_class = Some(AssetClass::Commodities);
                ed.share_edit = rune::TextEdit::new("100");
                let _ = ed.validate();
            }
        }
    }),
    ("networth-overview-review-split", |s| {
        overview(s, home_split());
        s.networth.overview_page = Some(OverviewPage::Review);
    }),
    ("networth-overview-defaults", |s| {
        overview(s, home_split());
        s.networth.overview_page = Some(OverviewPage::Review);
        if let Some(id) = acc(&s.data, "Brokerage") {
            s.open_choices_direct(id, None);
            if let Some(ed) = &mut s.networth.choices {
                ed.reset_to_defaults();
            }
        }
    }),
    ("networth-overview-add-account", |s| {
        overview(s, household::household());
        s.open_add_account();
        if let Some(f) = &mut s.networth.add {
            f.name.set_text("12-month CD");
        }
    }),
    ("networth-overview-cd", |s| {
        overview(s, household::household());
        s.open_add_account();
        if let Some(f) = &mut s.networth.add {
            f.name.set_text("12-month CD");
        }
        s.open_choices_from_add();
        if let Some(ed) = &mut s.networth.choices {
            ed.starts_at = Tier::Investable;
        }
    }),
    ("networth-overview-applied", |s| {
        overview(s, household::household());
        s.open_add_account();
        if let Some(f) = &mut s.networth.add {
            f.name.set_text("12-month CD");
            f.breakdown = Some(Breakdown { starts_at: Some(Tier::Investable), ..Default::default() });
        }
    }),
    ("networth-overview-edit-account", |s| {
        overview(s, home_split());
        s.networth.overview_page = Some(OverviewPage::Review);
        if let Some(id) = acc(&s.data, "Brokerage") {
            s.open_edit_account(id);
        }
    }),
    ("networth-overview-loan-choice", |s| {
        overview(s, household::household());
        s.networth.overview_page = Some(OverviewPage::Review);
        if let Some(id) = acc(&s.data, "Student Loan") {
            s.open_choices_direct(id, None);
            if let Some(ed) = &mut s.networth.choices {
                ed.starts_at = Tier::Investable;
            }
        }
    }),
    ("networth-overview-loan-result", |s| {
        let mut d = household::household();
        if let Some(id) = acc(&d, "Student Loan") {
            d.set_breakdown(id, Some(Breakdown { starts_at: Some(Tier::Investable), ..Default::default() }));
        }
        overview(s, d);
    }),
    ("networth-overview-loan-detail", |s| {
        let mut d = household::household();
        if let Some(id) = acc(&d, "Student Loan") {
            d.set_breakdown(id, Some(Breakdown { starts_at: Some(Tier::Investable), ..Default::default() }));
        }
        overview(s, d);
        s.networth.overview_page = Some(OverviewPage::Tier(Tier::Investable));
    }),
    ("networth-overview-gold-choice", |s| {
        let mut d = keep_accounts(household::household(), &["Everyday Checking", "Brokerage", "Visa Signature"]);
        if let Some(id) = acc(&d, "Brokerage") {
            d.update_account(id, "Gold reserve", crate::model::AccountCategory::Investment);
            overview(s, d);
            s.networth.overview_page = Some(OverviewPage::Review);
            s.open_choices_direct(id, None);
            if let Some(ed) = &mut s.networth.choices {
                ed.starts_at = Tier::Investable;
                ed.primary_class = AssetClass::Commodities;
            }
        }
    }),
    ("networth-overview-gold-saved", |s| {
        let mut d = keep_accounts(household::household(), &["Everyday Checking", "Brokerage", "Visa Signature"]);
        if let Some(id) = acc(&d, "Brokerage") {
            d.update_account(id, "Gold reserve", crate::model::AccountCategory::Investment);
            d.set_breakdown(
                id,
                Some(Breakdown { starts_at: Some(Tier::Investable), asset_class: Some(AssetClass::Commodities), split: None }),
            );
        }
        overview(s, d);
    }),
    ("networth-overview-empty", |s| overview(s, Data::new_file())),
    ("networth-overview-no-snapshot", |s| overview(s, super::scenes::accounts_only())),
    ("networth-overview-one", |s| {
        let mut d = household::household();
        if let Some(last) = d.snapshots.pop() {
            d.snapshots = vec![last];
        }
        overview(s, d);
    }),
    ("networth-overview-cash", |s| {
        let d = keep_accounts(household::household(), &["Everyday Checking", "High-Yield Savings"]);
        overview(s, d);
    }),
    ("networth-overview-no-liquid", |s| {
        let d = keep_accounts(household::household(), &["401(k)", "Roth IRA", "Home", "Mortgage"]);
        overview(s, d);
    }),
    ("networth-overview-short", |s| {
        let mut d = keep_accounts(household::household(), &["Everyday Checking", "Visa Signature"]);
        set_latest(&mut d, "Visa Signature", Some(Money::from_cents(410_000)));
        overview(s, d);
    }),
    ("networth-overview-short-detail", |s| {
        let mut d = keep_accounts(household::household(), &["Everyday Checking", "Visa Signature"]);
        set_latest(&mut d, "Visa Signature", Some(Money::from_cents(410_000)));
        overview(s, d);
        s.networth.overview_page = Some(OverviewPage::Tier(Tier::Liquid));
    }),
    ("networth-overview-credit", |s| {
        let mut d = keep_accounts(household::household(), &["Everyday Checking", "High-Yield Savings", "Brokerage", "Visa Signature"]);
        set_latest(&mut d, "Visa Signature", Some(Money::from_cents(-12_000)));
        overview(s, d);
        s.networth.overview_page = Some(OverviewPage::Tier(Tier::Liquid));
    }),
    ("networth-overview-archive", |s| {
        let mut d = household::household();
        if let Some(id) = acc(&d, "High-Yield Savings") {
            d.set_archived(id, true);
        }
        overview(s, d);
    }),
    ("networth-overview-archived-detail", |s| {
        let mut d = household::household();
        if let Some(id) = acc(&d, "High-Yield Savings") {
            d.set_archived(id, true);
        }
        overview(s, d);
        s.networth.overview_page = Some(OverviewPage::Tier(Tier::Liquid));
    }),
    ("networth-overview-missing", |s| {
        let mut d = household::household();
        set_latest(&mut d, "Brokerage", None);
        overview(s, d);
    }),
    ("networth-overview-missing-review", |s| {
        let mut d = household::household();
        set_latest(&mut d, "Brokerage", None);
        overview(s, d);
        s.networth.overview_page = Some(OverviewPage::Review);
    }),
    ("networth-overview-overdrawn", |s| {
        let mut d = keep_accounts(household::household(), &["Everyday Checking", "High-Yield Savings", "Visa Signature"]);
        set_latest(&mut d, "Everyday Checking", Some(Money::from_cents(-25_000)));
        overview(s, d);
    }),
    ("networth-overview-debt", |s| {
        let d = keep_accounts(household::household(), &["Visa Signature"]);
        overview(s, d);
    }),
    ("networth-overview-zero", |s| {
        let mut d = keep_accounts(household::household(), &["Everyday Checking"]);
        set_latest(&mut d, "Everyday Checking", Some(Money::ZERO));
        overview(s, d);
    }),
    ("networth-overview-places", |s| {
        let mut d = crate::model::demo_more::placed();
        if let Some(id) = acc(&d, "Brokerage") {
            d.set_breakdown(
                id,
                Some(Breakdown {
                    starts_at: None,
                    asset_class: None,
                    split: Some(ClassSplit { second_class: AssetClass::Commodities, share_bps: 5000 }),
                }),
            );
        }
        overview(s, d);
        s.networth.overview_page = Some(OverviewPage::Tier(Tier::Liquid));
    }),
    ("networth-overview-newer", |s| {
        let mut d = home_split();
        d.level = LEVEL + 1;
        overview(s, d);
    }),
    ("networth-overview-newer-review", |s| {
        let mut d = home_split();
        d.level = LEVEL + 1;
        overview(s, d);
        s.networth.overview_page = Some(OverviewPage::Review);
    }),
    ("networth-overview-euro", |s| {
        let mut d = home_split();
        if let Some(eur) = crate::model::currency::CURRENCIES.iter().find(|c| c.code == "EUR") {
            d.set_currency(eur);
        }
        overview(s, d);
    }),
    ("networth-overview-chart-hover", |s| {
        overview(s, home_split());
        s.networth.hover = s.data.snapshots.iter().position(|sn| sn.date == on(2026, 2, 1));
    }),
    ("networth-overview-assets-and-debts", |s| {
        overview(s, home_split());
        s.networth.breakdown = true;
        s.networth.hover = s.data.snapshots.iter().position(|sn| sn.date == on(2026, 6, 1));
    }),
    ("networth-overview-earlier-comparison", |s| {
        overview(s, home_split());
        s.networth.compare.from = s.data.snapshot_on(on(2025, 12, 1)).map(|sn| sn.id);
        s.networth.compare.to = s.data.snapshot_on(on(2026, 8, 1)).map(|sn| sn.id);
    }),
];
