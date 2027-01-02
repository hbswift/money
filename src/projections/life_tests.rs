//! Life events end to end: clicked and typed in the real app.

use rune::{Key, Runtime};

use super::View;
use super::life::Shows;
use super::life_list::{amount_words, event_words};
use crate::app::{App, Route};
use crate::model::household::{household, with_life_events};
use crate::model::life_events::{EventInput, Flow, LifeEvent, When};
use crate::model::{AccountCategory, AccountId, Balance, Data, Date, LEVEL, LifeEventId, Money, MoneyFmt, demo};
use crate::testutil::{TempDir, focused_key, frames, has_state, node, press, runtime, runtime_with, shows_text, store, type_text};

fn open(mut app: App) -> Runtime<App> {
    app.projections.view = View::Life;
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    rt
}

fn scene(d: Data) -> Runtime<App> {
    open(App::scene(d, Route::Projections))
}

fn account(d: &Data, name: &str) -> AccountId {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap()
}

fn event_id(rt: &Runtime<App>, name: &str) -> LifeEventId {
    rt.state.data.life_events.iter().find(|e| e.name == name).map(|e| e.id).unwrap()
}

/// Brings `key` into view and clicks it.
fn click(rt: &mut Runtime<App>, key: &str) {
    let k = key.to_owned();
    rt.update(move |_, tx| tx.scroll_center_in_instant("projections-life/page", k));
    frames(rt, 3);
    rt.click(key);
    frames(rt, 3);
}

fn focus(rt: &mut Runtime<App>, key: &'static str) {
    rt.update(move |_, tx| tx.focus(key, false));
    frames(rt, 1);
}

fn name_of(rt: &Runtime<App>, key: &str) -> String {
    let tree = rt.accessibility_json();
    node(&tree, key).unwrap_or_else(|| panic!("no {key}: {tree}"))["name"].as_str().unwrap_or_default().to_owned()
}

fn shows(rt: &Runtime<App>, text: &str) -> bool {
    shows_text(&rt.accessibility_json(), text)
}

/// Opens a month field and takes `month` of the year `later` years after the one it opens on.
fn pick_month(rt: &mut Runtime<App>, field: &str, later: usize, month: u32) {
    rt.click(&format!("{field}/month"));
    frames(rt, 30);
    for _ in 0..later {
        rt.click(&format!("{field}/year-more"));
        frames(rt, 2);
    }
    rt.click(&format!("{field}/month-{month}"));
    frames(rt, 2);
    rt.click(&format!("{field}/month-done"));
    frames(rt, 30);
}

