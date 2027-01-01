//! Headless tests for Retirement: the three things it asks for, the answer, what counts and
//! how it's taxed, other income, a partner, and input that can't be used.

use rune::{Key, KeyEvent, Mods, Runtime};

use super::Input;
use crate::app::{App, Route};
use crate::model::retire::TaxTreatment;
use crate::model::{AccountId, Data, Money, demo, demo_more};
use crate::testutil::{TempDir, frames, node, press, runtime, saved, shows_text, store, type_text};

fn tall(data: Data) -> Runtime<App> {
    let app = App::scene(data, Route::Retirement);
    let mut rt = crate::rune_app().init(move || app).headless_runtime((1180.0, 2600.0), rune::Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    rt
}

fn name_of(rt: &Runtime<App>, key: &str) -> String {
    let tree = rt.accessibility_json();
    node(&tree, key).and_then(|n| n["name"].as_str()).unwrap_or_else(|| panic!("{key} isn't shown")).to_owned()
}

fn id(rt: &Runtime<App>, name: &str) -> AccountId {
    rt.state.data.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("no account {name}"))
}

#[test]
fn three_things_typed_give_an_answer_from_the_books_accounts_and_are_saved() {
    let dir = TempDir::new("retire");
    let mut rt = runtime(App::new(demo::data(), Some(store(&dir.0)), demo::today()));
    rt.frame(0.0);
    rt.key(KeyEvent { key: Key::Command('7'), mods: Mods::CMD });
    frames(&mut rt, 2);
    assert_eq!(rt.state.route, Route::Retirement);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Tell it three things") && shows_text(&tree, "not financial or tax advice"));
    assert!(node(&tree, "retirement/verdict").is_none());
    // Age, Tab, the age to retire at, Tab, spending.
    rt.update(|_, tx| tx.focus("retirement/in/age-0", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "42");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "65");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "5,500");
    press(&mut rt, Key::Enter);
    let d = &rt.state.data;
    assert_eq!(d.retire.people.iter().map(|p| (p.born, p.retire_age)).collect::<Vec<_>>(), [(1984, 65)]);
    assert_eq!(d.retire.monthly_spend, Money::from_cents(550_000));
    let a = d.retirement_answer(demo::today()).unwrap_or_else(|| panic!("ready"));
    // It starts from this book's accounts: the counted ones' latest balances.
    let counted: Money = d.retirement_pots().iter().map(|p| Money::from_units_f64(p.start.balance)).sum();
    assert_eq!(a.asked.rows[0].start, counted);
    assert_eq!(name_of(&rt, "retirement/counted-total"), format!("Counted toward retirement: {}", counted.format(crate::model::MoneyFmt::visible("$"))));
    let verdict = name_of(&rt, "retirement/verdict");
    match a.asked.runs_out_at {
        None => assert_eq!(verdict, "On track to retire at 65"),
        Some(age) => {
            assert_eq!(verdict, "Shortfall if you retire at 65");
            assert_eq!(name_of(&rt, "retirement/outcome"), format!("Your savings run out at age {age}"));
        }
    }
    assert_eq!(name_of(&rt, "retirement/at-retirement"), format!("saved by 2049, in today's money: {}", a.asked.at_retirement.format(crate::model::MoneyFmt::visible("$"))));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "The 4% rule, as a cross-check: 25 times a year's spending is $1,650,000"));
    assert!(shows_text(&tree, "Money is spent in a fixed order"));
    assert!(node(&tree, "retirement/year-2049").is_some());

    rt.state.flush();
    assert_eq!(saved(&dir.0, "Home").retire, rt.state.data.retire);
}

