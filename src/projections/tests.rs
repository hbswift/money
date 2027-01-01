//! Headless UI tests: the main flows on the Projections screen, driven with clicks and keys.

use rune::{Key, Runtime};

use super::Field;
use super::chart::{chart_plan, point_label};
use crate::app::{App, Route};
use crate::model::{AccountCategory, AccountId, Data, Money, ScenarioId, demo};
use crate::testutil::{TempDir, frames, has_state, node, press, runtime, shows_text, type_text};

fn open(app: App) -> Runtime<App> {
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 1);
    rt
}

fn account(s: &App, name: &str) -> AccountId {
    s.data.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("no account {name}"))
}

fn edited(rt: &Runtime<App>) -> ScenarioId {
    rt.state.edited_scenario().map(|s| s.id).unwrap_or_else(|| panic!("a scenario is edited"))
}

/// The account's balance at the horizon in the edited scenario, as the table shows it.
fn end_of(s: &App, id: AccountId) -> Money {
    let sc = s.edited_scenario().unwrap();
    let p = s.preview_projections().iter().find(|p| p.scenario == sc.id).cloned().unwrap();
    p.account(id).map(|a| a.end).unwrap_or_else(|| panic!("account projected"))
}

/// Scrolls the page so `key` is in view (the test window is the default size, and the
/// assumptions sit below the chart), then clicks it.
fn click(rt: &mut Runtime<App>, key: &str) {
    if ["projections/rename-scenario", "projections/duplicate-scenario", "projections/delete-scenario"].contains(&key) {
        // The edited scenario's actions are in its menu.
        rt.update(|_, tx| tx.scroll_center_in_instant("projections/page", "projections/scenario-menu-trigger"));
        frames(rt, 3);
        rt.update(|s, _| s.projections.menu_open = true);
        frames(rt, 2);
        if crate::testutil::node(&rt.accessibility_json(), key).is_none() {
            rt.update(|s, _| s.projections.menu_open = false);
            frames(rt, 1);
            return;
        }
        rt.click(key);
        return;
    }
    let k = key.to_owned();
    rt.update(move |_, tx| tx.scroll_center_in_instant("projections/page", k));
    frames(rt, 3);
    rt.click(key);
}

/// Clicks a field and empties it.
fn clear_field(rt: &mut Runtime<App>, key: &str) {
    click(rt, key);
    frames(rt, 2);
    press(rt, Key::End);
    for _ in 0..12 {
        press(rt, Key::Backspace);
    }
}

