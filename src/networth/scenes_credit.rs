//! Headless scenes for credit card limits and utilization.

use crate::app::{App, Route, Scene};
use crate::model::{AccountCategory, AccountId, Balance, Data, Money};

fn id(d: &Data, name: &str) -> AccountId {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_default()
}

/// The demo with three cards, all with limits: Visa Signature, Travel Plus and Store card,
/// the last owing `store` (or not in the latest snapshot).
pub(super) fn cards(store: Option<Money>) -> Data {
    let mut d = crate::model::demo_more::placed();
    let visa = id(&d, "Visa Signature");
    d.set_credit_limit(visa, Some(Money::from_units(6_000)));
    for (name, limit, owed) in [("Travel Plus", 10_000, Some(Money::from_units(1_200))), ("Store card", 4_000, store)] {
        let account = d.add_account(name, AccountCategory::CreditCard);
        d.set_credit_limit(account, Some(Money::from_units(limit)));
        if let (Some(amount), Some(latest)) = (owed, d.snapshots.last_mut()) {
            latest.balances.push(Balance { account, amount, by: Default::default() });
        }
    }
    d
}

fn page(s: &mut App, data: Data, name: &str) {
    *s = App::scene(data, Route::NetWorth);
    s.networth.tab = super::Tab::Accounts;
    s.networth.account = Some(id(&s.data, name));
}

pub const SCENES: &[Scene] = &[
    ("networth-cards", |s| *s = App::scene(cards(Some(Money::from_units(1_000))), Route::NetWorth)),
    ("networth-cards-over", |s| *s = App::scene(cards(Some(Money::from_units(21_000))), Route::NetWorth)),
    ("networth-cards-partial", |s| *s = App::scene(cards(None), Route::NetWorth)),
    ("networth-cards-unavailable", |s| {
        let mut data = cards(None);
        for name in ["Visa Signature", "Travel Plus"] {
            let card = id(&data, name);
            data.set_credit_limit(card, None);
        }
        *s = App::scene(data, Route::NetWorth);
    }),
    ("networth-card", |s| page(s, cards(Some(Money::from_units(1_000))), "Visa Signature")),
    ("networth-card-over", |s| page(s, cards(Some(Money::from_units(4_320))), "Store card")),
    ("networth-card-credit", |s| {
        let mut data = crate::model::demo_more::overpaid();
        let visa = id(&data, "Visa Signature");
        data.set_credit_limit(visa, Some(Money::from_units(6_000)));
        page(s, data, "Visa Signature");
    }),
    // Its newest balance is from the snapshot before the latest: the limit, no utilization.
    ("networth-card-stale", |s| {
        let mut data = cards(None);
        let visa = id(&data, "Visa Signature");
        data.snapshots.last_mut().into_iter().for_each(|latest| latest.balances.retain(|b| b.account != visa));
        page(s, data, "Visa Signature");
    }),
    ("networth-card-no-balance", |s| page(s, cards(None), "Store card")),
    ("networth-card-add", |s| {
        *s = App::scene(cards(None), Route::NetWorth);
        s.open_add_account();
        if let Some(f) = &mut s.networth.add {
            f.name.set_text("Everyday Visa");
            f.category = AccountCategory::CreditCard;
            f.balance.set_text("2400");
            f.credit_limit.set_text("6000");
        }
    }),
    ("networth-card-add-invalid", |s| {
        *s = App::scene(cards(None), Route::NetWorth);
        s.open_add_account();
        if let Some(f) = &mut s.networth.add {
            f.name.set_text("Everyday Visa");
            f.category = AccountCategory::CreditCard;
            f.credit_limit.set_text("0");
        }
        s.submit_add_account();
    }),
    ("networth-card-edit", |s| {
        page(s, cards(None), "Visa Signature");
        s.open_edit_account(id(&s.data, "Visa Signature"));
    }),
];