#[test]
fn the_answer_follows_the_model_and_says_the_earliest_age() {
    let rt = tall(demo_more::retiring());
    let d = &rt.state.data;
    let a = d.retirement_answer(demo::today()).unwrap_or_else(|| panic!("ready"));
    let earliest = a.earliest.unwrap_or_else(|| panic!("some age works"));
    let earliest = earliest[0];
    assert!(a.asked.lasts() && earliest < 65, "the demo plan works with room to spare: {earliest}");
    assert_eq!(name_of(&rt, "retirement/verdict"), "On track to retire at 65");
    assert_eq!(name_of(&rt, "retirement/outcome"), "Your savings last to age 95");
    assert_eq!(name_of(&rt, "retirement/earliest"), format!("With these assumptions, you could retire as early as {earliest}."));
    assert_eq!(name_of(&rt, "retirement/left"), format!("left at 95: {}", a.asked.left().format(crate::model::MoneyFmt::visible("$"))));
    for y in &a.asked.rows {
        assert_eq!(name_of(&rt, &format!("retirement/year-{}", y.year)), format!("{}, age {}: {} at the end", y.year, y.ages[0], y.end.format(crate::model::MoneyFmt::visible("$"))));
    }
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());

    // Asking for too much too soon: it says when the money runs out and what would work.
    let mut d = demo_more::retiring();
    d.retire.monthly_spend = Money::from_cents(900_000);
    d.retire.people[0].retire_age = 52;
    let rt = tall(d);
    let a = rt.state.data.retirement_answer(demo::today()).unwrap_or_else(|| panic!("ready"));
    let out = a.asked.runs_out_at.unwrap_or_else(|| panic!("it can't last"));
    assert_eq!(name_of(&rt, "retirement/verdict"), "Shortfall if you retire at 52");
    assert_eq!(name_of(&rt, "retirement/outcome"), format!("Your savings run out at age {out}"));
    let tree = rt.accessibility_json();
    match a.earliest {
        Some(e) => assert!(shows_text(&tree, &format!("The earliest that works is {} years later, at {}.", e[0] - 52, e[0]))),
        None => assert!(shows_text(&tree, "No retirement age up to 95 makes the money last")),
    }
    let short = a.asked.rows.iter().find(|y| !y.unmet.is_zero()).unwrap_or_else(|| panic!("a short year"));
    assert!(name_of(&rt, &format!("retirement/year-{}", short.year)).ends_with(", short"));
}

#[test]
fn accounts_are_ticked_and_their_tax_treatment_asked_for_here() {
    let mut rt = tall(demo_more::retiring());
    let (home, roth, brokerage, mortgage) = (id(&rt, "Home"), id(&rt, "Roth IRA"), id(&rt, "Brokerage"), id(&rt, "Mortgage"));
    let d = &rt.state.data;
    // The guesses: not the house or the car; debts aren't listed; a Roth isn't taxed.
    let at = |id: AccountId| d.account(id).unwrap_or_else(|| panic!("account"));
    assert!(!d.counts_toward_retirement(at(home)) && d.counts_toward_retirement(at(roth)));
    assert_eq!((at(roth).tax, at(roth).tax_treatment(), at(brokerage).tax_treatment()), (None, TaxTreatment::Free, TaxTreatment::Taxable));
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("retirement/account-{mortgage}")).is_none());
    assert!(shows_text(&tree, "a guess"));
    let before = d.retirement_answer(demo::today()).map(|a| a.asked.at_retirement).unwrap_or_default();
    // Tick the house: it counts, and the answer moves.
    rt.click(&format!("retirement/account-{home}/counts"));
    frames(&mut rt, 2);
    let d = &rt.state.data;
    assert!(d.counts_toward_retirement(at_now(d, home)));
    assert!(d.retirement_answer(demo::today()).map(|a| a.asked.at_retirement).unwrap_or_default() > before);
    // Untick it again from the keyboard (Space on the tick).
    rt.update(move |_, tx| tx.focus(format!("retirement/account-{home}/counts"), true));
    frames(&mut rt, 1);
    press(&mut rt, Key::Text(" ".into()));
    frames(&mut rt, 2);
    assert!(!rt.state.data.counts_toward_retirement(at_now(&rt.state.data, home)));
    // Say the brokerage account isn't taxed: it's remembered on the account.
    rt.click(&format!("retirement/account-{brokerage}/tax/segment2"));
    frames(&mut rt, 2);
    assert_eq!(at_now(&rt.state.data, brokerage).tax, Some(TaxTreatment::Free));
    assert!(rt.state.is_dirty() || !rt.state.saves());
}

fn at_now(d: &Data, id: AccountId) -> &crate::model::Account {
    d.account(id).unwrap_or_else(|| panic!("account"))
}