#[test]
fn editing_a_rate_moves_the_projection_and_saves() {
    let dir = TempDir::new("projections-edit");
    let mut app = App::new(demo::data(), Some(crate::testutil::store(&dir.0)), demo::today());
    app.route = Route::Projections;
    app.select_scenario(app.data.scenarios[0].id);
    let mut rt = open(app);
    let brokerage = account(&rt.state, "Brokerage");
    let scenario = edited(&rt);
    let before = end_of(&rt.state, brokerage);
    let before_net = rt.state.data.project_all(10)[0].end().net_worth;
    assert!(shows_text(&rt.accessibility_json(), &before.format_whole(crate::model::MoneyFmt::visible("$"))));

    let key = format!("projections/rate-{brokerage}");
    clear_field(&mut rt, &key);
    type_text(&mut rt, "9.50");
    // It applies while typing: the figure moved before Enter.
    let rate = rt.state.current_assumption(brokerage).map(|a| a.annual_rate_bp);
    assert_eq!(rate, Some(950));
    let after = end_of(&rt.state, brokerage);
    assert!(after > before, "{after:?} > {before:?}");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, &after.format_whole(crate::model::MoneyFmt::visible("$"))), "the table shows the new end balance");
    let net = rt.state.preview_projections()[0].end().net_worth;
    assert_eq!(before_net, rt.state.data.project_all(10)[0].end().net_worth, "only a preview before Enter");
    assert!(net > before_net);
    assert!(shows_text(&tree, &net.format_whole(crate::model::MoneyFmt::visible("$"))), "the milestone table follows");

    press(&mut rt, Key::Enter);
    frames(&mut rt, 1);
    let shown = rt.state.assumption_cell(brokerage, Field::Rate).map(|c| c.edit.text.clone());
    assert!(shown.is_none() || shown.as_deref() == Some("9.5"), "Enter tidies the field: {shown:?}");

    // ↑ nudges a quarter point.
    click(&mut rt, &format!("projections/rate-{brokerage}"));
    press(&mut rt, Key::Up);
    assert_eq!(rt.state.current_assumption(brokerage).map(|a| a.annual_rate_bp), Some(975));

    // The monthly contribution, then Tab away commits it.
    let key = format!("projections/monthly-{brokerage}");
    clear_field(&mut rt, &key);
    type_text(&mut rt, "$1,250");
    press(&mut rt, Key::Tab);
    frames(&mut rt, 1);
    assert_eq!(rt.state.current_assumption(brokerage).map(|a| a.monthly), Some(Money::from_cents(125_000)));
    let cell = rt.state.assumption_cell(brokerage, Field::Monthly);
    // Tidied to the amount's own text, without commas (drawn `1,250`).
    assert!(cell.is_none_or(|c| c.error.is_none() && c.edit.text == "1250"), "tidied: {cell:?}");

    rt.state.flush();
    let saved = crate::testutil::saved(&dir.0, "Home");
    let a = saved.scenario(scenario).and_then(|s| s.assumptions.iter().find(|a| a.account == brokerage).copied());
    assert_eq!(a.map(|a| (a.annual_rate_bp, a.monthly)), Some((975, Money::from_cents(125_000))));
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn bad_input_shows_an_inline_message_and_esc_puts_it_back() {
    let mut app = App::scene(demo::data(), Route::Projections);
    app.select_scenario(app.data.scenarios[0].id);
    let mut rt = open(app);
    let k401 = account(&rt.state, "401(k)");
    let original = rt.state.current_assumption(k401);
    let key = format!("projections/rate-{k401}");
    clear_field(&mut rt, &key);
    type_text(&mut rt, "abc");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 1);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Enter a number, like 6.5"));
    let input = node(&tree, &key).and_then(|n| node(n, "input"));
    assert!(input.is_some_and(|n| has_state(n, "invalid")), "marked invalid: {input:?}");

    // An absurd rate is refused too, and the last good value stays in force.
    for _ in 0..3 {
        press(&mut rt, Key::Backspace);
    }
    type_text(&mut rt, "650");
    press(&mut rt, Key::Enter);
    assert!(shows_text(&rt.accessibility_json(), "between −50% and 50%"));
    assert_eq!(rt.state.current_assumption(k401), original, "650 must not become 6");

    // Esc, with the field still focused, restores what was there before the edit and clears
    // the message.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 1);
    assert_eq!(rt.state.current_assumption(k401), original);
    let cell = rt.state.assumption_cell(k401, Field::Rate);
    assert!(cell.is_none_or(|c| c.error.is_none() && c.edit.text == "4"), "{cell:?}");
    assert!(!shows_text(&rt.accessibility_json(), "between −50% and 50%"));

    // A bad amount.
    let key = format!("projections/monthly-{k401}");
    clear_field(&mut rt, &key);
    type_text(&mut rt, "12.345");
    press(&mut rt, Key::Enter);
    assert!(shows_text(&rt.accessibility_json(), "Use at most two decimal places."));
    assert_eq!(rt.state.current_assumption(k401), original, "12.345 must not become 12.34");
}

