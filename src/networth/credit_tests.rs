//! Headless tests: a card's limit typed, changed and cleared, and what the screens say of it.

use rune::{Key, KeyEvent, Mods, Runtime};

use super::scenes_credit::cards;
use crate::app::{App, Route};
use crate::model::{Account, AccountCategory, Data, Money, demo};
use crate::testutil::{TempDir, frames, has_state, node, press, runtime, saved, shows_text, store, type_text};

const LIMIT: &str = "networth/add/credit-limit";
const EDIT_LIMIT: &str = "networth/edit/credit-limit";

fn shown(data: Data) -> Runtime<App> {
    let mut rt = runtime(App::scene(data, Route::NetWorth));
    rt.frame(0.0);
    rt
}

/// Picks a category in the open dialog (`networth/add` or `networth/edit`) with the keyboard.
fn pick(rt: &mut Runtime<App>, dialog: &str, category: AccountCategory) {
    let trigger = format!("{dialog}/category-trigger");
    rt.update(|_, tx| tx.focus(trigger, true));
    frames(rt, 2);
    press(rt, Key::Text(" ".into()));
    frames(rt, 20);
    // Its first word: a space would choose what is highlighted so far.
    type_text(rt, category.label().split(' ').next().unwrap_or_default());
    press(rt, Key::Enter);
    // The list closes, and its type-ahead forgets what was typed.
    frames(rt, 90);
}

fn retype(rt: &mut Runtime<App>, key: &'static str, text: &str) {
    rt.update(move |_, tx| tx.focus(key, true));
    frames(rt, 2);
    rt.key(KeyEvent { key: Key::Command('a'), mods: Mods::CMD });
    press(rt, Key::Backspace);
    type_text(rt, text);
}

fn account<'a>(rt: &'a Runtime<App>, name: &str) -> &'a Account {
    rt.state.data.accounts.iter().find(|a| a.name == name).unwrap_or_else(|| panic!("{name}"))
}

fn said(rt: &Runtime<App>, key: &str) -> Option<String> {
    node(&rt.accessibility_json(), key).and_then(|n| n["name"].as_str()).map(str::to_owned)
}

fn open_edit(rt: &mut Runtime<App>, name: &str) {
    let id = account(rt, name).id;
    rt.update(move |s, _| s.open_account(id));
    frames(rt, 2);
    rt.click("networth/account/edit");
    frames(rt, 2);
}

#[test]
fn a_card_is_added_with_a_limit_edited_and_cleared() {
    let dir = TempDir::new("credit-limit");
    let mut app = App::new(Data::new_file(), Some(store(&dir.0)), demo::today());
    app.route = Route::NetWorth;
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.click("networth/add-account");
    frames(&mut rt, 2);
    type_text(&mut rt, "Everyday Visa");
    assert!(rt.find(LIMIT).is_none(), "cash has no limit");
    pick(&mut rt, "networth/add", AccountCategory::CreditCard);
    // Tab goes from the category to the balance, then to the limit beside it.
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "2,400");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "6000");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(rt.state.networth.add.is_none(), "saved and closed");
    assert_eq!(account(&rt, "Everyday Visa").credit_limit, Some(Money::from_units(6_000)));
    assert_eq!(said(&rt, "networth/overview/credit/used").as_deref(), Some("Used: $2,400.00"));
    assert_eq!(said(&rt, "networth/overview/credit/limit").as_deref(), Some("Total credit limit: $6,000.00"));
    assert_eq!(said(&rt, "networth/overview/credit/utilization").as_deref(), Some("Total utilization: 40.0%"));
    assert!(shows_text(&rt.accessibility_json(), "Latest snapshot · Nov"));

    open_edit(&mut rt, "Everyday Visa");
    retype(&mut rt, EDIT_LIMIT, "12000");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(rt.state.networth.edit.is_none());
    assert_eq!(said(&rt, "networth/account/utilization").as_deref(), Some("Utilization: 20.0%"));
    assert_eq!(said(&rt, "networth/account/credit-limit").as_deref(), Some("Credit limit: $12,000.00"));
    rt.state.flush();
    assert_eq!(saved(&dir.0, "Home").accounts[0].credit_limit, Some(Money::from_units(12_000)));

    open_edit(&mut rt, "Everyday Visa");
    retype(&mut rt, EDIT_LIMIT, "");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert_eq!(account(&rt, "Everyday Visa").credit_limit, None);
    assert_eq!(said(&rt, "networth/account/credit-limit"), None);
    rt.update(|s, _| s.close_account());
    frames(&mut rt, 2);
    assert!(node(&rt.accessibility_json(), "networth/overview/credit").is_none(), "the band goes with the last limit");
}

