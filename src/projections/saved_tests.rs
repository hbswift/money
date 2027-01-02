//! Saved forecasts end to end: clicked and typed in the real app.

use rune::{Key, Runtime};

use super::View;
use super::saved_table::story_words;
use super::scenes_saved::one_sided;
use crate::app::{App, Route};
use crate::model::household::{household, with_life_events, with_saved_forecast};
use crate::model::projection_compare::{Group, Part, Story};
use crate::model::projection_saved::ForecastAccount;
use crate::model::{AccountCategory, Balance, Data, Date, LEVEL, MASK, Money, MoneyFmt, demo};
use crate::testutil::{TempDir, boxed_runtime_at, focused_key, frames, has_state, node, press, runtime, shows_text, store, type_text};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn open(mut app: App) -> Runtime<App> {
    app.projections.view = View::Saved;
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    rt
}

fn scene(d: Data) -> Runtime<App> {
    open(App::scene(d, Route::Projections))
}

fn shows(rt: &Runtime<App>, text: &str) -> bool {
    shows_text(&rt.accessibility_json(), text)
}

fn name_of(rt: &Runtime<App>, key: &str) -> String {
    let tree = rt.accessibility_json();
    node(&tree, key).unwrap_or_else(|| panic!("no {key}: {tree}"))["name"].as_str().unwrap_or_default().to_owned()
}

/// Brings `key` into view and clicks it.
fn click(rt: &mut Runtime<App>, key: &str) {
    let k = key.to_owned();
    rt.update(move |_, tx| tx.scroll_center_in_instant("projections-saved/page", k));
    frames(rt, 3);
    rt.click(key);
    frames(rt, 3);
}

fn account(d: &Data, name: &str) -> crate::model::AccountId {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap()
}

#[test]
fn a_forecast_saved_here_is_kept_while_the_scenario_and_the_balances_move_on() {
    let dir = TempDir::new("saved-forecasts");
    let mut app = App::new(with_life_events(household()), Some(store(&dir.0)), demo::today());
    app.navigate(Route::Projections);
    let mut rt = open(app);
    let before = rt.state.data.clone();
    assert!(shows(&rt, "No saved forecasts yet"));
    rt.click("projections/saved/add");
    frames(&mut rt, 30);
    assert!(shows(&rt, "the 3 life events that are switched on aren\u{2019}t part of it"));
    assert_eq!(focused_key(&rt).as_deref(), Some("input"), "the name");
    type_text(&mut rt, "Before the move");
    rt.click("projections/saved/years/segment1");
    frames(&mut rt, 2);
    rt.click("projections/saved/form/submit");
    frames(&mut rt, 30);
    let id = rt.state.data.forecasts[0].id;
    let kept = rt.state.data.forecast(id).unwrap().clone();
    assert_eq!((kept.name.as_str(), kept.scenario.as_str(), kept.years, kept.from, kept.saved), ("Before the move", "Expected", 5, on(2026, 11, 1), demo::today()));
    assert!(shows(&rt, "Nothing recorded since Nov 1, 2026"));
    let mut same = rt.state.data.clone();
    (same.forecasts, same.next_id) = (Vec::new(), before.next_id);
    assert_eq!(same, before, "saving changes nothing else");

    // The live scenario, typed on Scenarios, and then the day's balances from the button here.
    let brokerage = account(&rt.state.data, "Brokerage");
    rt.update(move |s, _| {
        s.set_projections_view(View::Scenarios);
        s.type_assumption(brokerage, super::Field::Monthly, "9000");
        assert!(s.commit_assumption(brokerage, super::Field::Monthly));
        s.set_projections_view(View::Saved);
    });
    frames(&mut rt, 3);
    rt.click("projections/saved/update");
    frames(&mut rt, 30);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    assert_eq!(rt.state.data.latest_snapshot().map(|s| s.date), Some(demo::today()));
    rt.update(|s, _| s.navigate(Route::Projections));
    frames(&mut rt, 3);
    assert_eq!(*rt.state.data.forecast(id).unwrap(), kept, "still what was saved");
    // 19 of November's 30 days on. Its balances are the same, so the forecast is ahead of them.
    assert_eq!(name_of(&rt, "projections/saved/state"), "Behind forecast on");
    let forecast = kept.net_worth(&kept.path(), 19.0 / 30.0, None);
    assert!(shows(&rt, &forecast.format_whole(MoneyFmt::visible("$"))) && shows(&rt, "$461,876"));
    rt.state.flush();
    let saved = crate::testutil::saved(&dir.0, "Home");
    assert_eq!((&saved.forecasts, saved.level), (&vec![kept], LEVEL));
}