#[test]
fn reset_returns_an_account_to_the_scenario_default() {
    let mut app = App::scene(demo::data(), Route::Projections);
    app.select_scenario(app.data.scenarios[0].id);
    let mut rt = open(app);
    let car = account(&rt.state, "Subaru Outback");
    let scenario = edited(&rt);
    assert!(rt.state.data.scenario(scenario).is_some_and(|s| s.is_custom(car)));
    click(&mut rt, &format!("projections/reset-{car}"));
    frames(&mut rt, 2);
    let s = rt.state.data.scenario(scenario).cloned().unwrap_or_else(|| panic!("scenario"));
    assert!(!s.is_custom(car));
    let a = rt.state.data.account(car).cloned().unwrap_or_else(|| panic!("car"));
    assert_eq!(s.assumption(&a).annual_rate_bp, -1500, "Conservative's vehicle default");
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("projections/default-{car}")).is_some(), "marked Default");
    assert!(node(&tree, &format!("projections/reset-{car}")).is_none());

    // Editing a default makes it the user's again; focusing and leaving without a change doesn't.
    let home = account(&rt.state, "Home");
    click(&mut rt, &format!("projections/reset-{home}"));
    frames(&mut rt, 2);
    click(&mut rt, &format!("projections/rate-{home}"));
    frames(&mut rt, 1);
    press(&mut rt, Key::Tab);
    frames(&mut rt, 1);
    assert!(!rt.state.data.scenario(scenario).is_some_and(|s| s.is_custom(home)), "still default");
    press(&mut rt, Key::Up);
    press(&mut rt, Key::Enter);
    assert!(rt.state.data.scenario(scenario).is_some_and(|s| s.is_custom(home)), "committed nudge: now set");
}