#[test]
fn other_income_is_added_edited_and_removed() {
    let mut rt = tall(demo_more::retiring());
    let before = rt.state.data.retirement_answer(demo::today()).map(|a| a.asked.left()).unwrap_or_default();
    rt.click("retirement/incomes/add");
    frames(&mut rt, 3);
    assert!(crate::menu::dialog_open(&rt.state));
    // Name, Tab, a month, Tab, from age, Tab, until age (left empty: for life); Enter.
    type_text(&mut rt, "Pension");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "850");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "65");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(rt.state.retirement.income_form.is_none());
    let line = rt.state.data.retire.incomes.last().cloned().unwrap_or_else(|| panic!("a line"));
    assert_eq!((line.name.as_str(), line.monthly, line.from_age, line.to_age, line.taxed), ("Pension", Money::from_cents(85_000), 65, None, true));
    assert_eq!(name_of(&rt, &format!("retirement/income-{}", line.id)), "Pension, $850.00 a month, from 65, for life · taxed as income");
    assert!(rt.state.data.retirement_answer(demo::today()).map(|a| a.asked.left()).unwrap_or_default() > before, "more is left");
    // Edit it from its row: until 75, not taxed.
    rt.click(&format!("retirement/income-{}", line.id));
    frames(&mut rt, 3);
    rt.update(|s, _| {
        if let Some(f) = &mut s.retirement.income_form {
            f.to.set_text("60");
            f.taxed = false;
        }
    });
    rt.click("retirement/income-form/submit");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "Enter a later age than it starts at"));
    rt.update(|s, _| {
        if let Some(f) = &mut s.retirement.income_form {
            f.to.set_text("75");
        }
    });
    rt.click("retirement/income-form/submit");
    frames(&mut rt, 3);
    let now = rt.state.data.retire.incomes.iter().find(|i| i.id == line.id).cloned().unwrap_or_else(|| panic!("still there"));
    assert_eq!((now.to_age, now.taxed), (Some(75), false));
    // Remove it.
    rt.update(move |s, _| s.open_edit_income(line.id));
    frames(&mut rt, 3);
    rt.click("retirement/income-form/remove");
    frames(&mut rt, 3);
    assert!(rt.state.data.retire.incomes.iter().all(|i| i.id != line.id));
}

#[test]
fn a_partner_is_added_and_removed_and_bad_input_is_refused_under_its_field() {
    let mut rt = tall(demo_more::retiring());
    rt.click("retirement/add-partner");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.retire.people.len(), 2);
    rt.update(|_, tx| tx.focus("retirement/in/age-1", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "38");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "58");
    press(&mut rt, Key::Enter);
    let p = rt.state.data.retire.people[1].clone();
    assert_eq!((demo::today().year() - p.born, p.retire_age), (38, 58));
    let a = rt.state.data.retirement_answer(demo::today()).unwrap_or_else(|| panic!("ready"));
    assert_eq!(a.asked.years_to_retire, 23, "retired once both are: you at 65");
    assert_eq!(a.asked.rows.len(), 57, "until the younger is 95");
    assert!(name_of(&rt, "retirement/verdict").contains("at 65, with your partner retiring at 58"));
    assert!(name_of(&rt, "retirement/year-2026").starts_with("2026, age 42 & 38"));
    rt.click("retirement/remove-partner");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.retire.people.len(), 1);
    assert!(node(&rt.accessibility_json(), "retirement/in/age-1").is_none());

    // A retirement age already passed, and a tax rate over 100: refused, the old values stand.
    for (input, typed, said) in [
        (Input::RetireAge(0), "30", "That age has passed"),
        (Input::IncomeTax, "150", "Enter a percentage from 0 to 100."),
        (Input::EndAge, "old", "Enter an age from 50 to 120."),
        (Input::Spend, "12.345", "Use at most two decimal places."),
    ] {
        rt.update(move |s, _| s.retirement_type(input, typed));
        frames(&mut rt, 2);
        assert!(shows_text(&rt.accessibility_json(), said), "{said}");
    }
    let r = &rt.state.data.retire;
    assert_eq!((r.people[0].retire_age, r.income_tax_bp, r.end_age, r.monthly_spend), (65, 2_200, 95, Money::from_cents(550_000)));
}

#[test]
fn a_book_without_assets_says_where_to_start() {
    let mut rt = runtime(App::scene(Data::new_file(), Route::Retirement));
    rt.frame(0.0);
    assert!(shows_text(&rt.accessibility_json(), "No accounts to retire on"));
    rt.click("retirement/start");
    frames(&mut rt, 3);
    assert_eq!(rt.state.route, Route::NetWorth);
    assert!(rt.state.networth.add.is_some());
}

