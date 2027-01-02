//! Save forecast (a name, the scenario, how far), Rename forecast, and Remove "{name}"?.

use rune::{El, Tx, icon, row, text};
use rune_kit::{Field, Kit, SegmentedControl, Select, SelectOption, SelectState};

use super::{HORIZONS, years_word};
use crate::app::App;
use crate::instant::{PickNow, switching};
use crate::model::{SavedForecastId, ScenarioId};
use crate::ui::edits::OffWhenLocked;
use crate::ui::{ConfirmDialog, FormDialog, LabeledInput, TextDraft, icons, theme};

/// The form while open: of a new forecast, or the name of one.
#[derive(Clone, Debug, Default)]
pub struct ForecastForm {
    pub renaming: Option<SavedForecastId>,
    pub name: TextDraft,
    pub scenario: Option<ScenarioId>,
    pub scenario_menu: SelectState,
    pub years: u32,
}

impl App {
    /// Save forecast, with the scenario and the horizon the other views show.
    pub fn open_forecast_form(&mut self) {
        self.finish_forecast_inputs();
        let scenario = self.edited_scenario().map(|sc| sc.id);
        self.projections.saved.form = Some(ForecastForm { scenario, years: self.projections.horizon, ..ForecastForm::default() });
    }

    pub fn open_forecast_rename(&mut self, id: SavedForecastId) {
        let Some(f) = self.data.forecast(id) else { return };
        self.projections.saved.form = Some(ForecastForm { renaming: Some(id), name: TextDraft::new(&f.name), ..ForecastForm::default() });
    }

    /// Saves the forecast and shows it, or gives one its name. Returns whether the form was
    /// accepted.
    pub fn submit_forecast_form(&mut self) -> bool {
        let Some(f) = &mut self.projections.saved.form else { return false };
        f.name.error = self.data.check_forecast_name(f.name.value(), f.renaming);
        if f.name.error.is_some() {
            return false;
        }
        let (renaming, name, scenario, years, today) = (f.renaming, f.name.value().to_owned(), f.scenario, f.years, self.today);
        self.projections.saved.form = None;
        if let Some(id) = renaming {
            self.edit(|d| d.rename_forecast(id, &name));
            return true;
        }
        let Some(id) = scenario.and_then(|sc| self.edit(|d| d.save_forecast(sc, years, &name, today))) else { return false };
        self.choose_forecast(id);
        true
    }

    pub fn remove_forecast_now(&mut self) {
        let Some(id) = self.projections.saved.removing.take() else { return };
        self.edit(|d| d.remove_forecast(id));
        let saved = &mut self.projections.saved;
        (saved.chosen, saved.picked, saved.hover, saved.assumptions) = (None, None, None, false);
    }
}

fn form(s: &mut App) -> &mut ForecastForm {
    s.projections.saved.form.get_or_insert_with(Default::default)
}

fn scenario_field(s: &App, k: &Kit, layer: &mut Vec<El>, f: &ForecastForm) -> El {
    let options: Vec<SelectOption> = s.data.scenarios.iter().map(|sc| SelectOption::new(sc.id.to_string(), sc.name.clone())).collect();
    let current = f.scenario.map(|id| id.to_string());
    let select = Select::options("projections/saved/scenario", &options).appearance(rune_kit::SelectAppearance::Field).fill()
        .disabled(crate::ui::edits::locked()).label("Scenario").current(current.as_deref())
        .open_state(&f.scenario_menu, |s: &mut App| &mut form(s).scenario_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| form(s).scenario = id.parse().ok().map(ScenarioId))
        .build(k, layer);
    Field::new().label("Scenario").control(select).build(k)
}

/// The horizons the other views offer, and the custom one in use there.
fn horizon_field(s: &App, k: &Kit, f: &ForecastForm) -> El {
    let mut years = HORIZONS.to_vec();
    if !years.contains(&s.projections.horizon) {
        years.push(s.projections.horizon);
        years.sort_unstable();
    }
    let labels: Vec<String> = years.iter().map(|y| format!("{y}Y")).collect();
    let words: Vec<&str> = labels.iter().map(String::as_str).collect();
    let mut control = SegmentedControl::new(&words, years.iter().position(|y| *y == f.years)).label("How far ahead")
        .width(Some(theme::segments_width(k, &words))).scrolls(false).off_when_locked();
    for (i, y) in years.iter().enumerate() { control = control.help(i, years_word(*y)); }
    let control = control.on_pick_now(move |s: &mut App, i: usize, _: &mut Tx| form(s).years = years.get(i).copied().unwrap_or(super::DEFAULT_HORIZON))
        .build(&theme::segments(k)).key("projections/saved/years");
    Field::new().label("How far ahead").control(row().w_full().child(control)).build(k)
}

pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if let Some(f) = &s.projections.saved.form {
        let day = f.renaming.and_then(|id| s.data.forecast(id)).map_or(s.today, |f| f.saved).short();
        let name = LabeledInput::new(&f.name, "Name").placeholder(format!("Saved {day}")).help("Optional. Without one it goes by the day it was saved.")
            .key("projections/saved/name").build(k, |s: &mut App| &mut form(s).name);
        let mut d = FormDialog::new("projections/saved/form", if f.renaming.is_some() { "Rename forecast" } else { "Save forecast" }).open(true).width(440.0).field(name);
        if f.renaming.is_none() {
            let from = s.data.latest_snapshot().map_or(day, |x| x.date.short());
            let on = s.data.life_events.iter().filter(|e| e.on).count();
            let events = match on {
                0 => String::new(),
                1 => " It is the scenario alone: the life event that is switched on isn\u{2019}t part of it.".to_owned(),
                n => format!(" It is the scenario alone: the {n} life events that are switched on aren\u{2019}t part of it."),
            };
            let note = row().key("projections/saved/form/note").w_full().gap(8.0).items_start().child(icon(&icons::INFO, 16.0).color(k.c.icon_muted))
                .child(text(format!("It starts from your balances on {from}, and nothing you change later changes it.{events}")).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0));
            d = d.field(scenario_field(s, k, layer, f)).field(horizon_field(s, k, f)).field(note);
        }
        d.submit(if f.renaming.is_some() { "Rename" } else { "Save forecast" }, switching(|s: &mut App, _: &mut Tx| { s.submit_forecast_form(); }))
            .on_cancel(|s: &mut App, _: &mut Tx| s.projections.saved.form = None)
            .build(k, layer);
    }
    if let Some(f) = s.projections.saved.removing.and_then(|id| s.data.forecast(id)) {
        ConfirmDialog::new("projections/saved/remove-dialog", format!("Remove \u{201c}{}\u{201d}?", s.data.forecast_title(f)), "You can\u{2019}t save it again as it was. Your scenarios and recorded balances stay as they are.")
            .width(420.0).open(true).cancel_is_default()
            .confirm("Remove forecast", switching(|s: &mut App, _: &mut Tx| s.remove_forecast_now()))
            .on_cancel(|s: &mut App, _: &mut Tx| s.projections.saved.removing = None)
            .build(k, layer);
    }
}