#[test]
fn a_limit_must_be_an_amount_above_zero() {
    let mut rt = shown(cards(None));
    rt.click("networth/add-account");
    frames(&mut rt, 2);
    type_text(&mut rt, "Everyday Visa");
    pick(&mut rt, "networth/add", AccountCategory::CreditCard);
    let accounts = rt.state.data.accounts.len();
    for (typed, why) in [("0", "Enter an amount above zero."), ("-500", "Enter an amount above zero."), ("lots", "Enter a number, like 1,234.50.")] {
        retype(&mut rt, LIMIT, typed);
        press(&mut rt, Key::Enter);
        frames(&mut rt, 2);
        let tree = rt.accessibility_json();
        assert!(shows_text(&tree, why), "{typed}");
        assert!(node(&tree, LIMIT).and_then(|n| node(n, "input")).is_some_and(|n| has_state(n, "invalid")), "{typed}");
        assert_eq!(rt.state.data.accounts.len(), accounts, "{typed}");
    }
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    open_edit(&mut rt, "Visa Signature");
    retype(&mut rt, EDIT_LIMIT, "0");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.edit.is_some() && shows_text(&rt.accessibility_json(), "Enter an amount above zero."));
    assert_eq!(account(&rt, "Visa Signature").credit_limit, Some(Money::from_units(6_000)));
}

#[test]
fn a_limit_hidden_by_the_category_neither_blocks_nor_changes_the_save() {
    let mut rt = shown(cards(None));
    rt.click("networth/add-account");
    frames(&mut rt, 2);
    type_text(&mut rt, "Savings");
    pick(&mut rt, "networth/add", AccountCategory::CreditCard);
    retype(&mut rt, LIMIT, "lots");
    pick(&mut rt, "networth/add", AccountCategory::Cash);
    assert!(rt.find(LIMIT).is_none());
    rt.click("networth/add/submit");
    frames(&mut rt, 2);
    assert_eq!((account(&rt, "Savings").category, account(&rt, "Savings").credit_limit), (AccountCategory::Cash, None));

    // To a loan and back leaves what was typed; saved as a loan, the limit goes.
    open_edit(&mut rt, "Visa Signature");
    retype(&mut rt, EDIT_LIMIT, "7,000");
    pick(&mut rt, "networth/edit", AccountCategory::Loan);
    assert!(rt.find(EDIT_LIMIT).is_none());
    pick(&mut rt, "networth/edit", AccountCategory::CreditCard);
    assert!(rt.find(EDIT_LIMIT).is_some());
    rt.click("networth/edit/submit");
    frames(&mut rt, 2);
    assert_eq!(account(&rt, "Visa Signature").credit_limit, Some(Money::from_units(7_000)));
    open_edit(&mut rt, "Visa Signature");
    pick(&mut rt, "networth/edit", AccountCategory::Loan);
    rt.click("networth/edit/submit");
    frames(&mut rt, 2);
    assert_eq!((account(&rt, "Visa Signature").category, account(&rt, "Visa Signature").credit_limit), (AccountCategory::Loan, None));
}

#[test]
fn add_another_clears_the_limit_and_keeps_the_category() {
    let mut rt = shown(Data::new_file());
    rt.update(|s, _| s.open_add_account());
    frames(&mut rt, 2);
    type_text(&mut rt, "Everyday Visa");
    pick(&mut rt, "networth/add", AccountCategory::CreditCard);
    retype(&mut rt, LIMIT, "6000");
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::CMD });
    frames(&mut rt, 2);
    assert_eq!(account(&rt, "Everyday Visa").credit_limit, Some(Money::from_units(6_000)));
    let form = rt.state.networth.add.as_ref().expect("still open");
    assert_eq!((form.category, form.credit_limit.edit.text.as_str()), (AccountCategory::CreditCard, ""));
    assert!(shows_text(&rt.accessibility_json(), "everything else is cleared"));
    type_text(&mut rt, "Store card");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert_eq!(account(&rt, "Store card").credit_limit, None);
}

#[test]
fn the_overview_says_what_a_partial_total_covers_and_when_there_is_none() {
    let mut rt = shown(cards(None));
    assert_eq!(said(&rt, "networth/overview/credit/limit").as_deref(), Some("Total credit limit: $20,000.00"));
    assert_eq!(said(&rt, "networth/overview/credit/utilization").as_deref(), Some("Total utilization: 15.9% of $16,000.00 used"));
    rt.update(|s, _| {
        let ids: Vec<_> = s.data.accounts.iter().filter(|a| a.name != "Store card").map(|a| a.id).collect();
        ids.into_iter().for_each(|id| s.data.set_credit_limit(id, None));
    });
    frames(&mut rt, 2);
    assert_eq!(said(&rt, "networth/overview/credit/used").as_deref(), Some("Used: unavailable"));
    assert_eq!(said(&rt, "networth/overview/credit/limit").as_deref(), Some("Total credit limit: $4,000.00"));
    assert_eq!(said(&rt, "networth/overview/credit/utilization").as_deref(), Some("Total utilization: unavailable"));
    // That card's own page has its limit and nothing to compare it with.
    let store = account(&rt, "Store card").id;
    rt.update(move |s, _| s.open_account(store));
    frames(&mut rt, 2);
    assert_eq!(said(&rt, "networth/account/credit-limit").as_deref(), Some("Credit limit: $4,000.00"));
    assert_eq!(said(&rt, "networth/account/utilization"), None);
}

