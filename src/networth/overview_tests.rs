//! Headless UI tests for Net worth › Overview: landing, drills, Review accounts,
//! Net worth choices (direct and child of Add/Edit account), category conflicts,
//! stale previews, read-only newer books, and keyboard navigation.

use rune::{Key, KeyEvent, Mods};

use super::{OverviewPage, Tab};
use crate::app::{App, Route};
use crate::model::tiers::{AssetClass, Breakdown, ClassSplit, Tier};
use crate::model::{AccountCategory, Balance, Data, Date, LEVEL, Money, household};
use crate::testutil::{TempDir, frames, has_state, node, press, runtime, saved, shows_text, store, type_text};

fn acc_id(d: &Data, name: &str) -> crate::model::AccountId {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("account {name}"))
}

#[test]
fn overview_opens_first_and_drills_into_tiers_classes_and_review() {
    let mut rt = runtime(App::scene(super::scenes_overview::home_split(), Route::NetWorth));
    rt.frame(0.0);
    assert_eq!(rt.state.networth.tab, Tab::Overview);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Total net worth on Nov 1, 2026"));
    assert!(shows_text(&tree, "$105,163"));
    assert!(shows_text(&tree, "$323,553"));
    assert!(shows_text(&tree, "$461,876"));
    assert!(shows_text(&tree, "1 account customized"));
    assert!(shows_text(&tree, "Brokerage uses a fixed split of 50% Taxable and 50% Commodities."));

    // Open Liquid net worth calculation.
    rt.click("networth/overview/liquid");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.overview_page, Some(OverviewPage::Tier(Tier::Liquid)));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "$106,508.41"));
    assert!(shows_text(&tree, "$1,344.99"));
    assert!(shows_text(&tree, "$105,163.42"));
    assert!(node(&tree, "networth/overview/back").is_some_and(|n| n["name"] == "Back to Net worth overview"));

    // Return via ‹ Overview.
    rt.click("networth/overview/back");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.overview_page, None);

    // Open Total net worth via upper headline button.
    rt.click("networth/overview/total");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.overview_page, Some(OverviewPage::Tier(Tier::Total)));
    assert!(shows_text(&rt.accessibility_json(), "$461,876.00"));
    rt.click("networth/overview/back");
    frames(&mut rt, 2);

    // Open Commodities class detail and check the 1-cent split reconciliation.
    rt.update(|_, tx| tx.scroll_center_in_instant("networth/page", "networth/overview/class-commodities"));
    frames(&mut rt, 2);
    rt.click("networth/overview/class-commodities");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.overview_page, Some(OverviewPage::Class(AssetClass::Commodities)));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "How Brokerage is split"));
    assert!(shows_text(&tree, "$34,088.42"));
    assert!(shows_text(&tree, "$34,088.43"));
    assert!(shows_text(&tree, "$68,176.85"));

    // Open Review accounts from the class page.
    rt.click("networth/overview/review");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.overview_page, Some(OverviewPage::Review));
    assert!(shows_text(&rt.accessibility_json(), "Where accounts count"));
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn direct_choices_edit_split_validation_reset_and_empty_class_return() {
    let dir = TempDir::new("choices-direct");
    let mut app = App::new(household::household(), Some(store(&dir.0)), crate::model::demo::today());
    app.route = Route::NetWorth;
    let brok = acc_id(&app.data, "Brokerage");
    let mut rt = runtime(app);
    rt.frame(0.0);

    // Review accounts -> Change… on Brokerage.
    rt.click("networth/overview/review");
    frames(&mut rt, 2);
    rt.click(&format!("networth/overview/review-change-{brok}"));
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_some());

    // Turn on Split by class and try submitting with no second class -> error.
    rt.click("networth/choices/split-switch");
    frames(&mut rt, 2);
    rt.click("networth/choices/submit");
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_some());
    assert!(shows_text(&rt.accessibility_json(), "Choose a second class."));

    // Set Commodities + invalid 100% -> error and no preview.
    rt.update(|s, _| {
        if let Some(ed) = &mut s.networth.choices {
            ed.second_class = Some(AssetClass::Commodities);
            ed.share_edit = rune::TextEdit::new("100");
        }
    });
    frames(&mut rt, 2);
    rt.click("networth/choices/submit");
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_some());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Enter a share above 0% and below 100%."));
    assert!(node(&tree, "networth/choices/split-preview").is_none());

    // Fix to 50% -> preview shows $34,088.42 and $34,088.43 -> Save persists at level 8.
    rt.update(|s, _| {
        if let Some(ed) = &mut s.networth.choices {
            ed.share_edit = rune::TextEdit::new("50");
            ed.share_error = None;
        }
    });
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "$34,088.42") && shows_text(&tree, "$34,088.43"));
    rt.click("networth/choices/submit");
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_none());
    rt.state.flush();
    let loaded = saved(&dir.0, "Home");
    assert_eq!(loaded.level, LEVEL);
    assert_eq!(
        loaded.account(brok).and_then(|a| a.breakdown),
        Some(Breakdown { starts_at: None, asset_class: None, split: Some(ClassSplit { second_class: AssetClass::Commodities, share_bps: 5000 }) })
    );

    // Open Commodities class page, then reset Brokerage to defaults -> class has no contributors, returns to Overview!
    rt.update(|s, _| s.networth.overview_page = Some(OverviewPage::Class(AssetClass::Commodities)));
    frames(&mut rt, 2);
    rt.click(&format!("networth/overview/class-change-{brok}"));
    frames(&mut rt, 2);
    rt.click("networth/choices/reset");
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Saving will remove the split and use the Investment defaults."));
    rt.click("networth/choices/submit");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.overview_page, None, "empty class returns to Net worth › Overview");
    assert!(rt.state.data.account(brok).unwrap().breakdown.is_none());
}

