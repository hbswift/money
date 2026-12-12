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
