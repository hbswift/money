//! Headless scenes for this screen (`--scene <name>`): every distinct state.

use super::Tab;
use crate::app::{App, Route, Scene};
use crate::model::prices::Price;
use crate::model::{AccountCategory, Balance, Data, Money, demo};

pub const SCENES: &[Scene] = &[
    ("networth", |s| *s = App::scene(demo::data(), Route::NetWorth)),
    ("networth-empty", |s| *s = App::scene(Data::new_file(), Route::NetWorth)),
    ("networth-extreme", |s| *s = App::scene(demo::extreme(), Route::NetWorth)),
    ("networth-no-snapshot", |s| *s = App::scene(accounts_only(), Route::NetWorth)),
    ("networth-one-snapshot", |s| *s = App::scene(one_snapshot(), Route::NetWorth)),
    ("networth-negative", |s| {
        let mut data = Data::new_file();
        let id = data.add_account("Spending", AccountCategory::Cash);
        data.record_balance(demo::today(), id, Money::from_units(-50));
        *s = App::scene(data, Route::NetWorth);
    }),
    ("networth-headline-zero", |s| {
        // Net worth −$0.25 reads "$0" in the headline: the ordinary ink, not the loss colour.
        let mut data = Data::new_file();
        let id = data.add_account("Spending", AccountCategory::Cash);
        data.record_balance(demo::today(), id, Money::from_cents(-25));
        *s = App::scene(data, Route::NetWorth);
    }),
    ("networth-archived", |s| {
        *s = App::scene(demo::data(), Route::NetWorth);
        s.networth.tab = Tab::Accounts;
        s.networth.show_archived = true;
    }),
    ("networth-add", |s| {
        *s = App::scene(demo::data(), Route::NetWorth);
        s.open_add_account();
    }),
    ("networth-add-next", |s| {
        // The dialog after "Add another" saved one account: ready for the next.
        *s = App::scene(demo::data(), Route::NetWorth);
        s.open_add_account();
        if let Some(add) = &mut s.networth.add {
            add.name.set_text("Health Savings");
            add.category = crate::model::AccountCategory::Retirement;
            add.balance.set_text("6240.18");
        }
        s.save_add_account_scene();
    }),
    ("networth-places", |s| {
        // Accounts held at places: grouped under Assets and under Liabilities, with subtotals.
        *s = App::scene(crate::model::demo_more::placed(), Route::NetWorth);
        s.networth.tab = Tab::Accounts;
    }),
    ("networth-places-collapsed", |s| {
        *s = App::scene(crate::model::demo_more::placed(), Route::NetWorth);
        s.networth.tab = Tab::Accounts;
        s.networth.collapsed.insert((false, "fidelity".into()));
        s.networth.collapsed.insert((true, "cascade bank".into()));
    }),
    ("networth-add-place", |s| {
        // Add account with "Held at" being typed: the places in use that match are offered.
        *s = App::scene(crate::model::demo_more::placed(), Route::NetWorth);
        s.open_add_account();
        if let Some(add) = &mut s.networth.add {
            add.name.set_text("Rollover IRA");
            add.category = crate::model::AccountCategory::Retirement;
            add.balance.set_text("36950");
        }
    }),
    ("networth-update-places", |s| {
        *s = App::scene(crate::model::demo_more::placed(), Route::NetWorth);
        s.open_update_balances(None);
    }),
    ("networth-account", |s| account_scene(s, "Brokerage")),
    ("networth-account-over", |s| account_scene(s, "Roth IRA")),
    ("networth-account-empty", |s| account_scene(s, "401(k)")),
    ("networth-account-liability", |s| account_scene(s, "Mortgage")),
    ("networth-account-made-debt", |s| {
        // Brokerage, with its holdings, made a loan: they stay in the file and count nowhere.
        account_scene(s, "Brokerage");
        if let Some(id) = s.networth.account {
            s.data.update_account(id, "Brokerage", crate::model::AccountCategory::Loan);
        }
    }),
    ("networth-liability-credit", |s| {
        // A credit card paid over: it is owed to you. Written as a credit in the ordinary
        // ink (never a minus in the loss colour), and net worth is the higher for it.
        *s = App::scene(crate::model::demo_more::overpaid(), Route::NetWorth);
        s.networth.tab = Tab::Accounts;
    }),
    ("networth-account-credit", |s| {
        // That card's own page.
        *s = App::scene(crate::model::demo_more::overpaid(), Route::NetWorth);
        s.networth.account = s.data.accounts.iter().find(|a| a.name == "Visa Signature").map(|a| a.id);
    }),
    ("networth-add-credit", |s| {
        // Add account with a balance below zero typed: a card that starts in credit.
        *s = App::scene(demo::data(), Route::NetWorth);
        s.open_add_account();
        if let Some(f) = &mut s.networth.add {
            f.name.set_text("Store card");
            f.category = crate::model::AccountCategory::CreditCard;
            f.balance.set_text("-120");
        }
    }),
    ("networth-holding-add", |s| {
        account_scene(s, "Brokerage");
        holding_scene(s, "Brokerage", ("SCHD", "25", "1650.00"));
    }),
    ("networth-holding-add-over", |s| {
        // More than the balance has room for: allowed, and the dialog says what will happen.
        account_scene(s, "Brokerage");
        holding_scene(s, "Brokerage", ("QQQ", "12", "6140.40"));
    }),
    ("networth-holding-next", |s| {
        account_scene(s, "Brokerage");
        holding_scene(s, "Brokerage", ("SCHD", "25", "1650.00"));
        s.submit_holding_and_stay_plain();
    }),
    ("networth-holding-grouped", |s| {
        // Shares and a value with thousands: drawn grouped, the texts without commas.
        account_scene(s, "Brokerage");
        holding_scene(s, "Brokerage", ("BND", "12345.678", "1500"));
    }),
    ("networth-holding-edit", |s| {
        account_scene(s, "Roth IRA");
        if let Some(h) = s.data.holdings.iter().find(|h| h.name == "Target Retirement 2050") {
            s.networth.holding = Some(super::HoldingForm::edit(h));
        }
    }),
    // ---- Refresh prices (canned answers: scenes never touch the network) ----
    ("networth-prices-on", |s| {
        // Settings' Prices switch is on for the book: "Refresh prices" is in the toolbar.
        // (With it off, as in every other scene of this book, there is no such button.)
        *s = App::scene(crate::model::demo_more::held(), Route::NetWorth);
        s.data.allow_prices_in("USD");
    }),
    ("networth-refreshing", |s| {
        *s = App::scene(crate::model::demo_more::held(), Route::NetWorth);
        s.data.allow_prices_in("USD");
        s.prices.state = crate::prices::State::Running { stop: Default::default(), asked: 4, currency: "USD".into() };
    }),
    ("networth-refreshed", |s| refreshed_scene(s, &[("VTI", Ok(296.1)), ("VXUS", Ok(69.4)), ("AAPL", Ok(248.3)), ("BND", Ok(72.8))])),
    ("networth-refresh-partial", |s| {
        use crate::model::prices::QuoteError as E;
        refreshed_scene(s, &[("VTI", Ok(296.1)), ("VXUS", Err(E::Unknown)), ("AAPL", Ok(248.3)), ("BND", Err(E::RateLimited))]);
    }),
    ("networth-refresh-offline", |s| {
        use crate::model::prices::QuoteError as E;
        refreshed_scene(s, &[("VTI", Err(E::Offline)), ("VXUS", Err(E::Offline)), ("AAPL", Err(E::Offline)), ("BND", Err(E::Offline))]);
    }),
    ("networth-holding-priced", |s| {
        account_scene(s, "Brokerage");
        if let Some(h) = s.data.holdings.iter_mut().find(|h| h.ticker == "VTI") {
            h.quantity = crate::model::holdings::Quantity::parse("0.5").unwrap_or_default();
            h.value = Money::from_cents(101);
            h.quote = Some(crate::model::prices::Quote { price: Price::sample(2.01), currency: "USD".into(), at: 1_795_190_400 });
            s.networth.holding = Some(super::HoldingForm::edit(h));
        }
    }),
    ("networth-account-priced", |s| {
        refreshed_scene(s, &[("VTI", Ok(296.1)), ("VXUS", Ok(69.4)), ("AAPL", Ok(248.3)), ("BND", Ok(72.8))]);
        s.networth.account = s.data.accounts.iter().find(|a| a.name == "Brokerage").map(|a| a.id);
        // One holding quoted in another currency: left as typed, and it says so.
        if let Some(h) = s.data.holdings.iter_mut().find(|h| h.ticker == "BND") {
            h.quote = Some(crate::model::prices::Quote { price: Price::sample(57.2), currency: "GBP".into(), at: 1_795_190_400 });
        }
    }),
    // ---- Crypto and metals (canned prices) ----
    ("networth-crypto", |s| hoard_scene(s, "Coinbase")),
    ("networth-metal", |s| hoard_scene(s, "Bullion")),
    ("networth-holding-coin", |s| {
        hoard_scene(s, "Coinbase");
        let Some(a) = s.networth.account.and_then(|id| s.data.account(id)).cloned() else { return };
        let mut f = super::HoldingForm::for_account(&a);
        f.coin = "solana".into();
        f.shares.set_text("12.5");
        f.value.set_text("1480");
        s.networth.holding = Some(f);
    }),
    ("networth-holding-metal", |s| {
        hoard_scene(s, "Bullion");
        let Some(id) = s.networth.account else { return };
        let mut f = super::HoldingForm::new(id);
        f.kind = super::holding_form::FormKind::Metal;
        f.metal = crate::model::holdings::Metal::Platinum;
        f.unit = crate::model::holdings::WeightUnit::Gram;
        f.shares.set_text("100");
        s.networth.holding = Some(f);
    }),
    ("networth-refresh-no-snapshot", |s| {
        // A new book: one account with holdings and no balance recorded yet. The refresh
        // repriced the holding; no balance moved, so no snapshot was made (Undo still offered).
        new_account_scene(s);
        s.networth.account = None;
        s.data.allow_prices_in("USD");
        let answers = [(crate::model::prices::Ask::Ticker("VTI".into()), Ok(crate::model::prices::Quote { price: Price::sample(296.1), currency: "USD".into(), at: 1_795_190_400 }))];
        let (report, undo) = s.data.apply_prices(s.today, &answers, "USD");
        s.prices.undo = (!report.priced.is_empty()).then_some(undo);
        s.prices.state = crate::prices::State::Done(Box::new(report));
    }),
    ("networth-account-no-balance", new_account_scene),
    ("networth-refresh-currency", |s| {
        // The switch is on, but the book's file doesn't say its currency (only "kr", which
        // is three of them): Refresh prices asks for it, from the list, before sending.
        *s = App::scene(crate::model::demo_more::held(), Route::NetWorth);
        s.data.set_prices_on(true);
        s.data.settings.currency_symbol = "kr".into();
        s.data.settings.currency_code.clear();
        s.refresh_prices();
    }),
    ("networth-crypto-refreshed", |s| {
        // Yahoo answered for the tickers and the metals; CoinGecko refused, so every coin failed.
        use crate::model::prices::{Ask, Quote, QuoteError};
        *s = App::scene(crate::model::demo_more::hoard(), Route::NetWorth);
        s.data.allow_prices_in("USD");
        let at = 1_795_190_400;
        let mut answers: Vec<_> = [("VTI", 296.1), ("VXUS", 69.4), ("AAPL", 248.3), ("BND", 72.8), ("GC=F", 3_781.0), ("SI=F", 44.2)]
            .iter()
            .map(|(t, p)| (Ask::Ticker((*t).into()), Ok(Quote { price: Price::sample(*p), currency: "USD".into(), at })))
            .collect();
        answers.extend(["bitcoin", "ethereum"].iter().map(|id| (Ask::Coin((*id).into()), Err(QuoteError::RateLimited))));
        let (report, undo) = s.data.apply_prices(s.today, &answers, "USD");
        s.prices.undo = report.snapshot.then_some(undo);
        s.prices.state = crate::prices::State::Done(Box::new(report));
    }),
    ("networth-add-invalid", |s| {
        *s = App::scene(demo::data(), Route::NetWorth);
        s.open_add_account();
        if let Some(add) = &mut s.networth.add {
            add.balance.set_text("12,34.567");
        }
        s.submit_add_account();
    }),
    ("networth-edit", |s| {
        *s = App::scene(demo::data(), Route::NetWorth);
        if let Some(id) = s.data.accounts.first().map(|a| a.id) {
            s.open_edit_account(id);
        }
    }),
    ("networth-update", |s| {
        *s = App::scene(demo::data(), Route::NetWorth);
        s.open_update_balances(None);
    }),
    ("networth-update-preview", |s| {
        *s = App::scene(demo::data(), Route::NetWorth);
        s.open_update_balances(None);
        if let Some(f) = &mut s.networth.update {
            for l in &mut f.lines {
                match s.data.account(l.account).map(|a| a.name.as_str()) {
                    Some("Everyday Checking") => l.amount.set_text("4478.07"),
                    Some("Visa Signature") => l.amount.set_text("1094.99"),
                    _ => {}
                }
            }
        }
    }),
    ("networth-update-replace", |s| {
        *s = App::scene(demo::data(), Route::NetWorth);
        s.open_update_balances(None);
        if let (Some(f), Some(last)) = (&mut s.networth.update, s.data.latest_snapshot()) {
            f.date = crate::ui::DateDraft::new(last.date);
            f.follow_date(&s.data);
        }
    }),
    ("networth-update-invalid", |s| {
        *s = App::scene(demo::data(), Route::NetWorth);
        s.open_update_balances(None);
        if let Some(f) = &mut s.networth.update {
            if let Some(l) = f.lines.get_mut(1) {
                l.amount.set_text("4,50.1");
            }
            if let Some(l) = f.lines.get_mut(3) {
                l.amount.set_text("lots");
            }
        }
        s.submit_update_balances();
    }),
    ("networth-update-long", |s| {
        *s = App::scene(many_accounts(), Route::NetWorth);
        s.open_update_balances(None);
    }),
    ("networth-compare-year", |s| {
        // November 2026 against a year before, across the closed credit union account.
        *s = App::scene(demo::data(), Route::NetWorth);
        s.networth.tab = Tab::Accounts;
        s.networth.compare.from = s.data.snapshots.first().map(|x| x.id);
    }),
    ("networth-snapshots", |s| {
        *s = App::scene(demo::data(), Route::NetWorth);
        s.networth.tab = Tab::Snapshots;
        if let Some(last) = s.data.latest_snapshot() {
            s.networth.snapshots.select(last.id.to_string());
        }
    }),
    ("networth-breakdown", |s| {
        *s = App::scene(demo::data(), Route::NetWorth);
        s.networth.breakdown = true;
        s.networth.hover = Some(12);
    }),
    ("networth-delete-snapshot", |s| {
        *s = App::scene(demo::data(), Route::NetWorth);
        s.networth.tab = Tab::Snapshots;
        s.networth.delete_snapshot = s.data.latest_snapshot().map(|x| x.id);
    }),
];