#[test]
fn add_account_child_apply_cancel_add_another_and_category_conflict() {
    let mut rt = runtime(App::scene(household::household(), Route::NetWorth));
    rt.frame(0.0);

    // Open Add account, type 12-month CD, open Net worth choices child.
    rt.click("networth/add-account");
    frames(&mut rt, 2);
    type_text(&mut rt, "12-month CD");
    rt.click("networth/add/breakdown-change");
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_some());
    assert!(shows_text(&rt.accessibility_json(), "Apply"));
    // Parent Add account is unmounted while child is open.
    assert!(node(&rt.accessibility_json(), "networth/add").is_none());

    // Select Investable and total using arrow key and Apply.
    rt.update(|_, tx| tx.focus("networth/choices/tier-0", true));
    frames(&mut rt, 1);
    press(&mut rt, Key::Down);
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.choices.as_ref().map(|c| c.starts_at), Some(Tier::Investable));
    rt.click("networth/choices/submit");
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_none());
    assert!(rt.state.networth.add.is_some());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Cash · Investable and total"));
    // Nothing saved to book yet!
    assert!(rt.state.data.accounts.iter().all(|a| a.name != "12-month CD"));

    // Escape in child cancels only one level.
    rt.click("networth/add/breakdown-change");
    frames(&mut rt, 2);
    rt.click("networth/choices/tier-2");
    frames(&mut rt, 1);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_none() && rt.state.networth.add.is_some());
    assert_eq!(rt.state.networth.add.as_ref().and_then(|f| f.breakdown).and_then(|b| b.starts_at), Some(Tier::Investable));

    // Add another commits the CD with its breakdown and resets the next form to category defaults!
    rt.click("networth/add/secondary");
    frames(&mut rt, 2);
    let cd = rt.state.data.accounts.iter().find(|a| a.name == "12-month CD").expect("CD saved");
    assert_eq!(cd.resolved_tier(), Tier::Investable);
    let next_form = rt.state.networth.add.as_ref().expect("Add another stays open");
    assert!(next_form.breakdown.is_none(), "next account starts at defaults");

    // Category conflict: split Cash -> second_class = Taxable, then switch category to Investment!
    rt.update(|s, _| {
        if let Some(f) = &mut s.networth.add {
            f.name.set_text("Mixed");
            f.breakdown = Some(Breakdown { starts_at: None, asset_class: None, split: Some(ClassSplit { second_class: AssetClass::Taxable, share_bps: 5000 }) });
            f.set_category(AccountCategory::Investment);
        }
    });
    frames(&mut rt, 2);
    assert!(rt.state.networth.add.as_ref().is_some_and(|f| f.conflict));
    assert!(shows_text(&rt.accessibility_json(), "Choose a different second class or turn off Split by class."));
    rt.click("networth/add/submit");
    frames(&mut rt, 2);
    assert!(rt.state.networth.add.is_some(), "conflict blocks submit");

    // Crossing asset -> debt boundary resets breakdown with status message.
    rt.update(|s, _| {
        if let Some(f) = &mut s.networth.add {
            f.set_category(AccountCategory::Loan);
        }
    });
    frames(&mut rt, 2);
    assert!(rt.state.networth.add.as_ref().is_some_and(|f| !f.conflict && f.breakdown.is_none()));
    assert!(shows_text(&rt.accessibility_json(), "Changing between asset and debt resets this account\u{2019}s breakdown."));
}

