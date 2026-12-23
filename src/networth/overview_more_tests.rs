//! Council Round 1 regression tests for Net worth › Overview: footnotes, keyboard/Return
//! activation, roving radio focus, scroll isolation, EditDraft stale preview, empty class
//! cleanup on update/price refresh, focus restoration, snapshot deletion, compact/Largest
//! layouts, compacted MoneyText labels, VoiceOver summary structure, and 150-account virtualization.

use rune::{Key, KeyEvent, Mods};

use super::{OverviewPage, OverviewTip, Tab};
use crate::app::{App, Route};
use crate::model::tiers::{AssetClass, Breakdown, ClassSplit, Tier};
use crate::model::{AccountCategory, Balance, Data, Date, LEVEL, Money, household};
use crate::testutil::{boxed_runtime, focused_key, frames, node, press, runtime, shows_text, type_text};

fn acc_id(d: &Data, name: &str) -> crate::model::AccountId {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("account {name}"))
}

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

#[test]
fn tier_and_class_footnotes_match_membership_grammar_and_combine_disclosures() {
    // 1. Loan customized to Investable (Window 145): accurate Investable + Liquid footnotes.
    let mut d = household::household();
    let sl = acc_id(&d, "Student Loan");
    d.set_breakdown(sl, Some(Breakdown { starts_at: Some(Tier::Investable), ..Default::default() }));
    let mut rt = runtime(App::scene(d.clone(), Route::NetWorth));
    rt.update(|s, _| s.networth.overview_page = Some(OverviewPage::Tier(Tier::Investable)));
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Student Loan reduces investable and total. The mortgage and Auto Loan reduce total only."));
    assert!(!shows_text(&tree, "Loans and mortgages count toward total only."));

    rt.update(|s, _| s.networth.overview_page = Some(OverviewPage::Tier(Tier::Liquid)));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Student Loan counts toward investable and total."));
    assert!(shows_text(&tree, "The mortgage and Auto Loan count toward total only."));
    assert!(!shows_text(&tree, "Loans and mortgages count toward total only."));

    // 2. Mortgage-only book: "The mortgage counts toward total only."
    let mut d2 = Data::new_file();
    let chk = d2.add_account("Checking", AccountCategory::Cash);
    let m = d2.add_account("Mortgage", AccountCategory::Mortgage);
    d2.upsert_snapshot(on(2026, 11, 1), "", vec![
        Balance { account: chk, amount: Money::from_units(10_000), by: Default::default() },
        Balance { account: m, amount: Money::from_units(200_000), by: Default::default() },
    ]);
    let mut rt2 = runtime(App::scene(d2, Route::NetWorth));
    rt2.update(|s, _| s.networth.overview_page = Some(OverviewPage::Tier(Tier::Liquid)));
    rt2.frame(0.0);
    assert!(shows_text(&rt2.accessibility_json(), "The mortgage counts toward total only."));

    // 3. Singular grammar for 1 other asset + combined overdraft & split & archived disclosures.
    let mut d3 = Data::new_file();
    let od = d3.add_account("Checking", AccountCategory::Cash);
    let arch = d3.add_account("Old Savings", AccountCategory::Cash);
    let brk = d3.add_account("Brokerage", AccountCategory::Investment);
    let car = d3.add_account("Car", AccountCategory::Vehicle);
    d3.set_archived(arch, true);
    d3.set_breakdown(brk, Some(Breakdown { starts_at: None, asset_class: None, split: Some(ClassSplit { second_class: AssetClass::Commodities, share_bps: 3000 }) }));
    d3.upsert_snapshot(on(2026, 11, 1), "", vec![
        Balance { account: od, amount: Money::from_units(-250), by: Default::default() },
        Balance { account: arch, amount: Money::from_units(5_000), by: Default::default() },
        Balance { account: brk, amount: Money::from_units(10_000), by: Default::default() },
        Balance { account: car, amount: Money::from_units(20_000), by: Default::default() },
    ]);
    let mut rt3 = runtime(App::scene(d3, Route::NetWorth));
    rt3.frame(0.0);
    let tree = rt3.accessibility_json();
    // Both overdraft AND split explanations appear in Overview breakdown note.
    assert!(shows_text(&tree, "Checking is $250.00 below zero."));
    assert!(shows_text(&tree, "Brokerage uses a fixed split of 70% Taxable and 30% Commodities."));

    // Liquid tier footnote combines overdraft AND archived disclosures.
    rt3.update(|s, _| s.networth.overview_page = Some(OverviewPage::Tier(Tier::Liquid)));
    frames(&mut rt3, 2);
    let tree = rt3.accessibility_json();
    assert!(shows_text(&tree, "Checking reduces assets."));
    assert!(shows_text(&tree, "Old Savings is archived. Its recorded balance still counts."));

    // Asymmetric split reconciliation quotes both 70% Taxable and 30% Commodities.
    rt3.update(|s, _| s.networth.overview_page = Some(OverviewPage::Class(AssetClass::Commodities)));
    frames(&mut rt3, 2);
    assert!(shows_text(&rt3.accessibility_json(), "This split stays at 70% Taxable and 30% Commodities until you change it."));

    // 4. Single excluded asset uses singular "counts".
    let mut d4 = Data::new_file();
    let c4 = d4.add_account("Checking", AccountCategory::Cash);
    let h4 = d4.add_account("Home", AccountCategory::Property);
    d4.upsert_snapshot(on(2026, 11, 1), "", vec![
        Balance { account: c4, amount: Money::from_units(5_000), by: Default::default() },
        Balance { account: h4, amount: Money::from_units(300_000), by: Default::default() },
    ]);
    let mut rt4 = runtime(App::scene(d4, Route::NetWorth));
    rt4.update(|s, _| s.networth.overview_page = Some(OverviewPage::Tier(Tier::Liquid)));
    rt4.frame(0.0);
    assert!(shows_text(&rt4.accessibility_json(), "1 other asset counts toward total net worth."));

    // 5. Retirement class page when a Retirement account is moved to Liquid must not claim Investable-only.
    let mut d5 = household::household();
    let k401 = acc_id(&d5, "401(k)");
    d5.set_breakdown(k401, Some(Breakdown { starts_at: Some(Tier::Liquid), ..Default::default() }));
    let mut rt5 = runtime(App::scene(d5, Route::NetWorth));
    rt5.update(|s, _| s.networth.overview_page = Some(OverviewPage::Class(AssetClass::Retirement)));
    rt5.frame(0.0);
    let tree = rt5.accessibility_json();
    assert!(!shows_text(&tree, "Retirement accounts count toward investable and total net worth."));
    assert!(shows_text(&tree, "Changing an account\u{2019}s asset class only changes the charts."));
}