#[test]
fn an_event_is_added_switched_edited_and_deleted_and_nothing_else_changes() {
    let dir = TempDir::new("life-events");
    let mut app = App::new(household(), Some(store(&dir.0)), demo::today());
    app.navigate(Route::Projections);
    let mut rt = open(app);
    let before = rt.state.data.clone();
    assert!(shows(&rt, "No life events yet"));
    rt.click("projections/life/add");
    frames(&mut rt, 30);
    type_text(&mut rt, "Take six months off");
    // Nothing chosen yet: it says what is missing, goes there and saves nothing.
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(rt.state.data.life_events.is_empty());
    assert!(shows(&rt, "Choose an account.") && shows(&rt, "Enter an amount."));
    assert_eq!(focused_key(&rt).as_deref(), Some("projections/life/account-trigger"));
    press(&mut rt, Key::Text(" ".into()));
    frames(&mut rt, 30);
    type_text(&mut rt, "high");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    focus(&mut rt, "projections/life/amount");
    type_text(&mut rt, "4000");
    let drawn = rt.elements().into_iter().any(|e| e.text.as_deref() == Some("4,000"));
    assert!(drawn, "the amount is grouped as it is typed");
    rt.click("projections/life/repeat/segment2");
    frames(&mut rt, 2);
    pick_month(&mut rt, "projections/life/first", 5, 7);
    // The last month opens on the first one.
    pick_month(&mut rt, "projections/life/last", 0, 12);
    rt.click("projections/life/form/submit");
    frames(&mut rt, 30);
    assert_eq!(rt.state.projections.life.form.as_ref().map(|f| &f.errors), None);
    let id = event_id(&rt, "Take six months off");
    let savings = account(&rt.state.data, "High-Yield Savings");
    assert_eq!(*rt.state.data.life_event(id).unwrap(), LifeEvent {
        id, name: "Take six months off".into(), account: savings, flow: Flow::Withdrawal, amount: Money::from_units(4_000),
        when: When::Between { first: (2031, 7), last: (2031, 12) }, on: true,
    });
    assert!(shows(&rt, "Six withdrawals from High-Yield Savings, through Dec 2031") && shows(&rt, "\u{2212}$4,000 / mo"));
    assert!(shows(&rt, "1 of 1 included"));

    // Off: the scenario's own figure, and the switch is saved.
    click(&mut rt, &format!("projections/life/switch-{id}"));
    assert!(shows(&rt, "$1,551,563") && shows(&rt, "Same as Expected") && shows(&rt, "0 of 1 included"));
    rt.state.flush();
    assert!(!crate::testutil::saved(&dir.0, "Home").life_events[0].on);

    // Edit keeps it off, and each field.
    click(&mut rt, &format!("projections/life/event-{id}"));
    frames(&mut rt, 30);
    rt.click("projections/life/repeat/segment0");
    rt.click("projections/life/flow/segment1");
    frames(&mut rt, 2);
    rt.click("projections/life/form/submit");
    frames(&mut rt, 30);
    let e = rt.state.data.life_event(id).unwrap();
    assert_eq!((e.on, e.flow, e.when, e.amount), (false, Flow::Deposit, When::Once((2031, 7)), Money::from_units(4_000)));

    // Only the events ever changed.
    let mut now = rt.state.data.clone();
    (now.life_events, now.next_id) = (Vec::new(), before.next_id);
    assert_eq!(now, before);

    click(&mut rt, &format!("projections/life/event-{id}"));
    frames(&mut rt, 30);
    rt.click("projections/life/form/delete");
    frames(&mut rt, 30);
    assert!(shows(&rt, "Delete \u{201c}Take six months off\u{201d}?"));
    rt.click("projections/life/delete/confirm");
    frames(&mut rt, 30);
    assert!(rt.state.data.life_events.is_empty() && shows(&rt, "No life events yet"));
    rt.state.flush();
    assert_eq!(crate::testutil::saved(&dir.0, "Home").life_events, []);
}

#[test]
fn escape_closes_the_month_before_the_form() {
    let mut rt = scene(with_life_events(household()));
    let id = event_id(&rt, "Renovate the kitchen");
    click(&mut rt, &format!("projections/life/event-{id}"));
    frames(&mut rt, 30);
    type_text(&mut rt, " and bath");
    rt.click("projections/life/first/month");
    frames(&mut rt, 30);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    let form = rt.state.projections.life.form.as_ref().expect("the form stays open");
    assert!(form.month.is_none());
    assert!(form.name.edit.text.contains("and bath"), "what was typed stays: {}", form.name.edit.text);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert!(rt.state.projections.life.form.is_none());
    assert_eq!(rt.state.data.life_event(id).unwrap().name, "Renovate the kitchen");
}

#[test]
fn a_month_is_picked_with_return_and_the_form_stays() {
    let mut rt = scene(with_life_events(household()));
    let id = event_id(&rt, "Take six months off");
    click(&mut rt, &format!("projections/life/event-{id}"));
    frames(&mut rt, 30);
    focus(&mut rt, "projections/life/first/month");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    for key in ["projections/life/first/month-3", "projections/life/first/year-less", "projections/life/first/month-done"] {
        focus(&mut rt, key);
        press(&mut rt, Key::Enter);
        frames(&mut rt, 30);
        assert!(rt.state.projections.life.form.is_some(), "Return on {key} leaves the form open");
    }
    assert_eq!(rt.state.projections.life.form.as_ref().unwrap().first, Some((2030, 3)));
    assert_eq!(focused_key(&rt).as_deref(), Some("projections/life/first/month"), "focus goes back to the field");

    // Tab can leave the popover. Return in the form then goes back to it and saves nothing.
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    focus(&mut rt, "projections/life/first/month-9");
    press(&mut rt, Key::Enter);
    focus(&mut rt, "projections/life/name");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    assert_eq!(rt.state.projections.life.form.as_ref().unwrap().month, Some((super::life_form::End::First, (2030, 9))));
    assert_eq!(focused_key(&rt).as_deref(), Some("projections/life/first/month-done"));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert_eq!(rt.state.projections.life.form.as_ref().unwrap().first, Some((2030, 3)), "Escape leaves the month as it was");
    assert_eq!(focused_key(&rt).as_deref(), Some("projections/life/first/month"));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert_eq!(rt.state.data.life_event(id).unwrap().when, When::Between { first: (2031, 7), last: (2031, 12) });
}