#[test]
fn scenarios_add_rename_duplicate_delete() {
    let mut rt = open(App::scene(demo::data(), Route::Projections));
    assert_eq!(rt.state.data.scenarios.len(), 3);

    // Add.
    click(&mut rt, "projections/new-scenario");
    frames(&mut rt, 2);
    assert!(rt.state.projections.name_form.is_some());
    press(&mut rt, Key::Enter);
    assert!(shows_text(&rt.accessibility_json(), "Enter a name for the scenario."));
    type_text(&mut rt, "expected");
    press(&mut rt, Key::Enter);
    assert!(shows_text(&rt.accessibility_json(), "already a scenario called"));
    for _ in 0..8 {
        press(&mut rt, Key::Backspace);
    }
    type_text(&mut rt, "Retire early");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.projections.name_form.is_none());
    assert_eq!(rt.state.data.scenarios.len(), 4);
    let added = rt.state.data.scenarios[3].id;
    assert_eq!(edited(&rt), added, "the new scenario is selected");
    // It starts from the Expected defaults, as its dialog says (`Scenario::preset`).
    let preset = rt.state.data.scenario(added).and_then(|s| s.preset);
    assert_eq!(preset, Some(crate::model::ScenarioPreset::Expected));
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("projections/scenario-{added}")).is_some());
    assert!(shows_text(&tree, "Editing Retire early"));
    assert!(shows_text(&tree, "Retire early"), "a fourth line in the chart legend and table");

    // Rename.
    click(&mut rt, "projections/rename-scenario");
    frames(&mut rt, 2);
    press(&mut rt, Key::End);
    type_text(&mut rt, " at 50");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.scenario(added).map(|s| s.name.as_str()), Some("Retire early at 50"));

    // Duplicate the Expected scenario, after selecting it.
    let expected = rt.state.data.scenarios[1].id;
    click(&mut rt, &format!("projections/scenario-{expected}"));
    frames(&mut rt, 1);
    assert_eq!(edited(&rt), expected);
    let all = rt.elements();
    let fill = |id| all.iter().find(|e| e.key.as_deref() == Some(&format!("projections/scenario-{id}"))).unwrap().fill;
    assert_eq!(fill(expected), crate::ui::theme::selected(&crate::ui::theme::kit(false)));
    assert_ne!(fill(added), fill(expected));
    click(&mut rt, "projections/duplicate-scenario");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.scenarios.len(), 5);
    let copy = rt.state.data.scenarios[2].clone();
    assert_eq!(copy.name, "Expected copy");
    assert_eq!(edited(&rt), copy.id);
    assert_eq!(Some(&copy.assumptions), rt.state.data.scenario(expected).map(|s| &s.assumptions));

    // Delete it: confirm, and the one before it is selected.
    click(&mut rt, "projections/delete-scenario");
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Delete “Expected copy”?"));
    click(&mut rt, "projections/delete/confirm");
    frames(&mut rt, 2);
    assert!(rt.state.data.scenario(copy.id).is_none());
    assert_eq!(edited(&rt), expected);

    // Down to one: Delete is disabled and deleting is refused.
    while rt.state.data.scenarios.len() > 1 {
        click(&mut rt, "projections/delete-scenario");
        frames(&mut rt, 2);
        click(&mut rt, "projections/delete/confirm");
        frames(&mut rt, 2);
    }
    click(&mut rt, "projections/delete-scenario");
    frames(&mut rt, 2);
    assert!(rt.state.projections.deleting.is_none());
    assert_eq!(rt.state.data.scenarios.len(), 1);
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn the_horizon_changes_the_chart_and_milestones() {
    let mut rt = open(App::scene(demo::data(), Route::Projections));
    assert_eq!(rt.state.projections.horizon, 10);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "projections/milestone-10").is_some());
    assert!(node(&tree, "projections/milestone-20").is_none());

    rt.click("projections/horizon-presets/segment6");
    frames(&mut rt, 2);
    assert!(rt.state.projections.custom_horizon);
    click(&mut rt, "projections/horizon-more");
    frames(&mut rt, 2);
    assert_eq!(rt.state.projections.horizon, 11);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "projections/milestone-11").is_some(), "the final year is always a row");
    assert!(shows_text(&tree, "Projected net worth over the next 11 years"));

    rt.update(|s, _| s.set_projection_horizon(40));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    for y in [1, 5, 10, 20, 30, 40] {
        assert!(node(&tree, &format!("projections/milestone-{y}")).is_some(), "year {y}");
    }
    assert!(shows_text(&tree, "40 yrs"), "the chart reaches 40 years");
    click(&mut rt, "projections/horizon-more");
    frames(&mut rt, 1);
    assert_eq!(rt.state.projections.horizon, 40, "+ is disabled at 40");

    rt.update(|s, _| s.set_projection_horizon(1));
    frames(&mut rt, 2);
    click(&mut rt, "projections/horizon-less");
    frames(&mut rt, 1);
    assert_eq!(rt.state.projections.horizon, 1, "− is disabled at 1");
    let tree = rt.accessibility_json();
    assert!(node(&tree, "projections/milestone-1").is_some());
    assert!(node(&tree, "projections/milestone-5").is_none());
    assert!(shows_text(&tree, "11 mo"), "a one-year chart is monthly");
}

#[test]
fn milestones_show_assets_and_liabilities_under_each_scenario() {
    let rt = open(App::scene(demo::data(), Route::Projections));
    let p = rt.state.data.project_all(10);
    let tree = rt.accessibility_json();
    for (sc, proj) in rt.state.data.scenarios.iter().zip(&p) {
        assert!(node(&tree, &format!("projections/milestone-scenario-{}", sc.id)).is_some(), "{}", sc.name);
        assert!(shows_text(&tree, &proj.at_year(5).liabilities.format_compact(crate::model::MoneyFmt::visible("$"))));
    }
}

