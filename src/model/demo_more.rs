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
        value: super::Money::from_cents(cents),
    };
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
