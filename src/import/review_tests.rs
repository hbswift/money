//! UI regression tests for CSV import review behavior (Groups C and D).

use super::scene_data::{cat, worked_app};
use crate::testutil::{boxed_runtime, frames};

#[test]
fn remember_rule_applies_only_to_next_import_and_untick_or_rules_remove_clears_it() {
    let (app, _) = worked_app(true);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);

    // East Pier Pharmacy (2 rows in view): ticking Remember + "Just this one" leaves the other row To review.
    let first_id = rt.state.import.selected.unwrap();
    let health = cat(&rt.state.data, "Health");
    rt.update(move |s, _| s.import.detail_cat = Some(health));
    rt.click("import/detail/remember");
    frames(&mut rt, 2);
    rt.click("import/detail/just-this-one");
    frames(&mut rt, 4);
    let d = rt.state.import_draft().unwrap();
    assert_eq!(d.counts(None).to_review, 3, "pending rule must not categorize other rows in this import");
    assert_eq!(d.pending_rules.len(), 1);

    // Simulate a restart (transient remember_keys cleared) and reselect the row: checkbox reflects draft's pending rule.
    rt.update(move |s, _| {
        s.import.remember_keys.clear();
        s.select_import_row(first_id, true);
    });
    frames(&mut rt, 3);
    // Unticking Remember removes the pending rule immediately.
    rt.click("import/detail/remember");
    frames(&mut rt, 3);
    assert!(rt.state.import_draft().unwrap().pending_rules.is_empty());

    // Tick Remember again, apply, then remove via Rules dialog -> box is unticked again.
    rt.click("import/detail/remember");
    frames(&mut rt, 2);
    rt.click("import/detail/apply");
    frames(&mut rt, 3);
    assert_eq!(rt.state.import_draft().unwrap().pending_rules.len(), 1);
    rt.click("import/rules-button");
    frames(&mut rt, 3);
    let key = rt.state.import_draft().unwrap().pending_rules[0].key.clone();
    rt.click(&format!("import/rules/remove-pending-{key}"));
    frames(&mut rt, 3);
    assert!(rt.state.import_draft().unwrap().pending_rules.is_empty());
    assert!(!rt.state.import.remember_keys.contains(&key));
}