#[test]
fn empty_and_thin_states() {
    let rt = open(App::scene(Data::new_file(), Route::Projections));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No accounts to project"));
    assert!(node(&tree, "projections/start").is_some());

    let mut d = Data::new_file();
    d.add_account("Checking", AccountCategory::Cash);
    let mut rt = open(App::scene(d, Route::Projections));
    assert!(shows_text(&rt.accessibility_json(), "Start with your balances"));
    click(&mut rt, "projections/start");
    frames(&mut rt, 1);
    assert_eq!(rt.state.route, Route::NetWorth);
    assert!(rt.state.networth.update.is_some(), "straight into Update balances");

    let mut d = demo::data();
    d.scenarios.clear();
    let mut rt = open(App::scene(d, Route::Projections));
    assert!(shows_text(&rt.accessibility_json(), "No scenarios"));
    click(&mut rt, "projections/restore");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.scenarios.len(), 3);
    assert!(node(&rt.accessibility_json(), "projections/chart").is_some());
}

#[test]
fn a_debt_that_grows_is_called_out() {
    let mut app = App::scene(demo::data(), Route::Projections);
    app.select_scenario(app.data.scenarios[0].id);
    let mut rt = open(app);
    assert!(node(&rt.accessibility_json(), "projections/growing-debts").is_none());
    let card = account(&rt.state, "Visa Signature");
    rt.update(|s, _| {
        s.type_assumption(card, Field::Rate, "24");
        s.commit_assumption(card, Field::Rate);
    });
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "projections/growing-debts").is_some());
    // Wherever Assumptions is: below the chart, or beside it in a large window.
    assert!(shows_text(&tree, "Raise the payment in Assumptions to see it paid off."), "{tree}");
    assert!(shows_text(&tree, "Visa Signature in Conservative"));
    assert!(shows_text(&tree, "Grows every month"));
}

#[test]
fn chart_labels_land_on_round_times() {
    for years in 1..=40u32 {
        let (step, max) = chart_plan(years);
        let points = (years * 12 / step) as usize + 1;
        // What the kit does with `max_x_labels`: every ceil(n / max)-th point.
        let stride = points.div_ceil(max) as u32 * step;
        let round = match years {
            1 => 3,
            2..=3 => 6,
            _ => 12,
        };
        assert_eq!(stride % round, 0, "{years} years: labels every {stride} months");
        assert!(points.div_ceil(points.div_ceil(max)) <= 13, "{years} years: not too many labels");
    }
    assert_eq!(point_label(0), "Now");
    assert_eq!(point_label(3), "3 mo");
    assert_eq!(point_label(12), "1 yr");
    assert_eq!(point_label(18), "1 yr 6 mo");
    assert_eq!(point_label(480), "40 yrs");
}



#[test]
fn detailed_milestone_columns_use_the_available_width() {
    // Three years fit in 363 points where six don't.
    assert!(super::milestones::fits(3, 363.0, "$"));
    assert!(!super::milestones::fits(4, 363.0, "$"));
    assert!(!super::milestones::fits(6, 363.0, "$"));
    assert!(super::milestones::fits(6, 530.0, "$"));
    // A three-letter symbol widens every figure: the same three columns no longer fit.
    assert!(!super::milestones::fits(3, 363.0, "USD"));
}

#[test]
fn the_highlighted_million_uses_the_first_month_of_the_selected_scenario() {
    let mut rt = open(App::scene(demo::data(), Route::Projections));
    let scenario = rt.state.data.expected_scenario().unwrap();
    assert_eq!(edited(&rt), scenario.id);
    let expected = rt.state.data.project(scenario, 10).unwrap();
    let goal = super::milestones::crossing(&rt.state, &expected).unwrap();
    assert_eq!((goal.amount, goal.month), (Money::from_units(1_000_000), 67));
    assert!(expected.at_month(66).net_worth < goal.amount && expected.at_month(67).net_worth >= goal.amount);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "$1 million in June 2032"));
    assert!(shows_text(&tree, "Expected first reaches $1 million in June 2032, Future dollars"));
    assert!(shows_text(&tree, "Now: net worth"));
    let conservative = rt.state.data.scenarios[0].id;
    rt.click("projections/scenarios-trigger");
    frames(&mut rt, 18);
    rt.click(&format!("projections/scenarios-option-{conservative}"));
    frames(&mut rt, 24);
    assert_eq!(edited(&rt), conservative);
    assert!(!shows_text(&rt.accessibility_json(), "$1 million in June 2032"));
    rt.click("projections/by-year");
    frames(&mut rt, 2);
    assert!(rt.find("projections/annual-10").is_some());
    rt.click("projections/horizon-presets/segment1");
    frames(&mut rt, 2);
    assert_eq!(rt.state.projections.horizon, 5);
    assert!(rt.find("projections/annual-5").is_some() && rt.find("projections/annual-6").is_none());
    rt.click("projections/by-year");
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "$1 million not reached in 5 years"), "no crossing inside five years");
    assert!(!rt.state.is_dirty());
}

