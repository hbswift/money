//! Cash flow's scenes (windows 19–22, 67–72, 78 and the chapter's other states), on the
//! designed household (`model::household`).

use crate::app::{App, Route, Scene};
use crate::model::household::{self, bill_on, household};
use crate::model::{Data, Date, Money};

fn on(s: &App, y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or(s.today)
}

fn home(s: &mut App, data: Data) {
    *s = App::scene(data, Route::CashFlow);
}

fn income(s: &mut App) {
    home(s, household());
    s.cashflow.view = super::View::Income;
}

fn form(s: &mut App) {
    let mut tx = rune::Tx::default();
    s.open_receipt_form(&mut tx);
}

fn student(s: &App) -> crate::model::AccountId {
    s.data.accounts.iter().find(|a| a.name == "Student Loan").map(|a| a.id).unwrap_or_default()
}

pub const SCENES: &[Scene] = &[
    ("cashflow", |s| home(s, household())),
    ("cashflow-empty", |s| home(s, Data::new_file())),
    ("cashflow-months", |s| home(s, household())),
    ("cashflow-income", income),
    ("cashflow-income-notes", |s| {
        income(s);
        for (day, note) in [(18, ""), (19, "Friday pay")] {
            s.data.add_receipt(crate::model::income::ReceiptInput {
                date: on(s, 2026, 11, day), amount: Money::from_units(4_000),
                source: "Employer".into(), note: note.into(),
            });
        }
    }),
    ("cashflow-month-no-income", |s| {
        home(s, household());
        s.data.receipts.retain(|r| r.date.month() != 3);
        s.cashflow.month = Some(on(s, 2026, 3, 1));
    }),
    ("cashflow-income-pay", |s| {
        income(s);
        form(s);
        let mut tx = rune::Tx::default();
        if let Some(id) = s.data.pay.people.first().map(|p| p.id) { s.fill_receipt_from_pay(id, &mut tx); }
    }),
    ("cashflow-income-empty", |s| {
        let mut d = household();
        d.receipts.clear();
        home(s, d);
    }),
    ("cashflow-incomplete", |s| home(s, household::missing_student_loan())),
    ("cashflow-missing-loans", |s| {
        home(s, household::missing_november_loans());
        s.cashflow.review = Some(on(s, 2026, 11, 1));
    }),
    ("cashflow-log-bill", |s| {
        home(s, household::missing_student_loan());
        let debt = student(s);
        let month = on(s, 2026, 11, 1);
        let mut tx = rune::Tx::default();
        s.log_loan_bill(debt, month, &mut tx);
    }),
    ("cashflow-unlinked-loan", |s| home(s, household::unlinked_student_loan())),
    // Astra round 2, 15: two loans linked to nothing, under Review loans.
    ("cashflow-review-loans", |s| {
        let mut d = household::unlinked_student_loan();
        let auto = d.accounts.iter().find(|a| a.name == "Auto Loan").map(|a| a.id);
        for b in &mut d.bills { if b.debt.is_some() && b.debt == auto { b.debt = None; } }
        for r in &mut d.reminders { if r.debt.is_some() && r.debt == auto { r.debt = None; } }
        home(s, d);
        s.cashflow.review_loans = true;
    }),
    ("cashflow-link-bill", |s| {
        home(s, household::unlinked_student_loan());
        let debt = student(s);
        s.open_link_bill(debt, on(s, 2026, 11, 1));
        let bill = bill_on(&s.data, "EdLoan Services", on(s, 2026, 11, 15));
        if let Some(l) = &mut s.cashflow.link {
            l.search = rune::TextEdit::new("EdLoan Services");
            l.chosen = bill;
        }
    }),
    ("cashflow-income-reuse", |s| {
        let mut d = household();
        d.pay.people.clear();
        home(s, d);
        s.cashflow.view = super::View::Income;
        form(s);
    }),
    ("cashflow-month-detail", |s| {
        home(s, household());
        s.cashflow.month = Some(on(s, 2026, 11, 1));
    }),
    // Round 4's follow-up: November's detail in a newer Money's book: Done without its ↩.
    ("cashflow-month-detail-newer", |s| {
        let mut d = household();
        d.level = crate::model::LEVEL + 1;
        home(s, d);
        s.cashflow.month = Some(on(s, 2026, 11, 1));
    }),
    // Astra round 2, 17: "a" typed in Source, Alex suggested under it; the list oldest first.
    ("cashflow-income-source-suggest", |s| {
        home(s, household());
        form(s);
        if let Some(f) = &mut s.cashflow.form {
            let mut edit = rune::TextEdit::new("a");
            edit.set_caret(1);
            edit.focused = true;
            f.source.edit = edit;
        }
    }),
    // Astra round 2, 14: November's income entries opened from its detail, under a date chip.
    ("cashflow-income-drill", |s| {
        home(s, household());
        s.cashflow.source = Some("sam".into());
        let (from, to) = (on(s, 2026, 11, 1), on(s, 2026, 11, 20));
        s.show_receipts_for(crate::model::expenses::Period { from, to });
    }),
    ("cashflow-income-oldest", |s| {
        home(s, household());
        s.cashflow.view = super::View::Income;
        s.cashflow.oldest_first = true;
    }),
    ("cashflow-income-new", |s| {
        let mut d = household();
        d.pay.people.clear();
        d.receipts.clear();
        home(s, d);
        form(s);
        if let Some(f) = &mut s.cashflow.form {
            f.amount.set_text("500");
        }
    }),
    ("cashflow-income-pay-single", |s| {
        let mut d = household();
        d.pay.people.truncate(1);
        home(s, d);
        s.cashflow.view = super::View::Income;
        form(s);
        let mut tx = rune::Tx::default();
        if let Some(id) = s.data.pay.people.first().map(|p| p.id) { s.fill_receipt_from_pay(id, &mut tx); }
        if let Some(f) = &mut s.cashflow.form {
            f.amount.set_text("2840.00");
        }
    }),
    ("cashflow-income-pay-check", |s| {
        income(s);
        form(s);
        let day = on(s, 2026, 11, 19);
        if let Some(f) = &mut s.cashflow.form {
            f.note = crate::ui::TextDraft::new("Direct deposit");
            f.date = crate::ui::DateDraft::new(day);
        }
        let mut tx = rune::Tx::default();
        if let Some(id) = s.data.pay.people.get(1).map(|p| p.id) { s.fill_receipt_from_pay(id, &mut tx); }
        if let Some(id) = s.data.pay.people.first().map(|p| p.id) { s.fill_receipt_from_pay(id, &mut tx); }
    }),
    ("cashflow-income-pay-unavailable", |s| {
        income(s);
        if let Some(p) = s.data.pay.people.get_mut(1) {
            p.salaries.clear();
        }
        form(s);
    }),
    ("cashflow-income-invalid", |s| {
        income(s);
        form(s);
        let day = on(s, 2026, 11, 21);
        if let Some(f) = &mut s.cashflow.form {
            f.amount.set_text("0");
            f.date = crate::ui::DateDraft::new(day);
        }
        s.save_receipt(false, false);
    }),
    ("cashflow-income-another", |s| {
        income(s);
        form(s);
        if let Some(f) = &mut s.cashflow.form {
            f.amount.set_text("125.00");
            f.source = crate::ui::TextDraft::new("Etsy shop");
        }
        s.save_receipt(true, false);
    }),
    ("cashflow-income-duplicate", |s| {
        income(s);
        form(s);
        let day = on(s, 2026, 11, 6);
        if let Some(f) = &mut s.cashflow.form {
            f.amount.set_text("2842.81");
            f.source = crate::ui::TextDraft::new("Alex");
            f.date = crate::ui::DateDraft::new(day);
        }
        s.save_receipt(false, false);
    }),
    ("cashflow-income-edit", |s| {
        income(s);
        let day = on(s, 2026, 10, 31);
        if let Some(id) = s.data.receipts.iter().find(|r| r.date == day).map(|r| r.id) {
            let mut tx = rune::Tx::default();
            s.open_edit_receipt(id, &mut tx);
        }
    }),
    ("cashflow-income-delete", |s| {
        income(s);
        let day = on(s, 2026, 10, 31);
        s.cashflow.delete = s.data.receipts.iter().find(|r| r.date == day).map(|r| r.id);
    }),
    ("cashflow-income-filter-empty", |s| {
        income(s);
        s.set_cashflow_period(crate::model::periods::Choice::Dates(crate::model::expenses::Period { from: on(s, 2026, 11, 1), to: s.today }));
        s.cashflow.source = Some("sam".into());
    }),
    ("cashflow-partial", |s| {
        let mut d = household();
        let (a, b) = (Date::new(2026, 9, 1).unwrap_or(d.receipts[0].date), Date::new(2026, 9, 30).unwrap_or(d.receipts[0].date));
        d.receipts.retain(|r| r.date < a || r.date > b);
        home(s, d);
    }),
    ("cashflow-no-bills", |s| {
        let mut d = household();
        d.bills.clear();
        d.reminders.clear();
        d.accounts.retain(|a| !matches!(a.category, crate::model::AccountCategory::Mortgage | crate::model::AccountCategory::Loan));
        home(s, d);
    }),
    ("cashflow-blank", |s| {
        let mut d = household();
        d.bills.clear();
        d.receipts.clear();
        d.reminders.clear();
        home(s, d);
    }),
    ("cashflow-refund", |s| {
        let mut d = Data::new_file();
        let other = d.categories.iter().find(|c| c.name == "Other").map(|c| c.id).unwrap_or_default();
        let day = Date::new(2026, 11, 2).unwrap_or(crate::model::demo::today());
        d.add_receipt(crate::model::income::ReceiptInput { date: day, amount: Money::from_cents(10_000), source: "Gift".into(), note: String::new() });
        d.add_bill(crate::model::expenses::BillInput { date: day, category: other, amount: Money::from_cents(-2_000), payee: "Store refund".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
        home(s, d);
    }),
    ("cashflow-refund-zero", |s| {
        // A net refund of $0.25: Spent reads "$0" in the ordinary ink, not the gain colour.
        let mut d = Data::new_file();
        let other = d.categories.iter().find(|c| c.name == "Other").map(|c| c.id).unwrap_or_default();
        let day = Date::new(2026, 11, 2).unwrap_or(crate::model::demo::today());
        d.add_receipt(crate::model::income::ReceiptInput { date: day, amount: Money::from_cents(10_000), source: "Gift".into(), note: String::new() });
        d.add_bill(crate::model::expenses::BillInput { date: day, category: other, amount: Money::from_cents(-25), payee: "Store refund".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
        home(s, d);
    }),
    ("cashflow-quiet-months", |s| {
        // Income and a bill in September and November only: October (and the months before)
        // hold neither, so their rows are four dashes, and the total adds what there is.
        let mut d = Data::new_file();
        let groceries = d.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id).unwrap_or_default();
        for (m, income, spent) in [(9, 320_000, 41_250), (11, 320_000, 38_975)] {
            let day = Date::new(2026, m, 3).unwrap_or(crate::model::demo::today());
            d.add_receipt(crate::model::income::ReceiptInput { date: day, amount: Money::from_cents(income), source: "Alex".into(), note: String::new() });
            d.add_bill(crate::model::expenses::BillInput { date: day, category: groceries, amount: Money::from_cents(spent), payee: "Fresh Market".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
        }
        home(s, d);
    }),
    ("cashflow-card", |s| {
        let mut d = Data::new_file();
        let groceries = d.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id).unwrap_or_default();
        let day = Date::new(2026, 11, 2).unwrap_or(crate::model::demo::today());
        d.add_account("Visa Signature", crate::model::AccountCategory::CreditCard);
        d.add_receipt(crate::model::income::ReceiptInput { date: day, amount: Money::from_cents(50_000), source: "Alex".into(), note: String::new() });
        d.add_bill(crate::model::expenses::BillInput { date: day, category: groceries, amount: Money::from_cents(10_000), payee: "Fresh Market".into(), note: "Paid by card".into(), tags: Vec::new(), debt: None, splits: Vec::new() });
        home(s, d);
    }),
    ("cashflow-bill-already-logged", |s| {
        let mut d = household();
        let day = Date::new(2026, 11, 15).unwrap_or(crate::model::demo::today());
        if let Some(id) = bill_on(&d, "EdLoan Services", day) {
            d.reopen_for_bill(id);
            if let Some(b) = d.bills.iter_mut().find(|b| b.id == id) {
                b.debt = None;
            }
        }
        home(s, d);
    }),
    ("cashflow-months-missing", |s| {
        let d = household::without_bills(household(), &[("EdLoan Services", Date::new(2026, 10, 15).unwrap_or(crate::model::demo::today())), ("EdLoan Services", Date::new(2026, 11, 15).unwrap_or(crate::model::demo::today()))]);
        home(s, d);
    }),
    ("cashflow-debt-credit", |s| {
        let mut d = household::missing_student_loan();
        let student = d.accounts.iter().find(|a| a.name == "Student Loan").map(|a| a.id);
        if let (Some(id), Some(last)) = (student, d.snapshots.last_mut()) {
            for b in &mut last.balances {
                if b.account == id {
                    b.amount = Money::from_cents(-4_000);
                }
            }
        }
        home(s, d);
    }),
    ("cashflow-link-empty", |s| {
        home(s, household::unlinked_student_loan());
        let debt = student(s);
        s.open_link_bill(debt, on(s, 2026, 11, 1));
        if let Some(l) = &mut s.cashflow.link {
            l.search = rune::TextEdit::new("Granite Lending");
        }
    }),
    ("cashflow-period-future", |s| {
        home(s, household());
        s.set_cashflow_period(crate::model::periods::Choice::Dates(crate::model::expenses::Period { from: on(s, 2027, 1, 1), to: on(s, 2027, 3, 31) }));
    }),
    // The same dates on the Income list (Gemini round 3, 3).
    ("cashflow-income-future", |s| {
        home(s, household());
        s.set_cashflow_period(crate::model::periods::Choice::Dates(crate::model::expenses::Period { from: on(s, 2027, 1, 1), to: on(s, 2027, 3, 31) }));
        s.cashflow.view = super::View::Income;
    }),
];