#[test]
fn a_month_with_many_events_says_how_many_it_doesnt_name() {
    for (events, said, missing) in [(5, "5  Gift 5", "more events"), (7, "3 more events", "5  Gift 5")] {
        let mut d = household();
        let on = account(&d, "Everyday Checking");
        for i in 1..=events {
            d.add_life_event(&EventInput { name: format!("Gift {i}"), account: Some(on), flow: Flow::Deposit, amount: Some(Money::from_units(100)), when: When::Once((2028, 5)) });
        }
        let mut app = App::scene(d, Route::Projections);
        app.projections.hover = Some(18);
        let rt = open(app);
        let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
        assert!(texts.iter().any(|t| t == said) && !texts.iter().any(|t| t.contains(missing)), "{events}: {texts:?}");
    }
}

#[test]
fn the_page_answers_for_the_scenario_horizon_and_money_chosen() {
    let mut rt = scene(with_life_events(household()));
    assert!(shows(&rt, "$1,555,932") && shows(&rt, "+$4,369"));
    assert_eq!(name_of(&rt, "projections/life/milestone"), "First $1 million: Sep 2032. 3 months later than Expected");
    assert!(shows(&rt, "Only this page uses life events."));

    // The same events against another scenario.
    let optimistic = rt.state.data.scenarios[2].id;
    rt.update(move |s, _| s.select_scenario(optimistic));
    frames(&mut rt, 2);
    assert!(name_of(&rt, "projections/life/milestone").contains("Optimistic"));
    let expected = rt.state.data.scenarios[1].id;
    rt.update(move |s, _| s.select_scenario(expected));

    // The shared horizon: 5 years end in Nov 2031, in the middle of the six months off.
    rt.click("projections/horizon-presets/segment1");
    frames(&mut rt, 2);
    assert!(shows(&rt, "Net worth in Nov 2031") && shows(&rt, "The months after Nov 2031 are past the end of this projection."));
    assert_eq!(name_of(&rt, "projections/life/milestone"), "First $1 million: Not within 5 years. Expected doesn\u{2019}t reach it either");
    rt.click("projections/horizon-presets/segment2");
    rt.update(|s, _| s.set_todays_money(true));
    frames(&mut rt, 2);
    assert!(shows(&rt, "$1,157,760") && shows(&rt, "\u{2212}$20,000"), "the result in today's money, the event as entered");
    rt.update(|s, _| s.set_todays_money(false));

    // An amount asked about in Goals is the one the card answers.
    for (units, said) in [(460_000, "First $460,000: Reached. With and without the events"), (1_553_000, "First $1,553,000: Nov 2036. Expected doesn\u{2019}t reach it in 10 years")] {
        rt.update(move |s, _| s.projections.quick_target = Some(Money::from_units(units)));
        frames(&mut rt, 2);
        assert_eq!(name_of(&rt, "projections/life/milestone"), said);
    }
}

#[test]
fn both_charts_say_their_figures_and_their_events() {
    let mut rt = scene(with_life_events(household()));
    assert_eq!(name_of(&rt, "projections/life/chart-band-17"), "Apr 2028 · 1 yr 5 mo: Against Expected $0");
    assert_eq!(name_of(&rt, "projections/life/chart-band-18"), "May 2028 · 1 yr 6 mo: Against Expected \u{2212}$20K, event 1 Renovate the kitchen");
    assert_eq!(name_of(&rt, "projections/life/chart-band-120"), "Nov 2036 · 10 yrs: Against Expected +$4.37K");
    let heading = |rt: &Runtime<App>| rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("projections/life/scenario")) || e.text.as_deref() == Some("Compared with"))
        .map(|e| (e.rect, e.text)).collect::<Vec<_>>();
    let before = heading(&rt);
    assert!(before.len() > 1);
    rt.click("projections/life/shows/segment1");
    frames(&mut rt, 2);
    assert_eq!(heading(&rt), before, "the words fit both charts, and nothing beside them moves");
    assert_eq!(rt.state.projections.life.shows, Shows::NetWorth);
    assert_eq!(name_of(&rt, "projections/life/chart-band-120"), "Nov 2036 · 10 yrs: Expected $1.55M, With events $1.56M");
    // The other views know nothing of them.
    rt.click("projections/view/segment0");
    frames(&mut rt, 2);
    assert!(shows(&rt, "$1,551,563") && !shows(&rt, "$1,555,932"));
}

