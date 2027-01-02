//! Milestones end to end: clicked and typed in the real app.

use rune::{Key, Runtime};

use super::{HistoryView, Tab};
use crate::app::{App, Route};
use crate::model::household::{household, with_milestones};
use crate::model::milestones::{Milestone, MilestoneInput};
use crate::model::{Data, Date, LEVEL, MilestoneId, demo};
use crate::testutil::{TempDir, focused_key, frames, has_state, node, press, runtime, saved, shows_text, store, type_text};

fn start(mut app: App, tab: Tab) -> Runtime<App> {
    app.networth.tab = tab;
    app.networth.history_view = HistoryView::Milestones;
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt
}

fn listed(d: Data) -> Runtime<App> {
    start(App::scene(d, Route::NetWorth), Tab::Snapshots)
}

fn shows(rt: &Runtime<App>, text: &str) -> bool {
    shows_text(&rt.accessibility_json(), text)
}

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn row(id: MilestoneId) -> String {
    format!("networth/milestone-{id}")
}

/// What assistive technology reads of the element `key`: its name and its description.
fn said(rt: &Runtime<App>, key: &str) -> String {
    let tree = rt.accessibility_json();
    let n = node(&tree, key).unwrap_or_else(|| panic!("no {key}: {tree}"));
    format!("{}. {}", n["name"].as_str().unwrap_or_default(), n["description"].as_str().unwrap_or_default())
}

fn labels(rt: &Runtime<App>) -> Vec<String> {
    (1..=40).filter(|n| rt.find(&format!("networth/chart-event-{n}")).is_some()).map(|n| said(rt, &format!("networth/chart-event-{n}"))).collect()
}

fn type_date(rt: &mut Runtime<App>, digits: &str) {
    rt.update(|_, tx| tx.focus("networth/milestones/date", true));
    frames(rt, 1);
    type_text(rt, digits);
}

