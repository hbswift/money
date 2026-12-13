//! The two lists under the tiles: the accounts that moved most since the previous snapshot,
//! and the latest bills. Each heading has a link to the screen with the rest.
//!
//! Keys: `overview/changes` (link `overview/all-accounts`, rows `overview/change-{id}`),
//! `overview/bills` (link `overview/all-bills`, rows `overview/bill-{id}`).

use rune::{Align, El, Tx, col, icon, row, text};
use rune_kit::{Kit, SegmentedControl};

use crate::app::{App, Route};
use crate::model::{AccountCategory, Date, Money};
use crate::ui::{MoneyText, badges, icons, theme};

pub(super) const ROWS: usize = 4;

pub fn view(s: &App, k: &Kit, width: f32) -> Option<El> {
    let changes = changes(s, k);
    let bills = bills(s, k);
    if changes.is_none() && bills.is_none() {
        return None;
    }
    let stacked = width < 755.0;
    let mut r = if stacked { col().gap(20.0) } else { row().gap(37.0).items_start() };
    r = r.key("overview/lists").w_full().pt(4.0);
    for (block, weight) in [(changes, 1.055), (bills, 1.0)] {
        if let Some(block) = block {
            r = r.child(if stacked { block.w_full() } else { block.grow(weight).w(0.0) });
        }
    }
    Some(r)
}

/// A list heading: its title and a link to the screen with the rest.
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
        .child(text(link.to_owned()).font(k.ty.ui).color(k.c.text_accent).a11y_hidden())
        .child(icon(&icons::CHEVRON_RIGHT, 13.0).color(k.c.text_accent));
    let (main, since) = title.split_once(" since ").map_or((title.as_str(), None), |(a, b)| (a, Some(b)));
    row().w_full().gap(8.0).h(35.0).pb(6.0).items_center().label(title.clone())
        .child(text(main.to_owned()).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").single_line())
        .children(since.map(|d| text(format!("since {d}")).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().shrink().min_w(0.0)))
        .child(rune::el().grow(1.0))
        .child(k.focus_ring(go, 2.0, 2.0))
}

fn line(k: &Kit, key: String, mark: badges::Mark, name: &str, kind: &str, cells: Vec<El>, last: bool) -> El {
    let mut who = col().grow(1.0).w(0.0).min_w(0.0).gap(1.0)
        .child(text(name.to_owned()).font(theme::CARD_LABEL).color(k.c.text_base).single_line().truncate());
    if !kind.is_empty() {
        who = who.child(text(kind.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line().truncate());
    }
    let mut content = row().grow(1.0).min_w(0.0).h_full().gap(10.0).items_center().child(who).children(cells);
    if !last { content = content.border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak); }
    row().key(key).w_full().h(53.0).gap(11.0).items_center().child(mark.disc(32.0)).child(content)
}

fn movement(k: &Kit, sym: &str, to: Money, change: Money, debt: bool) -> El {
    // This column is the effect on net worth. The underlying balance
    // (including any credit) stays available under the pointer.
    let effect = if debt { -change } else { change };
    let balance = if debt { crate::ui::owed_words(to, sym) } else { to.format(sym) };
    let hint = format!("Balance {balance}. Change to net worth {}", effect.format_signed(sym));
    MoneyText::new(effect, sym).change().compact_if_huge().style(theme::CARD_LABEL)
        .build(k).help(hint.clone()).description(hint)
}

fn changes(s: &App, k: &Kit) -> Option<El> {
    let d = &s.data;
    let rows = d.biggest_changes(ROWS);
    let prev = d.previous_snapshot()?.date;
    if rows.is_empty() {
        return None;
    }
    let sym = s.symbol();
    let by_place = d.uses_places() && s.overview.changes_by_place;
    let lines: Vec<El> = if by_place {
        // A place's assets and its debts are separate lines; the debt one says "owed" and
        // follows the debt rule (a drop is good).
        let places = d.biggest_place_changes(ROWS);
        let n = places.len();
        let line_of = |(i, p): (usize, &crate::model::places::PlaceChange)| {
            let half = if p.liability { "liabilities" } else { "assets" };
            let key = format!("overview/place-change-{half}-{}", p.place.as_deref().map(crate::model::places::place_key).unwrap_or_default());
            let name = p.place.as_deref().unwrap_or("No place");
            let category = if p.liability { AccountCategory::OtherLiability } else { AccountCategory::OtherAsset };
            let amount = movement(k, sym, p.to, p.change(), p.liability);
            let kind = if p.liability { "Amount owed" } else { "Assets" };
            line(k, key, badges::account(k, category, name), name, kind, vec![amount], i + 1 == n)
        };
        places.iter().enumerate().map(line_of).collect()
    } else {
        let n = rows.len();
        let line_of = |(i, r): (usize, &crate::model::accounts::CompareRow)| {
            let to = r.to.unwrap_or_default();
            let amount = movement(k, sym, to, r.change(), r.is_liability());
            let mark = badges::account(k, r.category, &r.name);
            let kind = if r.is_liability() && to.is_negative() {
                crate::ui::owed_words(to, sym)
            } else if r.category == AccountCategory::CreditCard && r.change().is_negative() {
                "Lower card balance".into()
            } else if r.is_liability() {
                format!("{} owed", if r.change().is_negative() { "Less" } else { "More" })
            } else { r.category.label().into() };
            line(k, format!("overview/change-{}", r.account), mark, &r.name, &kind, vec![amount], i + 1 == n)
        };
        rows.iter().enumerate().map(line_of).collect()
    };
    let title = format!("Biggest changes since {}", day(prev, d.latest_snapshot()?.date));
    let mut c = col().key("overview/changes").min_w(0.0).child(head(k, title, "All accounts", "overview/all-accounts", Route::NetWorth));
    if d.uses_places() {
        let pick = SegmentedControl::new(&["By account", "By place"], Some(usize::from(by_place)))
            .label("Biggest changes")
            .fit()
            .on_pick(|s: &mut App, i: usize, _: &mut Tx| s.overview.changes_by_place = i == 1)
            .build(&theme::segments(k))
            .key("overview/changes-by");
        c = c.child(row().w_full().pb(6.0).child(pick));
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
        let mark = badges::bill(k, category, &b.payee);
        let date = text(day(b.date, s.today)).font(k.ty.small).color(k.c.text_muted).single_line().align(Align::End).w(date_w);
        let amount = MoneyText::new(b.amount, sym).compact_if_huge().style(theme::CARD_LABEL).build(k).min_w(84.0);
        line(k, format!("overview/bill-{}", b.id), mark, name, kind, vec![date, amount], i + 1 == n)
    });
    Some(col().key("overview/bills").min_w(0.0).child(head(k, "Latest bills".into(), "All bills", "overview/all-bills", Route::Expenses)).children(lines))
}

/// `Nov 18`, or `Nov 18, 2025` when not in `now`'s year.
fn day(d: Date, now: Date) -> String {
    if d.year() == now.year() { format!("{} {}", d.month_short(), d.day()) } else { d.short() }
}