#[test]
fn switching_an_event_moves_nothing_above_its_switch() {
    // Off and on again takes the last marker, and an account's shortfall, off the page.
    let mut d = household();
    let on = account(&d, "High-Yield Savings");
    let id = d.add_life_event(&EventInput { name: "New roof".into(), account: Some(on), flow: Flow::Withdrawal, amount: Some(Money::from_units(90_000)), when: When::Once((2028, 5)) }).unwrap();
    for size in [crate::shell::MIN_WINDOW_SIZE, crate::shell::WINDOW_SIZE] {
        let mut app = App::scene(d.clone(), Route::Projections);
        app.projections.view = View::Life;
        let mut rt = crate::rune_app().init(move || app).headless_runtime(size, rune::Env::new(false, 1.0));
        rt.frame(0.0);
        assert!(shows(&rt, "High-Yield Savings runs short in May 2028"));
        let key = format!("projections/life/switch-{id}");
        let at = |rt: &Runtime<App>| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(&key)).unwrap().rect;
        let before = at(&rt);
        rt.update(move |s, _| s.edit(|d| d.switch_life_event(id, false)));
        frames(&mut rt, 30);
        assert!(!shows(&rt, "runs short"));
        assert_eq!(at(&rt), before, "at {size:?}");
    }
}

#[test]
fn a_shortfall_and_a_cleared_debt_are_said_in_words() {
    let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == "projections-life-short").unwrap();
    let mut app = App::scene(household(), Route::Projections);
    setup(&mut app);
    let mut rt = open(app);
    assert!(shows(&rt, "2 accounts run short"));
    assert!(shows(&rt, "High-Yield Savings runs short in Sep 2029 and is $37,519 short by Dec 2031. The withdrawals still count in full, with no interest on what is missing."));
    rt.update(|s, _| s.hide_amounts = true);
    frames(&mut rt, 2);
    assert!(!shows(&rt, "short"), "nor is that said while amounts are hidden");

    let mut d = household();
    let on = account(&d, "Auto Loan");
    d.add_life_event(&EventInput { name: "Bonus".into(), account: Some(on), flow: Flow::Deposit, amount: Some(Money::from_units(50_000)), when: When::Once((2027, 4)) });
    let rt = scene(d);
    assert!(shows(&rt, "Nothing is owed on Auto Loan from Apr 2027.") && shows(&rt, "of the extra payments isn\u{2019}t needed."));

    let mut d = rt.state.data.clone();
    d.add_life_event(&EventInput { name: "New car".into(), account: Some(on), flow: Flow::Withdrawal, amount: Some(Money::from_units(9_000)), when: When::Once((2030, 2)) });
    assert!(shows(&scene(d), "Nothing is owed on Auto Loan from Apr 2027 until more is borrowed in Feb 2030. It is paid off again in "));
}

#[test]
fn every_state_before_there_is_a_projection_leads_on() {
    let mut no_snapshot = with_life_events(household());
    no_snapshot.snapshots.clear();
    let mut no_scenarios = with_life_events(household());
    no_scenarios.scenarios.clear();
    for (d, title, action) in [
        (Data::new_file(), "No accounts to project", "projections/start"),
        (no_snapshot, "Start with your balances", "projections/start"),
        (no_scenarios, "No scenarios", "projections/restore"),
        (household(), "No life events yet", "projections/life/add"),
    ] {
        let rt = scene(d);
        let tree = rt.accessibility_json();
        assert!(shows_text(&tree, title) && node(&tree, action).is_some(), "{title}");
        assert!(node(&tree, "projections/view").is_some(), "{title}: the tabs stay");
    }
}

#[test]
fn an_account_deleted_under_an_event_is_asked_for_again() {
    let mut d = household();
    let fund = d.add_account("Car fund", AccountCategory::Cash);
    let id = d.add_life_event(&EventInput { name: "Save for a car".into(), account: Some(fund), flow: Flow::Deposit, amount: Some(Money::from_units(300)), when: When::From((2027, 2)) }).unwrap();
    let mut rt = scene(d);
    assert!(shows(&rt, "Car fund has no balance on Nov 1, 2026, so it starts empty."));
    rt.update(move |s, _| s.networth.delete_account = Some(fund));
    rt.update(|s, _| s.navigate(Route::NetWorth));
    frames(&mut rt, 30);
    assert!(shows(&rt, "A life event in Projections is on it, and won\u{2019}t count until you choose another account."));
    rt.update(|s, _| { s.confirm_delete_account(); s.navigate(Route::Projections); });
    frames(&mut rt, 30);
    assert!(shows(&rt, "Not counted. Its account was deleted. Choose another account.") && shows(&rt, "0 of 1 included"));
    click(&mut rt, &format!("projections/life/event-{id}"));
    frames(&mut rt, 30);
    rt.click("projections/life/form/submit");
    frames(&mut rt, 3);
    assert!(shows(&rt, "Choose an account."), "it can't be saved on an account that is gone");
    assert!(rt.state.projections.life.form.is_some());
}