#[test]
fn the_figures_the_chart_and_the_table_are_of_the_date_chosen() {
    let mut rt = scene(with_saved_forecast(household()));
    assert_eq!(name_of(&rt, "projections/saved/state"), "Behind forecast on");
    assert!(shows(&rt, "\u{2212}$45,086") && shows(&rt, "8.9% below the Expected forecast saved on Nov 1, 2025"));
    assert!(shows(&rt, "Credit Union Savings can\u{2019}t be compared. The others are $35,794 behind the forecast."));
    assert!(shows(&rt, "Nov 1, 2026: Recorded $462K, Forecast $507K"));
    // Cash is behind by the account left out of the sentence, which says it is of the rest.
    assert!(shows(&rt, "\u{2212}$1,889") && shows(&rt, "The rest of Cash pulled the other way, at $7,403 more than forecast."));
    rt.click("projections/saved/chart-band-7");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert_eq!(node(&tree, "projections/saved/date-trigger").unwrap()["value"], "Jun 1, 2026");
    let [recorded, forecast] = [452_923, 470_523].map(|u| Money::from_units(u).format_whole(MoneyFmt::visible("$")));
    for key in ["projections/saved/recorded", "projections/saved/forecast"] {
        let text = if key.ends_with("recorded") { &recorded } else { &forecast };
        assert!(shows_text(node(&tree, key).unwrap(), text), "{key}: {text}");
    }
    assert!(shows_text(node(&tree, "projections/saved/total").unwrap(), &forecast) && shows(&rt, "\u{2212}$17,600"));
    // The first day is level: whole, like the figures beside it.
    let first = rt.state.data.snapshot_on(on(2025, 11, 1)).unwrap().id;
    rt.update(move |s, _| s.projections.saved.picked = Some(first));
    frames(&mut rt, 2);
    assert_eq!((name_of(&rt, "projections/saved/state").as_str(), name_of(&rt, "projections/saved/difference").as_str()), ("Level with forecast on", "$0"));
    rt.click("projections/saved/chart-band-7");
    frames(&mut rt, 3);
    // A group opens to its accounts, and Escape closes it.
    click(&mut rt, "projections/saved/group-cash");
    assert!(shows(&rt, "High-Yield Savings") && shows(&rt, "Archived, no balance recorded"));
    rt.update(|_, tx| tx.blur());
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert!(rt.state.projections.saved.open.is_empty());
    assert_eq!(rt.state.projections.view, View::Saved);
}

#[test]
fn the_choice_moves_with_the_forecasts_and_the_snapshots() {
    let mut d = with_saved_forecast(household());
    let other = d.save_forecast(d.scenarios[2].id, 1, "Hopeful", on(2024, 1, 1)).unwrap();
    if let Some(f) = d.forecasts.last_mut() { f.from = on(2026, 2, 1); }
    let first = d.forecasts[0].id;
    let day = d.snapshot_on(on(2026, 5, 1)).unwrap().id;
    let mut rt = scene(d);
    assert_eq!(rt.state.shown_forecast().map(|f| f.id), Some(first), "the last saved");
    rt.update(move |s, _| s.projections.saved.picked = Some(day));
    frames(&mut rt, 2);
    assert_eq!(node(&rt.accessibility_json(), "projections/saved/date-trigger").unwrap()["value"], "May 1, 2026");
    // The date goes with the snapshot, and back to the latest when that is deleted.
    rt.update(move |s, _| { s.edit(|d| d.delete_snapshot(day)); });
    frames(&mut rt, 2);
    assert_eq!(node(&rt.accessibility_json(), "projections/saved/date-trigger").unwrap()["value"], "Nov 1, 2026");
    rt.update(move |s, _| s.choose_forecast(other));
    frames(&mut rt, 2);
    assert!(shows(&rt, "the Optimistic forecast saved on Jan 1, 2024") && shows(&rt, "Optimistic, 1 year"));
    assert_eq!(rt.state.projections.saved.picked, None);
}

