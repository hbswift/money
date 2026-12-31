//! Headless scenes for Net worth › Saved vs grew › Breakdown (issue #28).

use super::{SavedView, Tab};
use crate::app::{App, Route, Scene};
use crate::model::household::{self, household};
use crate::model::saved_change::ChangePartKind;
use crate::model::{Data, Date, Money, SnapshotId, demo};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(demo::today)
}

fn snap(s: &App, y: i32, m: u32) -> Option<SnapshotId> {
    s.data.snapshot_on(on(y, m, 1)).map(|x| x.id)
}

fn breakdown(s: &mut App, data: Data) {
    *s = App::scene(data, Route::NetWorth);
    s.networth.tab = Tab::Saved;
    s.networth.saved_view = SavedView::Breakdown;
    s.networth.compare.from = snap(s, 2026, 10);
    s.networth.compare.to = snap(s, 2026, 11);
}

fn unlinked_in_october(mut d: Data) -> Data {
    for b in d.bills.iter_mut().filter(|b| b.date >= on(2026, 10, 1) && b.date < on(2026, 11, 1)) {
        b.debt = None;
    }
    d
}

pub const SCENES: &[Scene] = &[
    ("networth-change", |s| {
        breakdown(s, household::with_paid_in(household()));
    }),
    ("networth-change-open", |s| {
        breakdown(s, household::with_paid_in(household()));
        s.networth.change_open.insert(ChangePartKind::DebtPayments);
        s.networth.change_open.insert(ChangePartKind::Growth);
    }),
    ("networth-change-deposits", |s| {
        breakdown(s, household::with_paid_in(household()));
        s.networth.change_open.insert(ChangePartKind::Deposits);
    }),
    ("networth-change-partial", |s| {
        breakdown(s, household::partly_paid_in(household()));
        s.networth.change_open.insert(ChangePartKind::Unexplained);
    }),
    ("networth-change-empty", |s| {
        breakdown(s, unlinked_in_october(household()));
    }),
    ("networth-change-missing-balance", |s| {
        let mut d = household::with_paid_in(household());
        let car = d.accounts.iter().find(|a| a.name == "Subaru Outback").map(|a| a.id);
        if let Some(x) = d.snapshots.iter_mut().find(|x| x.date == on(2026, 11, 1)) {
            x.balances.retain(|b| Some(b.account) != car);
        }
        breakdown(s, d);
        s.networth.change_open.insert(ChangePartKind::Unexplained);
    }),
    ("networth-change-one", |s| {
        let mut d = household();
        d.snapshots.truncate(1);
        *s = App::scene(d, Route::NetWorth);
        s.networth.tab = Tab::Saved;
        s.networth.saved_view = SavedView::Breakdown;
    }),
    ("networth-change-same", |s| {
        let d = household::with_paid_in(household());
        let nov = d.snapshot_on(on(2026, 11, 1)).map(|x| x.id);
        breakdown(s, d);
        s.networth.compare.from = nov;
        s.networth.compare.to = nov;
    }),
    ("networth-change-long", |s| {
        let mut d = demo::extreme();
        let len = d.snapshots.len();
        if len >= 2 {
            let (e, l) = (d.snapshots[len - 2].id, d.snapshots[len - 1].id);
            let ids: Vec<_> = d.accounts.iter().take(4).map(|a| a.id).collect();
            for (i, id) in ids.into_iter().enumerate() {
                d.set_paid_in(id, e, l, Some(Money::from_cents(if i == 0 { 0 } else { 250_000 })), None);
            }
            *s = App::scene(d, Route::NetWorth);
            s.networth.tab = Tab::Saved;
            s.networth.saved_view = SavedView::Breakdown;
            s.networth.compare.from = Some(e);
            s.networth.compare.to = Some(l);
            s.networth.change_open.insert(ChangePartKind::Deposits);
            s.networth.change_open.insert(ChangePartKind::Unexplained);
        }
    }),
    ("networth-change-newer", |s| {
        let mut d = household::partly_paid_in(household());
        d.level = crate::model::LEVEL + 1;
        breakdown(s, d);
        s.networth.change_open.insert(ChangePartKind::DebtPayments);
        s.networth.change_open.insert(ChangePartKind::Unexplained);
    }),
];