#[test]
fn return_activates_info_change_reset_and_roving_radio_keeps_return_for_submit() {
    let mut rt = runtime(App::scene(household::household(), Route::NetWorth));
    rt.frame(0.0);

    // Return on focused info_tip opens popover.
    rt.update(|_, tx| tx.focus("networth/overview/info-definitions", true));
    frames(&mut rt, 1);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 1);
    assert_eq!(rt.state.networth.overview_tip, Some(OverviewTip::Definitions));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 1);
    assert_eq!(rt.state.networth.overview_tip, None);

    // Return on focused Change in Add account opens Choices without saving Add account.
    rt.click("networth/add-account");
    frames(&mut rt, 2);
    type_text(&mut rt, "McDonald's");
    rt.update(|_, tx| tx.focus("networth/add/breakdown-change", true));
    frames(&mut rt, 1);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_some(), "Return on Change opens Choices");
    assert!(rt.state.data.accounts.iter().all(|a| a.name != "McDonald's"), "Add account was not submitted");

    // Return on info button inside Choices opens popover without submitting Choices, and Esc closes only popover.
    rt.update(|_, tx| tx.focus("networth/choices/info", true));
    frames(&mut rt, 1);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 1);
    assert_eq!(rt.state.networth.overview_tip, Some(OverviewTip::Choices));
    assert!(rt.state.networth.choices.is_some());
    press(&mut rt, Key::Escape);
    frames(&mut rt, 1);
    assert_eq!(rt.state.networth.overview_tip, None);
    assert!(rt.state.networth.choices.is_some(), "Esc closed only the popover");

    // Radio roving focus + Mods::NONE guard + no "This CD" hack + Return submits dialog.
    rt.update(|_, tx| tx.focus("networth/choices/tier-0", true));
    frames(&mut rt, 1);
    rt.key(KeyEvent { key: Key::Down, mods: Mods::CMD });
    frames(&mut rt, 1);
    assert_eq!(rt.state.networth.choices.as_ref().map(|c| c.starts_at), Some(Tier::Liquid), "Cmd+Down ignored");
    press(&mut rt, Key::Down);
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.choices.as_ref().map(|c| c.starts_at), Some(Tier::Investable));
    assert_eq!(focused_key(&rt).as_deref(), Some("networth/choices/tier-1"));
    assert!(shows_text(&rt.accessibility_json(), "McDonald's will count toward investable and total net worth."));
    assert!(!shows_text(&rt.accessibility_json(), "This CD"));

    // Return on Use category defaults resets without submitting!
    rt.update(|_, tx| tx.focus("networth/choices/reset", true));
    frames(&mut rt, 1);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_some(), "Return on reset did not submit");
    assert_eq!(rt.state.networth.choices.as_ref().map(|c| c.starts_at), Some(Tier::Liquid));

    // Move back to Investable and press Return on the focused radio -> submits dialog!
    rt.update(|_, tx| tx.focus("networth/choices/tier-0", true));
    frames(&mut rt, 1);
    press(&mut rt, Key::Down);
    frames(&mut rt, 1);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_none(), "Return on radio submits dialog");
    assert_eq!(focused_key(&rt).as_deref(), Some("networth/add/breakdown-change"), "focus returns to Change after Apply");

    // Re-open Choices from Add and Escape -> focus returns to Change too!
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_some());
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_none());
    assert_eq!(focused_key(&rt).as_deref(), Some("networth/add/breakdown-change"), "focus returns to Change after Escape");
}