#[test]
fn a_name_is_checked_changed_and_left_alone_by_escape() {
    let mut d = with_saved_forecast(household());
    d.save_forecast(d.scenarios[0].id, 5, "Plan A", on(2025, 1, 1)).unwrap();
    let id = d.forecasts[0].id;
    let mut rt = scene(d);
    let rename = |rt: &mut Runtime<App>| {
        rt.click("projections/saved/menu-trigger");
        frames(rt, 30);
        rt.click("projections/saved/rename");
        frames(rt, 30);
    };
    rename(&mut rt);
    type_text(&mut rt, "plan a");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(shows(&rt, "There\u{2019}s already a saved forecast with this name."));
    assert!(rt.state.projections.saved.form.is_some(), "what was typed stays");
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert_eq!(rt.state.data.forecast(id).unwrap().name, "");
    rename(&mut rt);
    type_text(&mut rt, "Our first year");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    assert_eq!(rt.state.data.forecast(id).unwrap().name, "Our first year");
    assert!(shows(&rt, "Our first year"));

    // Remove asks, Return keeps it, and the other one shows once it has gone.
    let others = rt.state.data.forecasts[1].clone();
    rt.click("projections/saved/menu-trigger");
    frames(&mut rt, 30);
    rt.click("projections/saved/remove");
    frames(&mut rt, 30);
    assert!(shows(&rt, "Remove \u{201c}Our first year\u{201d}?"));
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    assert_eq!(rt.state.data.forecasts.len(), 2);
    rt.update(move |s, _| s.projections.saved.removing = Some(id));
    frames(&mut rt, 30);
    let before = rt.state.data.clone();
    rt.click("projections/saved/remove-dialog/confirm");
    frames(&mut rt, 30);
    assert_eq!(rt.state.data.forecasts, [others]);
    assert_eq!((&rt.state.data.snapshots, &rt.state.data.scenarios, &rt.state.data.accounts), (&before.snapshots, &before.scenarios, &before.accounts));
    assert_eq!(rt.state.shown_forecast().map(|f| f.name.as_str()), Some("Plan A"));
}

#[test]
fn escape_isnt_used_up_on_a_group_the_date_doesnt_have() {
    let mut d = with_saved_forecast(household());
    let boat = d.add_account("Boat", AccountCategory::OtherAsset);
    d.snapshots.last_mut().unwrap().balances.push(Balance { account: boat, amount: Money::from_units(900), by: Default::default() });
    let first = d.snapshot_on(on(2025, 11, 1)).unwrap().id;
    let mut app = App::scene(d, Route::Projections);
    app.projections.view = View::Saved;
    app.projections.saved.open = vec![Group::Other];
    assert!(app.forecast_groups_open());
    app.projections.saved.picked = Some(first);
    assert!(!app.forecast_groups_open());
    app.projections.saved.open.push(Group::Cash);
    assert!(app.forecast_groups_open());
}

#[test]
fn what_was_assumed_has_a_page_and_escape_leaves_it() {
    let mut rt = scene(with_saved_forecast(household()));
    click(&mut rt, "projections/saved/assumptions");
    assert!(shows(&rt, "Your balances on Nov 1, 2025") && shows(&rt, "Nov 1, 2035, 10 years") && shows(&rt, "3% a year"));
    let tree = rt.accessibility_json();
    assert!(node(&tree, "projections/view").is_some(), "the tabs stay");
    assert!(shows_text(&tree, "$165,054.33") && shows_text(&tree, "6.5%") && shows_text(&tree, "$1,650.00"));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert!(!rt.state.projections.saved.assumptions && rt.state.projections.view == View::Saved);
    // Leaving the screen closes the page too.
    rt.update(|s, _| { s.projections.saved.assumptions = true; s.navigate(Route::Overview); });
    assert!(!rt.state.projections.saved.assumptions);
}

