//! Projections' changes to the app: `impl App` methods the view's handlers call. Every change
//! to saved data goes through `self.edit(..)`.

use rune::TextEdit;

use super::{CellDraft, Field, NameForm};
use crate::app::App;
use crate::model::projection::{MAX_HORIZON_YEARS, MAX_RATE_BP, MAX_SCENARIO_NAME, format_rate, parse_rate};
use crate::model::{AccountId, Assumption, Money, Scenario, ScenarioId, ScenarioPreset};
use crate::ui::TextDraft;

/// A value typed into an assumption field.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Value {
    Rate(i32),
    Monthly(Money),
}

impl Value {
    fn apply(self, a: &mut Assumption) {
        match self {
            Value::Rate(bp) => a.annual_rate_bp = bp,
            Value::Monthly(m) => a.monthly = m,
        }
    }
}

/// How far ↑/↓ nudges a field: a quarter point, or 50 of the currency.
const RATE_STEP_BP: i32 = 25;
const MONTHLY_STEP_CENTS: i64 = 50_00;

/// A monthly amount for its field: `1,650` or `1,650.50` (no symbol; parses back).
pub fn format_monthly(m: Money) -> String {
    // No comma in the text: the field draws its grouping (`ui::grouping`).
    let s = m.format_plain_signed();
    s.strip_suffix(".00").map(str::to_owned).unwrap_or(s)
}

/// What a field shows when nobody is typing in it.
pub fn field_text(a: &Assumption, field: Field) -> String {
    match field {
        Field::Rate => format_rate(a.annual_rate_bp),
        Field::Monthly => format_monthly(a.monthly),
    }
}

impl App {
    /// The scenario whose assumptions are shown: the selected one, else the same scenario as Overview.
    pub fn edited_scenario(&self) -> Option<&Scenario> {
        let d = &self.data;
        self.projections.selected.and_then(|id| d.scenario(id)).or_else(|| d.expected_scenario())
    }

    fn edited_scenario_id(&self) -> Option<ScenarioId> {
        self.edited_scenario().map(|s| s.id)
    }

    /// Only the chart and table see in-progress edits. The book keeps the
    /// last committed values even if an unrelated change triggers a save.
    pub fn current_assumption(&self, account: AccountId) -> Option<Assumption> {
        let mut a = self.edited_scenario()?.assumption(self.data.account(account)?);
        for field in [Field::Rate, Field::Monthly] {
            if let Some(Ok(v)) = self.parse_assumption_cell(account, field) {
                v.apply(&mut a);
            }
        }
        Some(a)
    }

    /// What a cached projection depends on, but for the scenario.
    pub(super) fn forecast_stamp(&self) -> (u64, u64, usize, usize, usize, u32) {
        let d = &self.data;
        (self.data_revision, d.next_id, d.snapshots.len(), d.accounts.len(), d.scenarios.len(), self.projections.horizon)
    }

    pub(super) fn preview_projections(&self) -> std::rc::Rc<Vec<crate::model::projection::Projection>> {
        let years = self.projections.horizon;
        let base = self.projections.base_cache.get_or_compute(self.forecast_stamp(), || self.data.project_all(years));
        if self.projections.cells.is_empty() {
            return base;
        }
        let edited = self.edited_scenario_id();
        let Some(sc) = edited.and_then(|id| self.data.scenario(id)) else {
            return base;
        };
        let mut preview = sc.clone();
        for cell in &self.projections.cells {
            if let Some(a) = self.current_assumption(cell.account) {
                preview.set_assumption(a);
            }
        }
        let Some(updated) = self.data.project(&preview, years) else {
            return base;
        };
        let mut out = (*base).clone();
        if let Some(slot) = out.iter_mut().find(|p| p.scenario == sc.id) {
            *slot = updated;
        }
        std::rc::Rc::new(out)
    }

    /// Navigation, locking and quitting may remove a field before Rune
    /// delivers blur. Commit valid drafts and discard any invalid text.
    pub(crate) fn finish_forecast_inputs(&mut self) {
        for cell in std::mem::take(&mut self.projections.cells) {
            if let Ok(value) = self.parse_assumption(cell.field, &cell.edit.text) {
                self.apply_assumption(cell.account, value);
            }
        }
        self.finish_invest_inputs();
        self.finish_retirement_inputs();
        self.flush_typed_import_tags();
        self.finish_review_note();
    }

    pub fn select_scenario(&mut self, id: ScenarioId) {
        if self.edited_scenario_id() != Some(id) {
            self.finish_forecast_inputs();
        }
        self.projections.selected = Some(id);
    }

