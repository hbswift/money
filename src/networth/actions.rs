//! Net worth's changes to the app: `impl App` methods the view's handlers call. Every change
//! to saved data goes through `self.edit(..)`.

use super::AddAccount;
use crate::app::App;
use crate::model::AccountId;

impl App {
    /// Opens the "Add account" dialog with an empty form.
    pub fn open_add_account(&mut self) {
        self.networth.add = Some(AddAccount::default());
    }

    pub fn cancel_add_account(&mut self) {
        self.networth.add = None;
    }

    /// Validates the form; if it's good, adds the account (and its balance today, if given)
    /// and closes the dialog. Otherwise leaves it open with the errors shown. Returns the new
    /// account's id.
    pub fn submit_add_account(&mut self) -> Option<AccountId> {
        let symbol = self.symbol().to_owned();
        let taken: Vec<String> = self.data.active_accounts().map(|a| a.name.to_lowercase()).collect();
        let form = self.networth.add.as_mut()?;
        let name = form.name.require("Enter a name for the account.");
        if let Some(n) = &name
            && taken.contains(&n.to_lowercase())
        {
            form.name.error = Some(format!("You already have an account named “{n}”."));
        }
        let balance = if form.balance.edit.text.trim().is_empty() {
            form.balance.error = None;
            Some(None)
        } else {
            form.balance.validate(&symbol, false).map(Some)
        };
        let (Some(name), Some(balance)) = (name, balance) else { return None };
        if form.name.error.is_some() {
            return None;
        }
        let category = form.category;
        let today = self.today;
        let id = self.edit(|d| {
            let id = d.add_account(&name, category);
            if let Some(amount) = balance {
                d.record_balance(today, id, amount);
            }
            id
        });
        self.networth.add = None;
        Some(id)
    }
}