#[test]
fn an_archived_account_with_a_balance_is_in_the_tick_list_and_nothing_tested_isnt_a_yes() {
    let mut data = demo_more::retiring();
    let old = data.add_account("Old 401(k)", crate::model::AccountCategory::Retirement);
    let on = data.latest_snapshot().map(|s| s.date).unwrap_or_else(demo::today);
    data.record_balance(on, old, Money::from_cents(50_000_000));
    data.set_archived(old, true);
    let starts = Money::from_units_f64(data.retirement_pots().iter().map(|p| p.start.balance).sum());
    let mut rt = tall(data);
    // The plan starts from it, so it is listed (marked archived) and the total says so.
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("retirement/account-{old}")).is_some());
    assert!(shows_text(&tree, "archived, still has a balance"));
    assert_eq!(name_of(&rt, "retirement/counted-total"), format!("Counted toward retirement: {}", starts.format(crate::model::MoneyFmt::visible("$"))));
    // And it can be unticked: the total and the plan drop by its half a million.
    rt.update(move |s, _| s.set_counts_toward_retirement(old, false));
    frames(&mut rt, 2);
    let after = Money::from_units_f64(rt.state.data.retirement_pots().iter().map(|p| p.start.balance).sum());
    assert_eq!(after, starts - Money::from_cents(50_000_000));
    assert_eq!(name_of(&rt, "retirement/counted-total"), format!("Counted toward retirement: {}", after.format(crate::model::MoneyFmt::visible("$"))));
    assert!(shows_text(&rt.accessibility_json(), "Debts never count; the house and the car count only if you tick them."));
    // Retiring at the age the money has to last to: nothing is tested, and it doesn't say yes.
    rt.update(|s, _| {
        s.edit(|d| {
            if let Some(p) = d.retire.people.first_mut() {
                p.retire_age = d.retire.end_age;
            }
        });
    });
    frames(&mut rt, 2);
    let verdict = name_of(&rt, "retirement/verdict");
    assert!(verdict.starts_with("Nothing to test") && !verdict.contains("works"), "{verdict}");
}

#[test]
fn the_total_is_what_the_plan_starts_from_and_nothing_tested_shows_no_left_at() {
    // An overdrawn account: the total leaves it out, as the plan does, and the page says so.
    let mut data = demo_more::retiring();
    let overdrawn = data.add_account("Overdrawn", crate::model::AccountCategory::Cash);
    let on = data.latest_snapshot().map(|s| s.date).unwrap_or_else(demo::today);
    let before = data.retirement_counted();
    data.record_balance(on, overdrawn, Money::from_cents(-100_000));
    let starts = data.retirement_answer(demo::today()).map(|a| a.asked.rows[0].start).unwrap_or_default();
    let mut rt = tall(data);
    assert_eq!(name_of(&rt, "retirement/counted-total"), format!("Counted toward retirement: {}", before.format(crate::model::MoneyFmt::visible("$"))));
    assert_eq!(starts, before, "the plan's first year starts from the same figure");
    assert!(shows_text(&rt.accessibility_json(), "An overdrawn account counts as nothing"));
    // "left at 95" is there for a plan that was tested…
    assert!(node(&rt.accessibility_json(), "retirement/left").is_some());
    // …and not when retiring past the end age: the rows stop at the retirement age, so the
    // last one isn't the balance at the end age.
    rt.update(|s, _| {
        s.edit(|d| {
            d.retire.end_age = 70;
            if let Some(p) = d.retire.people.first_mut() {
                p.retire_age = 80;
            }
        });
    });
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(name_of(&rt, "retirement/verdict").starts_with("Nothing to test"));
    assert!(node(&tree, "retirement/left").is_none() && !shows_text(&tree, "left at 70"));
}

#[test]
fn someone_past_their_retirement_age_retires_now_and_nothing_says_later() {
    // 70 this year, with "retire at 65" still in the field, spending little enough to last.
    let mut data = demo_more::retiring();
    data.retire.people[0].born = demo::today().year() - 70;
    data.retire.people[0].retire_age = 65;
    data.retire.monthly_spend = Money::from_cents(200_000);
    assert!(data.retirement_answer(demo::today()).is_some_and(|a| a.asked.lasts() && a.earliest == Some(vec![70])));
    let mut rt = tall(data);
    // It used to say "On track to retire at 65" and "The earliest that works is 5 years
    // later, at 70".
    assert_eq!(name_of(&rt, "retirement/verdict"), "On track to retire now (at 70)");
    assert_eq!(name_of(&rt, "retirement/earliest"), "The age to retire at, 65, has passed, so the test retires you now. Now is the earliest there is.");
    // Spending far more: retiring now doesn't work, and a later age isn't counted from 65.
    rt.update(|s, _| s.edit(|d| d.retire.monthly_spend = Money::from_cents(3_000_000)));
    frames(&mut rt, 2);
    let (verdict, line) = (name_of(&rt, "retirement/verdict"), name_of(&rt, "retirement/earliest"));
    assert_eq!(verdict, "Shortfall if you retire now (at 70)");
    assert!(name_of(&rt, "retirement/outcome").starts_with("Your savings run out at age"));
    assert!(line.starts_with("The age to retire at, 65, has passed, so the test retires you now."), "{line}");
    assert!(!line.contains("later, at 70") && !line.contains("later, now"), "{line}");
    // Someone whose age hasn't come reads as before.
    rt.update(|s, _| {
        s.edit(|d| {
            d.retire.monthly_spend = Money::from_cents(550_000);
            d.retire.people[0].born = demo::today().year() - 42;
        });
    });
    frames(&mut rt, 2);
    assert_eq!(name_of(&rt, "retirement/verdict"), "On track to retire at 65");
}