#[test]
fn edit_draft_stale_balance_focus_return_and_real_select_and_class_focus_fallback() {
    let mut d = super::scenes_overview::home_split();
    let brok = acc_id(&d, "Brokerage");
    let sav = acc_id(&d, "High-Yield Savings");
    // Give Savings a Commodities class too so Commodities has 2 contributors.
    d.set_breakdown(sav, Some(Breakdown { starts_at: None, asset_class: Some(AssetClass::Commodities), split: None }));
    let mut rt = runtime(App::scene(d, Route::NetWorth));
    rt.frame(0.0);

    // 1. Edit account -> Change -> stale balance blocks first Apply, "Applying" verb shown on reset, focus returns on Apply & Escape.
    rt.update(move |s, _| s.open_edit_account(brok));
    frames(&mut rt, 2);
    rt.click("networth/edit/breakdown-change");
    frames(&mut rt, 2);
    rt.click("networth/choices/reset");
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Applying will remove the split and use the Investment defaults."));

    // Mutate underlying Brokerage balance while EditDraft Choices is open.
    rt.update(move |s, _| {
        if let Some(last) = s.data.snapshots.last_mut()
            && let Some(b) = last.balances.iter_mut().find(|b| b.account == brok)
        {
            b.amount = Money::from_units(70_000);
        }
    });
    rt.click("networth/choices/submit");
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_some(), "EditDraft stale balance pauses first Apply");
    assert!(shows_text(&rt.accessibility_json(), "Review the updated preview and apply again."));
    // Second Apply succeeds and returns focus to Edit account's Change.
    rt.click("networth/choices/submit");
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_none());
    assert_eq!(focused_key(&rt).as_deref(), Some("networth/edit/breakdown-change"));

    // Open Choices again, exercise real second-class-trigger Select control, then Escape -> focus back on Change.
    rt.click("networth/edit/breakdown-change");
    frames(&mut rt, 2);
    rt.click("networth/choices/split-switch");
    frames(&mut rt, 2);
    rt.click("networth/choices/second-class-trigger");
    frames(&mut rt, 2);
    // Pick Commodities (index 1 after Cash) from the open Select listbox.
    rt.click("option1");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.choices.as_ref().and_then(|c| c.second_class), Some(AssetClass::Commodities));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert!(rt.state.networth.choices.is_none());
    assert_eq!(focused_key(&rt).as_deref(), Some("networth/edit/breakdown-change"));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);

    // 2. Class page focus restoration: 2 contributors -> remove first -> focus moves to second; remove second -> returns to Overview & focuses Review accounts.
    rt.update(|s, _| s.networth.overview_page = Some(OverviewPage::Class(AssetClass::Commodities)));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("networth/overview/class-change-{brok}")).is_some_and(|n| n["name"] == "Change Brokerage choices"));
    rt.click(&format!("networth/overview/class-change-{sav}"));
    frames(&mut rt, 2);
    rt.click("networth/choices/reset");
    frames(&mut rt, 1);
    rt.click("networth/choices/submit");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.overview_page, Some(OverviewPage::Class(AssetClass::Commodities)));
    assert_eq!(focused_key(&rt).as_deref(), Some(format!("networth/overview/class-change-{brok}").as_str()));

    rt.click(&format!("networth/overview/class-change-{brok}"));
    frames(&mut rt, 2);
    rt.click("networth/choices/reset");
    frames(&mut rt, 1);
    rt.click("networth/choices/submit");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.overview_page, None);
    assert_eq!(focused_key(&rt).as_deref(), Some("networth/overview/review"));
}