#[test]
fn every_state_says_what_it_is() {
    let says = |d: Data, words: &[&str]| {
        let rt = scene(d);
        for w in words { assert!(shows(&rt, w), "{w}: {}", rt.accessibility_json()); }
    };
    let of = |change: fn(&mut Data)| { let mut d = with_saved_forecast(household()); change(&mut d); d };
    says(of(|d| d.forecasts.clear()), &["No saved forecasts yet", "Save forecast"]);
    says(of(|d| { d.forecasts.clear(); d.snapshots.clear() }), &["Start with your balances"]);
    says(Data::new_file(), &["No accounts to project"]);
    says(of(|d| d.snapshots.retain(|s| s.date <= on(2025, 11, 1))), &["Nothing recorded since Nov 1, 2025", "on Nov 1, 2035", "Update balances", "Saved assumptions"]);
    says(of(|d| d.snapshots.clear()), &["Nothing recorded since Nov 1, 2025"]);
    says(of(|d| { d.snapshots.retain(|s| s.date <= on(2025, 11, 1)); if let Some(s) = d.snapshots.last_mut() { s.balances.pop(); } }), &["Nothing recorded since Nov 1, 2025", "The balances on Nov 1, 2025 were changed after this was saved."]);
    says(of(|d| { d.accounts.clear(); d.scenarios.clear() }), &["12 accounts can\u{2019}t be compared."]);
    says(of(|d| (d.forecasts[0].years, d.forecasts[0].from) = (1, on(2023, 3, 1))), &["Nothing later was recorded while this forecast ran", "Mar 1, 2023 to Mar 1, 2024"]);
    says(of(|d| (d.forecasts[0].years, d.forecasts[0].from) = (1, on(2025, 6, 1))), &["This forecast ends on Jun 1, 2026. The 5 later snapshots aren\u{2019}t compared.", "Jun 1, 2026"]);
    says(of(|d| d.snapshots.retain(|s| s.date != on(2025, 11, 1))), &["There is no longer a snapshot on Nov 1, 2025."]);
    says(of(|d| d.snapshots.iter_mut().filter(|s| s.date == on(2025, 11, 1)).for_each(|s| s.balances.truncate(3))), &["The balances on Nov 1, 2025 were changed after this was saved."]);
    says(of(|d| d.snapshots.retain(|s| s.date.month() != 3)), &["Nothing was recorded between Feb 1, 2026 and Apr 1, 2026. The faint line only joins the two."]);
    says(of(|d| d.snapshots.retain(|s| s.date.month() % 2 == 1)), &["There are 6 gaps of two months or more with nothing recorded."]);
    // Forecast at nothing and not recorded: on one side, and changing nothing.
    let rt = scene(of(|d| d.forecasts[0].accounts.iter_mut().filter(|a| a.name == "Credit Union Savings").for_each(|a| a.start = Some(Money::ZERO))));
    assert!(!shows(&rt, "be compared") && shows(&rt, "Investments and retirement set you back the most"));
    says(of(one_sided), &[
        "6 accounts can\u{2019}t be compared. The others are $36,357 behind the forecast.", "High-Yield Savings has no balance on Nov 1, 2026.", "Credit Union Savings and Subaru Outback are archived, with no balance on Nov 1, 2026.",
        "Roth IRA is no longer in the book.", "Coins isn\u{2019}t in the forecast.", "Loan to a friend has moved between assets and debts.",
        "They can\u{2019}t be compared, so all that was forecast or recorded for them is in the difference. The others are $36,357 behind the forecast.",
        "Among the accounts that can be compared, the rest of Investments and retirement set you back the most, at $37,427 less than forecast. The rest of Property and vehicles pulled the other way, at $1,846 more than forecast.",
    ]);
}

