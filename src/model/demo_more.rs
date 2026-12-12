//! Variants of the demo document for the scenes and tests of later features: the same data
//! with places, and so on. `demo::data()` itself stays as it was.

use super::{Data, demo};

/// Where each demo account is held (accounts left out are held nowhere).
const PLACES: &[(&str, &str)] = &[
    ("Everyday Checking", "Cascade Bank"),
    ("High-Yield Savings", "Cascade Bank"),
    ("Credit Union Savings", "Lakeside Credit Union"),
    ("Brokerage", "Fidelity"),
    ("401(k)", "Fidelity"),
    ("Roth IRA", "Fidelity"),
    ("Mortgage", "Cascade Bank"),
    ("Auto Loan", "Lakeside Credit Union"),
    ("Visa Signature", "Cascade Bank"),
];

/// The demo document with its accounts held at places: a bank with both savings and debts, a
/// broker, a credit union, and a house, a car and a loan held nowhere.
pub fn placed() -> Data {
    let mut d = demo::data();
    for (name, place) in PLACES {
        if let Some(id) = d.accounts.iter().find(|a| a.name == *name).map(|a| a.id) {
            d.set_place(id, place);
        }
    }
    d
}

/// The demo document (with places) in which the credit card was paid over: its latest
/// balance is $120.00 below zero, so the bank owes the owner. A debt in credit is a credit,
/// never a loss, and it raises net worth.
pub fn overpaid() -> Data {
    let mut d = placed();
    let card = d.accounts.iter().find(|a| a.name == "Visa Signature").map(|a| a.id);
    if let (Some(card), Some(latest)) = (card, d.latest_snapshot().map(|s| s.date)) {
        d.record_balance(latest, card, super::Money::from_cents(-12_000));
    }
    d
}

/// The demo document with tags on some bills: a work trip's costs ("conference", most of them
/// "reimbursable"), a remodel, and a holiday being saved for. Deterministic.
pub fn tagged() -> Data {
    let mut d = demo::data();
    let category = |d: &Data, name: &str| d.categories.iter().find(|c| c.name == name).map(|c| c.id);
    let (transport, other, groceries, subs) = (category(&d, "Transport"), category(&d, "Other"), category(&d, "Groceries"), category(&d, "Subscriptions"));
    let mut n = 0usize;
    for b in &mut d.bills {
        n += 1;
        let (year, month) = (b.date.year(), b.date.month());
        let mut tags: Vec<&str> = Vec::new();
        if Some(b.category) == transport && year == 2026 && (month == 3 || month == 9) {
            tags.push("conference");
            tags.push("reimbursable");
        } else if Some(b.category) == transport && n.is_multiple_of(5) {
            tags.push("reimbursable");
        }
        if Some(b.category) == other && year == 2026 && (4..=7).contains(&month) {
            tags.push("kitchen remodel");
        }
        if Some(b.category) == groceries && year == 2026 && month == 8 && n.is_multiple_of(2) {
            tags.push("vacation 2027");
        }
        if Some(b.category) == subs && n.is_multiple_of(7) {
            tags.push("reimbursable");
        }
        b.tags = tags.into_iter().map(str::to_owned).collect();
    }
    d
}

/// [`placed`] with holdings in two accounts: the brokerage account almost all allocated
/// (four funds and shares, a little left over), and the Roth IRA holding more than its
/// balance says (a balance out of date). The 401(k) has none.
pub fn held() -> Data {
    use super::holdings::{HoldingInput, Quantity};
    let mut d = placed();
    let account = |d: &Data, name: &str| d.accounts.iter().find(|a| a.name == name).map(|a| a.id);
    let holding = |name: &str, ticker: &str, shares: &str, cents: i64| HoldingInput {
        name: name.to_owned(),
        ticker: ticker.to_owned(),
        quantity: Quantity::parse(shares).unwrap_or_default(),
        value: super::Money::from_cents(cents), ..Default::default() };
    if let Some(a) = account(&d, "Brokerage") {
        d.add_holding(a, holding("Vanguard Total Stock Market ETF", "VTI", "135", 3_933_900));
        d.add_holding(a, holding("Vanguard Total Intl Stock ETF", "VXUS", "240", 1_638_000));
        d.add_holding(a, holding("Apple", "AAPL", "26", 629_668));
        d.add_holding(a, holding("Vanguard Total Bond Market ETF", "BND", "60", 438_360));
    }
    if let Some(a) = account(&d, "Roth IRA") {
        d.add_holding(a, holding("Vanguard Total Stock Market ETF", "VTI", "100", 2_914_000));
        d.add_holding(a, holding("Target Retirement 2050", "", "", 2_100_000));
    }
    d
}

/// The demo document with a couple's pay: Alex, paid every two weeks, with past salaries, a
/// yearly bonus and a signing bonus, and a promotion in 2028; and Sam, paid monthly. Both file
/// jointly in Oregon, so their federal and Oregon income tax is worked out from the tables
/// (Alex's is the worked example of `model/pay_tax.rs`) and only their other lines are typed.
pub fn paid() -> Data {
    couple(true)
}

/// The same couple with every tax typed by hand and no filing status, as Pay was before the
/// tables: Alex's is the payslip worked by hand in `model/pay_tests.rs`.
pub fn paid_typed() -> Data {
    couple(false)
}

