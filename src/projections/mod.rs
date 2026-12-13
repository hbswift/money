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
pub mod invest;
mod milestones;
#[cfg(test)]
mod invest_tests;
#[cfg(test)]
mod tests;

use rune::{Cx, El, TextEdit, Tx};
use rune_kit::Kit;

use crate::app::{App, Route, Scene};
use crate::model::{AccountCategory, AccountId, Assumption, Balance, Data, Date, ScenarioId, demo};
use crate::ui::{EmptyState, Screen, TextDraft, TopBar, icons, page};

/// The horizon a new window starts with, in years.
pub const DEFAULT_HORIZON: u32 = 10;
/// Horizons one click away.
pub const HORIZONS: [u32; 6] = [1, 5, 10, 20, 30, 40];

/// Which of Projections' two views shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// The scenarios, their chart, assumptions and milestones.
    #[default]
    Scenarios,
    /// "A regular investment": what a steady deposit grows to (`invest.rs`).
    Invest,
}

/// Projections' transient view state.
pub struct Ui {
    pub view: View,
    /// The regular-investment view's fields while typed in.
    pub invest: invest::Form,
    /// Years ahead, 1 to 40.
    pub horizon: u32,
    pub custom_horizon: bool,
    pub by_year: bool,
    pub scenario_menu: rune_kit::SelectState,
    /// The scenario whose assumptions are being edited (Overview's choice by default).
    pub selected: Option<ScenarioId>,
    /// The chart point under the pointer.
    pub hover: Option<usize>,
    /// The edited scenario's actions menu is open.
    pub menu_open: bool,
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
            view: View::default(),
            invest: invest::Form::default(),
            horizon: DEFAULT_HORIZON,
            custom_horizon: false,
            by_year: false,
            scenario_menu: Default::default(),
            selected: None,
            hover: None,
            menu_open: false,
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
    ("projections-stale", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.today = s.today.add_months(14);
    }),
    ("projections-years", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.projections.by_year = true;
    }),
    ("projections-custom", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.set_projection_horizon(7);
    }),
    ("projections-empty", |s| *s = App::scene(Data::new_file(), Route::Projections)),
    ("projections-places", |s| *s = App::scene(crate::model::demo_more::placed(), Route::Projections)),
    // A card in credit: it starts below zero and is held there (nothing is owed or paid).
    ("projections-liability-credit", |s| *s = App::scene(crate::model::demo_more::overpaid(), Route::Projections)),
    ("projections-extreme", |s| *s = App::scene(demo::extreme(), Route::Projections)),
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
            d.record_balance(last, id, crate::model::Money::from_cents(125_000));
        }
        *s = App::scene(d, Route::Projections);
    }),
    ("projections-invest", |s| {
        // The owner's example: $1,500 at the beginning of each month, 10%, 20 years.
        *s = App::scene(demo::data(), Route::Projections);
        s.projections.view = View::Invest;
        s.data.invest.amount = crate::model::Money::from_cents(150_000);
    }),
    ("projections-invest-biweekly", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.projections.view = View::Invest;
        s.data.invest = crate::model::invest::InvestPlan {
            amount: crate::model::Money::from_cents(70_000),
            cadence: crate::model::invest::Cadence::EveryTwoWeeks,
            at_beginning: false,
            annual_rate_bp: 700,
            years: 30,
            compounding: crate::model::invest::Compounding::Monthly,
        };
        s.projections.invest.hover = Some(18);
    }),
    ("projections-invest-empty", |s| {
        // Nothing typed yet, in a book with no accounts: an example, not a row of zeros.
        *s = App::scene(Data::new_file(), Route::Projections);
        s.projections.view = View::Invest;
    }),
    ("projections-invest-invalid", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.projections.view = View::Invest;
        s.data.invest.amount = crate::model::Money::from_cents(150_000);
        s.projections.invest.rate = Some(invest::Cell { edit: TextEdit::new("120"), error: None });
        s.invest_typed(invest::Input::Rate);
        s.projections.invest.years = Some(invest::Cell { edit: TextEdit::new("0"), error: None });
        s.invest_typed(invest::Input::Years);
    }),
    ("projections-breakdown", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.duplicate_edited_scenario();
        s.projections.horizon = 40;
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
        balances.push(Balance { account, amount: crate::model::Money::from_units_f64(units), by: Default::default() });
    }
    d.upsert_snapshot(on, "", balances);
    d
}