#[test]
fn empty_class_closes_on_update_balances_and_price_refresh_and_banner_mounts_on_details() {
    // 1. Update balances blanking sole contributor closes Commodities class page with unlanded == 0.
    let mut rt = runtime(App::scene(super::scenes_overview::home_split(), Route::NetWorth));
    rt.frame(0.0);
    frames(&mut rt, 5);
    let brok = acc_id(&rt.state.data, "Brokerage");
    rt.update(|s, _| s.networth.overview_page = Some(OverviewPage::Class(AssetClass::Commodities)));
    frames(&mut rt, 5);
    rt.state.unlanded = 0;

    // Also verify prices banner mounts on class detail page!
    rt.update(|s, _| {
        s.prices.state = crate::prices::State::Done(Box::new(crate::model::prices::Report { asked: 1, answered: 1, ..Default::default() }));
    });
    frames(&mut rt, 2);
    assert!(rt.find("prices/banner").is_some(), "prices banner mounts on class page");

    let latest_id = rt.state.data.latest_snapshot().unwrap().id;
    rt.update(move |s, _| {
        s.open_update_balances(Some(latest_id));
        if let Some(f) = &mut s.networth.update
            && let Some(line) = f.lines.iter_mut().find(|l| l.account == brok)
        {
            line.amount.set_text("");
        }
    });
    frames(&mut rt, 2);
    rt.click("networth/update/submit");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.overview_page, None, "Update balances blanking sole contributor exits class page");
    assert_eq!(rt.state.unlanded, 0);

    // 2. Price refresh removing an archived sole contributor from today's new snapshot closes class page cleanly.
    let mut d = Data::new_file();
    let brok2 = d.add_account("Brokerage", AccountCategory::Investment);
    let gold = d.add_account("Old Gold", AccountCategory::Investment);
    d.set_archived(gold, true);
    d.set_breakdown(gold, Some(Breakdown { starts_at: None, asset_class: Some(AssetClass::Commodities), split: None }));
    d.add_holding(brok2, crate::model::holdings::HoldingInput {
        ticker: "VTI".into(),
        quantity: crate::model::holdings::Quantity::parse("10").unwrap(),
        value: Money::from_units(3_000),
        ..Default::default()
    });
    d.set_prices_on(true);
    d.upsert_snapshot(on(2026, 10, 1), "", vec![
        Balance { account: brok2, amount: Money::from_units(3_000), by: Default::default() },
        Balance { account: gold, amount: Money::from_units(5_000), by: Default::default() },
    ]);
    let mut app = App::scene(d, Route::NetWorth);
    app.price_source = Some(std::sync::Arc::new(crate::prices::source::Canned(vec![(
        crate::model::prices::Ask::Ticker("VTI".into()),
        Ok(crate::model::prices::Quote {
            price: crate::model::prices::Price::sample(310.0),
            currency: "USD".into(),
            at: 1_797_000_000,
        }),
    )])));
    app.networth.overview_page = Some(OverviewPage::Class(AssetClass::Commodities));
    let mut rt2 = runtime(app);
    rt2.frame(0.0);
    frames(&mut rt2, 5);
    rt2.state.unlanded = 0;
    rt2.update(|s, _| s.refresh_prices());
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while rt2.state.prices.running() && std::time::Instant::now() < until {
        frames(&mut rt2, 2);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    frames(&mut rt2, 3);
    assert_eq!(rt2.state.networth.overview_page, None, "price refresh dropping archived sole contributor closes empty class page");
    assert_eq!(rt2.state.unlanded, 0);
}

