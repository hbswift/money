//! Adding, naming, copying and deleting scenarios, and setting their assumptions.

use super::{AccountId, Assumption, Data, Scenario, ScenarioId, ScenarioPreset};

/// The longest scenario name.
pub const MAX_SCENARIO_NAME: usize = 40;

impl Data {
    pub fn scenario(&self, id: ScenarioId) -> Option<&Scenario> {
        self.scenarios.iter().find(|s| s.id == id)
    }

    fn scenario_mut(&mut self, id: ScenarioId) -> Option<&mut Scenario> {
        self.scenarios.iter_mut().find(|s| s.id == id)
    }

    /// Whether another scenario than `except` is called `name` (ignoring case and spaces at the ends).
    pub fn scenario_name_taken(&self, name: &str, except: Option<ScenarioId>) -> bool {
        let name = name.trim().to_lowercase();
        self.scenarios.iter().any(|s| Some(s.id) != except && s.name.trim().to_lowercase() == name)
    }

    /// Adds a scenario at the end with no assumptions of its own; `preset` supplies its defaults.
    pub fn add_scenario(&mut self, name: &str, preset: Option<ScenarioPreset>) -> ScenarioId {
        let id = ScenarioId(self.new_id());
        self.scenarios.push(Scenario { id, name: name.trim().to_owned(), preset, assumptions: Vec::new() });
        id
    }

    /// A copy of scenario `id` (same defaults and assumptions) right after it, named
    /// "<name> copy" (or "copy 2", …).
    pub fn duplicate_scenario(&mut self, id: ScenarioId) -> Option<ScenarioId> {
        let at = self.scenarios.iter().position(|s| s.id == id)?;
        let mut copy = self.scenarios[at].clone();
        // "Name copy", "Name copy 2"…, shortening the original so the copy's name stays within
        // MAX_SCENARIO_NAME (a name the rename dialog would accept).
        let named = |n: u32| {
            let suffix = if n == 1 { " copy".to_owned() } else { format!(" copy {n}") };
            let keep = MAX_SCENARIO_NAME.saturating_sub(suffix.chars().count());
            let stem: String = copy.name.chars().take(keep).collect();
            format!("{}{suffix}", stem.trim_end())
        };
        let mut n = 1;
        let mut name = named(n);
        while self.scenario_name_taken(&name, None) {
            n += 1;
            name = named(n);
        }
        copy.id = ScenarioId(self.new_id());
        copy.name = name;
        let new = copy.id;
        self.scenarios.insert(at + 1, copy);
        Some(new)
    }

    pub fn rename_scenario(&mut self, id: ScenarioId, name: &str) -> bool {
        match self.scenario_mut(id) {
            Some(s) => {
                s.name = name.trim().to_owned();
                true
            }
            None => false,
        }
    }

    /// Deletes scenario `id`, unless it's the last one. Returns whether it was deleted.
    pub fn delete_scenario(&mut self, id: ScenarioId) -> bool {
        if self.scenarios.len() <= 1 {
            return false;
        }
        let before = self.scenarios.len();
        self.scenarios.retain(|s| s.id != id);
        self.scenarios.len() < before
    }

    /// Sets `a.account`'s assumption in scenario `id`, replacing any earlier one.
    pub fn set_assumption(&mut self, id: ScenarioId, a: Assumption) {
        if let Some(s) = self.scenario_mut(id) {
            s.set_assumption(a);
        }
    }

    /// Forgets `account`'s assumption in scenario `id`, so it uses the default again. Returns
    /// whether there was one.
    pub fn reset_assumption(&mut self, id: ScenarioId, account: AccountId) -> bool {
        let Some(s) = self.scenario_mut(id) else { return false };
        let before = s.assumptions.len();
        s.assumptions.retain(|x| x.account != account);
        s.assumptions.len() < before
    }

    /// Adds the three built-in scenarios (for a file that somehow has none).
    pub fn add_default_scenarios(&mut self) {
        for preset in ScenarioPreset::ALL {
            self.add_scenario(preset.name(), Some(preset));
        }
    }
}