#[test]
fn stale_balance_preview_blocks_first_direct_save_until_reviewed() {
    let mut rt = runtime(App::scene(household::household(), Route::NetWorth));
    rt.frame(0.0);
    let sl = acc_id(&rt.state.data, "Student Loan");
    rt.update(move |s, _| {
        s.networth.overview_page = Some(OverviewPage::Review);
        s.open_choices_direct(sl, None);
        if let Some(ed) = &mut s.networth.choices {
            ed.starts_at = Tier::Investable;
        }
    });
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "This loan will also reduce investable net worth by $10,767.52."));

    // Underlying balance changes while editor is open -> first Save updates preview and stays open.
    rt.update(move |s, _| {
        if let Some(last) = s.data.snapshots.last_mut()
            && let Some(b) = last.balances.iter_mut().find(|b| b.account == sl)
        {
            b.amount = Money::from_units(9_000);
        }
    });
    rt.click("networth/choices/submit");
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_some(), "stale preview pauses submit");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "by $9,000.00."));

    // Second Save accepts the reviewed choice.
    rt.click("networth/choices/submit");
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_none());
    assert_eq!(rt.state.data.account(sl).unwrap().resolved_tier(), Tier::Investable);
}

#[test]
fn read_only_newer_book_inspects_everything_without_edits_or_shortcuts() {
    let mut d = super::scenes_overview::home_split();
    d.level = LEVEL + 1;
    let mut rt = runtime(App::scene(d, Route::NetWorth));
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "This book was saved by a newer Money"));
    assert!(node(&tree, "networth/add-account").is_none());
    assert!(node(&tree, "networth/update-balances").is_none());

    // Keyboard shortcuts ⇧⌘N and ⌘U open no forms.
    rt.key(KeyEvent { key: Key::Command('n'), mods: Mods { cmd: true, shift: true, ..Mods::NONE } });
    rt.key(KeyEvent { key: Key::Command('u'), mods: Mods::CMD });
    frames(&mut rt, 2);
    assert!(rt.state.networth.add.is_none() && rt.state.networth.update.is_none());

    // Drill into Liquid, Commodities, and Review accounts; no Change… buttons exist.
    rt.click("networth/overview/liquid");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.overview_page, Some(OverviewPage::Tier(Tier::Liquid)));
    rt.click("networth/overview/review");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "These are the choices saved in this book"));
    assert!(!shows_text(&tree, "Change…"));
    assert!(rt.state.networth.choices.is_none());
}

#[test]
fn earlier_comparison_keeps_current_figures_and_restores_total_button() {
    let mut rt = runtime(App::scene(super::scenes_overview::home_split(), Route::NetWorth));
    rt.update(|s, _| {
        s.networth.compare.from = s.data.snapshot_on(Date::new(2025, 12, 1).unwrap()).map(|x| x.id);
        s.networth.compare.to = s.data.snapshot_on(Date::new(2026, 8, 1).unwrap()).map(|x| x.id);
    });
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Net worth on Aug 1, 2026"));
    assert!(shows_text(&tree, "$462,999"));
    assert!(node(&tree, "networth/overview/asof").is_some());
    assert!(node(&tree, "networth/overview/total").is_some());
    assert!(shows_text(&tree, "$461,876"));
}

