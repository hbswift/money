//! Headless UI tests for the outside-period notice and Show bill (#7, #8).

use rune::{Env, Runtime};

use crate::expenses::bills::row_id;
use crate::app::{App, Route};
use crate::model::expenses::Period;
use crate::model::household::household;
use crate::model::periods::Choice;
use crate::model::Date;
use crate::testutil::{frames, node, press, shows_text, type_text};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("date {y}-{m}-{d}"))
}

fn sized_runtime(app: App, size: (f32, f32)) -> Runtime<App> {
    let mut rt = crate::rune_app().init(move || app).headless_runtime(size, Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt
}

fn rect_of(rt: &Runtime<App>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("missing element {key}"))
        .rect
}

fn table_viewport_rect(rt: &Runtime<App>) -> [f32; 4] {
    let els = rt.elements();
    let table = els
        .iter()
        .find(|e| e.key.as_deref() == Some("expenses/bills/table") && !e.exiting)
        .expect("bill table");
    let prefix = format!("{}/", table.path);
    els.into_iter()
        .find(|e| {
            !e.exiting
                && e.path.starts_with(&prefix)
                && e.key.as_deref() == Some("viewport")
                && e.path.contains("viewport-scroll-area")
        })
        .expect("bill table viewport")
        .rect
}

fn assert_row_visible_in_page_and_table(rt: &Runtime<App>, key: &str, label: &str) {
    let page = rect_of(rt, "expenses/page");
    let vp = table_viewport_rect(rt);
    let row = rect_of(rt, key);
    assert!(row[3] > 0.0, "{label}: {key} has zero height: {row:?}");
    assert!(
        row[1] >= vp[1] - 2.0 && row[1] + row[3] <= vp[1] + vp[3] + 2.0,
        "{label}: {key} out of table viewport: row={row:?} vp={vp:?}"
    );
    assert!(
        row[1] >= page[1] - 2.0 && row[1] + row[3] <= page[1] + page[3] + 2.0,
        "{label}: {key} out of page viewport: row={row:?} page={page:?}"
    );
}

