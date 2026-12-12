//! The two lists under the tiles: the accounts that moved most since the previous snapshot,
//! and the latest bills. Each heading has a link to the screen with the rest.
//!
//! Keys: `overview/changes` (link `overview/all-accounts`, rows `overview/change-{id}`),
//! `overview/bills` (link `overview/all-bills`, rows `overview/bill-{id}`).

use rune::{El, TextStyle, Tx, icon, row, text};
use rune_kit::{Kit, SegmentedControl};

use crate::app::{App, Route};
use crate::model::Date;
use crate::ui::theme::{CARD_LABEL, tabular};
use crate::ui::{MoneyText, card, icons};

const ROWS: usize = 5;

pub fn view(s: &App, k: &Kit) -> Option<El> {
    let changes = changes(s, k);
    let bills = bills(s, k);
    if changes.is_none() && bills.is_none() {
        return None;
    }
    let mut r = row().key("overview/lists").w_full().gap(14.0).items_stretch();
    for block in [changes, bills].into_iter().flatten() {
        r = r.child(block.grow(1.0).w(0.0));
    }
    Some(r)
}

/// A list card's heading: its title and a link to the screen with the rest.
fn head(k: &Kit, title: String, link: &str, key: &str, route: Route) -> El {
    let go = row()
        .key(key.to_owned())
        .gap(4.0)
        .items_center()
        .role("link")
        .label(link.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(rune::Cursor::Pointer)
        .on_press(move |s: &mut App, _: &mut Tx| {
            // "All accounts" and "All bills" mean those lists, whichever tab was left showing.
            match route {
                Route::NetWorth => s.networth.tab = crate::networth::Tab::Accounts,
                Route::Expenses => s.expenses.grid_tab = false,
                _ => {}
            }
            s.navigate(route);
        })
        .child(text(link.to_owned()).font(k.ty.ui).color(k.c.text_muted).a11y_hidden())
        .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.text_muted));
    row()
        .w_full()
        .px(20.0)
        .py(9.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(text(title).font(TextStyle { size: 15.0, line_height: 20.0, ..CARD_LABEL }).color(k.c.text_base).role("heading").grow(1.0).shrink().min_w(0.0).single_line().truncate())
        .child(k.focus_ring(go, 2.0, 2.0))
}

/// A row: a name with a muted second part, then cells at the end.
fn line(k: &Kit, key: String, lead: Option<El>, name: &str, kind: &str, cells: Vec<El>, last: bool) -> El {
    let mut who = row().grow(1.0).w(0.0).min_w(0.0).gap(4.0).items_center();
    if let Some(l) = lead {
        who = who.child(l);
    }
    who = who.child(text(name.to_owned()).font(k.ty.ui).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0));
    if !kind.is_empty() {
        who = who.child(text(format!("\u{b7} {kind}")).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().shrink_by(4.0).min_w(0.0));
    }
    let mut r = row().key(key).w_full().px(20.0).h(32.0).gap(14.0).items_center().child(who).children(cells);
    if !last {
        r = r.border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak);
    }
    r
}

fn changes(s: &App, k: &Kit) -> Option<El> {
    let d = &s.data;
    let rows = d.biggest_changes(ROWS);
    let prev = d.previous_snapshot()?.date;
    if rows.is_empty() {
        return None;
    }
    let sym = s.symbol();
    let amounts = |to: crate::model::Money, change: crate::model::Money, liability: bool| {
        let mut change = MoneyText::new(change, sym).change().compact_if_huge().style(tabular(k.ty.ui));
        if liability {
            change = change.good_when_down();
        }
        let balance = MoneyText::new(to, sym).compact_if_huge().style(tabular(k.ty.ui));
        vec![if liability { balance.owed() } else { balance }.build(k).w(96.0), change.build(k).w(88.0)]
    };
    let by_place = d.uses_places() && s.overview.changes_by_place;
    let lines: Vec<El> = if by_place {
        // A place's assets and its debts are separate lines; the debt one says "owed" and
        // follows the debt rule (a drop is good).
        let places = d.biggest_place_changes(ROWS);
        let n = places.len();
        let line_of = |(i, p): (usize, &crate::model::places::PlaceChange)| {
            let half = if p.liability { "liabilities" } else { "assets" };
            let key = format!("overview/place-change-{half}-{}", p.place.as_deref().map(crate::model::places::place_key).unwrap_or_default());
            let kind = if p.liability { "owed" } else { "" };
            // Only the change: a place's name and "owed" need the room the balance would take.
            let change = amounts(p.to, p.change(), p.liability).pop().into_iter().collect();
            line(k, key, None, p.place.as_deref().unwrap_or("No place"), kind, change, i + 1 == n)
        };
        places.iter().enumerate().map(line_of).collect()
    } else {
        let n = rows.len();
        let line_of = |(i, r): (usize, &crate::model::accounts::CompareRow)| {
            let cells = amounts(r.to.unwrap_or_default(), r.change(), r.is_liability());
            line(k, format!("overview/change-{}", r.account), None, &r.name, r.category.label(), cells, i + 1 == n)
        };
        rows.iter().enumerate().map(line_of).collect()
    };
    let title = format!("Biggest changes since {}", day(prev, d.latest_snapshot()?.date));
    let mut c = card(k).key("overview/changes").min_w(0.0).child(head(k, title, "All accounts", "overview/all-accounts", Route::NetWorth));
    if d.uses_places() {
        let pick = SegmentedControl::new(&["By account", "By place"], Some(usize::from(by_place)))
            .label("Biggest changes")
            .fit()
            .on_pick(|s: &mut App, i: usize, _: &mut Tx| s.overview.changes_by_place = i == 1)
            .build(k)
            .key("overview/changes-by");
        c = c.child(row().w_full().px(20.0).pt(8.0).pb(4.0).child(pick));
    }
    Some(c.children(lines))
}

fn bills(s: &App, k: &Kit) -> Option<El> {
    let d = &s.data;
    let latest = d.latest_bills(ROWS);
    if latest.is_empty() {
        return None;
    }
    let sym = s.symbol();
    let n = latest.len();
    // A bill from another year shows its year too, and needs the room.
    let date_w = if latest.iter().any(|b| b.date.year() != s.today.year()) { 92.0 } else { 52.0 };
    let lines = latest.iter().enumerate().map(|(i, b)| {
        let category = d.category(b.category).map(|c| c.name.as_str()).unwrap_or("");
        let (name, kind) = if b.payee.trim().is_empty() { (category, "") } else { (b.payee.as_str(), category) };
        let date = text(day(b.date, s.today)).font(k.ty.ui).color(k.c.text_muted).single_line().w(date_w).mr(8.0);
        let cells = vec![MoneyText::new(b.amount, sym).compact_if_huge().style(tabular(k.ty.ui)).build(k).w(90.0)];
        line(k, format!("overview/bill-{}", b.id), Some(date), name, kind, cells, i + 1 == n)
    });
    Some(card(k).key("overview/bills").min_w(0.0).child(head(k, "Latest bills".into(), "All bills", "overview/all-bills", Route::Expenses)).children(lines))
}

/// `Nov 18`, or `Nov 18, 2025` when not in `now`'s year.
fn day(d: Date, now: Date) -> String {
    if d.year() == now.year() { format!("{} {}", d.month_short(), d.day()) } else { d.short() }
}
