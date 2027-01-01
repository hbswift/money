//! Headless scenes for split purchases (issue #35): bill form (2 lines, 6 lines, invalid),
//! bill list (unfiltered, category-filtered, Utilities only), and CSV review split states.

use crate::app::{App, Route, Scene};
use crate::expenses::BillForm;
use crate::expenses::split_editor::SplitDraft;
use crate::import::scene_data::worked_app;
use crate::model::csv_import::{DraftSplitLine, ReviewAction};
use crate::model::expenses::{BillInput, Scope};
use crate::model::splits::SplitLine;
use crate::model::{CategoryId, Data, Date, Money};

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn cat(data: &Data, name: &str) -> CategoryId {
    data.categories.iter().find(|c| c.name == name).unwrap().id
}

fn split_book() -> (Data, CategoryId, CategoryId, CategoryId) {
    let mut data = Data::new_file();
    let household = data.add_category("Household", false);
    let groceries = cat(&data, "Groceries");
    let water = cat(&data, "Water");
    let elec = cat(&data, "Electricity");
    let health = cat(&data, "Health");
    let other = cat(&data, "Other");

    data.add_bill(BillInput {
        date: d(2026, 11, 18),
        category: groceries,
        amount: Money::from_units(120),
        payee: "Costco".into(),
        note: "Weekly run".into(),
        tags: vec!["home".into()],
        debt: None,
        splits: vec![
            SplitLine { category: groceries, amount: Money::from_units(85) },
            SplitLine { category: household, amount: Money::from_units(35) },
        ],
    });
    data.add_bill(BillInput {
        date: d(2026, 11, 15),
        category: groceries,
        amount: Money::from_cents(14_177),
        payee: "Target".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
        splits: vec![
            SplitLine { category: groceries, amount: Money::from_cents(6_427) },
            SplitLine { category: household, amount: Money::from_cents(4_250) },
            SplitLine { category: health, amount: Money::from_cents(3_500) },
        ],
    });
    data.add_bill(BillInput {
        date: d(2026, 11, 12),
        category: water,
        amount: Money::from_units(110),
        payee: "City Services".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
        splits: vec![
            SplitLine { category: water, amount: Money::from_units(45) },
            SplitLine { category: elec, amount: Money::from_units(35) },
            SplitLine { category: other, amount: Money::from_units(30) },
        ],
    });
    data.add_bill(BillInput {
        date: d(2026, 11, 8),
        category: groceries,
        amount: Money::from_cents(6_240),
        payee: "Trader Joe's".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
        splits: Vec::new(),
    });
    data.add_bill(BillInput {
        date: d(2026, 11, 4),
        category: water,
        amount: Money::from_units(52),
        payee: "City Water".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
        splits: Vec::new(),
    });
    (data, groceries, household, water)
}

