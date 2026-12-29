//! Headless UI tests for the outside-period notice and Show bill (#7, #8).

use rune::{Env, Runtime};

use crate::expenses::bills::row_id;
use crate::app::{App, Route};
use crate::model::household::household;
use crate::model::Date;
use crate::testutil::{frames, type_text};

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