#[test]
fn one_is_added_beside_the_chart_edited_and_removed_and_nothing_else_changes() {
    let dir = TempDir::new("milestones");
    let mut app = App::new(household(), Some(store(&dir.0)), demo::today());
    app.navigate(Route::NetWorth);
    let mut rt = start(app, Tab::Overview);
    let before = rt.state.data.clone();
    rt.click("networth/chart-milestone");
    frames(&mut rt, 30);
    // Nothing typed: it says what is missing, goes there and saves nothing.
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(shows(&rt, "Enter a name for the milestone.") && rt.state.data == before);
    type_text(&mut rt, "  Paid off the car ");
    // The day after today is refused, with where a target goes.
    type_date(&mut rt, "20261121");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(shows(&rt, "Choose today or an earlier date. For a target still ahead, add a goal in Projections."));
    assert_eq!(rt.state.data, before);
    type_date(&mut rt, "20260612");
    rt.click("networth/milestones/form/submit");
    frames(&mut rt, 30);
    assert!(rt.state.networth.milestones.form.is_none());
    let id = rt.state.data.milestones[0].id;
    assert_eq!(rt.state.data.milestones, [Milestone { id, date: on(2026, 6, 12), name: "Paid off the car".into(), note: String::new() }]);
    // Saved from Overview, it is shown in the list, chosen.
    assert_eq!((rt.state.networth.tab, rt.state.networth.milestones.chosen.as_slice()), (Tab::Snapshots, &[id][..]));
    assert!(has_state(node(&rt.accessibility_json(), &row(id)).unwrap(), "selected"));
    assert_eq!(focused_key(&rt).as_deref(), Some(row(id).as_str()));

    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    assert!(shows(&rt, "Edit milestone"));
    rt.update(|_, tx| tx.focus("networth/milestones/note", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "Last payment");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    assert_eq!(rt.state.data.milestones, [Milestone { id, date: on(2026, 6, 12), name: "Paid off the car".into(), note: "Last payment".into() }]);
    rt.state.flush();
    assert_eq!(saved(&dir.0, "Home").milestones, rt.state.data.milestones);

    // Removing asks, and Return there is Cancel.
    for (key, left) in [("networth/milestones/confirm/cancel", 1), ("networth/milestones/confirm/confirm", 0)] {
        if rt.state.networth.milestones.form.is_none() {
            rt.click(&row(id));
            frames(&mut rt, 30);
        }
        rt.click("networth/milestones/remove");
        frames(&mut rt, 30);
        assert!(shows(&rt, "Remove this milestone?") && shows(&rt, "Jun 12, 2026"));
        rt.click(key);
        frames(&mut rt, 30);
        assert_eq!(rt.state.data.milestones.len(), left, "{key}");
    }
    assert!(!rt.state.networth.dialog_open() && shows(&rt, "No milestones yet"));
    assert_eq!(Data { next_id: before.next_id, ..rt.state.data.clone() }, before, "every balance, note and snapshot as it was");
}

#[test]
fn a_number_on_the_chart_goes_to_its_rows_and_escape_lets_them_go() {
    let mut rt = start(App::scene(with_milestones(household()), Route::NetWorth), Tab::Accounts);
    let ids: Vec<MilestoneId> = rt.state.data.milestones.iter().map(|m| m.id).collect();
    let names = labels(&rt);
    assert_eq!(names.len(), 4, "two on one day share a number: {names:?}");
    assert!(names[0].starts_with("Milestone 1, Emergency fund complete") && names[2].starts_with("Milestones 3, 4"), "{names:?}");
    let compared = rt.state.networth.compare.from;
    rt.click("networth/chart-event-3");
    frames(&mut rt, 3);
    assert_eq!((rt.state.networth.tab, rt.state.networth.history_view), (Tab::Snapshots, HistoryView::Milestones));
    assert_eq!(rt.state.networth.milestones.chosen, ids[2..4]);
    assert_eq!(focused_key(&rt), Some(row(ids[2])));
    assert_eq!(rt.state.networth.compare.from, compared);
    // Once on the list, another number only chooses.
    rt.click("networth/chart-event-5");
    frames(&mut rt, 3);
    assert_eq!(rt.state.networth.milestones.chosen, ids[4..]);
    // Leaving the screen lets it go too.
    rt.update(|s, _| {
        s.navigate(Route::Expenses);
        s.navigate(Route::NetWorth);
    });
    frames(&mut rt, 3);
    assert!(rt.state.networth.milestones.chosen.is_empty());
    rt.click("networth/chart-event-5");
    frames(&mut rt, 3);
    assert_eq!(rt.state.networth.milestones.chosen, ids[4..]);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert!(rt.state.networth.milestones.chosen.is_empty());
    assert_eq!((rt.state.back_step(), rt.state.networth.history_view), (None, HistoryView::Milestones), "one step, and no further");
}

#[test]
fn a_number_or_a_save_brings_its_row_into_view_from_another_tab() {
    for size in [crate::shell::MIN_WINDOW_SIZE, crate::shell::WINDOW_SIZE, (2316.0, 1417.0)] {
        let mut app = App::scene(with_milestones(household()), Route::NetWorth);
        for i in 0..30 {
            app.data.add_milestone(&MilestoneInput { name: format!("Day {i}"), date: Some(on(2026, 10, 2).add_days(i / 2)), note: String::new() });
        }
        let last = app.data.milestones_in_order().last().unwrap().id;
        let mut rt = crate::testutil::boxed_runtime_at(app, size);
        rt.frame(0.0);
        frames(&mut rt, 3);
        assert_eq!(rt.state.networth.tab, Tab::Overview);
        let in_view = |rt: &Runtime<App>, id: MilestoneId| {
            let at = rt.elements().into_iter().find(|e| e.key.as_deref() == Some(row(id).as_str())).unwrap().rect;
            assert!(at[1] >= 0.0 && at[1] + at[3] <= size.1, "{size:?}: {at:?}");
        };
        rt.click("networth/chart-event-5");
        frames(&mut rt, 3);
        in_view(&rt, rt.state.networth.milestones.chosen[0]);
        rt.update(|s, tx| {
            s.set_networth_tab(Tab::Accounts, tx);
            s.open_milestone_form(Some(last));
        });
        frames(&mut rt, 30);
        rt.click("networth/milestones/form/submit");
        frames(&mut rt, 30);
        in_view(&rt, last);
    }
}

#[test]
fn removing_one_leaves_the_focus_on_the_row_that_takes_its_place() {
    let mut rt = listed(with_milestones(household()));
    let ids: Vec<MilestoneId> = rt.state.data.milestones_in_order().iter().map(|m| m.id).collect();
    let mut remove = |id: MilestoneId, then: String| {
        rt.update(move |_, tx| tx.focus(row(id), true));
        frames(&mut rt, 1);
        press(&mut rt, Key::Enter);
        frames(&mut rt, 30);
        rt.click("networth/milestones/remove");
        frames(&mut rt, 30);
        rt.click("networth/milestones/confirm/confirm");
        frames(&mut rt, 30);
        assert_eq!(focused_key(&rt), Some(then));
    };
    remove(ids[2], row(ids[3]));
    remove(ids[4], row(ids[3]));
    remove(ids[3], row(ids[1]));
    remove(ids[0], row(ids[1]));
    remove(ids[1], "networth/milestones/add".into());
    // Before the first snapshot there is no list once it is empty, and so nothing to go to.
    let mut d = household();
    d.snapshots.clear();
    let id = d.add_milestone(&MilestoneInput { name: "Wedding".into(), date: Some(on(2026, 6, 12)), note: String::new() });
    let mut rt = listed(d);
    rt.update(move |s, tx| {
        s.networth.milestones.removing = id;
        s.remove_milestone_now(tx);
    });
    frames(&mut rt, 5);
    assert!(!shows(&rt, "Wedding") && focused_key(&rt).is_none());
}

#[test]
fn return_in_any_field_saves_once_and_the_form_stays_closed() {
    for field in ["name", "date", "note"] {
        let mut rt = listed(household());
        rt.update(|s, _| s.open_milestone_form(None));
        frames(&mut rt, 30);
        type_text(&mut rt, "Paid off the car");
        rt.update(move |_, tx| tx.focus(format!("networth/milestones/{field}"), true));
        frames(&mut rt, 2);
        press(&mut rt, Key::Enter);
        frames(&mut rt, 30);
        assert_eq!(rt.state.data.milestones.len(), 1, "{field}");
        assert!(rt.state.networth.milestones.form.is_none(), "{field}: {:?}", rt.state.networth.milestones.form);
    }
}

#[test]
fn a_milestone_between_snapshots_claims_no_balance() {
    let mut rt = listed(with_milestones(household()));
    let ids: Vec<MilestoneId> = rt.state.data.milestones.iter().map(|m| m.id).collect();
    let history = rt.state.data.history();
    let whole = |i: usize| history[i].totals.net_worth.format_whole(crate::model::MoneyFmt::visible("$"));
    // Sep 1, 2025 is the fourth snapshot. Jun 12, 2026 is between the thirteenth and the next.
    let day = said(&rt, &row(ids[0]));
    assert!(day.contains(&whole(3)) && day.contains("Net worth") && !day.contains("Nothing recorded"), "{day}");
    let between = said(&rt, &row(ids[2]));
    assert!(between.contains("Nothing recorded that day") && between.contains(&format!("Nearest: {} on Jun 1, 2026", whole(12))), "{between}");
    // The chart's points name only the ones on their own day, and still answer the pointer.
    let point = |rt: &Runtime<App>, i: usize| said(rt, &format!("networth/chart-band-{i}"));
    assert!(point(&rt, 3).contains("milestone 1 Emergency fund complete"));
    assert!((12..14).all(|i| !point(&rt, i).contains("milestone")), "{} {}", point(&rt, 12), point(&rt, 13));
    let (x, y) = rt.find("networth/chart-band-3").unwrap();
    rt.pointer_move(x, y);
    frames(&mut rt, 3);
    assert_eq!(rt.state.networth.hover, Some(3));
    // Going up to a number leaves the point, and back down finds it again.
    let (number, above) = rt.find("networth/chart-event-1").unwrap();
    rt.pointer_move(number, above);
    frames(&mut rt, 3);
    assert_eq!(rt.state.networth.hover, None);
    rt.pointer_move(x, y);
    frames(&mut rt, 3);
    assert_eq!(rt.state.networth.hover, Some(3));
    assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("Sep 1, 2025") && e.path.contains("readout")), "the line under the chart");
}

