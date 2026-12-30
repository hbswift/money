//! An account's recent balances, for the trend line beside it on Net worth.

use super::{AccountId, Data, Date, Money};

impl Data {
    /// The account's balance at each snapshot from `months` months before `until` up to
    /// `until`, oldest first; snapshots that don't record it are left out.
    pub fn balance_trend(&self, id: AccountId, until: Date, months: i32) -> Vec<Money> {
        let from = until.add_months(-months);
        let start = self.snapshots.partition_point(|s| s.date < from);
        self.snapshots[start..].iter().take_while(|s| s.date <= until).filter_map(|s| s.balance(id)).collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::model::demo;

    #[test]
    fn a_trend_covers_the_year_up_to_the_date() {
        let d = demo::data();
        let a = d.accounts[0].id;
        let last = d.latest_snapshot().map(|s| s.date).unwrap_or_else(demo::today);
        let t = d.balance_trend(a, last, 12);
        assert_eq!(t.len(), 13, "monthly snapshots, both ends included");
        assert_eq!(t.last().copied(), d.latest_balance(a));
        assert!(d.balance_trend(a, last.add_months(-60), 12).is_empty(), "before the first snapshot");
    }
}