#[test]
fn an_account_only_an_older_snapshot_has_starts_empty_and_says_so() {
    let mut d = household();
    let old = d.accounts.iter().find(|a| a.archived && d.latest_balance(a.id).is_some()).map(|a| a.id).expect("one archived with past balances");
    d.set_archived(old, false);
    d.add_life_event(&EventInput { name: "Save again".into(), account: Some(old), flow: Flow::Deposit, amount: Some(Money::from_units(100)), when: When::Once((2026, 12)) });
    assert!(shows(&scene(d), "has no balance on Nov 1, 2026, so it starts empty."));
}

#[test]
fn the_readout_is_the_same_with_every_event_off() {
    let size = |on: bool| {
        let mut d = with_life_events(household());
        d.life_events.iter_mut().for_each(|e| e.on = on);
        let mut app = App::scene(d, Route::Projections);
        app.projections.hover = Some(17);
        let rt = open(app);
        rt.elements().into_iter().find(|e| e.key.as_deref() == Some("readout")).map(|e| e.rect)
    };
    assert!(size(true).is_some());
    assert_eq!(size(true), size(false));
}

#[test]
fn a_month_no_calendar_has_can_be_put_right() {
    let mut d = with_life_events(household());
    d.life_events[0].when = When::Once((i32::MAX, 5));
    let id = d.life_events[0].id;
    let mut rt = scene(d);
    assert!(shows(&rt, "Its months or its amount can\u{2019}t be used."));
    click(&mut rt, &format!("projections/life/event-{id}"));
    frames(&mut rt, 30);
    rt.click("projections/life/form/submit");
    frames(&mut rt, 3);
    assert!(rt.state.projections.life.form.is_some(), "it asks for the month");
    rt.click("projections/life/first/month");
    frames(&mut rt, 30);
    rt.click("projections/life/first/month-done");
    frames(&mut rt, 30);
    rt.click("projections/life/form/submit");
    frames(&mut rt, 30);
    assert_eq!(rt.state.data.life_event(id).unwrap().when, When::Once((2026, 12)), "the month offered is one that can be saved");

    // A last month that isn't one opens on the first.
    rt.update(move |s, _| s.edit(|d| d.life_events.iter_mut().filter(|e| e.id == id).for_each(|e| e.when = When::Between { first: (2028, 5), last: (2028, 13) })));
    rt.update(move |s, _| s.open_event_form(Some(id)));
    frames(&mut rt, 30);
    rt.click("projections/life/last/month");
    frames(&mut rt, 30);
    assert_eq!(rt.state.projections.life.form.as_ref().unwrap().month, Some((super::life_form::End::Last, (2028, 5))));
}

#[test]
fn a_newer_moneys_book_shows_its_events_and_changes_none() {
    let mut d = with_life_events(household());
    d.level = LEVEL + 1;
    let mut rt = scene(d);
    let id = event_id(&rt, "Renovate the kitchen");
    assert!(shows(&rt, "$1,555,932"));
    let off = |rt: &Runtime<App>, key: &str| node(&rt.accessibility_json(), key).is_none_or(|n| has_state(n, "disabled"));
    assert!(off(&rt, "projections/life/add-top") && off(&rt, &format!("projections/life/switch-{id}")));
    rt.click("projections/life/shows/segment1");
    click(&mut rt, &format!("projections/life/event-{id}"));
    frames(&mut rt, 30);
    assert!(rt.state.projections.life.form.is_some() && off(&rt, "projections/life/form/submit") && off(&rt, "projections/life/first/month"));
    rt.click("projections/life/first/month");
    frames(&mut rt, 3);
    assert_eq!(rt.state.projections.life.form.as_ref().unwrap().month, None);
    assert!(!rt.state.is_dirty());
}