#[test]
fn hiding_them_takes_the_numbers_away_and_moves_nothing() {
    let mut rt = listed(with_milestones(household()));
    let place = |rt: &Runtime<App>| rt.find("networth/milestones/show").unwrap();
    let was = place(&rt);
    rt.click("networth/milestones/show");
    frames(&mut rt, 3);
    assert!(rt.state.networth.milestones.hidden && labels(&rt).is_empty());
    assert!(!said(&rt, "networth/chart-band-3").contains("milestone"));
    assert_eq!(place(&rt), was);
    assert!(shows(&rt, "Emergency fund complete"), "the list still has them");
    rt.click("networth/milestones/show");
    frames(&mut rt, 3);
    assert_eq!(labels(&rt).len(), 4);
}

#[test]
fn one_the_chart_cannot_show_says_where_it_is() {
    let mut d = household();
    for (name, date) in [("Home", on(2019, 8, 15)), ("Loan", on(2026, 11, 15)), ("Retire", on(2041, 6, 1))] {
        d.add_milestone(&MilestoneInput { name: name.into(), date: Some(date), note: String::new() });
    }
    let ids: Vec<MilestoneId> = d.milestones.iter().map(|m| m.id).collect();
    let mut rt = listed(d);
    assert!(labels(&rt).is_empty());
    let years_before = said(&rt, &row(ids[0]));
    assert!(years_before.contains("Before your first snapshot") && years_before.contains("Nothing recorded that day"), "{years_before}");
    assert!(!years_before.contains("Nearest") && !years_before.contains('$'), "a figure from years away says nothing of it: {years_before}");
    assert!(said(&rt, &row(ids[1])).contains("After your latest snapshot"));
    let ahead = said(&rt, &row(ids[2]));
    assert!(ahead.contains("hasn\u{2019}t come yet") && !ahead.contains('$') && !ahead.contains("recorded"), "{ahead}");
    // One snapshot, then none: no chart, and the list stays, with nothing said of a chart.
    rt.update(|s, _| s.data.snapshots.drain(1..).for_each(drop));
    frames(&mut rt, 3);
    assert!(said(&rt, &row(ids[0])).contains("Nothing recorded that day") && !shows(&rt, "on the chart."));
    rt.update(|s, _| s.data.snapshots.clear());
    frames(&mut rt, 3);
    assert!(shows(&rt, "Record your first balances"));
    let none = said(&rt, &row(ids[0]));
    assert!(none.contains("Nothing recorded that day") && !none.contains("Nearest"), "{none}");
    // Saving there stays there: the first snapshot will still open on Overview.
    rt.update(|s, tx| {
        s.networth.tab = Tab::Overview;
        s.show_milestones(vec![ids[0]], tx);
    });
    assert_eq!(rt.state.networth.tab, Tab::Overview);
    frames(&mut rt, 3);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert!(rt.state.networth.milestones.chosen.is_empty(), "Escape lets it go here too");
    rt.update(|s, _| s.data.accounts.clear());
    frames(&mut rt, 3);
    assert!(shows(&rt, "No accounts yet") && shows(&rt, "Retire"));
}

