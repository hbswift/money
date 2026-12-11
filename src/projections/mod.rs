//! Projections: where net worth is heading under each scenario.
//!
//! The screen, top to bottom: the chart (one line per scenario, horizon one click away, what
//! the projection is in one line, warnings about debts that never shrink), the assumptions of
//! the scenario being edited (scenario chips and actions, then every active account with its
//! rate and monthly amount editable in place, and where it ends up), and the milestone table.
//!
//! Editing works like a dial: a rate or amount applies as soon as what's typed is valid, so the
//! lines move while typing; Enter, Tab or clicking away tidies the field (or shows why it can't
//! be used); Esc puts back what was there before; ↑/↓ nudge the value.

mod actions;
mod assumptions;
mod chart;
mod dialogs;
mod milestones;
#[cfg(test)]
mod tests;

use rune::{Cx, El, TextEdit, Tx};
use rune_kit::Kit;

use crate::app::{App, Route, Scene};
use crate::model::{AccountCategory, AccountId, Assumption, Balance, Data, Date, ScenarioId, demo};
use crate::ui::{EmptyState, PageHeader, TextDraft, icons, page};

/// The horizon a new window starts with, in years.
pub const DEFAULT_HORIZON: u32 = 10;
/// Horizons one click away.
pub const HORIZONS: [u32; 6] = [1, 5, 10, 20, 30, 40];

/// Projections' transient view state.
pub struct Ui {
    /// Years ahead, 1 to 40.
    pub horizon: u32,
    /// The scenario whose assumptions are being edited (the first when unset or gone).
    pub selected: Option<ScenarioId>,
    /// The chart point under the pointer.
    pub hover: Option<usize>,
    /// The milestone table shows assets and liabilities as well as net worth.
    pub breakdown: bool,
    /// Assumption fields being typed in (for the selected scenario).
    pub cells: Vec<CellDraft>,
    /// The new / rename scenario dialog, while open.
    pub name_form: Option<NameForm>,
    /// The scenario waiting for delete confirmation.
    pub deleting: Option<ScenarioId>,
}

impl Default for Ui {
    fn default() -> Ui {
        Ui {
            horizon: DEFAULT_HORIZON,
            selected: None,
            hover: None,
            breakdown: false,
            cells: Vec::new(),
            name_form: None,
            deleting: None,
        }
    }
}

/// Which half of an assumption a field edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Rate,
    Monthly,
}

/// One assumption field being typed in.
#[derive(Clone, Debug)]
pub struct CellDraft {
    pub account: AccountId,
    pub field: Field,
    pub edit: TextEdit,
    pub error: Option<String>,
    /// What the user had set before this edit (`None`: the default), for Esc.
    pub original: Option<Assumption>,
}

/// The scenario name dialog.
#[derive(Clone, Debug, Default)]
pub struct NameForm {
    /// `None`: a new scenario; `Some`: renaming that one.
    pub renaming: Option<ScenarioId>,
    pub name: TextDraft,
}

/// Headless scenes for this screen (`--scene <name>`).
pub const SCENES: &[Scene] = &[
    ("projections", |s| *s = App::scene(demo::data(), Route::Projections)),
    ("projections-empty", |s| *s = App::scene(Data::new_file(), Route::Projections)),
    ("projections-no-snapshot", |s| {
        let mut d = Data::new_file();
        d.add_account("Everyday Checking", AccountCategory::Cash);
        d.add_account("Brokerage", AccountCategory::Investment);
        *s = App::scene(d, Route::Projections);
    }),
    ("projections-single", |s| {
        let mut d = thin_data();
        let keep = d.scenarios.get(1).map(|x| x.id);
        d.scenarios.retain(|x| Some(x.id) == keep);
        *s = App::scene(d, Route::Projections);
    }),
    ("projections-editing", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.projections.horizon = 20;
        s.projections.selected = s.data.scenarios.get(1).map(|x| x.id);
        if let Some(id) = demo_account(s, "Brokerage") {
            s.start_assumption_edit(id, Field::Rate);
            s.type_assumption(id, Field::Rate, "8.5");
        }
        if let Some(id) = demo_account(s, "Visa Signature") {
            s.start_assumption_edit(id, Field::Monthly);
            s.type_assumption(id, Field::Monthly, "40");
            s.commit_assumption(id, Field::Monthly);
            s.start_assumption_edit(id, Field::Rate);
            s.type_assumption(id, Field::Rate, "24");
            s.commit_assumption(id, Field::Rate);
        }
    }),
    ("projections-invalid", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        if let Some(id) = demo_account(s, "401(k)") {
            s.start_assumption_edit(id, Field::Rate);
            s.type_assumption(id, Field::Rate, "650");
            s.commit_assumption(id, Field::Rate);
        }
        if let Some(id) = demo_account(s, "Roth IRA") {
            s.start_assumption_edit(id, Field::Monthly);
            s.type_assumption(id, Field::Monthly, "lots");
            s.commit_assumption(id, Field::Monthly);
        }
    }),
    ("projections-rename", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.open_rename_scenario();
    }),
    ("projections-delete", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.projections.selected = s.data.scenarios.get(2).map(|x| x.id);
        s.ask_delete_scenario();
    }),
    ("projections-archived", |s| {
        // An archived account that still has a balance in the latest snapshot: held flat.
        let mut d = demo::data();
        let old = d.accounts.iter().find(|a| a.archived).map(|a| a.id);
        if let (Some(id), Some(last)) = (old, d.latest_snapshot().map(|x| x.date)) {
            d.record_balance(last, id, crate::model::Money::from_cents(1_250_00));
        }
        *s = App::scene(d, Route::Projections);
    }),
    ("projections-breakdown", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.duplicate_edited_scenario();
        s.projections.horizon = 40;
        s.projections.breakdown = true;
        s.projections.hover = Some(20);
    }),
];

