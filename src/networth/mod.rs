//! Net worth: accounts, balance updates, snapshots, comparison, history.
//!
//! This is the starter screen and the worked example of the whole path every feature follows:
//! `Ui` state here → `view` builds the page and its dialog → handlers call `App` methods in
//! `actions.rs` → those change the document through `App::edit` → the store saves → the view
//! re-renders. `tests.rs` drives it headlessly. Replace the account list with the real screen.

mod actions;
mod add_account;
#[cfg(test)]
mod tests;

use rune::{Cx, El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Kit};

pub use add_account::AddAccount;

use crate::app::{App, Route, Scene};
use crate::model::{Account, AccountKind, Data, demo};
use crate::ui::{DeltaBadge, EmptyState, MoneyText, PageHeader, StatCard, icons, page, section};

/// Net worth's transient view state.
#[derive(Default)]
pub struct Ui {
    /// The "Add account" dialog's form, while it's open.
    pub add: Option<AddAccount>,
}

/// Headless scenes for this screen (`--scene <name>`).
pub const SCENES: &[Scene] = &[
    ("networth", |s| *s = App::scene(demo::data(), Route::NetWorth)),
    ("networth-empty", |s| *s = App::scene(Data::new_file(), Route::NetWorth)),
    ("networth-add", |s| {
        *s = App::scene(demo::data(), Route::NetWorth);
        s.open_add_account();
    }),
    ("networth-add-invalid", |s| {
        *s = App::scene(demo::data(), Route::NetWorth);
        s.open_add_account();
        if let Some(add) = &mut s.networth.add {
            add.balance.edit = rune::TextEdit::new("12,34.567");
        }
        s.submit_add_account();
    }),
];

pub fn view(s: &App, _cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> El {
    let d = &s.data;
    add_account::dialog(s, k, layer);
    let subtitle = match d.latest_snapshot() {
        Some(snap) => format!("As of {}", snap.date.short()),
        None => "No balances recorded yet".to_owned(),
    };
    let add = Button::new("Add account")
        .variant(ButtonVariant::Contrast)
        .leading(rune::icon(&icons::PLUS, 14.0))
        .on_press(|s: &mut App, _: &mut Tx| s.open_add_account())
        .build(k)
        .key("networth/add-account");
    let header = PageHeader::new("Net worth").subtitle(subtitle).action(add).build(k);
    if d.accounts.is_empty() {
        let empty = EmptyState::new(
            "No accounts yet",
            "Add your bank accounts, investments, property and debts. Then record their balances to \
             see your net worth and how it changes.",
        )
        .icon(&icons::NET_WORTH)
        .action("networth/empty-add", "Add account", |s: &mut App, _: &mut Tx| s.open_add_account())
        .build(k);
        return page(k, "networth", header, [empty]);
    }
    page(k, "networth", header, [totals(s, k), accounts(s, k)])
}

/// Assets, liabilities and net worth from the latest snapshot, with the change since the one
/// before.
fn totals(s: &App, k: &Kit) -> El {
    let d = &s.data;
    let sym = d.symbol();
    let now = d.current_totals();
    let before = d.previous_snapshot().map(|p| p.totals(&d.accounts));
    let card = |label: &str, value, old: Option<_>, down_is_good: bool| {
        let mut c = StatCard::new(label, value, sym);
        if let Some(old) = old {
            let mut badge = DeltaBadge::new(value - old, old.change_ratio(value), sym);
            if down_is_good {
                badge = badge.good_when_down();
            }
            c = c.delta(badge).caption(d.previous_snapshot().map(|p| format!("since {}", p.date.short())).unwrap_or_default());
        }
        c.build(k).grow(1.0).shrink().w(0.0)
    };
    row()
        .key("networth/totals")
        .w_full()
        .gap(16.0)
        .child(card("Net worth", now.net_worth, before.map(|b| b.net_worth), false))
        .child(card("Assets", now.assets, before.map(|b| b.assets), false))
        .child(card("Liabilities", now.liabilities, before.map(|b| b.liabilities), true))
}

/// Active accounts grouped as assets then liabilities, with their latest balances.
fn accounts(s: &App, k: &Kit) -> El {
    let d = &s.data;
    let group = |kind: AccountKind, title: &str| {
        let rows: Vec<El> = d.active_accounts().filter(|a| a.kind() == kind).map(|a| account_row(s, k, a)).collect();
        if rows.is_empty() {
            return None;
        }
        Some(
            col()
                .w_full()
                .child(text(title.to_owned()).font(k.ty.small_medium).color(k.c.text_muted).pb(4.0))
                .children(rows),
        )
    };
    let body = col()
        .w_full()
        .gap(16.0)
        .children(group(AccountKind::Asset, "ASSETS"))
        .children(group(AccountKind::Liability, "LIABILITIES"));
    section(k, "networth/accounts", "Accounts", None, body)
}

fn account_row(s: &App, k: &Kit, a: &Account) -> El {
    let balance = match s.data.latest_balance(a.id) {
        Some(m) => MoneyText::new(m, s.symbol()).build(k),
        None => text("No balance yet").font(k.ty.ui).color(k.c.text_faint).align(rune::Align::End),
    };
    row()
        .key(format!("networth/account-{}", a.id))
        .w_full()
        .h(36.0)
        .gap(12.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(text(a.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0).shrink().truncate())
        .child(text(a.category.label()).font(k.ty.ui).color(k.c.text_muted).w(140.0).single_line())
        .child(col().w(160.0).child(balance.w_full()))
}
