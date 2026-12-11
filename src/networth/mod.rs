//! Net worth: accounts, balance updates, snapshots, comparison, history.
//!
//! The page: a header (Add account, Update balances), the three headline figures with their
//! change since the previous snapshot, then a segmented control over three views:
//! - **Accounts**: every active account grouped as assets and liabilities, with subtotals, its
//!   latest balance and change; a row opens "Edit account" (rename, category, archive/delete).
//! - **Compare**: any two snapshots side by side.
//! - **History**: the net-worth chart and the snapshot list (edit, delete).
//!
//! Before the first snapshot the cards and views give way to a prompt to record balances.
//! Arithmetic lives in `model/accounts.rs`; these views only format and lay out.

mod accounts;
mod actions;
mod add_account;
mod cells;
mod compare;
mod edit_account;
mod history;
mod scenes;
mod summary;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod update_tests;
mod update;

use rune::{Cx, El, Tx, row};
use rune_kit::{Button, ButtonVariant, Kit, SegmentedControl, SelectState, TableState};

pub use add_account::AddAccount;
pub use edit_account::EditAccount;
pub use scenes::SCENES;
pub use update::UpdateBalances;

use crate::app::App;
use crate::model::{AccountId, SnapshotId};
use crate::ui::{EmptyState, PageHeader, icons, page};

/// The views under the headline figures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Accounts,
    Compare,
    History,
}

impl Tab {
    const ALL: [Tab; 3] = [Tab::Accounts, Tab::Compare, Tab::History];

    fn label(self) -> &'static str {
        match self {
            Tab::Accounts => "Accounts",
            Tab::Compare => "Compare",
            Tab::History => "History",
        }
    }
}

/// Which two snapshots Compare shows. `None` means the default (the one before the latest, and
/// the latest), and an id that no longer exists falls back to it.
#[derive(Default)]
pub struct ComparePick {
    pub from: Option<SnapshotId>,
    pub to: Option<SnapshotId>,
    pub from_menu: SelectState,
    pub to_menu: SelectState,
}

/// Net worth's transient view state.
pub struct Ui {
    pub tab: Tab,
    /// The "Add account" dialog's form, while it's open.
    pub add: Option<AddAccount>,
    /// The "Edit account" dialog's form, while it's open.
    pub edit: Option<EditAccount>,
    /// An account waiting for "Delete account?" to be confirmed.
    pub delete_account: Option<AccountId>,
    /// The "Update balances" form (new or editing a snapshot), while it's open.
    pub update: Option<UpdateBalances>,
    /// Lists archived accounts under the active ones.
    pub show_archived: bool,
    pub compare: ComparePick,
    /// The snapshot list's selection and cursor.
    pub snapshots: TableState,
    /// A snapshot waiting for "Delete snapshot?" to be confirmed.
    pub delete_snapshot: Option<SnapshotId>,
    /// The history chart also draws assets and liabilities.
    pub breakdown: bool,
    /// The history chart's hovered point.
    pub hover: Option<usize>,
}

impl Default for Ui {
    fn default() -> Ui {
        Ui {
            tab: Tab::default(),
            add: None,
            edit: None,
            delete_account: None,
            update: None,
            show_archived: false,
            compare: ComparePick::default(),
            snapshots: TableState::new(),
            delete_snapshot: None,
            breakdown: false,
            hover: None,
        }
    }
}

pub fn view(s: &App, _cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> El {
    let d = &s.data;
    add_account::dialog(s, k, layer);
    edit_account::dialogs(s, k, layer);
    update::dialog(s, k, layer);
    history::confirm_delete(s, k, layer);
    let header = header(s, k);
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
    if d.snapshots.is_empty() {
        return page(k, "networth", header, [summary::first_snapshot(k), accounts::view(s, k)]);
    }
    let body = match s.networth.tab {
        Tab::Accounts => accounts::view(s, k),
        Tab::Compare => compare::view(s, k, layer),
        Tab::History => history::view(s, k),
    };
    page(k, "networth", header, [summary::totals(s, k), tabs(s, k), body])
}

fn header(s: &App, k: &Kit) -> El {
    let d = &s.data;
    let subtitle = match d.latest_snapshot() {
        Some(snap) => {
            let n = d.snapshots.len();
            format!("As of {} · {n} snapshot{}", snap.date.short(), if n == 1 { "" } else { "s" })
        }
        None => "No balances recorded yet".to_owned(),
    };
    let add = Button::new("Add account")
        .leading(rune::icon(&icons::PLUS, 14.0).color(k.c.icon_base))
        .on_press(|s: &mut App, _: &mut Tx| s.open_add_account())
        .build(k)
        .key("networth/add-account");
    let mut h = PageHeader::new("Net worth").subtitle(subtitle).action(add);
    if d.active_accounts().next().is_some() {
        let update = Button::new("Update balances")
            .variant(ButtonVariant::Contrast)
            .on_press(|s: &mut App, _: &mut Tx| s.open_update_balances(None))
            .build(k)
            .key("networth/update-balances");
        h = h.action(update);
    }
    h.build(k)
}

fn tabs(s: &App, k: &Kit) -> El {
    let labels: Vec<&str> = Tab::ALL.iter().map(|t| t.label()).collect();
    let current = Tab::ALL.iter().position(|t| *t == s.networth.tab);
    let control = SegmentedControl::new(&labels, current)
        .label("View")
        .as_tabs()
        .scrolls(false)
        .fit()
        .on_pick(|s: &mut App, i: usize, _: &mut Tx| {
            if let Some(t) = Tab::ALL.get(i) {
                s.networth.tab = *t;
            }
        })
        .build(k)
        .key("networth/tabs");
    row().w_full().child(control)
}
