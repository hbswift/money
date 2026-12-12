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