/// Accounts, no balances yet.
pub fn accounts_only() -> Data {
    let mut d = Data::new_file();
    d.add_account("Everyday Checking", AccountCategory::Cash);
    d.add_account("Brokerage", AccountCategory::Investment);
    d.add_account("Visa Signature", AccountCategory::CreditCard);
    d
}

/// [`accounts_only`] with one snapshot.
pub fn one_snapshot() -> Data {
    let mut d = accounts_only();
    let b: Vec<Balance> =
        d.accounts.iter().zip([421_055, 6_180_000, 124_510]).map(|(a, c)| Balance { account: a.id, amount: Money::from_cents(c), by: Default::default() }).collect();
    d.upsert_snapshot(demo::today(), "Started tracking", b);
    d
}

/// The demo plus enough accounts that the balances form has to scroll (18 active).
pub fn many_accounts() -> Data {
    let mut d = demo::data();
    for (name, category) in [
        ("Emergency Fund", AccountCategory::Cash),
        ("HSA", AccountCategory::Retirement),
        ("529 Plan", AccountCategory::Investment),
        ("Crypto", AccountCategory::OtherAsset),
        ("Boat", AccountCategory::Vehicle),
        ("Store Card", AccountCategory::CreditCard),
        ("Personal Loan", AccountCategory::Loan),
    ] {
        d.add_account(name, category);
    }
    d
}