/// The switch between the two views, first among the toolbar's scope controls.
fn view_switch(s: &App, k: &Kit) -> El {
    rune_kit::SegmentedControl::new(&["Scenarios", "Regular investment"], Some(usize::from(s.projections.view == View::Invest)))
        .label("View")
        .width(Some(228.0)).scrolls(false)
        .on_pick(|s: &mut App, i: usize, _: &mut Tx| s.projections.view = if i == 1 { View::Invest } else { View::Scenarios })
        .build(&crate::ui::theme::segments(k))
        .key("projections/view")
}

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    let d = &s.data;
    let header = TopBar::new("Projections").scope(view_switch(s, k));
    if s.projections.view == View::Invest {
        // The calculator needs no accounts: it stands apart from the book's balances.
        let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
        let page_w = crate::ui::page_width(cx.window_size().0, sidebar);
        return header.subtitle("What a regular investment grows to").over(page(k, "projections-invest", [invest::build(s, k, layer, page_w)]));
    }
    if d.active_accounts().next().is_none() {
        let empty = EmptyState::new(
            "No accounts to project",
            "Projections start from your accounts' balances. Add your accounts and record what's in \
             them on Net worth; then come back to see where they're heading.",
        )
        .icon(&icons::PROJECTIONS)
        .action("projections/start", "Add account", crate::menu::add_account)
        .build(k);
        return header.subtitle("Where your net worth is heading").over(page(k, "projections", [empty]));
    }
    let Some(snapshot) = d.latest_snapshot() else {
        let empty = EmptyState::new(
            "Record your balances first",
            "A projection needs somewhere to start: record what each account holds today. \
             Projections start from your latest balances.",
        )
        .icon(&icons::PROJECTIONS)
        .action("projections/start", "Update balances", crate::menu::update_balances)
        .build(k);
        return header.subtitle("No balances recorded yet").over(page(k, "projections", [empty]));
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
        return header.subtitle("No scenarios").over(page(k, "projections", [empty]));
    }
    let projections = d.project_all(s.projections.horizon);
    let subtitle = match d.scenarios.len() {
        1 => "1 scenario".to_owned(),
        n => format!("{n} scenarios"),
    };
    dialogs::build(s, k, layer);
    let add = crate::ui::buttons::primary("New scenario")
        .icon(&icons::PLUS)
        .on_press(|s: &mut App, _: &mut Tx| s.open_new_scenario())
        .build(k)
        .key("projections/new-scenario");
    let header = header.subtitle(subtitle).action(add);
    let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
    let page_w = crate::ui::page_width(cx.window_size().0, sidebar);
    let wide = page_w >= 875.0;
    let chart = chart::build(s, k, &projections, snapshot.date, page_w);
    let assumptions = assumptions::build(s, k, layer, &projections);
    let summary = milestones::summary(s, k, &projections, snapshot.date);
    let lower = if wide {
        rune::row().gap(38.0).items_start().child(summary.grow(0.77).w(0.0)).child(assumptions.grow(1.23).w(0.0))
    } else {
        rune::col().gap(20.0).child(summary.w_full()).child(assumptions.w_full())
    };
    let lower = lower.key("projections/lower").w_full().pt(16.0).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak);
    let detail = milestones::build(s, k, &projections, snapshot.date, page_w);
    header.over(page(k, "projections", [chart, lower, detail]))
}

/// `1 year`, `5 years`.
fn years_word(n: u32) -> String {
    if n == 1 { "1 year".to_owned() } else { format!("{n} years") }
}
