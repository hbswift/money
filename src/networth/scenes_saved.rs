//! Net worth's scenes for Saved vs grew and Cost and gain (B4: windows 30–35, 75 and the
//! chapter's other states), on the designed household.

use super::Tab;
use crate::app::{App, Route, Scene};
use crate::model::household::{self, household};
use crate::model::{Data, Date, Money, SnapshotId};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(crate::model::demo::today)
}

fn snap(s: &App, y: i32, m: u32) -> Option<SnapshotId> {
    s.data.snapshot_on(on(y, m, 1)).map(|x| x.id)
}

fn acct(d: &Data, name: &str) -> Option<crate::model::AccountId> {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id)
}

/// Saved vs grew (By account) over Oct 1 – Nov 1, 2026 on `data`.
fn saved(s: &mut App, data: Data) {
    *s = App::scene(data, Route::NetWorth);
    s.networth.tab = Tab::Saved;
    s.networth.saved_view = super::SavedView::ByAccount;
    s.networth.compare.from = snap(s, 2026, 10);
    s.networth.compare.to = snap(s, 2026, 11);
}

fn unlinked_in_october(mut d: Data) -> Data {
    for b in d.bills.iter_mut().filter(|b| b.date >= on(2026, 10, 1) && b.date < on(2026, 11, 1)) {
        b.debt = None;
    }
    d
}

fn cost_scene(s: &mut App, data: Data) {
    *s = App::scene(data, Route::NetWorth);
    if let Some(id) = acct(&s.data, "Brokerage") {
        s.open_account(id);
    }
    s.networth.account_range = crate::ui::plot::Range::All;
    s.networth.cost_view = true;
}

fn edit_cost(s: &mut App, ticker: &str) {
    let id = s.data.holdings.iter().find(|h| h.ticker == ticker).map(|h| h.id);
    if let Some(id) = id {
        let mut tx = rune::Tx::default();
        s.open_edit_holding_cost(id, &mut tx);
    }
}