#[test]
fn removing_the_partner_takes_their_income_lines_with_them() {
    use crate::model::retire::Income;
    let mut data = demo_more::retiring();
    let like = data.retire.people[0].clone();
    data.retire.people.push(like);
    let id = data.new_id();
    data.retire.incomes.push(Income { id, name: "Their pension".into(), monthly: Money::from_cents(200_000), person: 1, from_age: 65, to_age: None, taxed: false });
    let mine = data.retire.incomes.iter().filter(|i| i.person == 0).count();
    let mut rt = tall(data);
    rt.click("retirement/remove-partner");
    frames(&mut rt, 2);
    let r = &rt.state.data.retire;
    assert_eq!(r.people.len(), 1);
    assert!(r.incomes.iter().all(|i| i.person == 0), "a pension of theirs isn't read at your age: {:?}", r.incomes);
    assert_eq!(r.incomes.len(), mine, "your own lines stay");
}

#[test]
fn the_last_chart_point_matches_the_final_year_and_try_age_recalculates_the_plan() {
    let mut rt = runtime(App::scene(demo_more::retiring(), Route::Retirement));
    rt.frame(0.0);
    let a = rt.state.data.retirement_answer(demo::today()).unwrap_or_else(|| panic!("plan"));
    assert_eq!(a.earliest, Some(vec![63]));
    let end = name_of(&rt, &format!("retirement/chart-band-{}", a.asked.rows.len()));
    assert!(end.contains("2079, age 95") && end.ends_with(&a.asked.left().format_compact(crate::model::MoneyFmt::visible("$"))), "{end}");
    assert!(shows_text(&rt.accessibility_json(), "Your projected savings at 65 are $13,208 above that amount."));
    rt.click("retirement/try-age");
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.retire.people[0].retire_age, 63);
    assert!(rt.find("retirement/try-age").is_none());
    assert_eq!(name_of(&rt, "retirement/verdict"), "On track to retire at 63");
    rt.click("retirement/in/retire-0/up");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.retire.people[0].retire_age, 64);
    rt.update(|_, tx| tx.focus("retirement/in/retire-0", false));
    frames(&mut rt, 2);
    press(&mut rt, Key::Up);
    assert_eq!(rt.state.retirement_preview().people[0].retire_age, 65);
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.retirement_preview().people[0].retire_age, 64);
}

#[test]
fn detail_shortcuts_reveal_their_sections_and_add_income_opens_from_the_toolbar() {
    for (trigger, destination) in [
        ("retirement/show-years", "retirement/years-head"),
        ("retirement/show-accounts", "retirement/accounts"),
        ("retirement/show-incomes", "retirement/incomes/add"),
        ("retirement/how", "retirement/assumptions"),
    ] {
        let mut rt = runtime(App::scene(demo_more::retiring(), Route::Retirement));
        rt.frame(0.0);
        rt.click(trigger);
        frames(&mut rt, 3);
        assert_eq!(crate::testutil::focused_key(&rt).as_deref(), Some(destination), "{trigger}");
        let (_, y) = rt.find(destination).unwrap_or_else(|| panic!("missing {destination}"));
        assert!((65.0..760.0).contains(&y), "{destination} at {y}");
    }
    let mut rt = runtime(App::scene(demo_more::retiring(), Route::Retirement));
    rt.frame(0.0);
    rt.click("retirement/add-income");
    frames(&mut rt, 3);
    assert!(rt.state.retirement.income_form.is_some());
}