#[test]
fn scroll_isolation_and_snapshot_deletion_compare_and_empty_landing() {
    // 1. Scroll isolation: separate scroll keys + reset on general Net worth entry.
    let mut rt = runtime(App::scene(super::scenes_overview::home_split(), Route::NetWorth));
    rt.frame(0.0);
    rt.update(|_, tx| tx.scroll_to_instant("networth/page", 0.0, 200.0));
    frames(&mut rt, 2);
    rt.click("networth/overview/liquid");
    frames(&mut rt, 2);
    assert_eq!(rt.scroll_offset_f64("networth-tier/page").map(|(_, y)| y), Some(0.0));
    rt.click("nav/overview");
    frames(&mut rt, 2);
    rt.click("nav/networth");
    frames(&mut rt, 2);
    assert_eq!(rt.scroll_offset_f64("networth/page").map(|(_, y)| y), Some(0.0));

    // 2. Snapshot deletion repairs compare pair (5 snapshots Jan..May: deleting Feb or Mar resets to Apr vs May; deleting unrelated preserves pair).
    let mut d = Data::new_file();
    let chk = d.add_account("Checking", AccountCategory::Cash);
    let jan = d.upsert_snapshot(on(2026, 1, 1), "", vec![Balance { account: chk, amount: Money::from_units(1_000), by: Default::default() }]);
    let feb = d.upsert_snapshot(on(2026, 2, 1), "", vec![Balance { account: chk, amount: Money::from_units(2_000), by: Default::default() }]);
    let mar = d.upsert_snapshot(on(2026, 3, 1), "", vec![Balance { account: chk, amount: Money::from_units(3_000), by: Default::default() }]);
    let apr = d.upsert_snapshot(on(2026, 4, 1), "", vec![Balance { account: chk, amount: Money::from_units(4_000), by: Default::default() }]);
    let may = d.upsert_snapshot(on(2026, 5, 1), "", vec![Balance { account: chk, amount: Money::from_units(5_000), by: Default::default() }]);
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Snapshots;
    app.networth.compare.from = Some(feb);
    app.networth.compare.to = Some(mar);
    let mut rt2 = runtime(app);
    rt2.frame(0.0);
    frames(&mut rt2, 5);
    rt2.state.unlanded = 0;

    // Delete unrelated Jan -> preserves Feb vs Mar.
    rt2.update(move |s, _| s.networth.delete_snapshot = Some(jan));
    frames(&mut rt2, 2);
    rt2.click("networth/delete-snapshot/confirm");
    frames(&mut rt2, 2);
    assert_eq!(super::table::picked(&rt2.state), Some((Some(feb), mar)));

    // Delete Feb while comparing Feb vs Mar -> resets to latest two (Apr, May).
    rt2.update(move |s, _| s.networth.delete_snapshot = Some(feb));
    frames(&mut rt2, 2);
    rt2.click("networth/delete-snapshot/confirm");
    frames(&mut rt2, 2);
    assert_eq!(super::table::picked(&rt2.state), Some((Some(apr), may)));

    // Delete remaining snapshots -> tab resets to Overview cleanly with unlanded == 0.
    for id in [mar, apr, may] {
        rt2.update(move |s, _| s.networth.delete_snapshot = Some(id));
        frames(&mut rt2, 2);
        rt2.click("networth/delete-snapshot/confirm");
        frames(&mut rt2, 2);
    }
    assert!(rt2.state.data.snapshots.is_empty());
    assert_eq!(rt2.state.networth.tab, Tab::Overview);
    assert_eq!(rt2.state.unlanded, 0);
}