#[test]
fn saving_an_unchanged_limit_changes_nothing_and_a_changed_one_is_saved() {
    let dir = TempDir::new("credit-limit-unchanged");
    let mut app = App::new(cards(None), Some(store(&dir.0)), demo::today());
    app.route = Route::NetWorth;
    let mut rt = runtime(app);
    rt.frame(0.0);
    for (typed, changed) in [("6,000", false), ("6,500", true)] {
        open_edit(&mut rt, "Visa Signature");
        retype(&mut rt, EDIT_LIMIT, typed);
        // Looked at before the next frame hands the change to the store.
        rt.update(move |s, _| {
            assert!(!s.is_dirty() && s.submit_edit_account(), "{typed}");
            assert_eq!(s.is_dirty(), changed, "{typed}");
        });
        frames(&mut rt, 2);
    }
    rt.state.flush();
    let visa = saved(&dir.0, "Home").accounts.into_iter().find(|a| a.name == "Visa Signature").expect("saved");
    assert_eq!(visa.credit_limit, Some(Money::from_units(6_500)));
}

#[test]
fn an_archived_card_shows_neither_figure_on_its_page() {
    let mut rt = shown(cards(None));
    let visa = account(&rt, "Visa Signature").id;
    rt.update(move |s, _| s.open_account(visa));
    frames(&mut rt, 2);
    assert!(said(&rt, "networth/account/utilization").is_some() && said(&rt, "networth/account/credit-limit").is_some());
    rt.update(move |s, _| s.data.set_archived(visa, true));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "networth/account/summary").is_some(), "still on its page");
    assert!(!shows_text(&tree, "Utilization") && !shows_text(&tree, "Credit limit"));
}

/// The colour of `words` as drawn inside the element `key`.
fn ink(rt: &Runtime<App>, key: &str, words: &str) -> Option<rune::Color> {
    let all = rt.elements();
    let inside = |i: usize| std::iter::successors(Some(i), |i| all[*i].parent).any(|i| all[i].key.as_deref() == Some(key));
    let i = (0..all.len()).find(|i| all[*i].text.as_deref() == Some(words) && inside(*i)).unwrap_or_else(|| panic!("{words} in {key}"));
    all[i].text_color
}

#[test]
fn over_the_limit_is_red_and_at_it_is_not() {
    let loss = crate::ui::loss(&crate::ui::theme::kit(false));
    let page = "networth/account/utilization";
    for (cents, words, red) in [(400_000, "100%", false), (400_001, ">100%", true), (432_000, "108%", true), (-12_000, "0.0%", false)] {
        let mut rt = shown(cards(Some(Money::from_cents(cents))));
        let store = account(&rt, "Store card").id;
        rt.update(move |s, _| s.open_account(store));
        frames(&mut rt, 2);
        assert_eq!(ink(&rt, page, words) == Some(loss), red, "{cents} cents");
        assert_eq!(said(&rt, page), Some(format!("Utilization: {words}")));
    }
    // The total, from what the third card can owe before all three are at their limits.
    let band = "networth/overview/credit/utilization";
    let others = cards(Some(Money::ZERO)).credit_summary().and_then(|c| c.utilization).expect("three balances");
    for (cents, words, red) in [(0, "100%", false), (1, ">100%", true)] {
        let rt = shown(cards(Some(others.limit - others.used + Money::from_cents(cents))));
        assert_eq!(ink(&rt, band, words) == Some(loss), red, "{cents} cents over");
        assert_eq!(said(&rt, band), Some(format!("Total utilization: {words}")));
    }
}

#[test]
fn a_huge_limit_is_short_on_screen_and_whole_when_read_out() {
    let mut data = cards(None);
    let visa = data.accounts.iter().find(|a| a.name == "Visa Signature").map(|a| a.id).unwrap_or_default();
    data.set_credit_limit(visa, Some(Money::from_units(12_000_000_000)));
    let rt = shown(data);
    let drawn: Vec<_> = rt.elements().iter().filter_map(|e| e.text.clone()).collect();
    assert!(drawn.iter().any(|t| t == "of $12B used"), "{drawn:?}");
    let band = said(&rt, "networth/overview/credit/utilization");
    assert_eq!(band.as_deref(), Some("Total utilization: 0.0% of $12,000,010,000.00 used"));
}

#[test]
fn deleting_a_card_says_its_limit_goes_too() {
    let mut rt = shown(cards(None));
    let store = account(&rt, "Store card").id;
    rt.update(move |s, _| s.networth.delete_account = Some(store));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "This can't be undone. Its credit limit will also be removed."), "{tree}");
    assert!(!shows_text(&tree, "nothing else changes"));
    rt.update(move |s, _| {
        let (from, to) = (s.data.snapshots[0].id, s.data.snapshots[1].id);
        s.data.set_paid_in(store, from, to, Some(Money::from_units(50)), None);
    });
    frames(&mut rt, 2);
    let both = "Its credit limit, its amounts between snapshots and the costs of its holdings will also be removed.";
    assert!(shows_text(&rt.accessibility_json(), both));
}