#[test]
fn snapshot_with_no_recorded_balances_avoids_zero_report() {
    let mut d = Data::new_file();
    let chk = d.add_account("Everyday Checking", AccountCategory::Cash);
    d.upsert_snapshot(
        Date::new(2026, 10, 1).unwrap(),
        "",
        vec![Balance { account: chk, amount: Money::from_units(100_000), by: Default::default() }],
    );
    d.upsert_snapshot(Date::new(2026, 11, 1).unwrap(), "", Vec::new());
    let mut rt = runtime(App::scene(d, Route::NetWorth));
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No balances recorded on Nov 1, 2026"));
    assert!(node(&tree, "networth/overview/edit-empty-snap").is_some());
    assert!(node(&tree, "networth/overview/total").is_none());
    assert!(node(&tree, "networth/summary").is_none(), "summary::block must not fabricate $0 / -100% above blank latest Overview");
    assert!(!shows_text(&tree, "$0"), "must not show fabricated $0");
    assert!(!shows_text(&tree, "100%"), "must not show fabricated -100%");
}

#[test]
fn compact_layout_amounts_and_shares_focuses_table_and_info_popover_closes_on_escape() {
    let app = App::scene(super::scenes_overview::home_split(), Route::NetWorth);
    let mut rt = crate::rune_app().init(move || app).headless_runtime((860.0, 560.0), rune::Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    assert!(rt.find("networth/overview/amounts-and-shares").is_some());
    rt.click("networth/overview/amounts-and-shares");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "networth/overview/class-real_estate").is_some_and(|n| has_state(n, "focused")));

    // Open info popover and dismiss with Escape.
    rt.update(|_, tx| tx.scroll_center_in_instant("networth/page", "networth/overview/info-definitions"));
    frames(&mut rt, 2);
    rt.click("networth/overview/info-definitions");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.overview_tip, Some(super::OverviewTip::Definitions));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.overview_tip, None);
}

#[test]
fn overview_missing_balance_warning_and_carried_forward_badge() {
    let mut d = household::household();
    let brok = acc_id(&d, "Brokerage");
    let chk = acc_id(&d, "Everyday Checking");
    if let Some(last) = d.snapshots.last_mut() {
        last.balances.retain(|b| b.account != brok);
        if let Some(b) = last.balances.iter_mut().find(|b| b.account == chk) {
            b.by = crate::model::prices::By::Carried;
        }
    }
    let mut rt = runtime(App::scene(d, Route::NetWorth));
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Brokerage has no balance on Nov 1. All three figures leave it out."));
    rt.click("networth/overview/liquid");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Carried forward"));
    assert!(shows_text(&tree, "Brokerage has no balance on Nov 1."));
}

#[test]
fn goal_update_balances_returns_to_goals_list_if_goal_was_deleted() {
    let d = household::with_goals(household::household());
    let goal = d.goals[0].id;
    let mut rt = runtime(App::scene(d, Route::Projections));
    rt.frame(0.0);
    rt.update(move |s, tx| s.update_balances_for_goal(goal, tx));
    frames(&mut rt, 2);
    assert_eq!(rt.state.route, Route::NetWorth);
    assert_eq!(rt.state.networth.tab, Tab::Overview);
    assert!(rt.state.networth.update.is_some());
    // Delete the goal while the form is up, then cancel.
    rt.update(move |s, _| s.data.goals.retain(|g| g.id != goal));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert_eq!(rt.state.route, Route::Projections);
    assert_eq!(rt.state.projections.view, crate::projections::View::Goals);
    assert_eq!(rt.state.projections.goals.open, None);
}

#[test]
fn empty_tier_and_balance_record_zero_work_cleanly() {
    let mut d = Data::new_file();
    let k401 = d.add_account("401(k)", AccountCategory::Retirement);
    d.upsert_snapshot(Date::new(2026, 11, 1).unwrap(), "", vec![Balance { account: k401, amount: Money::from_units(10_000), by: Default::default() }]);
    let mut rt = runtime(App::scene(d, Route::NetWorth));
    rt.frame(0.0);
    rt.click("networth/overview/liquid");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No assets counted"));
    assert!(shows_text(&tree, "No debts counted"));
    assert!(shows_text(&tree, "$0.00"));
}