    pub fn set_projection_horizon(&mut self, years: u32) {
        self.projections.horizon = years.clamp(1, MAX_HORIZON_YEARS);
        self.projections.hover = None;
    }

    // ---- Assumption fields ----

    pub fn assumption_cell(&self, account: AccountId, field: Field) -> Option<&CellDraft> {
        self.projections.cells.iter().find(|c| c.account == account && c.field == field)
    }

    /// The field's draft, created from the current value when typing starts.
    pub fn assumption_cell_mut(&mut self, account: AccountId, field: Field) -> &mut CellDraft {
        let ui_has = self.projections.cells.iter().position(|c| c.account == account && c.field == field);
        let at = match ui_has {
            Some(i) => i,
            None => {
                let current = self.current_assumption(account).unwrap_or_default();
                let (edit, prior) = if field == Field::Monthly {
                    crate::ui::grouping::edit(field_text(&current, field))
                } else {
                    (TextEdit::new(field_text(&current, field)), Default::default())
                };
                self.projections.cells.push(CellDraft { account, field, edit, error: None, prior });
                self.projections.cells.len() - 1
            }
        };
        &mut self.projections.cells[at]
    }

    /// Starts typing in a field (focus does this in the app; scenes and tests call it).
    pub fn start_assumption_edit(&mut self, account: AccountId, field: Field) {
        self.assumption_cell_mut(account, field);
    }

    /// Replaces a field's text as if typed (scenes).
    pub fn type_assumption(&mut self, account: AccountId, field: Field, text: &str) {
        self.assumption_cell_mut(account, field).edit.replace_text(text);
        self.assumption_typed(account, field);
    }

    fn parse_assumption_cell(&self, account: AccountId, field: Field) -> Option<Result<Value, String>> {
        Some(self.parse_assumption(field, &self.assumption_cell(account, field)?.edit.text))
    }

    fn parse_assumption(&self, field: Field, text: &str) -> Result<Value, String> {
        match field {
            Field::Rate => parse_rate(text).map(Value::Rate).map_err(|e| e.to_string()),
            Field::Monthly => {
                Money::parse_non_negative(text, self.currency_symbol()).map(Value::Monthly).map_err(|e| e.to_string())
            }
        }
    }

    /// Sets the value in the edited scenario, if it differs from what's there (so focusing a
    /// default and leaving it doesn't turn it into a set value).
    fn apply_assumption(&mut self, account: AccountId, value: Value) {
        let (Some(sc), Some(account)) = (self.edited_scenario(), self.data.account(account)) else { return };
        let id = sc.id;
        let before = sc.assumption(account);
        let mut a = before;
        value.apply(&mut a);
        if a != before {
            self.edit(|d| d.set_assumption(id, a));
        }
    }

    /// Keep the draft for the preview, including grouping in the amount field.
    pub fn assumption_typed(&mut self, account: AccountId, field: Field) {
        let Some(i) = self.projections.cells.iter().position(|c| c.account == account && c.field == field) else { return };
        let hidden = self.hide_amounts;
        let c = &mut self.projections.cells[i];
        if field == Field::Monthly {
            crate::ui::draw_masked(&mut c.edit, &mut c.prior, hidden, true);
        }
        self.projections.cells[i].error = self.parse_assumption(field, &self.projections.cells[i].edit.text).err();
    }

    /// Enter, Tab or leaving the field: apply and tidy the text, or show why it can't be used.
    /// Returns whether the value was accepted.
    pub fn commit_assumption(&mut self, account: AccountId, field: Field) -> bool {
        match self.parse_assumption_cell(account, field) {
            None => true,
            Some(Ok(v)) => {
                self.apply_assumption(account, v);
                self.projections.cells.retain(|c| !(c.account == account && c.field == field));
                true
            }
            Some(Err(e)) => {
                self.assumption_cell_mut(account, field).error = Some(e);
                false
            }
        }
    }

    /// Esc discards just this draft. The book hasn't been changed.
    pub fn revert_assumption(&mut self, account: AccountId, field: Field) {
        self.projections.cells.retain(|c| c.account != account || c.field != field);
    }