#[test]
fn hidden_amounts_leave_the_names_and_the_dates() {
    let mut app = App::scene(with_milestones(household()), Route::NetWorth);
    app.hide_amounts = true;
    let rt = start(app, Tab::Snapshots);
    let ids: Vec<MilestoneId> = rt.state.data.milestones.iter().map(|m| m.id).collect();
    for (id, words) in [(ids[0], "Emergency fund complete"), (ids[3], "on Jun 1, 2026")] {
        let row = said(&rt, &row(id));
        assert!(row.contains(words) && row.contains(crate::model::MASK) && !row.contains('$'), "{row}");
    }
    assert!(labels(&rt).is_empty(), "the chart is covered");
}

#[test]
fn a_newer_moneys_book_shows_them_and_changes_none() {
    let mut d = with_milestones(household());
    d.level = LEVEL + 1;
    let id = d.milestones[0].id;
    let mut rt = start(App::scene(d.clone(), Route::NetWorth), Tab::Overview);
    assert!(rt.find("networth/chart-milestone").is_none());
    rt.click("networth/chart-event-1");
    frames(&mut rt, 3);
    assert_eq!(rt.state.networth.milestones.chosen, [id]);
    assert!(has_state(node(&rt.accessibility_json(), "networth/milestones/add").unwrap(), "disabled"));
    rt.click(&row(id));
    frames(&mut rt, 30);
    for key in ["networth/milestones/remove", "networth/milestones/form/submit"] {
        assert!(has_state(node(&rt.accessibility_json(), key).unwrap(), "disabled"), "{key}");
    }
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.milestones, d.milestones);
}

#[test]
fn tab_goes_down_the_list_in_order_and_never_to_the_chart() {
    let mut rt = listed(with_milestones(household()));
    rt.update(|_, tx| tx.focus("networth/chart-lines", true));
    frames(&mut rt, 1);
    let mut seen = Vec::new();
    for _ in 0..8 {
        press(&mut rt, Key::Tab);
        seen.extend(focused_key(&rt));
    }
    let mut want = vec!["networth/milestones/show".to_owned(), "networth/milestones/add".to_owned()];
    want.extend(rt.state.data.milestones_in_order().iter().map(|m| row(m.id)));
    assert_eq!(seen.iter().filter(|k| k.contains("milestone")).collect::<Vec<_>>(), want.iter().collect::<Vec<_>>());
}