#[test]
fn todays_money_says_whose_and_keeps_the_latest_date_as_it_is() {
    let mut app = App::scene(with_saved_forecast(household()), Route::Projections);
    app.data.inflation.custom_bp = Some(900);
    app.projections.saved.picked = app.data.snapshot_on(on(2026, 5, 1)).map(|s| s.id);
    let mut rt = open(app);
    let recorded = |rt: &Runtime<App>, words: &str| shows_text(node(&rt.accessibility_json(), "projections/saved/recorded").unwrap(), words);
    let whole = |m: Money| m.format_whole(MoneyFmt::visible("$"));
    let may = rt.state.data.snapshot_on(on(2026, 5, 1)).unwrap().totals(&rt.state.data.accounts).net_worth;
    assert!(recorded(&rt, &whole(may)) && shows(&rt, "are both in that date\u{2019}s money"));
    click(&mut rt, "projections/saved/todays-money");
    // Half a year at the 3% saved with it, not the book's 9%: × 1.0148891…
    let today = whole(Money::from_units_f64(may.to_units_f64() * 1.014_889_156_509_222));
    assert!(recorded(&rt, &today), "{today}");
    assert!(shows(&rt, "Every amount is in Nov 2026 money, at inflation of 3% a year, the rate saved with this forecast."));
    rt.update(|s, _| s.projections.saved.picked = None);
    frames(&mut rt, 2);
    assert!(recorded(&rt, "$461,876"));
}

#[test]
fn what_a_forecast_comes_to_is_in_the_money_the_page_is_in() {
    let mut d = household();
    d.save_forecast(d.expected_scenario().unwrap().id, 10, "", demo::today()).unwrap();
    let mut app = App::scene(d, Route::Projections);
    app.set_todays_money(true);
    let mut rt = open(app);
    // $1,551,563 less ten years of 3%.
    assert!(shows(&rt, "$1,154,509 on Nov 1, 2036, in Nov 2026 money."));
    rt.update(|s, _| s.set_todays_money(false));
    frames(&mut rt, 2);
    assert!(shows(&rt, "$1,551,563 on Nov 1, 2036. Record"));
}

#[test]
fn beside_the_widest_sidebar_the_tabs_and_the_horizon_keep_one_line() {
    let mut d = with_life_events(with_saved_forecast(household()));
    d.forecasts[0].saved = on(2025, 11, 30);
    let mut app = App::scene(d, Route::Projections);
    app.projections.custom_horizon = true;
    let mut rt = boxed_runtime_at(app, (860.0, 560.0));
    for (view, sidebar) in [View::Scenarios, View::Life, View::Invest, View::Goals, View::Saved].into_iter().flat_map(|v| [240.0, 284.0, 300.0, 320.0].map(|w| (v, w))) {
        rt.update(move |s, _| { s.sidebar.set_width(sidebar); s.set_projections_view(view); });
        frames(&mut rt, 2);
        let tree = rt.accessibility_json();
        let bounds = |key: &str| node(&tree, key).unwrap()["bounds"].as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect::<Vec<_>>();
        let control = match view { View::Invest => continue, View::Saved => "projections/saved/picker-trigger", _ => "projections/horizon-list-trigger" };
        assert_eq!(bounds(control)[1], bounds("projections/view")[1], "{view:?} beside {sidebar}");
        if view == View::Saved {
            let day = rt.elements().into_iter().find(|e| e.text.as_deref() == Some("Nov 30, 2025")).unwrap();
            assert!(!day.text_cut, "beside {sidebar}: {:?}", day.rect);
        }
    }
}

