//! Goals end to end: a goal added through the form, saved with the book, opened and deleted.

use crate::app::{App, Route};
use crate::model::household::household;
use crate::testutil::{TempDir, frames, runtime, shows_text, type_text};

#[test]
fn goal_rows_follow_the_headings_even_with_a_missing_balance() {
    let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == "projections-goals-archived").unwrap();
    for size in [crate::shell::MIN_WINDOW_SIZE, crate::shell::WINDOW_SIZE] {
        let mut app = App::scene(household(), Route::Projections);
        setup(&mut app);
        let mut rt = crate::rune_app().init(move || app).headless_runtime(size, rune::Env::new(false, 1.0));
        rt.frame(0.0);
        let all = rt.elements();
        let header = all.iter().find(|e| e.text.as_deref() == Some("Progress")).unwrap().parent.unwrap();
        let columns = |parent| all.iter().filter(|e| e.parent == Some(parent)).map(|e| (e.rect[0], e.rect[2])).collect::<Vec<_>>();
        let expected = columns(header);
        assert!(all.iter().any(|e| e.text.as_deref() == Some("Update the accounts for this goal.")));
        for g in &rt.state.data.goals {
            let key = format!("projections/goals/goal-{}", g.id);
            let row = all.iter().position(|e| e.key.as_deref() == Some(&key)).unwrap();
            assert_eq!(columns(row), expected, "{} at {size:?}", g.name);
        }
    }
}

#[test]
fn the_selected_month_stays_readable_under_the_pointer() {
    for dark in [false, true] {
        let mut app = App::scene(household(), Route::Projections);
        app.projections.view = super::View::Goals;
        app.open_goal_form(None);
        let mut rt = crate::testutil::runtime_with(app, dark);
        rt.frame(0.0);
        rt.click("projections/goal/month");
        frames(&mut rt, 30);
        let key = "projections/goal/month-2";
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_move(x, y);
        rt.click(key);
        frames(&mut rt, 30);
        let all = rt.elements();
        let i = all.iter().position(|e| e.key.as_deref() == Some(key)).unwrap();
        assert!(all[i].hover > 0.9);
        let fill = all[i].effective_fill.unwrap();
        let label = all.iter().find(|e| e.parent == Some(i)).unwrap().text_color.unwrap();
        assert!(fill.a > 0.99);
        assert!((label.luminance() + 0.05) / (fill.luminance() + 0.05) >= 4.5);
    }
}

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

/// Gemini round 2, 11: the goal form's total adds what its rows show: an account since made
/// a debt counts for nothing there.
#[test]
fn the_goal_forms_total_leaves_out_an_account_now_a_debt() {
    let d = crate::model::household::with_goals(household());
    let goal = d.goals.iter().find(|g| g.name == "Retirement savings").map(|g| g.id).unwrap_or_else(|| panic!("goal"));
    let roth = d.accounts.iter().find(|a| a.name == "Roth IRA").map(|a| a.id).unwrap_or_else(|| panic!("roth"));
    let k401 = d.accounts.iter().find(|a| a.name == "401(k)").map(|a| a.id).unwrap_or_else(|| panic!("401k"));
    let mut app = App::scene(d, Route::Projections);
    let latest = app.data.snapshots.last().cloned().unwrap_or_else(|| panic!("snapshot"));
    let only_401k = latest.balance(k401).unwrap_or_default();
    app.edit(|d| if let Some(a) = d.accounts.iter_mut().find(|a| a.id == roth) { a.category = crate::model::AccountCategory::Loan; });
    app.projections.view = super::View::Goals;
    app.open_goal_form(Some(goal));
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, &only_401k.format(crate::model::MoneyFmt::visible("$"))), "{tree}");
    let both = only_401k + latest.balance(roth).unwrap_or_default();
    assert!(!shows_text(&tree, &both.format(crate::model::MoneyFmt::visible("$"))), "the debt's balance isn't in the total: {tree}");
}