#[test]
fn show_bill_brings_selected_row_into_view_at_default_and_small_sizes() {
    let cases = [
        ("today (top of year)", 10u32, None),
        ("mid-year (middle of long list)", 11, Some(day(2026, 6, 15))),
        ("january (bottom of long list)", 11, Some(day(2026, 1, 2))),
    ];
    for size in [crate::shell::WINDOW_SIZE, crate::shell::MIN_WINDOW_SIZE] {
        for (case, drill_month, bill_date) in cases {
            let app = App::scene(household(), Route::Expenses);
            let gas = app.data.categories.iter().find(|c| c.name == "Gas").unwrap().id;
            let mut rt = sized_runtime(app, size);

            // Budgets > Grid > click a month cell.
            rt.click("expenses/view/segment1");
            frames(&mut rt, 3);
            rt.click("expenses/budget-view/segment2");
            frames(&mut rt, 3);
            let cell = format!("expenses/budget-grid-{gas}-{drill_month}");
            rt.click(&cell);
            frames(&mut rt, 4);
            rt.settle_all();

            // Add a bill outside the drilled month.
            rt.click("expenses/add-bill");
            frames(&mut rt, 3);
            if let Some(d) = bill_date {
                rt.update(move |s, _| {
                    if let Some(f) = &mut s.expenses.form {
                        f.date = crate::ui::DateDraft::new(d);
                    }
                });
                frames(&mut rt, 2);
            }
            rt.update(|_, tx| tx.focus("expenses/bill/amount", false));
            frames(&mut rt, 2);
            type_text(&mut rt, "17");
            rt.click("expenses/bill/submit");
            frames(&mut rt, 4);
            rt.settle_all();

            let id = rt.state.expenses.outside.expect("outside notice set");
            let row = row_id(id);

            // Click Show bill: the selected row itself must be visible in both table and page.
            rt.click("expenses/outside/show");
            rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods::NONE));
            frames(&mut rt, 6);
            rt.settle_all();
            rt.frame(crate::testutil::DT);

            assert!(rt.state.expenses.bills.is_selected(&row));
            assert_row_visible_in_page_and_table(&rt, &row, &format!("{case} at {size:?}"));
            assert_eq!(rt.state.unlanded, 0);
        }

        // Long unfiltered list (>100 bills in 2026): a bill from January sits far down the
        // virtualised table. Start from a Cash flow month drill so all categories stay shown.
        for (case, bill_date) in [("long list mid-year", day(2026, 6, 15)), ("long list bottom", day(2026, 1, 2))] {
            let mut app = App::scene(household(), Route::CashFlow);
            let gas = app.data.categories.iter().find(|c| c.name == "Gas").unwrap().id;
            app.cashflow.month = Some(day(2026, 11, 1));
            let mut rt = sized_runtime(app, size);
            rt.update(|_, tx| tx.scroll_into_view_in("cashflow/month-dialog", "cashflow/month-detail/bills"));
            frames(&mut rt, 3);
            rt.click("cashflow/month-detail/bills");
            frames(&mut rt, 4);
            rt.settle_all();

            rt.click("expenses/add-bill");
            frames(&mut rt, 3);
            rt.update(move |s, tx| {
                if let Some(f) = &mut s.expenses.form {
                    f.category = Some(gas);
                    f.date = crate::ui::DateDraft::new(bill_date);
                }
                tx.focus("expenses/bill/amount", false);
            });
            frames(&mut rt, 2);
            type_text(&mut rt, "19");
            rt.click("expenses/bill/submit");
            frames(&mut rt, 4);
            rt.settle_all();

            let id = rt.state.expenses.outside.expect("outside notice set");
            let row = row_id(id);

            rt.click("expenses/outside/show");
            rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods::NONE));
            frames(&mut rt, 6);
            rt.settle_all();
            rt.frame(crate::testutil::DT);

            assert!(rt.state.expenses.bills.is_selected(&row));
            assert_row_visible_in_page_and_table(&rt, &row, &format!("{case} at {size:?}"));
            assert_eq!(rt.state.unlanded, 0);
        }

        // Empty period (no table mounted yet) -> Show bill mounts the table and reveals the row.
        let mut app = App::scene(household(), Route::Expenses);
        let gas = app.data.categories.iter().find(|c| c.name == "Gas").unwrap().id;
        app.set_spending_period(crate::model::periods::Choice::Dates(crate::model::expenses::Period {
            from: day(2026, 11, 18),
            to: day(2026, 11, 18),
        }));
        let mut rt = sized_runtime(app, size);
        rt.click("expenses/period-empty-add");
        frames(&mut rt, 3);
        rt.update(move |s, tx| {
            if let Some(f) = &mut s.expenses.form {
                f.category = Some(gas);
                f.date = crate::ui::DateDraft::new(day(2026, 1, 2));
            }
            tx.focus("expenses/bill/amount", false);
        });
        frames(&mut rt, 2);
        type_text(&mut rt, "21");
        rt.click("expenses/bill/submit");
        frames(&mut rt, 4);
        rt.settle_all();
        let id = rt.state.expenses.outside.expect("outside notice on empty period");
        let row = row_id(id);
        rt.click("expenses/outside/show");
        rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods::NONE));
        frames(&mut rt, 6);
        rt.settle_all();
        rt.frame(crate::testutil::DT);
        assert!(rt.state.expenses.bills.is_selected(&row));
        assert_row_visible_in_page_and_table(&rt, &row, &format!("empty period bottom at {size:?}"));
        assert_eq!(rt.state.unlanded, 0);
    }
}

fn add_outside_bill_via_ui(rt: &mut Runtime<App>, category: Option<crate::model::CategoryId>, date: Option<Date>, amount: &str) {
    rt.click("expenses/add-bill");
    frames(rt, 3);
    rt.update(move |s, tx| {
        if let Some(f) = &mut s.expenses.form {
            if let Some(c) = category { f.category = Some(c); }
            if let Some(d) = date { f.date = crate::ui::DateDraft::new(d); }
        }
        tx.focus("expenses/bill/amount", false);
    });
    frames(rt, 2);
    type_text(rt, amount);
    rt.click("expenses/bill/submit");
    frames(rt, 4);
    rt.settle_all();
}

