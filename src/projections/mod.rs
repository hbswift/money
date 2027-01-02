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
pub mod scenes_life;
pub mod invest;
mod invest_table;
pub mod life;
mod life_form;
mod life_list;
mod milestones;
mod month_field;
pub mod saved;
mod saved_form;
mod saved_page;
mod saved_table;
mod scenes;
pub mod scenes_saved;
#[cfg(test)]
mod goals_tests;
#[cfg(test)]
mod invest_tests;
#[cfg(test)]
mod life_form_tests;
#[cfg(test)]
mod life_tests;
#[cfg(test)]
mod draft_tests;
#[cfg(test)]
mod saved_tests;
#[cfg(test)]
mod tests;

use rune::{Cx, El, TextEdit, Tx};
use rune_kit::Kit;

use crate::instant::PickNow;
use crate::app::App;
use crate::model::{AccountId, ScenarioId};
use crate::ui::{EmptyState, Screen, TextDraft, TopBar, icons, page, theme};

pub use scenes::SCENES;

/// The horizon a new window starts with, in years.
pub const DEFAULT_HORIZON: u32 = 10;
/// Horizons one click away.
pub const HORIZONS: [u32; 6] = [1, 5, 10, 20, 30, 40];
/// The rules in Milestones and Assumptions line up when the two tables sit together.
const ROW_HEIGHT: f32 = 40.0;

/// Which of Projections' views shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// The scenarios, their chart, assumptions and milestones.
    #[default]
    Scenarios,
    /// Life events (issue #22): dated deposits and withdrawals on top of a scenario (`life.rs`).
    Life,
    /// "A regular investment": what a steady deposit grows to (`invest.rs`).
    Invest,
    /// Goals (B6): a net-worth question and named account goals (`goals.rs`).
    Goals,
    /// Saved forecasts (issue #42): a projection kept as it was, beside later balances (`saved.rs`).
    Saved,
}

/// Projections' transient view state.
pub struct Ui {
    pub view: View,
    /// The regular-investment view's fields while typed in.
    pub invest: invest::Form,
    /// Years ahead, 1 to 40.
    pub horizon: u32,
    pub custom_horizon: bool,
    /// The horizon's list, in a narrow page.
    pub horizon_menu: rune_kit::SelectState,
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
    /// Life events' view state.
    pub life: life::State,
    /// Saved forecasts' view state.
    pub saved: saved::State,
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
            horizon_menu: Default::default(),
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
            life: life::State::default(),
            saved: saved::State::default(),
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

/// The fixed row under Projections' toolbar (and its goal detail page): the views at the
/// leading edge and what the view has (`scope`, given the room left for it) at the trailing edge.
/// In a narrow page (`width`) the two fit one line with shorter words, whichever view shows, so
/// the tabs never change between views.
pub(super) fn view_row(s: &App, k: &Kit, width: f32, scope: impl FnOnce(f32) -> Option<El>) -> El {
    const GAP: f32 = 8.0;
    const VIEWS: [View; 5] = [View::Scenarios, View::Life, View::Invest, View::Goals, View::Saved];
    // What each set of names leaves room for beside it: every horizon, or a list of
    // them with the stepper under it, or a saved forecast by its day.
    let sets = [
        (["Scenarios", "Life events", "Regular investment", "Goals", "Saved forecasts"], 320.0),
        (["Scenarios", "Life events", "Investment", "Goals", "Saved forecasts"], k.text_size(156.0)),
        (["Scenarios", "Life events", "Investment", "Goals", "Saved"], 0.0),
    ];
    let fits = |(labels, beside): &([&str; 5], f32)| theme::segments_width(k, labels) + GAP + beside <= width;
    let labels = sets.iter().find(|set| fits(set)).unwrap_or(&sets[2]).0;
    let need = theme::segments_width(k, &labels);
    let switch = rune_kit::SegmentedControl::new(&labels, VIEWS.iter().position(|v| *v == s.projections.view))
        .label("Projections view")
        .as_tabs()
        .width(Some(need)).scrolls(false)
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| s.set_projections_view(VIEWS.get(i).copied().unwrap_or_default()))
        .build(&theme::segments(k))
        .key("projections/view");
    crate::ui::view_row("projections/view-row", switch, scope(width - need - GAP))
}

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    let d = &s.data;
    let layout = crate::ui::Layout::new(s, cx);
    let header = TopBar::new("Projections");
    if s.projections.view == View::Invest {
        // The calculator needs no accounts: it stands apart from the book's balances.
        let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
        let page_w = crate::ui::page_width(cx.window_size().0, sidebar);
        return header.subtitle("What a regular investment grows to").fixed_row(view_row(s, k, layout.width, |_| None))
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
        let row = view_row(s, k, layout.width, |room| d.latest_snapshot().map(|_| chart::horizon(s, k, layer, room)));
        return header.fixed_row(row).over(page(k, layout, "projections-goals", goals::build(s, k, layer, projections, page_w)));
    }
    if let (View::Saved, Some(f)) = (s.projections.view, s.shown_forecast()) {
        return saved::view(s, k, layer, f, layout);
    }
    if d.active_accounts().next().is_none() {
        let empty = EmptyState::new(
            "No accounts to project",
            "Add an account and its balance to compare scenarios.",
        )
        .icon(&icons::PROJECTIONS)
        .action("projections/start", "Add account", crate::menu::add_account)
        .build(k);
        return header.fixed_row(view_row(s, k, layout.width, |_| None)).over(page(k, layout, "projections", [empty]));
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
        return header.fixed_row(view_row(s, k, layout.width, |_| None)).over(page(k, layout, "projections", [empty]));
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
        return header.fixed_row(view_row(s, k, layout.width, |_| None)).over(page(k, layout, "projections", [empty]));
    }
    if s.projections.view == View::Saved {
        saved_form::dialogs(s, k, layer);
        return header.fixed_row(view_row(s, k, layout.width, |_| None)).over(page(k, layout, "projections-saved", [saved::empty(k)]));
    }
    let nominal = s.preview_projections();
    if s.projections.view == View::Life {
        return life_view(s, k, layer, header, &nominal, snapshot.date, layout);
    }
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
    let header = header.subtitle(subtitle).action(add).fixed_row(view_row(s, k, layout.width, |room| Some(chart::horizon(s, k, layer, room))));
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