#[test]
fn typing_the_first_plan_at_minimum_width_keeps_the_field_in_view() {
    let app = App::scene(demo::data(), Route::Retirement);
    let mut rt = crate::rune_app().init(move || app).headless_runtime((860.0, 560.0), rune::Env::new(true, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    rt.click("retirement/in/age-0");
    frames(&mut rt, 2);
    type_text(&mut rt, "42");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "65");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "5,500");
    frames(&mut rt, 20);
    assert_eq!(rt.state.retirement_preview().monthly_spend, Money::from_cents(550_000));
    assert!(rt.find("retirement/verdict").is_some());
    let (_, y) = rt.find("retirement/in/spend").unwrap_or_else(|| panic!("missing spending"));
    assert!((80.0..544.0).contains(&y), "spending scrolled offscreen to {y}");
}

#[test]
fn try_applies_both_earliest_ages_in_either_partner_order() {
    // 60 and 58, typed 65 and 62: each moves earlier until they reach now.
    for (now, asked, suggested) in [([60, 58], [65, 62], [60, 58]), ([58, 60], [62, 65], [58, 60])] {
        let mut d = demo_more::retiring();
        d.retire.monthly_spend = Money::from_units(100);
        d.retire.people = now.iter().zip(asked).map(|(age, retire_age)| crate::model::retire::Retiree {
            name: String::new(), born: demo::today().year() - age, retire_age,
        }).collect();
        let mut rt = tall(d);
        assert!(shows_text(&rt.accessibility_json(), &format!("Try {} & {}", suggested[0], suggested[1])));
        rt.click("retirement/try-age");
        frames(&mut rt, 2);
        let ages = rt.state.data.retire.people.iter().map(|p| p.retire_age).collect::<Vec<_>>();
        assert_eq!(ages, suggested);
        assert!(rt.find("retirement/try-age").is_none());
    }
}

#[test]
fn a_narrow_accounts_list_keeps_the_balance_by_its_name_and_the_tax_choice_below() {
    use crate::ui::theme::TextSize;
    for size in [TextSize::Default, TextSize::Largest] {
        let mut app = App::scene(demo_more::retiring(), Route::Retirement);
        app.text_size = size;
        let mut rt = crate::rune_app().init(move || app)
            .headless_runtime(size.min_window((860.0, 560.0)), rune::Env::new(true, 1.0));
        rt.frame(0.0);
        let checked = format!("retirement/account-{}", id(&rt, "Brokerage"));
        let unchecked = format!("retirement/account-{}", id(&rt, "Home"));
        rt.update(|_, tx| tx.scroll_center_in_instant("retirement/page", "retirement/accounts"));
        frames(&mut rt, 3);
        for key in [&checked, &unchecked] {
            let (_, y) = rt.find(&format!("{key}/counts")).unwrap();
            let (_, amount_y) = rt.find(&format!("{key}/balance")).unwrap();
            assert!((y - amount_y).abs() <= 1.0, "{key} at {y}, balance at {amount_y}");
        }
        let (_, tax_y) = rt.find(&format!("{checked}/tax")).unwrap();
        let (_, amount_y) = rt.find(&format!("{checked}/balance")).unwrap();
        assert!(tax_y > amount_y + 20.0);
    }
}

/// A couple: Alex 56 retiring at 65, Sam 67 with "retire at 65" still typed; Roth money.
fn couple_one_past(saved: i64) -> Data {
    use crate::model::accounts::{AccountCategory, Balance};
    use crate::model::retire::Retiree;
    let mut d = Data::new_file();
    let roth = d.add_account("Roth IRA", AccountCategory::Retirement);
    d.upsert_snapshot(demo::today(), "", vec![Balance { account: roth, amount: Money::from_units(saved), by: Default::default() }]);
    let year = demo::today().year();
    d.retire.people = vec![Retiree { name: "Alex".into(), born: year - 56, retire_age: 65 }, Retiree { name: "Sam".into(), born: year - 67, retire_age: 65 }];
    d.retire.monthly_spend = Money::from_units(4_000);
    d
}

