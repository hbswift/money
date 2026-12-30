//! Projections: where net worth is heading under each scenario.
//!
//! The screen, top to bottom: the chart (one line per scenario, horizon one click away, what
//! the projection is in one line, warnings about debts that never shrink), the assumptions of
//! the scenario being edited (scenario chips and actions, then every active account with its
//! rate and monthly amount editable in place, and where it ends up), and the milestone table.
//!
//! Typing previews the whole field. Enter, Tab or leaving the field saves a valid value.
//! Invalid input and Esc leave the last committed value intact. ↑/↓ nudge the value.

mod actions;
mod assumptions;
mod chart;
mod dialogs;
mod goal_form;
mod goal_page;
pub mod goals;
pub mod inflation;
pub mod scenes_inflation;
pub mod scenes_goals;
pub mod invest;
mod invest_table;
mod milestones;
#[cfg(test)]
mod goals_tests;
#[cfg(test)]
mod invest_tests;
#[cfg(test)]
mod draft_tests;
#[cfg(test)]
mod tests;

use rune::{Cx, El, TextEdit, Tx};
use rune_kit::Kit;

use crate::instant::PickNow;
use crate::app::{App, Route, Scene};
use crate::model::{AccountCategory, AccountId, Balance, Data, Date, ScenarioId, demo};
use crate::ui::{EmptyState, Screen, TextDraft, TopBar, icons, page};

/// The horizon a new window starts with, in years.
pub const DEFAULT_HORIZON: u32 = 10;
/// Horizons one click away.
pub const HORIZONS: [u32; 6] = [1, 5, 10, 20, 30, 40];
/// The rules in Milestones and Assumptions line up when the two tables sit together.
const ROW_HEIGHT: f32 = 40.0;