#[test]
fn the_projection_calendar_starts_on_the_snapshot_even_when_it_is_stale() {
    let mut app = App::scene(demo::data(), Route::Overview);
    app.today = app.today.add_months(14);
    let mut rt = open(app);
    let overview = rt.accessibility_json();
    assert!(shows_text(&overview, "Expected scenario · 2036"));
    assert!(!shows_text(&overview, "Expected scenario · 2038"));
    assert!(shows_text(&overview, "10-year projection from Nov 1, 2026"));
    rt.click("overview/outlook");
    frames(&mut rt, 2);
    assert_eq!(rt.state.route, Route::Projections);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Expected net worth in 2036"));
    assert!(shows_text(&tree, "$1 million in June 2032"));
    assert!(node(&tree, "projections/stale").is_some());
    assert!(shows_text(&tree, "Projected net worth over 10 years from Nov 1, 2026"));
    assert!(shows_text(&tree, "Nov 1, 2026: net worth"));
    assert!(!shows_text(&tree, "Now: net worth"));
    assert!(shows_text(&tree, "Nov 2027 (1 year from start)"));
}

#[test]
fn todays_money_converts_every_output_and_the_rate_applies_only_on_apply() {
    use crate::testutil::{frames, runtime, shows_text};
    let mut rt = runtime(App::scene(crate::model::household::household(), Route::Projections));
    rt.frame(0.0);
    assert!(shows_text(&rt.accessibility_json(), "$1,551,563"));
    rt.click("projections/todays-money");
    frames(&mut rt, 2);
    assert!(rt.state.todays_money());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "$1,154,509"));
    assert!(shows_text(&tree, "$1,551,563 before inflation."));
    assert!(shows_text(&tree, "$1 million in September 2034"));
    // Other rate typed but not applied: nothing moves; 20.01 is refused under the field.
    rt.click("projections/inflation-rate");
    frames(&mut rt, 3);
    rt.update(|s, _| if let Some(r) = &mut s.projections.rate { r.follow = false; r.edit = rune::TextEdit::new("20.01"); });
    frames(&mut rt, 2);
    rt.click("projections/inflation-apply");
    frames(&mut rt, 2);
    assert_eq!(rt.state.projections.rate.as_ref().and_then(|r| r.error.as_deref()), Some("Enter a rate from 0 to 20."));
    assert_eq!(rt.state.data.inflation.custom_bp, None);
    rt.update(|s, _| if let Some(r) = &mut s.projections.rate { r.edit = rune::TextEdit::new("2.5"); r.error = None; });
    frames(&mut rt, 2);
    rt.click("projections/inflation-apply");
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.inflation.custom_bp, Some(250));
    assert_eq!(rt.state.data.retire.inflation_bp, 300);
    assert!(shows_text(&rt.accessibility_json(), "$1,212,079"));
    // Off keeps the rate for next time.
    rt.click("projections/todays-money");
    frames(&mut rt, 2);
    assert!(!rt.state.todays_money());
    assert_eq!(rt.state.data.inflation.custom_bp, Some(250));
}