fn demo_account(s: &App, name: &str) -> Option<AccountId> {
    s.data.accounts.iter().find(|a| a.name == name).map(|a| a.id)
}

/// A small document with one snapshot and only default assumptions.
fn thin_data() -> Data {
    let mut d = Data::new_file();
    let on = Date::new(2026, 10, 1).unwrap_or_else(demo::today);
    let accounts = [
        ("Checking", AccountCategory::Cash, 4_200.0),
        ("Index fund", AccountCategory::Investment, 38_000.0),
        ("Car", AccountCategory::Vehicle, 18_500.0),
        ("Car loan", AccountCategory::Loan, 12_400.0),
    ];
    let mut balances = Vec::new();
    for (name, category, units) in accounts {
        let account = d.add_account(name, category);
        balances.push(Balance { account, amount: crate::model::Money::from_units_f64(units) });
    }
    d.upsert_snapshot(on, "", balances);
    d
}

pub fn view(s: &App, _cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> El {
    let d = &s.data;
    let header = PageHeader::new("Projections");
    let to_net_worth = |s: &mut App, _: &mut Tx| s.navigate(Route::NetWorth);
    if d.active_accounts().next().is_none() {
        let empty = EmptyState::new(
            "No accounts to project",
            "Projections start from your accounts' balances. Add your accounts on the Net worth \
             screen and record what's in them; then come back to see where they're heading.",
        )
        .icon(&icons::PROJECTIONS)
        .action("projections/start", "Go to Net worth", to_net_worth)
        .build(k);
        return page(k, "projections", header.subtitle("Where your net worth is heading").build(k), [empty]);
    }
    let Some(snapshot) = d.latest_snapshot() else {
        let empty = EmptyState::new(
            "Record your balances first",
            "A projection needs somewhere to start. On the Net worth screen, choose Update balances \
             to record what each account holds today; projections start from the latest record.",
        )
        .icon(&icons::PROJECTIONS)
        .action("projections/start", "Go to Net worth", to_net_worth)
        .build(k);
        return page(k, "projections", header.subtitle("No balances recorded yet").build(k), [empty]);
    };
    if d.scenarios.is_empty() {
        let empty = EmptyState::new(
            "No scenarios",
            "Scenarios are named sets of growth rates and monthly amounts, drawn side by side. \
             Start from the three defaults: Conservative, Expected and Optimistic.",
        )
        .icon(&icons::PROJECTIONS)
        .action("projections/restore", "Add default scenarios", |s: &mut App, _: &mut Tx| s.restore_default_scenarios())
        .build(k);
        return page(k, "projections", header.subtitle("No scenarios").build(k), [empty]);
    }
    let projections = d.project_all(s.projections.horizon);
    let years = s.projections.horizon;
    let subtitle = format!(
        "From your balances on {} · {} over {years} {}",
        snapshot.date.short(),
        match d.scenarios.len() {
            1 => "1 scenario".to_owned(),
            n => format!("{n} scenarios"),
        },
        if years == 1 { "year" } else { "years" },
    );
    dialogs::build(s, k, layer);
    page(
        k,
        "projections",
        header.subtitle(subtitle).build(k),
        [
            chart::build(s, k, &projections, snapshot.date),
            assumptions::build(s, k, &projections),
            milestones::build(s, k, &projections),
        ],
    )
}

/// `1 year`, `5 years`.
fn years_word(n: u32) -> String {
    if n == 1 { "1 year".to_owned() } else { format!("{n} years") }
}