#[test]
fn while_amounts_are_hidden_ahead_and_behind_look_the_same() {
    // Two books alike but for the amounts: one ahead and one behind, one with an account at nothing,
    // and one with something to be paid into an account never recorded.
    let drawn = |ahead: bool, difference: bool| {
        let mut d = with_saved_forecast(household());
        for b in d.snapshots.iter_mut().skip(6).flat_map(|s| &mut s.balances) { b.amount = Money::from_cents(if ahead { b.amount.cents() * 3 } else { b.amount.cents() / 7 }); }
        for a in &mut d.forecasts[0].accounts { if ahead && a.name == "Credit Union Savings" { a.start = Some(Money::ZERO); } }
        // Closed before the forecast was saved, one of them at nothing in one book.
        let closed = ["Closed", "Shut"].map(|name| d.add_account(name, AccountCategory::Loan));
        for id in closed { d.set_archived(id, true); }
        let mut then = Data { snapshots: d.snapshots.iter().filter(|s| s.date == on(2025, 11, 1)).cloned().collect(), ..d.clone() };
        for (account, units) in closed.into_iter().zip([if ahead { 0 } else { 1 }, 5]) {
            then.snapshots[0].balances.push(Balance { account, amount: Money::from_units(units), by: Default::default() });
        }
        then.forecasts.clear();
        then.save_forecast(then.scenarios[1].id, 10, "", on(2025, 11, 1)).unwrap();
        d.forecasts[0].accounts.extend(then.forecasts[0].accounts.iter().filter(|a| closed.contains(&a.account)).cloned());
        let monthly = if ahead { Money::from_units(100) } else { Money::ZERO };
        let plan = ForecastAccount { account: d.add_account("Plan", AccountCategory::OtherAsset), name: "Plan".into(), category: AccountCategory::OtherAsset, start: None, annual_rate_bp: 0, monthly };
        d.forecasts[0].accounts.push(plan);
        if let Some(s) = d.snapshots.iter_mut().find(|s| s.date == on(2025, 11, 1) && ahead) { s.balances[0].amount = Money::from_units(3); }
        let mut app = App::scene(d, Route::Projections);
        app.hide_amounts = true;
        app.projections.saved.open = Group::ALL.to_vec();
        app.projections.saved.difference = difference;
        app.projections.view = View::Saved;
        let mut rt = boxed_runtime_at(app, (1180.0, 2400.0));
        rt.frame(0.0);
        frames(&mut rt, 3);
        let drawn: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text.map(|t| format!("{t} {:?} {:?}", e.rect, e.text_color))).collect();
        (drawn, rt.accessibility_json().to_string())
    };
    for difference in [false, true] {
        let (a, b) = (drawn(true, difference), drawn(false, difference));
        assert_eq!(a.0, b.0);
        assert_eq!(a.1, b.1);
        assert!(a.1.contains(MASK) && a.1.contains("Compared with forecast on") && a.1.contains("4 accounts can\u{2019}t be compared.") && a.1.contains("Credit Union Savings, Closed and Shut are archived"));
        for said in ["Ahead", "Behind", "ahead", "behind", "above", "below", "furthest", "0.9%"] { assert!(!a.1.contains(said), "{said}: {}", a.1); }
    }
}

#[test]
fn the_axis_names_a_month_once() {
    let words = |to: Date| {
        let from = on(2025, 11, 1);
        super::saved::axis(from, to, crate::model::projection_saved::months_between(from, to), 900.0).into_iter().map(|(_, w)| w).collect::<Vec<_>>()
    };
    assert_eq!(words(on(2026, 2, 25)), ["Nov 2025", "Dec", "Jan 2026", "Feb"]);
    assert_eq!(words(on(2026, 2, 1)), ["Nov 2025", "Dec", "Jan 2026", "Feb"]);
    // Seven months after the last yearly one there is no room for both in a narrow page.
    let narrow = super::saved::axis(on(2019, 12, 1), on(2026, 7, 10), 79.3, 690.0);
    assert_eq!(narrow.iter().rev().take(2).map(|(_, w)| w.as_str()).collect::<Vec<_>>(), ["Jul 2026", "Dec 2024"]);
    assert_eq!(words(on(2025, 11, 18)), ["Nov 1, 2025", "Nov 18, 2025"]);
}

