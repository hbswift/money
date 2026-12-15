//! Net worth's scenes for Holdings across accounts (B8: windows 51–56 and the chapter's other
//! states), on the placed household with holdings (`demo_more::held`).

use super::Tab;
use crate::app::{App, Route, Scene};
use crate::model::demo_more::held;
use crate::model::holdings::HoldingInput;
use crate::model::portfolio::{By, KindKey};
use crate::model::{AccountCategory, Data, Money};

fn holdings(s: &mut App, data: Data) {
    *s = App::scene(data, Route::NetWorth);
    s.networth.tab = Tab::Holdings;
}

fn acct(d: &Data, name: &str) -> Option<crate::model::AccountId> {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id)
}

pub const SCENES: &[Scene] = &[
    ("networth-holdings", |s| holdings(s, held())),
    ("networth-holdings-kind", |s| {
        holdings(s, held());
        s.networth.portfolio.by = By::Kind;
    }),
    ("networth-holdings-vti", |s| {
        holdings(s, held());
        s.networth.portfolio.group = Some("ticker:VTI".into());
    }),
    ("networth-holdings-balances", |s| {
        holdings(s, held());
        s.networth.portfolio.review = true;
    }),
    // Brokerage left blank in the latest snapshot: its last balance is an older one.
    ("networth-holdings-balances-dates", |s| {
        let mut d = held();
        let brokerage = acct(&d, "Brokerage");
        if let Some(snap) = d.snapshots.last_mut() {
            snap.balances.retain(|b| Some(b.account) != brokerage);
        }
        holdings(s, d);
        s.networth.portfolio.review = true;
    }),
    // VTI's page with no value or price entered anywhere (Gemini round 3, 7; Astra 16).
    ("networth-holdings-vti-unpriced", |s| {
        let mut d = held();
        for h in d.holdings.iter_mut().filter(|h| h.ticker == "VTI") {
            h.value = Money::ZERO;
            h.quote = None;
        }
        holdings(s, d);
        s.networth.portfolio.group = Some("ticker:VTI".into());
    }),
    ("networth-holdings-empty", |s| {
        let mut d = held();
        d.holdings.clear();
        holdings(s, d);
    }),
    ("networth-holdings-debts-only", |s| {
        // Every holding belongs to an account made a debt: the empty state alone, no controls.
        let mut d = held();
        let with: Vec<crate::model::AccountId> = d.holdings.iter().map(|h| h.account).collect();
        for id in with {
            if let Some(name) = d.account(id).map(|a| a.name.clone()) {
                d.update_account(id, &name, crate::model::AccountCategory::Loan);
            }
        }
        holdings(s, d);
    }),
    ("networth-holdings-account", |s| {
        let mut d = held();
        d.holdings.clear();
        holdings(s, d);
        s.networth.portfolio.choose = acct(&s.data, "Brokerage");
    }),
    ("networth-holdings-no-assets", |s| {
        let mut d = held();
        d.holdings.clear();
        d.accounts.retain(|a| a.is_liability());
        holdings(s, d);
        s.networth.portfolio.choose = Some(crate::model::AccountId::default());
    }),
    ("networth-holdings-one", |s| {
        let mut d = held();
        let keep = d.holdings.iter().find(|h| h.ticker == "VXUS").map(|h| h.id);
        d.holdings.retain(|h| Some(h.id) == keep);
        holdings(s, d);
    }),
    ("networth-holdings-zero", |s| {
        let mut d = held();
        for h in &mut d.holdings {
            h.value = Money::ZERO;
        }
        holdings(s, d);
    }),
    ("networth-holdings-mixed", |s| {
        let mut d = held();
        if let (Some(b), Some(r)) = (acct(&d, "Brokerage"), acct(&d, "Roth IRA")) {
            for a in [b, r] {
                d.add_holding(a, HoldingInput { name: "Cash reserve".into(), value: Money::from_cents(50_000), ..Default::default() });
            }
            d.add_holding(b, HoldingInput { coin: "bitcoin".into(), quantity: crate::model::holdings::Quantity::parse("0.01").unwrap_or_default(), value: Money::from_cents(90_000), ..Default::default() });
        }
        holdings(s, d);
    }),
    ("networth-holdings-metals", |s| {
        let mut d = held();
        if let Some(b) = acct(&d, "Brokerage") {
            use crate::model::holdings::{Metal, Quantity, WeightUnit};
            d.add_holding(b, HoldingInput { metal: Some(Metal::Gold), unit: WeightUnit::TroyOunce, quantity: Quantity::parse("1").unwrap_or_default(), value: Money::from_cents(265_000), ..Default::default() });
            d.add_holding(b, HoldingInput { metal: Some(Metal::Gold), unit: WeightUnit::Gram, quantity: Quantity::parse("31.1034768").unwrap_or_default(), value: Money::from_cents(265_000), ..Default::default() });
        }
        holdings(s, d);
    }),
    ("networth-holdings-kind-ticker", |s| {
        holdings(s, held());
        s.networth.portfolio.kind = Some(KindKey::Ticker);
    }),
    ("networth-holdings-price-differs", |s| {
        let mut d = held();
        let roth = acct(&d, "Roth IRA");
        if let Some(h) = d.holdings.iter_mut().find(|h| h.ticker == "VTI" && Some(h.account) == roth) {
            h.value = Money::from_cents(2_900_000);
        }
        holdings(s, d);
        s.networth.portfolio.group = Some("ticker:VTI".into());
    }),
    ("networth-holdings-foreign", |s| holdings(s, held())),
    ("networth-holdings-archived", |s| {
        let mut d = held();
        if let Some(a) = d.accounts.iter_mut().find(|a| a.name == "Roth IRA") {
            a.archived = true;
        }
        holdings(s, d);
    }),
    ("networth-holdings-balanced", |s| {
        let mut d = held();
        let r = d.holdings_review();
        if let Some(last) = d.snapshots.last_mut() {
            for x in r {
                if let Some(b) = last.balances.iter_mut().find(|b| b.account == x.account) {
                    b.amount = x.holdings;
                }
            }
        }
        holdings(s, d);
    }),
    ("networth-holdings-unrecorded", |s| {
        let mut d = held();
        let roth = acct(&d, "Roth IRA");
        for snap in &mut d.snapshots {
            snap.balances.retain(|b| Some(b.account) != roth);
        }
        holdings(s, d);
    }),
    ("networth-holdings-long", |s| {
        let mut d = held();
        for i in 0..8 {
            let a = d.add_account(&format!("Brokerage {i}"), AccountCategory::Investment);
            d.add_holding(a, HoldingInput { ticker: format!("FUND{i}"), name: format!("Index fund number {i} with a long descriptive name"), quantity: crate::model::holdings::Quantity::parse("10").unwrap_or_default(), value: Money::from_cents(100_000 + i * 1_000), ..Default::default() });
        }
        holdings(s, d);
    }),
];
