use super::*;

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap_or_else(|| panic!("{y}-{m}-{day}"))
}

fn units(n: i64) -> Money {
    Money::from_units(n)
}

#[test]
fn new_file_has_default_categories_and_scenarios() {
    let data = Data::new_file();
    assert!(data.accounts.is_empty() && data.snapshots.is_empty() && data.bills.is_empty());
    let utilities: Vec<&str> = data.categories.iter().filter(|c| c.utility).map(|c| c.name.as_str()).collect();
    assert_eq!(utilities, ["Electricity", "Gas", "Water", "Internet", "Phone", "Trash"]);
    let others: Vec<&str> = data.categories.iter().filter(|c| !c.utility).map(|c| c.name.as_str()).collect();
    assert_eq!(others, ["Housing", "Insurance", "Groceries", "Transport", "Subscriptions", "Health", "Other"]);
    let names: Vec<&str> = data.scenarios.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Conservative", "Expected", "Optimistic"]);
    assert_eq!(data.symbol(), "$");
    assert_eq!(data.version, VERSION);
}

#[test]
fn snapshot_totals_and_latest() {
    let mut data = Data::new_file();
    let cash = data.add_account("  Checking ", AccountCategory::Cash);
    let home = data.add_account("Home", AccountCategory::Property);
    let mortgage = data.add_account("Mortgage", AccountCategory::Mortgage);
    assert_eq!(data.account(cash).map(|a| a.name.as_str()), Some("Checking"), "names are trimmed");
    assert_eq!(data.current_totals(), Totals::default());

    let bal = |a, n| Balance { account: a, amount: units(n), by: Default::default() };
    data.upsert_snapshot(d(2026, 2, 1), "", vec![bal(cash, 1_000), bal(home, 300_000), bal(mortgage, 250_000)]);
    data.upsert_snapshot(d(2026, 1, 1), "first", vec![bal(cash, 500), bal(home, 300_000), bal(mortgage, 251_000)]);
    assert_eq!(data.snapshots.iter().map(|s| s.date).collect::<Vec<_>>(), [d(2026, 1, 1), d(2026, 2, 1)]);

    let t = data.current_totals();
    assert_eq!(t, Totals { assets: units(301_000), liabilities: units(250_000), net_worth: units(51_000) });
    assert_eq!(data.previous_snapshot().map(|s| s.note.as_str()), Some("first"));
    assert_eq!(data.latest_balance(cash), Some(units(1_000)));

    // Saving again on the same date replaces that snapshot, keeping its id.
    let id = data.latest_snapshot().map(|s| s.id);
    let again = data.upsert_snapshot(d(2026, 2, 1), "fixed", vec![bal(cash, 2_000), bal(mortgage, 260_000)]);
    assert_eq!(Some(again), id);
    assert_eq!(data.snapshots.len(), 2);
    let t = data.current_totals();
    assert_eq!(t.net_worth, units(-258_000), "net worth can be negative");
    // A balance for an account the document doesn't know is ignored.
    let stray = Balance { account: AccountId(9_999), amount: units(5), by: Default::default() };
    let s = Snapshot { id: SnapshotId(1), date: d(2026, 3, 1), note: String::new(), balances: vec![stray] };
    assert_eq!(s.totals(&data.accounts), Totals::default());
}

#[test]
fn deleting_an_account_with_history_archives_it() {
    let mut data = Data::new_file();
    let kept = data.add_account("Old", AccountCategory::Cash);
    let gone = data.add_account("Never used", AccountCategory::Loan);
    data.upsert_snapshot(d(2026, 1, 1), "", vec![Balance { account: kept, amount: units(10), by: Default::default() }]);
    assert!(data.delete_account(kept));
    assert!(data.account(kept).is_some_and(|a| a.archived));
    assert_eq!(data.active_accounts().count(), 1);
    assert!(!data.delete_account(gone));
    assert!(data.account(gone).is_none());
    assert_eq!(data.current_totals().assets, units(10), "archived accounts still count in their snapshots");
}