/// Round 4's follow-up: Update balances on a goal's page opens the form on Net worth and,
/// saved or cancelled, comes back to that goal's page. From anywhere else it stays on Net
/// worth.
#[test]
fn update_balances_from_a_goals_page_comes_back_to_it() {
    let mut app = App::scene(crate::model::household::with_goals(household()), Route::Projections);
    app.projections.view = super::View::Goals;
    let goal = app.data.goals.iter().find(|g| g.name == "Emergency fund").map(|g| g.id).unwrap_or_else(|| panic!("goal"));
    app.projections.goals.open = Some(goal);
    let mut rt = runtime(app);
    frames(&mut rt, 2);
    // Cancelled.
    rt.click("projections/goal-page/update");
    frames(&mut rt, 3);
    assert_eq!(rt.state.route, Route::NetWorth);
    assert!(rt.state.networth.update.is_some());
    rt.click("networth/update/cancel");
    frames(&mut rt, 3);
    assert_eq!((rt.state.route, rt.state.projections.view, rt.state.projections.goals.open), (Route::Projections, super::View::Goals, Some(goal)));
    // Saved.
    rt.click("projections/goal-page/update");
    frames(&mut rt, 3);
    rt.click("networth/update/submit");
    frames(&mut rt, 3);
    assert!(rt.state.networth.update.is_none());
    assert_eq!((rt.state.route, rt.state.projections.goals.open), (Route::Projections, Some(goal)));
    assert!(shows_text(&rt.accessibility_json(), "Current balance"), "the goal's page");
    // From the menu (not a goal's page), the form closes on Net worth as before.
    rt.update(crate::menu::update_balances);
    frames(&mut rt, 3);
    rt.click("networth/update/cancel");
    frames(&mut rt, 3);
    assert_eq!(rt.state.route, Route::NetWorth);
}

#[test]
fn a_target_month_beyond_forty_years_is_said_never_shown_as_another_months_figure() {
    let (d, id) = crate::model::goals::tests::beyond_forty_years();
    let mut app = App::scene(d, Route::Projections);
    app.projections.view = crate::projections::View::Goals;
    let mut rt = runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    // Today's balance was shown as the balance at the target month.
    assert!(!shows_text(&tree, "short in Jan"), "{tree}");
    assert!(shows_text(&tree, "Target past 40 years"));
    rt.update(|s, _| s.projections.goals.open = Some(id));
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    // Month 480's balance stood under "By Jan 2066", beside a note that no scenario reached it.
    assert!(!shows_text(&tree, "By Jan 2066"), "{tree}");
    assert!(shows_text(&tree, "In Nov 2065"));
    assert!(shows_text(&tree, "Gap at the end"));
    assert!(!shows_text(&tree, "None of three scenarios"));
    assert!(shows_text(&tree, "Jan 2066 is more than 40 years after the latest snapshot"));
    assert!(shows_text(&tree, "these estimates end in Nov 2065"));
}

#[test]
fn a_gap_under_half_a_unit_reads_to_the_cent() {
    use crate::projections::goals::gap_amount;
    use crate::model::{Money, MoneyFmt};
    let usd = MoneyFmt::visible("$");
    assert_eq!(gap_amount(Money::from_cents(30), usd), "$0.30");
    assert_eq!(gap_amount(Money::from_cents(-49), usd), "$0.49");
    assert_eq!(gap_amount(Money::from_cents(50), usd), "$1");
    assert_eq!(gap_amount(Money::from_cents(266_777), usd), "$2,668");
}

#[test]
fn selection_and_total_follow_the_goal_account_columns() {
    for scene in ["projections-goals-add", "projections-goals-edit"] {
        let mut app = App::scene(household(), Route::Projections);
        let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == scene).unwrap();
        setup(&mut app);
        let mut rt = runtime(app);
        rt.frame(0.0);
        let all = rt.elements();
        let check = all.iter().find(|e| e.key.as_deref().is_some_and(|k| k.starts_with("projections/goal/account-"))).unwrap();
        let count = all.iter().find(|e| e.text.as_deref().is_some_and(|t| t.ends_with(" selected"))).unwrap();
        let end = |parent| {
            let r = all.iter().rfind(|e| e.parent == parent).unwrap().rect;
            r[0] + r[2]
        };
        assert!((check.rect[0] - count.rect[0]).abs() < 0.5, "{scene}");
        assert!((end(check.parent) - end(count.parent)).abs() < 0.5, "{scene}");
    }
}