/// Which of Projections' two views shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// The scenarios, their chart, assumptions and milestones.
    #[default]
    Scenarios,
    /// "A regular investment": what a steady deposit grows to (`invest.rs`).
    Invest,
    /// Goals (B6): a net-worth question and named account goals (`goals.rs`).
    Goals,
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
    /// The books whose Projections show today's money on this Mac (kept when another book
    /// opens, remembered between launches).
    pub real_books: Vec<String>,
    /// The inflation rate popover, while open.
    pub rate: Option<inflation::RateDraft>,
    /// Goals' net-worth question: the target typed or brought from the milestone chip.
    pub quick_target: Option<crate::model::Money>,
    /// Goals' view state (B6).
    pub goals: goals::State,
    /// Cached committed projections keyed by `(data_revision, horizon)`.
    pub(super) base_cache: rune::Selector<Vec<crate::model::projection::Projection>>,
    /// Cached monthly point labels keyed by `(snapshot, horizon, current)`.
    pub(super) labels_cache: rune::Selector<Vec<String>>,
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
            real_books: Vec::new(),
            rate: None,
            quick_target: None,
            goals: goals::State::default(),
            base_cache: rune::Selector::new(),
            labels_cache: rune::Selector::new(),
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
    /// A monthly cell as its last change left it (`ui::grouping::draw` keeps it).
    pub prior: crate::ui::grouping::Prior,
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
    ("projections-cents", |s| {
        // An account overdrawn by 25 cents, held there: every compact figure reads "$0", in
        // the ordinary ink rather than the loss colour.
        let mut d = Data::new_file();
        let cash = d.add_account("Checking", crate::model::AccountCategory::Cash);
        d.upsert_snapshot(demo::today(), "", vec![crate::model::Balance { account: cash, amount: crate::model::Money::from_cents(-25), by: Default::default() }]);
        for sc in &mut d.scenarios {
            sc.preset = None;
        }
        *s = App::scene(d, Route::Projections);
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
    ("projections-monthly-grouped", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        if let Some(id) = demo_account(s, "401(k)") {
            s.start_assumption_edit(id, Field::Monthly);
            s.type_assumption(id, Field::Monthly, "9876543");
            s.commit_assumption(id, Field::Monthly);
        }
        if let Some(id) = demo_account(s, "Brokerage") {
            s.start_assumption_edit(id, Field::Monthly);
            s.type_assumption(id, Field::Monthly, "9876543");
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
            start: crate::model::Money::ZERO,
            amount: crate::model::Money::from_cents(70_000),
            cadence: crate::model::invest::Cadence::EveryTwoWeeks,
            at_beginning: false,
            annual_rate_bp: 700,
            years: 30,
            compounding: crate::model::invest::Compounding::Monthly,
        };
        s.projections.invest.hover = Some(18);
    }),
    ("projections-invest-start", |s| {
        // The header's example: $10,000 to start and $500 at the beginning of each month, 7%,
        // 10 years; the starting amount being typed (drawn grouped).
        *s = App::scene(demo::data(), Route::Projections);
        s.projections.view = View::Invest;
        s.data.invest.amount = crate::model::Money::from_cents(50_000);
        s.data.invest.annual_rate_bp = 700;
        s.data.invest.years = 10;
        s.projections.invest.start = Some(invest::Cell::new("10000"));
        s.invest_typed(invest::Input::Start);
    }),
    ("projections-invest-start-only", |s| {
        // A starting amount and no regular amount: a real answer, not the example.
        *s = App::scene(Data::new_file(), Route::Projections);
        s.projections.view = View::Invest;
        s.data.invest.start = crate::model::Money::from_units(25_000);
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
        s.projections.invest.rate = Some(invest::Cell::new("120"));
        s.invest_typed(invest::Input::Rate);
        s.projections.invest.years = Some(invest::Cell::new("0"));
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

/// The fixed row under Projections' toolbar (and its goal detail page): the three views at
/// the leading edge and, on Scenarios and Goals, the shared horizon at the trailing edge.
pub(super) fn view_row(s: &App, k: &Kit, scope: Option<El>) -> El {
    let labels = ["Scenarios", "Regular investment", "Goals"];
    let at = match s.projections.view { View::Scenarios => 0, View::Invest => 1, View::Goals => 2 };
    let switch = rune_kit::SegmentedControl::new(&labels, Some(at))
        .label("Projections view")
        .as_tabs()
        .width(Some(crate::ui::theme::segments_width(k, &labels))).scrolls(false)
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| {
            s.set_projections_view(match i { 1 => View::Invest, 2 => View::Goals, _ => View::Scenarios });
        })
        .build(&crate::ui::theme::segments(k))
        .key("projections/view");
    crate::ui::view_row("projections/view-row", switch, scope)
}

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    let d = &s.data;
    let layout = crate::ui::Layout::new(s, cx);
    let header = TopBar::new("Projections");
    if s.projections.view == View::Invest {
        // The calculator needs no accounts: it stands apart from the book's balances.
        let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
        let page_w = crate::ui::page_width(cx.window_size().0, sidebar);
        return header.subtitle("What a regular investment grows to").fixed_row(view_row(s, k, None))
            .over(page(k, layout, "projections-invest", [invest::build(s, k, layer, page_w)]));
    }
    if s.projections.view == View::Goals {
        if let Some(g) = s.projections.goals.open.and_then(|id| d.goal(id)) {
            goal_form::dialogs(s, k, layer);
            return goal_page::view(s, k, g, layout);
        }
        let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
        let page_w = crate::ui::page_width(cx.window_size().0, sidebar);
        let nominal = s.preview_projections();
        let real: Option<Vec<_>> = s.todays_money().then(|| nominal.iter().map(|p| p.in_todays_money(d.inflation_bp())).collect());
        let projections: &[_] = real.as_deref().unwrap_or(&nominal);
        let mut header = header.subtitle(match d.scenarios.len() { 1 => "1 scenario".to_owned(), n => format!("{n} scenarios") });
        if !d.goals.is_empty() {
            header = header.action(crate::ui::buttons::primary("Add goal").icon(&icons::PLUS)
                .on_press(|s: &mut App, _: &mut Tx| s.open_goal_form(None)).build(k).key("projections/goals/add-top"));
        }
        let scope = d.latest_snapshot().map(|_| chart::horizon(s, k));
        return header.fixed_row(view_row(s, k, scope)).over(page(k, layout, "projections-goals", goals::build(s, k, layer, projections, page_w)));
    }
    if d.active_accounts().next().is_none() {
        let empty = EmptyState::new(
            "No accounts to project",
            "Add an account and its balance to compare scenarios.",
        )
        .icon(&icons::PROJECTIONS)
        .action("projections/start", "Add account", crate::menu::add_account)
        .build(k);
        return header.fixed_row(view_row(s, k, None)).over(page(k, layout, "projections", [empty]));
    }
    let Some(snapshot) = d.latest_snapshot() else {
        let words = if s.data.currency().is_none_or(|c| c.code == "USD") {
            "Enter today\u{2019}s balances to compare scenarios in future dollars or today\u{2019}s money. You can try a regular investment without a snapshot."
        } else {
            "Enter today\u{2019}s balances to compare scenarios in future amounts or today\u{2019}s money. You can try a regular investment without a snapshot."
        };
        let empty = EmptyState::new("Start with your balances", words)
        .icon(&icons::PROJECTIONS)
        .action("projections/start", "Update balances", crate::menu::update_balances)
        .build(k);
        return header.fixed_row(view_row(s, k, None)).over(page(k, layout, "projections", [empty]));
    };
    if d.scenarios.is_empty() {
        let empty = EmptyState::new(
            "No scenarios",
            "Scenarios are named sets of growth rates and monthly amounts, drawn side by side. \
             Start from the three defaults: Conservative, Expected and Optimistic.",
        )
        .icon(&icons::PROJECTIONS)
        .action("projections/restore", "Add default scenarios", crate::instant::switching(|s: &mut App, _: &mut Tx| s.restore_default_scenarios()))
        .build(k);
        return header.fixed_row(view_row(s, k, None)).over(page(k, layout, "projections", [empty]));
    }
    let nominal = s.preview_projections();
    let real: Option<Vec<_>> = s.todays_money().then(|| nominal.iter().map(|p| p.in_todays_money(d.inflation_bp())).collect());
    let projections: &[_] = real.as_deref().unwrap_or(&nominal);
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
    let header = header.subtitle(subtitle).action(add).fixed_row(view_row(s, k, Some(chart::horizon(s, k))));
    let page_w = layout.width;
    let wide = page_w >= 875.0;
    let plot_w = if layout.wide() { (page_w * 0.55).round() } else { page_w };
    let chart = chart::build(s, k, layer, (projections, &nominal), snapshot.date, plot_w, layout);
    let assumptions = assumptions::build(s, k, layer, projections, layout);
    let summary = milestones::summary(s, k, projections, snapshot.date);
    if layout.wide() {
        let detail = milestones::build(s, k, projections, snapshot.date, plot_w);
        let result = rune::col().gap(layout.gap()).child(chart).child(summary.w_full()).child(detail);
        let work = layout.columns(result, plot_w, assumptions).key("projections/lower");
        return header.over(layout.page(k, "projections", layout.gap(), [work]));
    }
    let lower = if wide {
        rune::row().gap(32.0).items_start().child(summary.grow(0.77).w(0.0)).child(assumptions.grow(1.23).w(0.0))
    } else {
        rune::col().gap(layout.gap()).child(summary.w_full()).child(assumptions.w_full())
    };
    let lower = lower.key("projections/lower").w_full().pt(16.0).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak);
    let detail = milestones::build(s, k, projections, snapshot.date, page_w);
    header.over(page(k, layout, "projections", [chart, lower, detail]))
}

impl App {
    /// Scenarios, Regular investment or Goals (its list).
    pub fn set_projections_view(&mut self, view: View) {
        self.finish_forecast_inputs();
        self.projections.goals.open = None;
        self.projections.view = view;
    }

    /// Back from a goal's own page to the list.
    pub fn close_goal(&mut self) {
        self.projections.goals.open = None;
    }
}

/// `1 year`, `5 years`.
fn years_word(n: u32) -> String {
    if n == 1 { "1 year".to_owned() } else { format!("{n} years") }
}

impl Ui {
    /// A dialog (or the Inflation popover) of Projections' is open (menu commands wait).
    pub fn dialog_open(&self) -> bool {
        self.name_form.is_some() || self.deleting.is_some() || self.rate.is_some() || self.goals.form.is_some() || self.goals.deleting.is_some()
    }
}