#[test]
fn ids_are_unique_and_normalize_repairs_hand_edits() {
    let mut data = Data::new_file();
    let a = data.add_account("A", AccountCategory::Cash);
    let b = data.add_account("B", AccountCategory::Cash);
    assert_ne!(a, b);
    assert!(data.categories.iter().all(|c| c.id.0 != a.0 && c.id.0 != b.0));

    // A hand-edited file: snapshots out of order, a duplicate date, a stale next_id.
    let snap = |id, day, n| Snapshot {
        id: SnapshotId(id),
        date: d(2026, 1, day),
        note: String::new(),
        balances: vec![Balance { account: a, amount: units(n), by: Default::default() }],
    };
    data.snapshots = vec![snap(500, 9, 1), snap(501, 2, 2), snap(502, 9, 3)];
    data.next_id = 3;
    data.normalize();
    assert_eq!(data.snapshots.len(), 2);
    assert_eq!(data.snapshots[0].date, d(2026, 1, 2));
    assert_eq!(data.snapshots[1].balance(a), Some(units(3)), "the later duplicate wins");
    assert_eq!(data.next_id, 503);
    assert_eq!(data.new_id(), 503);
}

#[test]
fn scenario_assumptions_fall_back_to_the_preset() {
    let mut data = Data::new_file();
    let fund = data.add_account("Index fund", AccountCategory::Investment);
    let account = data.account(fund).cloned().unwrap_or_else(|| panic!("added"));
    let expected = data.scenarios.iter().find(|s| s.preset == Some(ScenarioPreset::Expected));
    let x = expected.map(|s| s.assumption(&account)).unwrap_or_default();
    assert_eq!((x.annual_rate_bp, x.monthly), (600, Money::ZERO));
    assert!((x.annual_rate() - 0.06).abs() < 1e-12);

    let custom = Scenario { id: ScenarioId(77), name: "Mine".into(), preset: None, assumptions: vec![] };
    assert_eq!(custom.assumption(&account).annual_rate_bp, 0);
    let set = Assumption { account: fund, annual_rate_bp: -250, monthly: units(100) };
    let custom = Scenario { assumptions: vec![set], ..custom };
    assert_eq!(custom.assumption(&account), set);
}

#[test]
fn json_round_trip_and_tolerance() {
    let data = demo::data();
    let json = serde_json::to_string(&data).unwrap_or_default();
    let back: Data = serde_json::from_str(&json).unwrap_or_default();
    assert_eq!(back, data);

    // Unknown fields are ignored and missing ones default, so older and newer files still load.
    let json = r#"{"version":1,"future_field":{"x":1},"accounts":[{"id":4,"name":"A","category":"cash","later":true}]}"#;
    let back: Data = serde_json::from_str(json).unwrap_or_default();
    assert_eq!(back.accounts.len(), 1);
    assert!(!back.accounts[0].archived);
    assert_eq!(back.settings.currency_symbol, "$");
}

#[test]
fn recording_one_balance_carries_the_others_forward() {
    let mut data = Data::new_file();
    let a = data.add_account("A", AccountCategory::Cash);
    let b = data.add_account("B", AccountCategory::Loan);
    data.upsert_snapshot(d(2026, 1, 1), "", vec![Balance { account: a, amount: units(100), by: Default::default() }, Balance { account: b, amount: units(40), by: Default::default() }]);
    let c = data.add_account("C", AccountCategory::Investment);

    data.record_balance(d(2026, 2, 1), c, units(7));
    let s = data.latest_snapshot().cloned().unwrap_or_else(|| panic!("snapshot"));
    assert_eq!((s.date, s.balance(a), s.balance(b), s.balance(c)), (d(2026, 2, 1), Some(units(100)), Some(units(40)), Some(units(7))));
    assert_eq!(data.current_totals().net_worth, units(67));

    // Same date again: updates that snapshot in place.
    data.record_balance(d(2026, 2, 1), a, units(150));
    assert_eq!(data.snapshots.len(), 2);
    assert_eq!(data.latest_balance(a), Some(units(150)));
    assert_eq!(data.snapshots[0].balance(a), Some(units(100)), "history untouched");
}