/// `worked`: income tax from the tables (a filing status and a state, and no typed federal or
/// state line, so nothing is counted twice) rather than typed.
fn couple(worked: bool) -> Data {
    use super::pay::{Bonus, Frequency, LineKind as K, Value as V};
    use super::tax_tables::Filing;
    use super::{BonusId, Date, Money};
    let mut d = demo::data();
    let on = |y, m, day| Date::new(y, m, day).unwrap_or_else(demo::today);
    let usd = |units: i64| Money::from_cents(units * 100);
    let alex = d.add_person("Alex", Frequency::EveryTwoWeeks, usd(104_000), on(2026, 3, 1));
    for (name, kind, value) in [
        ("401(k)", K::BeforeTax, V::Percent(600)),
        ("Health insurance", K::BeforeTax, V::Amount(usd(85))),
        ("Federal tax", K::Tax, V::Percent(1_400)),
        ("State tax", K::Tax, V::Percent(450)),
        ("Social Security", K::Tax, V::Percent(620)),
        ("Medicare", K::Tax, V::Percent(145)),
        ("Parking", K::AfterTax, V::Amount(usd(20))),
    ] {
        if !(worked && typed_income_tax(name)) {
            d.save_pay_line(alex, None, name, kind, value);
        }
    }
    d.save_bonus(alex, None, Bonus { id: BonusId(0), name: "Annual bonus".into(), value: V::Percent(1_000), year: None, withholding_bp: 2_200 });
    d.save_bonus(alex, None, Bonus { id: BonusId(0), name: "Signing bonus".into(), value: V::Amount(usd(5_000)), year: Some(2026), withholding_bp: 2_200 });
    if let Some(p) = d.person_mut(alex) {
        p.set_salary(on(2024, 1, 15), usd(92_000));
        p.set_salary(on(2025, 3, 1), usd(98_000));
        p.set_raises(300, [(2028, 800)]);
    }
    let sam = d.add_person("Sam", Frequency::Monthly, usd(68_400), on(2025, 9, 1));
    for (name, kind, value) in [
        ("403(b)", K::BeforeTax, V::Percent(500)),
        ("Dental", K::BeforeTax, V::Amount(usd(18))),
        ("Federal tax", K::Tax, V::Percent(1_100)),
        ("State tax", K::Tax, V::Percent(400)),
        ("Social Security", K::Tax, V::Percent(620)),
        ("Medicare", K::Tax, V::Percent(145)),
    ] {
        if !(worked && typed_income_tax(name)) {
            d.save_pay_line(sam, None, name, kind, value);
        }
    }
    if let Some(p) = d.person_mut(sam) {
        p.set_raises(250, []);
    }
    if worked {
        for id in [alex, sam] {
            if let Some(p) = d.person_mut(id) {
                p.set_tax_setup(Some(Filing::MarriedJoint), "OR");
            }
        }
    }
    d
}

/// The demo's typed lines that the tables replace.
fn typed_income_tax(name: &str) -> bool {
    matches!(name, "Federal tax" | "State tax")
}

/// The demo document with the Retirement page filled in: 42 now, hoping to retire at 65 on
/// $5,500 a month, with Social Security from 67.
pub fn retiring() -> Data {
    use super::retire::{Income, Retiree};
    let mut d = demo::data();
    d.retire.people = vec![Retiree { name: String::new(), born: demo::today().year() - 42, retire_age: 65 }];
    d.retire.monthly_spend = super::Money::from_cents(550_000);
    let id = d.new_id();
    d.retire.incomes.push(Income { id, name: "Social Security".into(), monthly: super::Money::from_cents(240_000), person: 0, from_age: 67, to_age: None, taxed: true });
    d
}

/// [`held`] with a crypto account on an exchange (two coins) and a hardware wallet (one), and
/// physical gold and silver in a safe: what item 5 adds.
pub fn hoard() -> Data {
    use super::holdings::{HoldingInput, Metal, Quantity, WeightUnit};
    use super::{AccountCategory as C, Money};
    let mut d = held();
    let Some(on) = d.latest_snapshot().map(|s| s.date) else { return d };
    let q = |t: &str| Quantity::parse(t).unwrap_or_default();
    let coin = |id: &str, n: &str, cents: i64| HoldingInput { coin: id.into(), quantity: q(n), value: Money::from_cents(cents), ..Default::default() };
    let exchange = d.add_account("Coinbase", C::Crypto);
    d.set_place(exchange, "Coinbase");
    d.record_balance(on, exchange, Money::from_cents(289_010));
    d.add_holding(exchange, coin("bitcoin", "0.04", 189_704));
    d.add_holding(exchange, coin("ethereum", "0.5", 72_835));
    let wallet = d.add_account("Cold storage", C::Crypto);
    d.set_place(wallet, "Ledger Nano X");
    d.record_balance(on, wallet, Money::from_cents(474_260));
    d.add_holding(wallet, coin("bitcoin", "0.1", 474_260));
    let safe = d.add_account("Bullion", C::OtherAsset);
    d.set_place(safe, "Home safe");
    d.record_balance(on, safe, Money::from_cents(2_620_000));
    d.add_holding(safe, HoldingInput { metal: Some(Metal::Gold), quantity: q("5"), value: Money::from_cents(1_876_700), name: "Maple Leaf coins".into(), ..Default::default() });
    d.add_holding(safe, HoldingInput { metal: Some(Metal::Silver), unit: WeightUnit::Gram, quantity: q("5000"), value: Money::from_cents(705_467), ..Default::default() });
    d
}