#[test]
fn hidden_amounts_take_the_sign_and_the_colour_with_them() {
    for dark in [false, true] {
        let figures = |cents: i64| {
            let mut d = household();
            let on = account(&d, "High-Yield Savings");
            d.add_life_event(&EventInput { name: "Event".into(), account: Some(on), flow: Flow::Deposit, amount: Some(Money::from_cents(cents)), when: When::Once((2028, 5)) });
            if cents == 1 { d.life_events[0].on = false; d.life_events[0].amount = Money::from_units(3); }
            let mut app = App::scene(d, Route::Projections);
            app.projections.view = View::Life;
            app.hide_amounts = true;
            let mut rt = runtime_with(app, dark);
            rt.frame(0.0);
            let all = rt.elements();
            let line = all.iter().position(|e| e.key.as_deref() == Some("projections/life/difference")).unwrap();
            let said: Vec<_> = all.iter().filter(|e| e.parent == Some(line)).map(|e| (e.text.clone(), e.text_color.map(|c| [c.r, c.g, c.b].map(f32::to_bits)))).collect();
            (said, name_of(&rt, "projections/life/milestone"))
        };
        let (more, none) = (figures(5_000_000), figures(1));
        assert_eq!(more, none, "no difference, and a large one, look the same");
        assert!(more.1.contains(crate::model::MASK) && !more.1.contains("20"));
    }
}

#[test]
fn the_form_hides_the_amount_it_opens_with() {
    let mut app = App::scene(with_life_events(household()), Route::Projections);
    app.hide_amounts = true;
    app.open_event_form(app.data.life_events.first().map(|e| e.id));
    let rt = open(app);
    assert!(rt.state.projections.life.form.is_some());
    assert!(!shows(&rt, "20,000") && !shows(&rt, "20000"));
    assert!(rt.elements().iter().all(|e| e.text.as_deref().is_none_or(|t| !t.contains("20,000") && !t.contains("20000"))));
}

#[test]
fn words_for_each_kind_of_event() {
    let e = |flow, when| LifeEvent { id: LifeEventId(1), name: String::new(), account: AccountId(1), flow, amount: Money::from_cents(125_050), when, on: true };
    let (out, into) = (Flow::Withdrawal, Flow::Deposit);
    let few = When::Between { first: (2031, 11), last: (2032, 2) };
    for (event, debt, words) in [
        (e(out, When::Once((2031, 7))), false, "One withdrawal from X"),
        (e(into, When::Once((2031, 7))), false, "One deposit into X"),
        (e(out, When::From((2031, 7))), false, "Monthly withdrawals from X"),
        (e(into, When::From((2031, 7))), false, "Extra deposits into X"),
        (e(out, few), false, "Four withdrawals from X, through Feb 2032"),
        (e(into, When::Between { first: (2031, 7), last: (2031, 7) }), false, "One deposit into X, through Jul 2031"),
        (e(into, When::Between { first: (2031, 1), last: (2033, 12) }), false, "36 deposits into X, through Dec 2033"),
        (e(out, When::Once((2031, 7))), true, "One amount borrowed on X"),
        (e(into, When::Once((2031, 7))), true, "One extra payment on X"),
        (e(out, When::From((2031, 7))), true, "More borrowed on X each month"),
        (e(into, When::From((2031, 7))), true, "Extra payments on X"),
        (e(into, few), true, "Four extra payments on X, through Feb 2032"),
    ] {
        assert_eq!(event_words(&event, "X", debt), words);
    }
    let euros = MoneyFmt::visible("€");
    assert_eq!(amount_words(&e(out, few), euros), "\u{2212}€1,250.50 / mo");
    assert_eq!(amount_words(&LifeEvent { amount: Money::from_units(500), ..e(into, When::Once((2031, 7))) }, euros), "+€500");
}

#[test]
fn a_new_event_starts_after_both_today_and_the_latest_snapshot() {
    let mut d = Data::new_file();
    let a = d.add_account("Savings", AccountCategory::Cash);
    let on = |y, m, day| Date::new(y, m, day).unwrap();
    d.upsert_snapshot(on(2026, 3, 31), "", vec![Balance { account: a, amount: Money::from_units(9), by: Default::default() }]);
    let mut app = App::scene(d, Route::Projections);
    app.today = on(2026, 11, 20);
    app.open_event_form(None);
    assert_eq!(app.projections.life.form.as_ref().unwrap().first, Some((2026, 12)));
    app.today = on(2026, 2, 1);
    app.open_event_form(None);
    assert_eq!(app.projections.life.form.as_ref().unwrap().first, Some((2026, 4)));
    app.today = on(2070, 2, 1);
    app.open_event_form(None);
    assert_eq!(app.projections.life.form.as_ref().unwrap().first, Some((2066, 3)), "the last month there is");
}