pub const SCENES: &[Scene] = &[
    ("networth-saved", |s| saved(s, household::with_paid_in(household()))),
    ("networth-saved-empty", |s| saved(s, unlinked_in_october(household()))),
    ("networth-saved-partial", |s| saved(s, household::partly_paid_in(household()))),
    ("networth-saved-entry", |s| {
        saved(s, household::partly_paid_in(household()));
        s.open_saved_amounts();
        if let Some(f) = &mut s.networth.saved {
            for (name, text) in [("Everyday Checking", "-3109.03"), ("High-Yield Savings", "450.00"), ("Visa Signature", "772.16")] {
                let id = acct(&s.data, name);
                if let Some(l) = f.lines.iter_mut().find(|l| Some(l.account) == id) {
                    l.draft.set_text(text);
                }
            }
        }
    }),
    ("networth-saved-linked-bills", |s| {
        saved(s, household::partly_paid_in(household()));
        s.open_saved_amounts();
        if let Some(id) = acct(&s.data, "Mortgage") {
            s.open_saved_payments(id);
        }
    }),
    ("networth-holding-cost", |s| cost_scene(s, household::held_costs())),
    ("networth-holding-cost-edit", |s| {
        cost_scene(s, household::held_costs());
        edit_cost(s, "VTI");
    }),
    ("networth-saved-no-snapshots", |s| {
        let mut d = household();
        d.snapshots.clear();
        saved(s, d);
    }),
    ("networth-saved-one", |s| {
        let mut d = household();
        d.snapshots.truncate(1);
        saved(s, d);
    }),
    // The same snapshot picked in both pickers (Astra round 3, 15).
    ("networth-saved-same", |s| {
        let d = household::with_paid_in(household());
        let nov = crate::model::Date::new(2026, 11, 1).and_then(|on| d.snapshot_on(on)).map(|x| x.id);
        saved(s, d);
        s.networth.compare.from = nov;
        s.networth.compare.to = nov;
    }),
    ("networth-saved-reversed", |s| {
        saved(s, household::with_paid_in(household()));
        std::mem::swap(&mut s.networth.compare.from, &mut s.networth.compare.to);
    }),
    ("networth-saved-disjoint", |s| {
        let mut d = household();
        let ids: Vec<_> = d.accounts.iter().map(|a| a.id).collect();
        if let Some(x) = d.snapshots.iter_mut().find(|x| x.date == on(2026, 10, 1)) {
            x.balances.retain(|b| b.account == ids[0]);
        }
        if let Some(x) = d.snapshots.iter_mut().find(|x| x.date == on(2026, 11, 1)) {
            x.balances.retain(|b| b.account != ids[0]);
        }
        saved(s, d);
    }),
    ("networth-saved-missing", |s| {
        let mut d = household::with_paid_in(household());
        let home = acct(&d, "Subaru Outback");
        if let Some(x) = d.snapshots.iter_mut().find(|x| x.date == on(2026, 11, 1)) {
            x.balances.retain(|b| Some(b.account) != home);
        }
        saved(s, d);
    }),
    ("networth-saved-range", |s| {
        saved(s, household::with_paid_in(household()));
        s.networth.compare.from = snap(s, 2026, 9);
        s.open_saved_amounts();
    }),
    ("networth-saved-archive-credit", |s| {
        let mut d = household::with_paid_in(household());
        if let Some(id) = acct(&d, "Student Loan") {
            for (date, cents) in [(on(2026, 10, 1), 10_000), (on(2026, 11, 1), -2_000)] {
                if let Some(x) = d.snapshots.iter_mut().find(|x| x.date == date)
                    && let Some(b) = x.balances.iter_mut().find(|b| b.account == id)
                {
                    b.amount = Money::from_cents(cents);
                }
            }
            for b in d.bills.iter_mut().filter(|b| b.debt == Some(id) && b.date == on(2026, 10, 15)) {
                b.amount = Money::from_cents(12_000);
            }
            if let Some(a) = d.accounts.iter_mut().find(|a| a.id == id) {
                a.archived = true;
            }
        }
        saved(s, d);
    }),
    ("networth-saved-invalid", |s| {
        saved(s, household::partly_paid_in(household()));
        s.open_saved_amounts();
        let id = acct(&s.data, "Everyday Checking");
        if let Some(f) = &mut s.networth.saved
            && let Some(l) = f.lines.iter_mut().find(|l| Some(l.account) == id)
        {
            l.draft.set_text("1.234");
        }
        s.save_saved_amounts();
    }),
    ("networth-saved-zero", |s| {
        saved(s, household::partly_paid_in(household()));
        s.open_saved_amounts();
        s.zero_saved_blanks();
    }),
    ("networth-saved-snapshot-replace", |s| {
        saved(s, household::with_paid_in(household()));
        s.networth.delete_snapshot = snap(s, 2026, 10);
    }),
    ("networth-saved-boundary", |s| {
        let mut d = household();
        if let (Some(m), Some(housing)) = (acct(&d, "Mortgage"), d.categories.iter().find(|c| c.name == "Housing").map(|c| c.id)) {
            for (date, c) in [(on(2026, 10, 1), 2_500), (on(2026, 11, 1), 1_000)] {
                d.add_bill(crate::model::expenses::BillInput { date, category: housing, amount: Money::from_cents(c), payee: "Cedar Mortgage".into(), note: "Escrow".into(), tags: Vec::new(), debt: Some(m), splits: Vec::new() });
            }
        }
        saved(s, household::with_paid_in(d));
    }),
    ("networth-saved-adjusted", |s| {
        let mut d = household::with_paid_in(household());
        if let (Some(m), Some(e), Some(l)) = (acct(&d, "Mortgage"), d.snapshot_on(on(2026, 10, 1)).map(|x| x.id), d.snapshot_on(on(2026, 11, 1)).map(|x| x.id)) {
            d.set_paid_in(m, e, l, None, Some(Money::from_cents(-10_000)));
        }
        saved(s, d);
    }),
    ("networth-saved-link-existing", |s| {
        let mut d = household::with_paid_in(household());
        if let Some(b) = d.bills.iter_mut().find(|b| b.payee == "Cedar Mortgage" && b.date == on(2026, 10, 5)) {
            b.debt = None;
        }
        saved(s, d);
        if let Some(m) = acct(&s.data, "Mortgage") {
            s.open_link_bill(m, on(2026, 10, 1));
        }
    }),
    ("networth-saved-link-replaces-net", |s| {
        let mut d = household::with_paid_in(household());
        if let (Some(m), Some(e), Some(l)) = (acct(&d, "Mortgage"), d.snapshot_on(on(2026, 10, 1)).map(|x| x.id), d.snapshot_on(on(2026, 11, 1)).map(|x| x.id)) {
            if let Some(b) = d.bills.iter_mut().find(|b| b.payee == "Cedar Mortgage" && b.date == on(2026, 10, 5)) {
                b.debt = None;
            }
            d.set_paid_in(m, e, l, Some(Money::from_cents(264_000)), None);
        }
        saved(s, d);
        // Link a bill chooses the Oct 5 payment: the $2,640 typed for October would be
        // replaced, so the question is asked (Cancel leaves both as they were).
        let bill = s.data.bills.iter().find(|b| b.payee == "Cedar Mortgage" && b.date == on(2026, 10, 5)).map(|b| b.id);
        if let Some(m) = acct(&s.data, "Mortgage") {
            s.open_link_bill_span(m, on(2026, 10, 1), on(2026, 11, 1));
            if let Some(l) = &mut s.cashflow.link { l.chosen = bill; }
            s.link_bill();
        }
    }),
    ("networth-saved-last-link", |s| {
        // A −$100 adjustment on the student loan's October payments, then its one linked
        // bill asked to be deleted: the confirmation says the adjustment goes too.
        let mut d = household::with_paid_in(household());
        let bill = d.bills.iter().find(|b| b.payee == "EdLoan Services" && b.date == on(2026, 10, 15)).map(|b| b.id);
        if let (Some(a), Some(e), Some(l)) = (acct(&d, "Student Loan"), d.snapshot_on(on(2026, 10, 1)).map(|x| x.id), d.snapshot_on(on(2026, 11, 1)).map(|x| x.id)) {
            d.set_paid_in(a, e, l, None, Some(Money::from_cents(-10_000)));
        }
        saved(s, std::mem::take(&mut d));
        s.expenses.delete = bill;
    }),
    ("networth-holding-cost-empty", |s| {
        let mut d = household::held_costs();
        for h in &mut d.holdings {
            h.cost = None;
        }
        cost_scene(s, d);
    }),
    ("networth-holding-cost-zero", |s| {
        let mut d = household::held_costs();
        if let Some(h) = d.holdings.iter_mut().find(|h| h.ticker == "VTI") {
            h.cost = Some(Money::ZERO);
        }
        cost_scene(s, d);
    }),
    ("networth-holding-cost-quantity", |s| {
        cost_scene(s, household::held_costs());
        edit_cost(s, "VTI");
        if let Some(f) = &mut s.networth.holding {
            f.shares.set_text("120");
        }
    }),
    ("networth-holding-cost-invalid", |s| {
        cost_scene(s, household::held_costs());
        edit_cost(s, "VTI");
        if let Some(f) = &mut s.networth.holding {
            f.cost.set_text("-50");
        }
        s.submit_holding();
    }),
    // Astra round 2, 9: the mortgage about to become a cash account: what goes is said.
    ("networth-edit-unlinks", |s| {
        *s = App::scene(household(), Route::NetWorth);
        if let Some(id) = s.data.accounts.iter().find(|a| a.name == "Mortgage").map(|a| a.id) {
            s.open_edit_account(id);
            if let Some(f) = &mut s.networth.edit {
                f.category = crate::model::AccountCategory::Cash;
            }
        }
    }),
];
