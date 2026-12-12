//! Places: where accounts are held ("Fidelity", "Cascade Bank"). A place is only a name on an
//! account; there is no list of places to manage. Accounts are grouped by it inside Assets and
//! inside Liabilities (never across: a bank holding savings and a mortgage shows in both
//! halves and is not netted), in the order each place first appears among the accounts, with
//! the accounts that name no place last. Names are compared ignoring case and outer space.

use super::{Account, AccountId, AccountKind, Data, Money, Snapshot};

/// The longest a place's name may be.
pub const MAX_PLACE_LEN: usize = 40;

/// What groups are compared by: a place's name trimmed and lowercased; empty for no place.
pub fn place_key(name: &str) -> String {
    name.trim().to_lowercase()
}

impl Account {
    /// Where the account is held, if it says.
    pub fn place(&self) -> Option<&str> {
        let p = self.place.trim();
        (!p.is_empty()).then_some(p)
    }
}

/// Accounts held at one place (or at none), in one half of the balance sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceGroup<'a> {
    /// The place's name as first spelled; `None` for the accounts without one.
    pub place: Option<&'a str>,
    pub accounts: Vec<&'a Account>,
}

impl PlaceGroup<'_> {
    /// [`place_key`] of this group's place (empty for none).
    pub fn key(&self) -> String {
        self.place.map(place_key).unwrap_or_default()
    }

    /// The heading shown for the group.
    pub fn title(&self) -> &str {
        self.place.unwrap_or("No place")
    }

    /// The sum of the group's balances in `snapshot`; `None` when it records none of them.
    pub fn subtotal(&self, snapshot: &Snapshot) -> Option<Money> {
        let mut amounts = self.accounts.iter().filter_map(|a| snapshot.balance(a.id)).peekable();
        amounts.peek()?;
        Some(amounts.sum())
    }
}

/// Groups `accounts` by place, in order of first appearance, those without a place last. The
/// accounts keep their order inside a group.
pub fn group_by_place<'a>(accounts: impl IntoIterator<Item = &'a Account>) -> Vec<PlaceGroup<'a>> {
    let mut groups: Vec<PlaceGroup<'a>> = Vec::new();
    let mut none = PlaceGroup { place: None, accounts: Vec::new() };
    for a in accounts {
        match a.place() {
            None => none.accounts.push(a),
            Some(p) => {
                let key = place_key(p);
                match groups.iter_mut().find(|g| g.key() == key) {
                    Some(g) => g.accounts.push(a),
                    None => groups.push(PlaceGroup { place: Some(p), accounts: vec![a] }),
                }
            }
        }
    }
    if !none.accounts.is_empty() {
        groups.push(none);
    }
    groups
}

/// A place's balances in two snapshots, for one half of the balance sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceChange {
    pub place: Option<String>,
    pub liability: bool,
    pub from: Money,
    pub to: Money,
}

impl PlaceChange {
    pub fn change(&self) -> Money {
        self.to - self.from
    }
}

impl Data {
    /// Whether any account that isn't archived names a place: only then are lists grouped.
    pub fn uses_places(&self) -> bool {
        self.active_accounts().any(|a| a.place().is_some())
    }

    /// Every place in use by an active account, as first spelled, with how many active accounts
    /// it holds, in order of first appearance: what "Held at" suggests.
    pub fn places(&self) -> Vec<(String, usize)> {
        group_by_place(self.active_accounts()).into_iter().filter_map(|g| Some((g.place?.to_owned(), g.accounts.len()))).collect()
    }

    /// The spelling to store for a place typed for account `id`: another account's spelling when
    /// the two differ only by case or outer space (so "fidelity" joins "Fidelity"), else the
    /// text trimmed.
    pub fn place_spelling(&self, id: AccountId, typed: &str) -> String {
        let key = place_key(typed);
        let others = self.accounts.iter().filter(|a| a.id != id).filter_map(Account::place);
        others.into_iter().find(|p| place_key(p) == key).unwrap_or(typed.trim()).to_owned()
    }

    /// Sets where an account is held (empty: nowhere), in the spelling already in use.
    pub fn set_place(&mut self, id: AccountId, place: &str) {
        let place = self.place_spelling(id, place);
        if let Some(a) = self.accounts.iter_mut().find(|a| a.id == id) {
            a.place = place;
        }
    }

    /// The places that moved most between the previous snapshot and the latest, at most `n`,
    /// unchanged ones left out. Assets and debts at one place are separate lines. Like
    /// [`Data::biggest_changes`], an account left blank in the latest snapshot is left out.
    pub fn biggest_place_changes(&self, n: usize) -> Vec<PlaceChange> {
        let (Some(prev), Some(latest)) = (self.previous_snapshot(), self.latest_snapshot()) else { return Vec::new() };
        let mut out = Vec::new();
        for kind in [AccountKind::Asset, AccountKind::Liability] {
            let recorded = self.accounts.iter().filter(|a| a.kind() == kind && latest.balance(a.id).is_some());
            for g in group_by_place(recorded) {
                let from: Money = g.accounts.iter().filter_map(|a| prev.balance(a.id)).sum();
                let to = g.subtotal(latest).unwrap_or_default();
                if from != to {
                    out.push(PlaceChange { place: g.place.map(str::to_owned), liability: kind == AccountKind::Liability, from, to });
                }
            }
        }
        out.sort_by_key(|c| std::cmp::Reverse(c.change().abs()));
        out.truncate(n);
        out
    }
}

#[cfg(test)]
#[path = "places_tests.rs"]
mod tests;
