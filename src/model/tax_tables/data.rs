//! Reading the two bundled files (`federal.json`, `states.json`, written by
//! `scripts/tax-tables.py`) into the tables. Their format is the script's; a file that isn't
//! in it gives `None`, never a panic or a partly-read table.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::{Allowance, Bracket, Caveat, Federal, Filing, Rate, Schedule, StateTable, StateYear, Tables};
use crate::model::Money;

#[derive(Deserialize)]
struct RawBracket {
    /// Whole dollars.
    over: i64,
    rate_ppm: u32,
}

#[derive(Deserialize)]
struct RawFederalFile {
    years: BTreeMap<String, RawFederalYear>,
}

#[derive(Deserialize)]
struct RawFederalYear {
    tax_year: u16,
    filing: BTreeMap<String, RawFiling>,
}

#[derive(Deserialize)]
struct RawFiling {
    standard_deduction: i64,
    brackets: Vec<RawBracket>,
}

#[derive(Deserialize)]
struct RawStatesFile {
    years: BTreeMap<String, RawStateYear>,
}

#[derive(Deserialize)]
struct RawStateYear {
    as_of: String,
    #[serde(default)]
    caveats: Vec<RawCaveat>,
    states: BTreeMap<String, RawState>,
    notes: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct RawCaveat {
    state: String,
    text: String,
    checked: String,
}

#[derive(Deserialize)]
struct RawState {
    name: String,
    wage_tax: bool,
    #[serde(default)]
    capital_gains_only: bool,
    #[serde(default)]
    single: Vec<RawBracket>,
    #[serde(default)]
    joint: Vec<RawBracket>,
    #[serde(default)]
    standard_deduction: Option<RawPair>,
    #[serde(default)]
    personal_exemption: Option<RawPair>,
    #[serde(default)]
    notes: Vec<String>,
}

#[derive(Deserialize)]
struct RawPair {
    single: Option<RawAllowance>,
    joint: Option<RawAllowance>,
    #[serde(default)]
    dependent: Option<RawAllowance>,
}

/// `{"amount": 3000}` or `{"credit": 153}`, whole dollars.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum RawAllowance {
    Amount(i64),
    Credit(i64),
}

fn schedule(raw: &[RawBracket]) -> Schedule {
    Schedule::new(raw.iter().map(|b| Bracket { over: Money::from_units(b.over), rate: Rate(b.rate_ppm) }).collect())
}

fn allowance(raw: &Option<RawAllowance>) -> Allowance {
    match raw {
        None => Allowance::None,
        Some(RawAllowance::Amount(dollars)) => Allowance::Deduction(Money::from_units(*dollars)),
        Some(RawAllowance::Credit(dollars)) => Allowance::Credit(Money::from_units(*dollars)),
    }
}

fn pair(raw: &Option<RawPair>) -> ([Allowance; 2], Allowance) {
    match raw {
        Some(p) => ([allowance(&p.single), allowance(&p.joint)], allowance(&p.dependent)),
        None => ([Allowance::None; 2], Allowance::None),
    }
}

/// Both files as tables, years and states in order.
pub(super) fn parse(federal: &str, states: &str) -> Option<Tables> {
    let federal: RawFederalFile = serde_json::from_str(federal).ok()?;
    let states: RawStatesFile = serde_json::from_str(states).ok()?;
    let mut out = Tables::default();
    let mut years: Vec<&RawFederalYear> = federal.years.values().collect();
    years.sort_by_key(|y| y.tax_year);
    for year in years {
        for filing in Filing::ALL {
            let raw = year.filing.get(filing.key())?;
            out.federal.push(Federal { year: year.tax_year, filing, standard_deduction: Money::from_units(raw.standard_deduction), schedule: schedule(&raw.brackets) });
        }
    }
    for (label, raw) in &states.years {
        let mut year = StateYear { year: label.parse().ok()?, as_of: raw.as_of.clone(), ..StateYear::default() };
        for (code, state) in &raw.states {
            let (standard_deduction, _) = pair(&state.standard_deduction);
            let (personal_exemption, dependent_exemption) = pair(&state.personal_exemption);
            // A note the sheet cites but doesn't have would be the script's failure: skipped.
            let notes = state.notes.iter().filter_map(|mark| raw.notes.get(mark).cloned()).collect();
            let table = StateTable {
                code: code.clone(),
                name: state.name.clone(),
                single: schedule(&state.single),
                joint: schedule(&state.joint),
                standard_deduction,
                personal_exemption,
                dependent_exemption,
                notes,
            };
            year.states.push((table, state.wage_tax, state.capital_gains_only));
        }
        year.caveats = raw.caveats.iter().map(|c| Caveat { state: c.state.clone(), text: c.text.clone(), checked: c.checked.clone() }).collect();
        out.states.push(year);
    }
    out.states.sort_by_key(|y| y.year);
    Some(out)
}