/// Life events, once there are balances and a scenario to put them on.
fn life_view(s: &App, k: &Kit, layer: &mut Vec<El>, header: TopBar, nominal: &[crate::model::projection::Projection], snapshot: crate::model::Date, layout: crate::ui::Layout) -> Screen {
    life_form::dialogs(s, k, layer);
    let Some((sc, alone)) = s.edited_scenario().and_then(|sc| Some((sc, nominal.iter().find(|p| p.scenario == sc.id)?))) else {
        return header.over(rune::el());
    };
    if s.data.life_events.is_empty() {
        return header.fixed_row(view_row(s, k, layout.width, |_| None)).over(page(k, layout, "projections-life", [life::empty(k)]));
    }
    let add = crate::ui::buttons::primary("Add event").icon(&icons::PLUS)
        .on_press(|s: &mut App, _: &mut Tx| s.open_event_form(None)).build(k).key("projections/life/add-top");
    let header = header.subtitle(sc.name.clone()).action(add).fixed_row(view_row(s, k, layout.width, |room| Some(chart::horizon(s, k, layer, room))));
    let width = if layout.wide() { (layout.width * 0.55).round() } else { layout.width };
    let (first, second) = life::build(s, k, layer, &life::Against { scenario: sc, alone, snapshot, layout, width });
    if layout.wide() {
        return header.over(layout.page(k, "projections-life", layout.gap(), [layout.columns(first, width, second)]));
    }
    header.over(page(k, layout, "projections-life", [first, second.pt(16.0).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)]))
}

impl App {
    /// One of the views, from its start: Goals' list, and Saved forecasts itself.
    pub fn set_projections_view(&mut self, view: View) {
        self.projections.life.room.clear();
        self.finish_forecast_inputs();
        self.projections.close_pages();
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
    /// The pages over a view: a goal's, and what a saved forecast assumed.
    pub fn close_pages(&mut self) {
        self.goals.open = None;
        self.saved.assumptions = false;
    }

    /// A dialog (or the Inflation popover) of Projections' is open (menu commands wait).
    pub fn dialog_open(&self) -> bool {
        self.name_form.is_some() || self.deleting.is_some() || self.rate.is_some() || self.goals.form.is_some() || self.goals.deleting.is_some()
            || self.life.form.is_some() || self.life.deleting.is_some() || self.saved.form.is_some() || self.saved.removing.is_some()
    }
}