/// The page of the demo account called `name`, with holdings (`demo_more::held`).
fn account_scene(s: &mut App, name: &str) {
    *s = App::scene(crate::model::demo_more::held(), Route::NetWorth);
    s.networth.account = s.data.accounts.iter().find(|a| a.name == name).map(|a| a.id);
}

/// The Add holding dialog on `account` with a ticker, shares and a value typed.
fn holding_scene(s: &mut App, account: &str, (ticker, shares, value): (&str, &str, &str)) {
    let Some(id) = s.data.accounts.iter().find(|a| a.name == account).map(|a| a.id) else { return };
    let mut f = super::HoldingForm::new(id);
    f.ticker.set_text(ticker);
    f.shares.set_text(shares);
    f.value.set_text(value);
    s.networth.holding = Some(f);
}

/// The demo with holdings just after a refresh that got `answers` (a price, or why not), as
/// if quoted at the demo day's close.
fn refreshed_scene(s: &mut App, answers: &[(&str, Result<f64, crate::model::prices::QuoteError>)]) {
    use crate::model::prices::{Ask, Quote};
    *s = App::scene(crate::model::demo_more::held(), Route::NetWorth);
    s.data.allow_prices_in("USD");
    let answers: Vec<_> =
        answers.iter().map(|(t, r)| (Ask::Ticker((*t).into()), r.clone().map(|price| Quote { price: Price::sample(price), currency: "USD".into(), at: 1_795_190_400 }))).collect();
    let (report, undo) = s.data.apply_prices(s.today, &answers, "USD");
    s.prices.undo = report.snapshot.then_some(undo);
    s.prices.rest_until = s.vault_now() + crate::prices::REST;
    s.prices.state = crate::prices::State::Done(Box::new(report));
}

/// A new book's first account on its page: ten VTI typed in, no balance recorded yet.
fn new_account_scene(s: &mut App) {
    use crate::model::holdings::{HoldingInput, Quantity};
    let mut d = crate::model::Data::new_file();
    let a = d.add_account("Brokerage", crate::model::AccountCategory::Investment);
    d.add_holding(a, HoldingInput { ticker: "VTI".into(), quantity: Quantity::parse("10").unwrap_or_default(), value: crate::model::Money::from_cents(290_000), ..Default::default() });
    *s = App::scene(d, Route::NetWorth);
    s.networth.account = Some(a);
}

/// The page of `name` in the demo with crypto and metal (`demo_more::hoard`).
fn hoard_scene(s: &mut App, name: &str) {
    *s = App::scene(crate::model::demo_more::hoard(), Route::NetWorth);
    s.networth.account = s.data.accounts.iter().find(|a| a.name == name).map(|a| a.id);
}
