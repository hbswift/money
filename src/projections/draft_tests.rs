//! A valid prefix can move the preview, but only a finished field belongs in the file.

use rune::{Key, KeyEvent, Mods};

use super::{Field, View, invest};
use crate::app::{App, Route};
use crate::model::{demo, demo_more};
use crate::testutil::{TempDir, frames, press, runtime, saved, store, type_text};

#[test]
fn invalid_rates_and_ages_never_save_a_prefix_on_navigation_or_quit() {
    for navigate in [false, true] {
        for (route, view, typed) in [
            (Route::Projections, View::Scenarios, "80"),
            (Route::Projections, View::Invest, "80"),
            (Route::Retirement, View::Scenarios, "200"),
        ] {
            let dir = TempDir::new("forecast-invalid");
            let original = demo_more::retiring();
            let mut app = App::new(original.clone(), Some(store(&dir.0)), demo::today());
            app.route = route;
            app.projections.view = view;
            app.edit(|_| ()); // A real file even if the entire edit is invalid.
            let key = match (route, view) {
                (Route::Retirement, _) => "retirement/in/age-0".to_owned(),
                (_, View::Invest) => "projections/invest/rate".to_owned(),
                _ => format!("projections/rate-{}", original.active_accounts().next().unwrap().id),
            };
            let mut rt = runtime(app);
            rt.frame(0.0);
            rt.update(move |_, tx| tx.focus(key, false));
            frames(&mut rt, 2);
            rt.key(KeyEvent { key: Key::Command('a'), mods: Mods::CMD });
            frames(&mut rt, 1);
            type_text(&mut rt, &typed[..typed.len() - 1]);
            assert_eq!(rt.state.data.scenarios, original.scenarios);
            assert_eq!(rt.state.data.invest, original.invest);
            assert_eq!(rt.state.data.retire, original.retire);
            type_text(&mut rt, "0");
            let actual = match (route, view) {
                (Route::Retirement, _) => &rt.state.retirement.cells[0].1.edit.text,
                (_, View::Invest) => &rt.state.projections.invest.rate.as_ref().unwrap().edit.text,
                _ => &rt.state.projections.cells[0].edit.text,
            };
            assert_eq!(actual, typed);
            if navigate {
                rt.key(KeyEvent { key: Key::Command('1'), mods: Mods::CMD });
                frames(&mut rt, 2);
                assert_eq!(rt.state.route, Route::Overview);
            }
            rt.state.flush();
            drop(rt);
            let reopened = saved(&dir.0, "Home");
            assert_eq!(reopened.scenarios, original.scenarios);
            assert_eq!(reopened.invest, original.invest);
            assert_eq!(reopened.retire, original.retire);
        }
    }
}

#[test]
fn duplicating_or_leaving_a_preview_commits_the_completed_value() {
    let dir = TempDir::new("forecast-valid");
    let mut app = App::new(demo_more::retiring(), Some(store(&dir.0)), demo::today());
    app.navigate(Route::Projections);
    let account = app.data.active_accounts().next().unwrap().clone();
    let original = app.edited_scenario().unwrap().id;
    app.type_assumption(account.id, Field::Rate, "9.25");
    let copied = app.duplicate_edited_scenario().unwrap();
    app.projections.view = View::Invest;
    app.projections.invest.rate = Some(invest::Cell::new("7.25"));
    app.invest_typed(invest::Input::Rate);
    app.navigate(Route::Overview);
    app.flush();
    drop(app);
    let reopened = saved(&dir.0, "Home");
    for id in [original, copied] {
        assert_eq!(reopened.scenario(id).unwrap().assumption(&account).annual_rate_bp, 925);
    }
    assert_eq!(reopened.invest.annual_rate_bp, 725);
}

#[test]
fn escape_discards_a_live_preview_and_quit_keeps_a_valid_focused_field() {
    let dir = TempDir::new("forecast-commit");
    let original = demo_more::retiring();
    let mut app = App::new(original.clone(), Some(store(&dir.0)), demo::today());
    app.route = Route::Projections;
    app.projections.view = View::Invest;
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.update(|_, tx| tx.focus("projections/invest/rate", false));
    frames(&mut rt, 2);
    type_text(&mut rt, "8");
    assert_eq!(rt.state.invest_preview().annual_rate_bp, 800);
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.invest_preview(), &original.invest);
    rt.update(|s, _| s.navigate(Route::Retirement));
    frames(&mut rt, 2);
    rt.update(|_, tx| tx.focus("retirement/in/age-0", false));
    frames(&mut rt, 2);
    type_text(&mut rt, "45");
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.data.retire, original.retire);
    rt.update(|_, tx| tx.focus("retirement/in/age-0", false));
    frames(&mut rt, 2);
    type_text(&mut rt, "51");
    rt.state.flush();
    drop(rt);
    let reopened = saved(&dir.0, "Home");
    assert_eq!(reopened.invest, original.invest);
    assert_eq!(reopened.retire.people[0].born, demo::today().year() - 51);
}