/// Another month's bills from Cash flow: dates that leave the bill out again.
fn assert_gone_for_good(rt: &mut Runtime<App>, month: Date, label: &str) {
    rt.update(move |s, tx| {
        s.navigate(Route::CashFlow);
        s.cashflow.month = Some(month);
        s.land_switch(tx);
    });
    frames(rt, 4);
    rt.update(|_, tx| tx.scroll_into_view_in("cashflow/month-dialog", "cashflow/month-detail/bills"));
    frames(rt, 3);
    rt.click("cashflow/month-detail/bills");
    frames(rt, 4);
    rt.settle_all();
    assert!(rt.state.expenses.drill.is_some(), "{label}: another month's bills are open");
    assert!(node(&rt.accessibility_json(), "expenses/outside").is_none(), "{label}: must not come back");
}

#[test]
fn outside_notice_clears_when_period_includes_bill_and_stays_when_not() {
    // 1. Leaving a budget's bills by Escape, back link, or tab restores 2026 (includes today's bill).
    for exit in ["escape", "back", "tab"] {
        let app = App::scene(household(), Route::Expenses);
        let gas = app.data.categories.iter().find(|c| c.name == "Gas").unwrap().id;
        let mut rt = sized_runtime(app, crate::shell::WINDOW_SIZE);
        rt.click("expenses/view/segment1");
        frames(&mut rt, 3);
        rt.click("expenses/budget-view/segment2");
        frames(&mut rt, 3);
        rt.click(&format!("expenses/budget-grid-{gas}-10"));
        frames(&mut rt, 4);
        rt.settle_all();
        add_outside_bill_via_ui(&mut rt, None, None, "14");
        assert!(node(&rt.accessibility_json(), "expenses/outside").is_some(), "{exit}: notice appears");

        match exit {
            "escape" => press(&mut rt, rune::Key::Escape),
            "back" => {
                rt.update(|_, tx| tx.scroll_into_view_in("expenses/page", "expenses/budget-back"));
                frames(&mut rt, 3);
                rt.click("expenses/budget-back");
            }
            _ => rt.click("expenses/view/segment1"),
        }
        frames(&mut rt, 4);
        rt.settle_all();
        rt.click("expenses/view/segment0");
        frames(&mut rt, 4);
        rt.settle_all();
        let tree = rt.accessibility_json();
        assert!(node(&tree, "expenses/outside").is_none(), "{exit}: notice must go on 2026");
        assert!(!shows_text(&tree, "Bill added outside this period."), "{exit}: {tree}");
        assert!(rt.state.outside_bill().is_none(), "{exit}: cleared in state");

        // Opening another past month drill later must not resurrect the cleared notice.
        rt.click("expenses/view/segment1");
        frames(&mut rt, 3);
        rt.click(&format!("expenses/budget-grid-{gas}-9"));
        frames(&mut rt, 4);
        rt.settle_all();
        assert!(node(&rt.accessibility_json(), "expenses/outside").is_none(), "{exit}: must not reappear");
    }

    // 2. Leaving a Cash flow month's dates clears the notice when Spending's period includes it.
    {
        let mut app = App::scene(household(), Route::CashFlow);
        let gas = app.data.categories.iter().find(|c| c.name == "Gas").unwrap().id;
        app.cashflow.month = Some(day(2026, 10, 1));
        let mut rt = sized_runtime(app, crate::shell::WINDOW_SIZE);
        rt.update(|_, tx| tx.scroll_into_view_in("cashflow/month-dialog", "cashflow/month-detail/bills"));
        frames(&mut rt, 3);
        rt.click("cashflow/month-detail/bills");
        frames(&mut rt, 4);
        rt.settle_all();
        add_outside_bill_via_ui(&mut rt, Some(gas), None, "15");
        assert!(node(&rt.accessibility_json(), "expenses/outside").is_some());
        rt.update(|_, tx| tx.scroll_into_view_in("expenses/page", "expenses/drill-dates/remove"));
        frames(&mut rt, 3);
        rt.click("expenses/drill-dates/remove");
        frames(&mut rt, 4);
        rt.settle_all();
        assert!(node(&rt.accessibility_json(), "expenses/outside").is_none(), "Cash flow chip removal restores 2026");
    }

    // 3. Notice STAYS when the restored period still excludes the bill, then clears when a drill includes it.
    {
        let mut app = App::scene(household(), Route::Expenses);
        let gas = app.data.categories.iter().find(|c| c.name == "Gas").unwrap().id;
        app.set_spending_period(Choice::Year(2025));
        let mut rt = sized_runtime(app, crate::shell::WINDOW_SIZE);
        // Open Oct 2026 bills from Cash flow (leaving 2025 underneath).
        rt.update(|s, tx| {
            s.navigate(Route::CashFlow);
            s.cashflow.month = Some(day(2026, 10, 1));
            s.land_switch(tx);
        });
        frames(&mut rt, 4);
        rt.update(|_, tx| tx.scroll_into_view_in("cashflow/month-dialog", "cashflow/month-detail/bills"));
        frames(&mut rt, 3);
        rt.click("cashflow/month-detail/bills");
        frames(&mut rt, 4);
        rt.settle_all();
        add_outside_bill_via_ui(&mut rt, Some(gas), None, "16");
        assert!(node(&rt.accessibility_json(), "expenses/outside").is_some());
        // Remove the Oct 2026 chip: back to 2025, which still excludes Nov 20, 2026.
        rt.update(|_, tx| tx.scroll_into_view_in("expenses/page", "expenses/drill-dates/remove"));
        frames(&mut rt, 3);
        rt.click("expenses/drill-dates/remove");
        frames(&mut rt, 4);
        rt.settle_all();
        assert_eq!(rt.state.expenses.choice(rt.state.today), Choice::Year(2025));
        assert!(node(&rt.accessibility_json(), "expenses/outside").is_some(), "2025 still excludes Nov 20, 2026");

        // Now open Nov 2026 bills from Cash flow: span includes Nov 20, 2026, so notice clears.
        rt.update(|s, tx| {
            s.navigate(Route::CashFlow);
            s.cashflow.month = Some(day(2026, 11, 1));
            s.land_switch(tx);
        });
        frames(&mut rt, 4);
        rt.update(|_, tx| tx.scroll_into_view_in("cashflow/month-dialog", "cashflow/month-detail/bills"));
        frames(&mut rt, 3);
        rt.click("cashflow/month-detail/bills");
        frames(&mut rt, 4);
        rt.settle_all();
        assert!(node(&rt.accessibility_json(), "expenses/outside").is_none(), "Nov 2026 drill includes Nov 20, 2026");
        assert_gone_for_good(&mut rt, day(2026, 9, 1), "a drill that included it");
    }

    // 4. Editing the bill's date into the shown period, or deleting it, clears the notice too.
    {
        let mut app = App::scene(household(), Route::Expenses);
        let gas = app.data.categories.iter().find(|c| c.name == "Gas").unwrap().id;
        app.set_spending_period(Choice::Dates(Period { from: day(2026, 9, 1), to: day(2026, 9, 30) }));
        let mut rt = sized_runtime(app, crate::shell::WINDOW_SIZE);

        add_outside_bill_via_ui(&mut rt, Some(gas), Some(day(2026, 10, 5)), "22");
        let id = rt.state.expenses.outside.expect("outside set");
        assert!(node(&rt.accessibility_json(), "expenses/outside").is_some());
        rt.update(move |s, tx| s.open_edit_bill_focused(id, tx));
        frames(&mut rt, 3);
        rt.update(|s, _| {
            if let Some(f) = &mut s.expenses.form {
                f.date = crate::ui::DateDraft::new(day(2026, 9, 15));
            }
        });
        frames(&mut rt, 2);
        rt.click("expenses/bill/submit");
        frames(&mut rt, 4);
        assert!(node(&rt.accessibility_json(), "expenses/outside").is_none(), "edited into period clears notice");
        assert_gone_for_good(&mut rt, day(2026, 8, 1), "edited into the period");
        rt.update(|s, _| s.set_spending_period(Choice::Dates(Period { from: day(2026, 9, 1), to: day(2026, 9, 30) })));
        frames(&mut rt, 4);

        add_outside_bill_via_ui(&mut rt, Some(gas), Some(day(2026, 10, 6)), "23");
        let id = rt.state.expenses.outside.expect("outside set again");
        assert!(node(&rt.accessibility_json(), "expenses/outside").is_some());
        rt.update(move |s, _| s.ask_delete_bill(id));
        frames(&mut rt, 3);
        rt.click("expenses/delete-bill/confirm");
        frames(&mut rt, 4);
        assert!(node(&rt.accessibility_json(), "expenses/outside").is_none(), "deleting the bill clears notice");
        assert_gone_for_good(&mut rt, day(2026, 8, 1), "deleted");
    }
}