#[test]
fn a_crowd_of_numbers_never_overlaps_and_stands_for_every_one() {
    for size in [crate::shell::MIN_WINDOW_SIZE, crate::shell::WINDOW_SIZE, (2316.0, 1417.0)] {
        let mut app = App::scene(household(), Route::NetWorth);
        let first = app.data.snapshots[0].date;
        for i in 0..60_i64 {
            app.data.add_milestone(&MilestoneInput { name: format!("Day {i}"), date: Some(first.add_days(i * i / 7)), note: String::new() });
        }
        app.networth.tab = Tab::Snapshots;
        let mut rt = crate::testutil::boxed_runtime_at(app, size);
        rt.frame(0.0);
        frames(&mut rt, 3);
        rt.settle_all();
        let button = |path: &str| path.rsplit('/').next().is_some_and(|key| key.contains("networth%2Fchart-event-"));
        let mut rects: Vec<[f32; 4]> = rt.elements().into_iter().filter(|e| button(&e.path)).map(|e| e.rect).collect();
        rects.sort_by(|a, b| a[0].total_cmp(&b[0]));
        assert!(rects.len() > 3, "{size:?}: {rects:?}");
        assert!(rects.windows(2).all(|w| w[0][0] + w[0][2] <= w[1][0] + 0.5), "{size:?}: {rects:?}");
        rt.click("networth/chart-event-1");
        frames(&mut rt, 3);
        assert!(rt.state.networth.milestones.chosen.len() > 1, "{size:?}: the first ones share a number");
    }
}

#[test]
fn a_word_as_long_as_a_name_or_a_link_stays_inside_the_list_and_the_confirmation() {
    for size in [crate::shell::MIN_WINDOW_SIZE, crate::shell::WINDOW_SIZE, (2316.0, 1417.0)] {
        let mut app = App::scene(household(), Route::NetWorth);
        app.data.add_milestone(&MilestoneInput { name: "W".repeat(60), date: Some(on(2026, 6, 12)), note: "m".repeat(200) });
        (app.networth.tab, app.networth.history_view) = (Tab::Snapshots, HistoryView::Milestones);
        let mut rt = crate::testutil::boxed_runtime_at(app, size);
        rt.frame(0.0);
        frames(&mut rt, 3);
        rt.settle_all();
        let mut words: Vec<_> = rt.elements().into_iter().filter(|e| e.path.contains("milestone-row-") && e.text.is_some()).collect();
        assert!(words.len() >= 6, "{size:?}");
        rt.update(|s, _| s.networth.milestones.removing = s.data.milestones.first().map(|m| m.id));
        frames(&mut rt, 3);
        rt.settle_all();
        let asked: Vec<_> = rt.elements().into_iter().filter(|e| e.path.contains("confirm") && e.text.is_some()).collect();
        assert!(asked.iter().any(|e| e.text == Some("W".repeat(60))), "{size:?}: {asked:?}");
        words.extend(asked);
        for e in words {
            assert!(e.text_size.unwrap()[0] <= e.rect[2] + 0.5, "{:?} at {size:?}: {:?} in {:?}", e.text, e.text_size, e.rect);
        }
    }
}

#[test]
fn the_line_over_the_chart_fits_at_every_window_width() {
    // Months apart, and two days of one month, which takes the longest words.
    let mut one_month = household();
    one_month.snapshots.drain(..one_month.snapshots.len() - 2);
    for (x, day) in one_month.snapshots.iter_mut().zip([10, 30]) { x.date = on(2026, 9, day); }
    for (d, range) in [(with_milestones(household()), "Jun 2025 \u{2013} Nov 2026"), (one_month, "Sep 10, 2026 \u{2013} Sep 30, 2026")] {
        let mut shown = Vec::new();
        for width in (860..1200).step_by(20) {
            let mut rt = crate::testutil::boxed_runtime_at(App::scene(d.clone(), Route::NetWorth), (width as f32, 700.0));
            rt.frame(0.0);
            frames(&mut rt, 3);
            rt.settle_all();
            let all = rt.elements();
            let at = |key: &str| all.iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("{key}")).rect;
            let (add, lines, chart) = (at("networth/chart-milestone"), at("networth/chart-lines"), at("networth/chart"));
            assert!(chart[0] <= add[0] + 0.5 && add[0] + add[2] <= lines[0] && lines[0] + lines[2] <= chart[0] + chart[2] + 0.5, "{width}: {chart:?} {add:?} {lines:?}");
            let dates = all.iter().find(|e| e.text.as_deref() == Some(range));
            assert!(dates.is_none_or(|e| !e.text_cut), "{width}: {range} is cut");
            shown.push(dates.is_some());
        }
        assert!(shown.is_sorted() && !shown[0] && shown[shown.len() - 1], "{range}: once there is room for it, it stays: {shown:?}");
    }
}