#[test]
fn large_balances_largest_text_a11y_summary_and_virtualized_150_accounts() {
    // 1. $12B balance carries exact accessible label on compacted MoneyText & summary does not hide Assets/Liabilities.
    let mut d = Data::new_file();
    let fund = d.add_account("Sovereign Fund", AccountCategory::Investment);
    let card = d.add_account("Corporate Card", AccountCategory::CreditCard);
    d.upsert_snapshot(on(2026, 10, 1), "", vec![
        Balance { account: fund, amount: Money::from_units(11_000_000_000), by: Default::default() },
        Balance { account: card, amount: Money::from_units(50_000), by: Default::default() },
    ]);
    d.upsert_snapshot(on(2026, 11, 1), "", vec![
        Balance { account: fund, amount: Money::from_units(12_000_000_000), by: Default::default() },
        Balance { account: card, amount: Money::from_units(50_000), by: Default::default() },
    ]);
    let mut rt = boxed_runtime(App::scene(d, Route::NetWorth));
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    let total_node = node(&tree, "networth/overview/total").expect("Total button");
    assert!(total_node["description"].as_str().unwrap_or("").contains("Sovereign Fund"), "tier description names membership");
    // Assets, Liabilities, and change line are NOT swallowed inside the Total button!
    assert!(node(&tree, "networth/headline-assets").is_some());
    assert!(node(&tree, "networth/headline-liabilities").is_some());
    assert!(shows_text(&tree, "since Oct 1"));
    // Check compacted MoneyText carries full exact accessible label on Liquid detail ($12,000,000,000.00).
    rt.click("networth/overview/liquid");
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "$12,000,000,000.00"));

    // 2. $9,999,999,999.99 at 860x560 + TextSize::Largest on Overview & Commodities: zero collapse, zero dup keys.
    let mut d_big = super::scenes_overview::home_split();
    let brok = acc_id(&d_big, "Brokerage");
    if let Some(last) = d_big.snapshots.last_mut()
        && let Some(b) = last.balances.iter_mut().find(|b| b.account == brok)
    {
        b.amount = Money::from_cents(999_999_999_999);
    }
    let mut app_big = App::scene(d_big, Route::NetWorth);
    app_big.text_size = crate::ui::theme::TextSize::Largest;
    let mut rt_big = crate::rune_app().init(move || app_big).headless_runtime((860.0, 560.0), rune::Env::new(false, 1.0));
    rt_big.set_strict_keys(true);
    rt_big.frame(0.0);
    assert!(rt_big.duplicate_keys().is_empty());
    assert!(rt_big.find("networth/overview/compact-rings").is_some(), "$9.99B stacks rings cleanly");
    rt_big.update(|s, _| s.networth.overview_page = Some(OverviewPage::Class(AssetClass::Commodities)));
    frames(&mut rt_big, 2);
    assert!(rt_big.duplicate_keys().is_empty());
    let row_el = rt_big.elements().into_iter().find(|e| e.key.as_deref() == Some(&format!("networth/overview/class-row-{brok}"))).expect("class row");
    assert!(row_el.rect[2] > 200.0, "class row does not collapse at Largest text size");

    // 3. Read-only Review row carries tooltip/description and 150-account virtualization works cleanly.
    let mut d_ro = super::scenes_overview::home_split();
    d_ro.level = LEVEL + 1;
    let mut app_ro = App::scene(d_ro, Route::NetWorth);
    app_ro.networth.overview_page = Some(OverviewPage::Review);
    let mut rt_ro = boxed_runtime(app_ro);
    rt_ro.frame(0.0);
    assert!(shows_text(&rt_ro.accessibility_json(), "Everyday Checking"));

    let mut d_many = Data::new_file();
    let mut bals = Vec::new();
    for i in 0..150 {
        let id = d_many.add_account(&format!("Account {i:03}"), AccountCategory::Cash);
        bals.push(Balance { account: id, amount: Money::from_units(1_000 + i as i64), by: Default::default() });
    }
    d_many.upsert_snapshot(on(2026, 11, 1), "", bals);
    let first_id = d_many.accounts[0].id;
    let mut app_many = App::scene(d_many, Route::NetWorth);
    app_many.networth.overview_page = Some(OverviewPage::Review);
    let mut rt_many = boxed_runtime(app_many);
    rt_many.frame(0.0);
    assert!(rt_many.duplicate_keys().is_empty());
    assert!(rt_many.find("networth/overview/review-assets-scroll").is_some(), "150 accounts virtualized");
    rt_many.click(&format!("networth/overview/review-change-{first_id}"));
    frames(&mut rt_many, 2);
    assert!(rt_many.state.networth.choices.is_some());
    press(&mut rt_many, Key::Escape);
    frames(&mut rt_many, 2);
    rt_many.update(|s, _| s.networth.overview_page = Some(OverviewPage::Tier(Tier::Liquid)));
    frames(&mut rt_many, 2);
    assert!(rt_many.duplicate_keys().is_empty());
    assert!(rt_many.find("networth/overview/tier-asset-scroll").is_some(), "150 tier entries virtualized");
    rt_many.update(|s, _| s.networth.overview_page = Some(OverviewPage::Class(AssetClass::Cash)));
    frames(&mut rt_many, 2);
    assert!(rt_many.duplicate_keys().is_empty());
    assert!(rt_many.find("networth/overview/class-scroll").is_some(), "150 class contributors virtualized");
    // Scroll near the bottom (account 140), move it out of Cash, and confirm focus lands on surviving neighbor 141.
    let id140 = rt_many.state.data.accounts[140].id;
    let id141 = rt_many.state.data.accounts[141].id;
    rt_many.update(|_, tx| tx.scroll_to_instant("networth/overview/class-scroll", 0.0, 140.0 * 44.0));
    frames(&mut rt_many, 3);
    rt_many.click(&format!("networth/overview/class-change-{id140}"));
    frames(&mut rt_many, 2);
    rt_many.update(|s, _| s.networth.choices.as_mut().unwrap().primary_class = AssetClass::Other);
    rt_many.click("networth/choices/submit");
    frames(&mut rt_many, 3);
    assert_eq!(focused_key(&rt_many).as_deref(), Some(format!("networth/overview/class-change-{id141}").as_str()));

    // 4. >24 split accounts virtualize reconciliation cards cleanly with zero vertical overlap.
    let mut d_sp = Data::new_file();
    let mut sp_bals = Vec::new();
    for i in 0..28 {
        let id = d_sp.add_account(&format!("Split Fund {i:02}"), AccountCategory::Investment);
        d_sp.set_breakdown(id, Some(Breakdown {
            starts_at: None,
            asset_class: None,
            split: Some(ClassSplit { second_class: AssetClass::Commodities, share_bps: 2500 }),
        }));
        sp_bals.push(Balance { account: id, amount: Money::from_units(10_000 + i as i64 * 100), by: Default::default() });
    }
    d_sp.upsert_snapshot(on(2026, 11, 1), "", sp_bals);
    let mut app_sp = App::scene(d_sp, Route::NetWorth);
    app_sp.networth.overview_page = Some(OverviewPage::Class(AssetClass::Commodities));
    let mut rt_sp = boxed_runtime(app_sp);
    rt_sp.frame(0.0);
    assert!(rt_sp.duplicate_keys().is_empty());
    assert!(rt_sp.find("networth/overview/reconcile-scroll").is_some(), "28 split cards virtualized");
    let mut cards: Vec<[f32; 4]> = rt_sp
        .elements()
        .into_iter()
        .filter(|e| {
            e.key.as_deref().is_some_and(|k| {
                k.starts_with("networth/overview/reconcile-")
                    && !k.starts_with("networth/overview/reconcile-slot-")
                    && k.chars().last().is_some_and(|c| c.is_ascii_digit())
            })
        })
        .map(|e| e.rect)
        .collect();
    cards.sort_by(|a, b| a[1].total_cmp(&b[1]));
    assert!(cards.len() >= 2, "at least two split cards mounted in viewport");
    for pair in cards.windows(2) {
        assert!(pair[0][1] + pair[0][3] <= pair[1][1] + 0.5, "virtualized split cards must not overlap: {:?} vs {:?}", pair[0], pair[1]);
    }
}