    /// ↑/↓: nudges the value by a quarter point (rates) or 50 (amounts), from what's typed if
    /// it's valid, else from the current value.
    pub fn step_assumption(&mut self, account: AccountId, field: Field, up: bool) {
        let Some(current) = self.current_assumption(account) else { return };
        let next = match field {
            Field::Rate => {
                let step = if up { RATE_STEP_BP } else { -RATE_STEP_BP };
                Value::Rate((current.annual_rate_bp + step).clamp(-MAX_RATE_BP, MAX_RATE_BP))
            }
            Field::Monthly => {
                let step = Money::from_cents(if up { MONTHLY_STEP_CENTS } else { -MONTHLY_STEP_CENTS });
                Value::Monthly((current.monthly + step).max(Money::ZERO))
            }
        };
        let mut shown = current;
        next.apply(&mut shown);
        let c = self.assumption_cell_mut(account, field);
        if field == Field::Monthly {
            crate::ui::grouping::set_text(&mut c.edit, &mut c.prior, field_text(&shown, field));
        } else {
            c.edit.replace_text(field_text(&shown, field));
        }
        c.error = None;
    }

    /// Back to the scenario's default for `account`.
    pub fn reset_assumption_to_default(&mut self, account: AccountId) {
        self.projections.cells.retain(|c| c.account != account);
        if let Some(id) = self.edited_scenario_id() {
            self.edit(|d| d.reset_assumption(id, account));
        }
    }

    // ---- Scenarios ----

    pub fn open_new_scenario(&mut self) {
        self.projections.name_form = Some(NameForm::default());
    }

    pub fn open_rename_scenario(&mut self) {
        let Some(s) = self.edited_scenario() else { return };
        self.projections.name_form = Some(NameForm { renaming: Some(s.id), name: TextDraft::new(&s.name) });
    }

    pub fn cancel_scenario_name(&mut self) {
        self.projections.name_form = None;
    }

    /// Adds or renames, if the name is usable; otherwise shows why. Returns the scenario's id.
    pub fn submit_scenario_name(&mut self) -> Option<ScenarioId> {
        let form = self.projections.name_form.as_ref()?;
        let renaming = form.renaming;
        let name = form.name.value().to_owned();
        let error = if name.is_empty() {
            Some("Enter a name for the scenario.".to_owned())
        } else if name.chars().count() > MAX_SCENARIO_NAME {
            Some(format!("Keep it under {MAX_SCENARIO_NAME} characters."))
        } else if self.data.scenario_name_taken(&name, renaming) {
            Some(format!("There's already a scenario called “{name}”."))
        } else {
            None
        };
        if let Some(e) = error {
            if let Some(f) = &mut self.projections.name_form {
                f.name.error = Some(e);
            }
            return None;
        }
        let id = match renaming {
            Some(id) => {
                self.edit(|d| d.rename_scenario(id, &name));
                id
            }
            // A new scenario starts from the Expected defaults rather than 0% everywhere.
            None => self.edit(|d| d.add_scenario(&name, Some(ScenarioPreset::Expected))),
        };
        self.projections.name_form = None;
        self.select_scenario(id);
        Some(id)
    }

    /// Copies the edited scenario and selects the copy.
    pub fn duplicate_edited_scenario(&mut self) -> Option<ScenarioId> {
        self.finish_forecast_inputs();
        let id = self.edited_scenario_id()?;
        let copy = self.edit(|d| d.duplicate_scenario(id))?;
        self.select_scenario(copy);
        Some(copy)
    }

    pub fn ask_delete_scenario(&mut self) {
        if self.data.scenarios.len() > 1 {
            self.projections.deleting = self.edited_scenario_id();
        }
    }

    pub fn cancel_delete_scenario(&mut self) {
        self.projections.deleting = None;
    }

    pub fn confirm_delete_scenario(&mut self) -> bool {
        let Some(id) = self.projections.deleting.take() else { return false };
        let at = self.data.scenarios.iter().position(|s| s.id == id);
        let deleted = self.edit(|d| d.delete_scenario(id));
        if deleted {
            // Select its neighbour (the one before, else the new first).
            let next = at.and_then(|i| self.data.scenarios.get(i.saturating_sub(1))).map(|s| s.id);
            self.projections.cells.clear();
            self.projections.selected = next;
            self.projections.hover = None;
        }
        deleted
    }

    pub fn restore_default_scenarios(&mut self) {
        if self.data.scenarios.is_empty() {
            self.edit(|d| d.add_default_scenarios());
        }
    }
}

impl App {
    /// The milestone chip: Goals' net-worth question with this target (B6).
    pub fn open_quick_goal(&mut self, target: crate::model::Money) {
        self.finish_forecast_inputs();
        self.projections.view = super::View::Goals;
        self.projections.quick_target = Some(target);
        self.projections.goals.target = None;
        self.projections.goals.open = None;
    }
}