#[test]
fn a_partner_past_their_age_is_retired_now_and_nothing_contradicts_the_verdict() {
    let mut rt = tall(couple_one_past(1_400_000));
    // It said "On track to retire at 65" and then "The earliest that works is 2 years later,
    // at 67" with a "Try 67 & 67" button.
    assert_eq!(name_of(&rt, "retirement/verdict"), "On track to retire at 65, with your partner retiring now (at 67)");
    let a = rt.state.data.retirement_answer(demo::today()).unwrap_or_else(|| panic!("ready"));
    let e = a.earliest.clone().unwrap_or_else(|| panic!("some age works"));
    assert!(e[0] > 56 && e[0] < 65 && e[1] == 67, "{e:?}");
    let line = name_of(&rt, "retirement/earliest");
    assert_eq!(line, format!("Your partner\u{2019}s age to retire at, 65, has passed, so the test retires them now. The earliest you could retire is at {}, with your partner retiring now (at 67).", e[0]));
    assert!(!line.contains("later"));
    assert!(shows_text(&rt.accessibility_json(), &format!("Try {} & 67", e[0])));
    rt.click("retirement/try-age");
    frames(&mut rt, 2);
    let ages: Vec<u32> = rt.state.data.retire.people.iter().map(|p| p.retire_age).collect();
    assert_eq!(ages, e, "the ages the sentence named");
    assert!(rt.find("retirement/try-age").is_none(), "and that is the earliest");
    assert_eq!(name_of(&rt, "retirement/verdict"), format!("On track to retire at {}, with your partner retiring now (at 67)", e[0]));
    assert!(name_of(&rt, "retirement/earliest").ends_with("This is the earliest retirement that covers the full plan."));
    let after = rt.state.data.retirement_answer(demo::today()).unwrap_or_else(|| panic!("ready"));
    assert_eq!(after.asked, crate::model::retire::plan(&rt.state.data.retire, &rt.state.data.retirement_pots(), demo::today().year(), 0));
    assert!(after.asked.lasts());
}

#[test]
fn a_partner_past_their_age_stays_now_when_the_earliest_is_later() {
    // Too little saved: it said "…10 years later, at 75, with your partner retiring at 75" and
    // offered "Try 75 & 75", moving a partner who is already retired.
    let mut rt = tall(couple_one_past(500_000));
    assert_eq!(name_of(&rt, "retirement/verdict"), "Shortfall if you retire at 65, with your partner retiring now (at 67)");
    let a = rt.state.data.retirement_answer(demo::today()).unwrap_or_else(|| panic!("ready"));
    let e = a.earliest.clone().unwrap_or_else(|| panic!("a later age works"));
    assert!(e[0] > 65 && e[1] == 67, "{e:?}");
    let n = e[0] - 65;
    assert_eq!(
        name_of(&rt, "retirement/earliest"),
        format!("Your partner\u{2019}s age to retire at, 65, has passed, so the test retires them now. The earliest that works is {n} years later, at {}, with your partner retiring now (at 67).", e[0])
    );
    assert!(shows_text(&rt.accessibility_json(), &format!("Try {} & 67", e[0])));
    rt.click("retirement/try-age");
    frames(&mut rt, 2);
    let ages: Vec<u32> = rt.state.data.retire.people.iter().map(|p| p.retire_age).collect();
    assert_eq!(ages, e);
    assert!(rt.find("retirement/try-age").is_none());
    assert_eq!(name_of(&rt, "retirement/verdict"), format!("On track to retire at {}, with your partner retiring now (at 67)", e[0]));
}

#[test]
fn a_partner_at_their_age_doesnt_hold_back_one_who_could_retire_now() {
    // Alex 65 with 65 typed, Sam 60 with 65 typed: Sam could retire now, but the page said 65
    // & 65 was the earliest retirement that covers the full plan.
    let mut d = couple_one_past(2_000_000);
    let year = demo::today().year();
    d.retire.people[0].born = year - 65;
    d.retire.people[1].born = year - 60;
    d.retire.monthly_spend = Money::from_units(1_000);
    let mut rt = tall(d);
    assert_eq!(name_of(&rt, "retirement/verdict"), "On track to retire now (at 65), with your partner retiring at 65");
    assert_eq!(name_of(&rt, "retirement/earliest"), "The earliest you could retire is now (at 65), with your partner retiring now (at 60).");
    assert!(shows_text(&rt.accessibility_json(), "Try 65 & 60"));
    rt.click("retirement/try-age");
    frames(&mut rt, 2);
    let ages: Vec<u32> = rt.state.data.retire.people.iter().map(|p| p.retire_age).collect();
    assert_eq!(ages, [65, 60]);
    assert!(rt.find("retirement/try-age").is_none());
    assert_eq!(name_of(&rt, "retirement/verdict"), "On track to retire now (at 65), with your partner retiring now (at 60)");
    assert_eq!(name_of(&rt, "retirement/earliest"), "Now is the earliest there is.");
}