pub const SCENES: &[Scene] = &[
    ("expenses-split-two", |s| {
        let (data, ..) = split_book();
        let id = data.bills[0].id;
        *s = App::scene(data, Route::Expenses);
        s.open_edit_bill(id);
    }),
    ("expenses-split-six", |s| {
        let (data, groceries, household, water) = split_book();
        let elec = cat(&data, "Electricity");
        let health = cat(&data, "Health");
        let other = cat(&data, "Other");
        let mut form = BillForm::new(d(2026, 11, 19), Some(groceries));
        form.amount = crate::ui::AmountDraft::new(Some(Money::from_units(320)));
        form.payee = crate::ui::TextDraft::new("Department Store");
        form.splits = Some(SplitDraft::from_splits(&[
            SplitLine { category: groceries, amount: Money::from_units(80) },
            SplitLine { category: household, amount: Money::from_units(65) },
            SplitLine { category: health, amount: Money::from_units(55) },
            SplitLine { category: water, amount: Money::from_units(45) },
            SplitLine { category: elec, amount: Money::from_units(40) },
            SplitLine { category: other, amount: Money::from_units(35) },
        ]));
        *s = App::scene(data, Route::Expenses);
        s.expenses.form = Some(form);
    }),
    ("expenses-split-six-invalid", |s| {
        let (data, groceries, household, water) = split_book();
        let elec = cat(&data, "Electricity");
        let health = cat(&data, "Health");
        let other = cat(&data, "Other");
        let mut form = BillForm::new(d(2026, 11, 19), Some(groceries));
        form.amount = crate::ui::AmountDraft::new(Some(Money::from_units(320)));
        form.payee = crate::ui::TextDraft::new("Department Store");
        form.splits = Some(SplitDraft::from_splits(&[
            SplitLine { category: groceries, amount: Money::from_units(80) },
            SplitLine { category: household, amount: Money::from_units(65) },
            SplitLine { category: health, amount: Money::from_units(55) },
            SplitLine { category: water, amount: Money::from_units(45) },
            SplitLine { category: elec, amount: Money::from_units(40) },
            SplitLine { category: other, amount: Money::from_units(20) },
        ]));
        *s = App::scene(data, Route::Expenses);
        s.expenses.form = Some(form);
        s.submit_bill_form();
    }),
    ("expenses-split-invalid", |s| {
        let (data, groceries, household, _) = split_book();
        let mut form = BillForm::new(d(2026, 11, 19), Some(groceries));
        form.amount = crate::ui::AmountDraft::new(Some(Money::from_units(120)));
        form.payee = crate::ui::TextDraft::new("Costco");
        form.splits = Some(SplitDraft::from_splits(&[
            SplitLine { category: groceries, amount: Money::from_units(85) },
            SplitLine { category: household, amount: Money::from_units(20) },
        ]));
        *s = App::scene(data, Route::Expenses);
        s.expenses.form = Some(form);
        // Trigger validation so the inline alert is shown.
        s.submit_bill_form();
    }),
    ("expenses-split-list", |s| {
        let (data, ..) = split_book();
        *s = App::scene(data, Route::Expenses);
    }),
    ("expenses-split-filtered", |s| {
        let (data, groceries, ..) = split_book();
        *s = App::scene(data, Route::Expenses);
        s.expenses.category = Some(groceries);
    }),
    ("expenses-split-utilities", |s| {
        let (data, ..) = split_book();
        *s = App::scene(data, Route::Expenses);
        s.set_expense_scope(Scope::Utilities);
    }),
    ("import-split-dialog", |s| {
        let (mut app, _) = worked_app(true);
        let household = app.data.add_category("Household", false);
        let groceries = cat(&app.data, "Groceries");
        let row_id = app
            .data
            .import
            .draft
            .as_ref()
            .and_then(|d| {
                d.rows
                    .iter()
                    .find(|r| d.parsed(r).is_some_and(|p| p.amount.is_positive()))
                    .map(|r| r.id)
            });
        if let Some(id) = row_id {
            app.select_import_row(id, true);
            let amt = app
                .data
                .import
                .draft
                .as_ref()
                .and_then(|d| d.row(id).and_then(|r| d.parsed(r)))
                .map(|p| p.amount)
                .unwrap_or(Money::from_units(100));
            let first = Money::from_cents((amt.cents() * 7) / 10);
            let second = amt - first;
            let draft = SplitDraft::from_splits(&[
                SplitLine { category: groceries, amount: first },
                SplitLine { category: household, amount: second },
            ]);
            app.import.split_dialog = Some(crate::import::ImportSplitDialog { row: id, draft });
        }
        *s = app;
    }),
    ("import-split-unfinished", |s| {
        let (mut app, _) = worked_app(true);
        let household = app.data.add_category("Household", false);
        let groceries = cat(&app.data, "Groceries");
        let row_id = app
            .data
            .import
            .draft
            .as_ref()
            .and_then(|d| {
                d.rows
                    .iter()
                    .find(|r| d.parsed(r).is_some_and(|p| p.amount.is_positive()))
                    .map(|r| r.id)
            });
        if let Some(id) = row_id {
            let _ = app.step_import_draft(ReviewAction::SetSplit {
                row: id,
                lines: vec![
                    DraftSplitLine { category: Some(groceries), amount: Some(Money::from_units(45)) },
                    DraftSplitLine { category: Some(household), amount: None },
                ],
            });
            app.select_import_row(id, true);
        }
        *s = app;
    }),
];
