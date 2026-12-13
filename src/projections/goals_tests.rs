//! Goals end to end: a goal added through the form, saved with the book, opened and deleted.

use crate::app::{App, Route};
use crate::model::household::household;
use crate::testutil::{TempDir, frames, runtime, shows_text, type_text};

#[test]
fn a_goal_added_in_the_form_is_saved_shown_and_deleted() {
    let dir = TempDir::new("goals-flow");
    let mut app = App::new(household(), Some(crate::testutil::store(&dir.0)), crate::model::demo::today());
    app.navigate(Route::Projections);
    app.projections.view = super::View::Goals;
    let mut rt = runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No account goals yet"));
    assert!(shows_text(&tree, "Jun 2032"), "the million question answers before any goal");
    rt.click("projections/goals/add");
    frames(&mut rt, 3);
    type_text(&mut rt, "Emergency fund");
    rt.update(|_, tx| tx.focus("projections/goal/target", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "40000");
    let hys = rt.state.data.accounts.iter().find(|a| a.name == "High-Yield Savings").map(|a| a.id).unwrap_or_else(|| panic!("hys"));
    // Saving with no account says so and saves nothing.
    rt.click("projections/goal/submit");
    frames(&mut rt, 2);
    assert!(rt.state.data.goals.is_empty());
    assert_eq!(rt.state.projections.goals.form.as_ref().and_then(|f| f.errors.accounts.as_deref()), Some("Choose at least one account."));
    rt.update(move |s, _| if let Some(f) = &mut s.projections.goals.form { f.accounts.push(hys); f.by = Some((2027, 3)); });
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "1 selected"));
    rt.click("projections/goal/submit");
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.goals.len(), 1);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Open goal Emergency fund"));
    assert!(shows_text(&tree, "$35,053.49 of $40,000, 87.6%"));
    rt.state.flush();
    let saved = crate::testutil::saved(&dir.0, "Home");
    assert_eq!(saved.goals.len(), 1);
    let id = saved.goals[0].id;
    rt.click(&format!("projections/goals/goal-{id}"));
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "All three scenarios reach $40,000 after March."));
    rt.click("projections/goal-page/edit");
    frames(&mut rt, 3);
    rt.click("projections/goal/delete");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "Only this goal will be removed."));
    rt.click("projections/goal-delete/confirm");
    frames(&mut rt, 3);
    assert!(rt.state.data.goals.is_empty());
    assert!(rt.state.projections.goals.open.is_none());
}

/// Astra 18: the Scenarios chip and the chart's marked month answer the Goals question as
/// typed ($1.5 million), and the chip takes that amount back to Goals.
#[test]
fn the_milestone_chip_answers_the_goals_question() {
    let mut app = App::scene(crate::model::household::household(), Route::Projections);
    app.projections.view = crate::projections::View::Goals;
    app.projections.goals.target = Some(crate::ui::AmountDraft::grouped(Some(crate::model::Money::from_units(1_500_000))));
    app.projections.view = crate::projections::View::Scenarios;
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(crate::testutil::shows_text(&tree, "$1,500,000 in"), "{tree}");
    rt.update(|s, _| s.open_quick_goal(crate::model::Money::from_units(1_500_000)));
    assert_eq!(crate::projections::goals::quick_target(&rt.state), Some(crate::model::Money::from_units(1_500_000)));
}