#[test]
fn both_past_and_short_move_later_together_from_now() {
    // 67 and 69, both typed 65, a year short: it offered "Try 68 & 69".
    let mut d = couple_one_past(324_000);
    let year = demo::today().year();
    d.retire.people[0].born = year - 67;
    d.retire.people[1].born = year - 69;
    d.retire.monthly_spend = Money::from_units(1_000);
    d.retire.inflation_bp = 0;
    d.retire.growth_after_bp = 0;
    let mut rt = tall(d);
    assert_eq!(name_of(&rt, "retirement/verdict"), "Shortfall if you retire now (at 67), with your partner retiring now (at 69)");
    assert_eq!(name_of(&rt, "retirement/earliest"), "Both ages to retire at have passed, so the test retires you both now. The earliest that works is 1 year later, at 68, with your partner retiring at 70.");
    assert!(shows_text(&rt.accessibility_json(), "Try 68 & 70"));
    rt.click("retirement/try-age");
    frames(&mut rt, 2);
    assert_eq!(name_of(&rt, "retirement/verdict"), "On track to retire at 68, with your partner retiring at 70");
    assert_eq!(name_of(&rt, "retirement/earliest"), "This is the earliest retirement that covers the full plan.");
    assert!(rt.find("retirement/try-age").is_none());
}

#[test]
fn both_partners_past_their_ages_retire_now() {
    let mut d = couple_one_past(2_000_000);
    d.retire.people[0].born = demo::today().year() - 68;
    let rt = tall(d);
    assert_eq!(name_of(&rt, "retirement/verdict"), "On track to retire now (at 68), with your partner retiring now (at 67)");
    assert_eq!(name_of(&rt, "retirement/earliest"), "Both ages to retire at have passed, so the test retires you both now. Now is the earliest there is.");
    assert!(rt.find("retirement/try-age").is_none());
}

#[test]
fn the_page_says_the_gains_rate_is_on_the_gain_and_how_much_has_a_known_cost() {
    let d = demo_more::retiring();
    let (balance, cost) = d.retirement_gains_cost();
    assert!(balance.is_positive() && cost.is_zero());
    let rt = tall(d.clone());
    let tree = rt.accessibility_json();
    assert!(!shows_text(&tree, "applied to the whole withdrawal"));
    assert!(shows_text(&tree, "The rate on gains is taken only on the gain in what comes out"));
    assert!(shows_text(&tree, &format!("None of the {} in accounts taxed on gains has a known cost, so all of it is treated as gain.", balance.format_whole(crate::model::MoneyFmt::visible("$")))));
    // With a cost on a brokerage holding, the page says how much.
    let mut d = d;
    let brokerage = d.accounts.iter().find(|a| d.counts_toward_retirement(a) && a.tax_treatment() == crate::model::retire::TaxTreatment::Taxable).map(|a| a.id).unwrap_or_else(|| panic!("a brokerage account"));
    d.add_holding(brokerage, crate::model::holdings::HoldingInput { name: "Fund".into(), value: Money::from_units(10_000), cost: Some(Money::from_units(4_000)), ..Default::default() });
    let rt = tall(d);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, &format!("Of the {} in accounts taxed on gains, $4,000 has a known cost from its holdings; the rest is treated as gain.", balance.format_whole(crate::model::MoneyFmt::visible("$")))));
}

#[test]
fn the_known_cost_line_describes_the_balances_the_plan_starts_from() {
    use crate::model::accounts::{AccountCategory, Balance};
    use crate::model::retire::Retiree;
    // An account last recorded before the latest snapshot starts the plan at nothing: its
    // holdings' cost isn't known cost of the $10,000 the plan has (it said "All of").
    let mut d = Data::new_file();
    let a = d.add_account("A", AccountCategory::Investment);
    let b = d.add_account("B", AccountCategory::Investment);
    let bal = |account, units| Balance { account, amount: Money::from_units(units), by: Default::default() };
    d.upsert_snapshot(crate::model::Date::new(2026, 1, 1).unwrap(), "", vec![bal(a, 20_000)]);
    d.upsert_snapshot(crate::model::Date::new(2026, 2, 1).unwrap(), "", vec![bal(b, 10_000)]);
    d.add_holding(a, crate::model::holdings::HoldingInput { name: "A fund".into(), value: Money::from_units(20_000), cost: Some(Money::from_units(15_000)), ..Default::default() });
    d.retire.people.push(Retiree { name: "A".into(), born: 1966, retire_age: 60 });
    d.retire.monthly_spend = Money::from_units(500);
    d.retire.gains_tax_bp = 2_000;
    let rt = tall(d);
    let tree = rt.accessibility_json();
    assert!(!shows_text(&tree, "All of the $10,000 in accounts taxed on gains has a known cost"));
    assert!(shows_text(&tree, "None of the $10,000 in accounts taxed on gains has a known cost, so all of it is treated as gain."));
}