#[test]
fn the_sentence_is_right_either_way() {
    let part = |group, forecast, recorded| Part { group, forecast: Money::from_cents(forecast), recorded: Money::from_cents(recorded) };
    let say = |story, partial: bool| story_words(story, if partial { &[Group::Cash] } else { &[] }, MoneyFmt::visible("$"));
    let (cash, debts) = (part(Group::Cash, 100_000, 183_200), part(Group::Liabilities, 100_000, 173_000));
    assert_eq!(say(Story::Level, false), "Every group is level with its forecast.");
    assert_eq!(say(Story::One(debts), false), "All of the difference is in Liabilities, at $730 more owed than forecast.");
    assert_eq!(say(Story::Most(cash), false), "Cash put you furthest ahead, at $832 more than forecast.");
    assert_eq!(say(Story::Against { lead: cash, other: debts }, false), "Cash put you furthest ahead, at $832 more than forecast. Liabilities pulled the other way, at $730 more owed than forecast.");
    assert_eq!(say(Story::Against { lead: debts, other: cash }, true), "Among the accounts that can be compared, Liabilities set you back the most, at $730 more owed than forecast. The rest of Cash pulled the other way, at $832 more than forecast.");
    let paid = part(Group::Liabilities, 100_000, 99_970);
    assert_eq!(say(Story::Most(paid), false), "Liabilities put you furthest ahead, at $0.30 less owed than forecast.", "never $0");
    let down = part(Group::Property, 200_000, 116_800);
    assert_eq!(say(Story::Even { up: cash, down }, false), "The groups cancel out. Cash put you furthest ahead, at $832 more than forecast, and Property and vehicles set you back the most, at $832 less than forecast.");
}

#[test]
fn in_a_narrow_page_the_horizon_is_a_list_and_does_the_same() {
    let app = App::scene(household(), Route::Projections);
    let mut rt = boxed_runtime_at(app, (860.0, 560.0));
    rt.frame(0.0);
    frames(&mut rt, 2);
    rt.click("projections/horizon-list-trigger");
    frames(&mut rt, 30);
    rt.click("projections/horizon-list-option-20");
    frames(&mut rt, 30);
    assert_eq!(rt.state.projections.horizon, 20);
    assert_eq!(node(&rt.accessibility_json(), "projections/horizon-list-trigger").unwrap()["value"], "20 years");
    rt.update(|_, tx| tx.focus("projections/horizon-list-trigger", true));
    press(&mut rt, Key::Text(" ".into()));
    frames(&mut rt, 30);
    type_text(&mut rt, "cus");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    assert_eq!(focused_key(&rt).as_deref(), Some("projections/horizon-less"));
    rt.click("projections/horizon-less");
    frames(&mut rt, 3);
    assert_eq!(rt.state.projections.horizon, 19);
    assert!(rt.elements().iter().all(|e| e.key.as_deref() != Some("projections/horizon-presets")));
}

#[test]
fn a_newer_moneys_book_can_be_read_and_not_changed() {
    let mut d = with_saved_forecast(household());
    d.level = LEVEL + 1;
    let mut rt = scene(d);
    let before = rt.state.data.clone();
    assert!(shows(&rt, "\u{2212}$45,086"));
    assert!(rt.state.read_only());
    assert!(node(&rt.accessibility_json(), "projections/saved/add-top").is_none());
    rt.click("projections/saved/menu-trigger");
    frames(&mut rt, 30);
    let tree = rt.accessibility_json();
    assert!(["rename", "remove"].iter().all(|what| has_state(node(&tree, &format!("projections/saved/{what}")).unwrap(), "disabled")));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    rt.click("projections/saved/chart-band-3");
    frames(&mut rt, 2);
    assert!(rt.state.projections.saved.picked.is_some());
    assert_eq!(rt.state.data, before);
}

#[test]
fn a_category_changed_since_leaves_the_forecast_where_it_was() {
    let mut d = with_saved_forecast(household());
    let savings = account(&d, "High-Yield Savings");
    d.update_account(savings, "House fund", AccountCategory::Investment);
    let mut rt = scene(d);
    assert!(shows(&rt, "$40,221"), "Cash was forecast at the same");
    click(&mut rt, "projections/saved/group-cash");
    assert!(shows(&rt, "House fund") && shows(&rt, "Forecast as High-Yield Savings"));
}
