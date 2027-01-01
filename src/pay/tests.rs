//! Headless tests for Pay: a first person and their payslip by keyboard, a couple's page, what
//! if, salary changes, bonuses, raises, and deleting a person.

use rune::{Key, KeyEvent, Mods, Runtime};

use super::shown;
use crate::app::{App, Route};
use crate::model::pay::{Frequency, LineKind, Value};
use crate::model::{Data, Money, demo, demo_more};
use crate::testutil::{TempDir, focused_key, frames, node, press, runtime, saved, shows_text, store, type_text};

fn usd(units: i64) -> Money {
    Money::from_cents(units * 100)
}

/// The demo couple with every tax typed and no filing status: Pay as it is without the
/// tables. (`tax_tests.rs` has the page with them.)
fn couple() -> Runtime<App> {
    let app = App::scene(demo_more::paid_typed(), Route::Pay);
    let mut rt = crate::rune_app().init(move || app).headless_runtime((1180.0, 1700.0), rune::Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    rt
}

fn name_of(rt: &Runtime<App>, key: &str) -> String {
    let tree = rt.accessibility_json();
    node(&tree, key).and_then(|n| n["name"].as_str()).unwrap_or_else(|| panic!("{key} isn't shown")).to_owned()
}

#[test]
fn salary_comparison_and_household_align_and_bonuses_follow_by_one_gap() {
    let rt = couple();
    let all = rt.elements();
    let item = |key: &str| all.iter().find(|e| e.key.as_deref() == Some(key)).unwrap();
    let comparison = item("pay/what-if-block");
    let household = item("pay/household");
    assert_eq!(comparison.rect[0] + comparison.inset[0], household.rect[0] + household.inset[0]);
    let bottom = |e: &rune::ElementInfo| e.rect[1] + e.rect[3];
    let middle = bottom(item("pay/lines")).max(bottom(household));
    assert!((item("pay/bonuses").rect[1] - middle - crate::ui::theme::SECTION_GAP).abs() < 1.0);
}

#[test]
fn a_first_person_and_their_payslip_are_entered_by_keyboard_and_saved() {
    let dir = TempDir::new("pay");
    let mut rt = runtime(App::new(Data::new_file(), Some(store(&dir.0)), demo::today()));
    rt.frame(0.0);
    // ⌘6 opens Pay; with nobody yet it says what to do first.
    rt.key(KeyEvent { key: Key::Command('6'), mods: Mods::CMD });
    frames(&mut rt, 2);
    assert_eq!(rt.state.route, Route::Pay);
    assert!(shows_text(&rt.accessibility_json(), "No pay yet"));
    rt.click("pay/empty-add");
    frames(&mut rt, 3);
    assert!(crate::menu::dialog_open(&rt.state), "menu commands wait");
    type_text(&mut rt, "Alex");
    press(&mut rt, Key::Tab); // how often: every two weeks to start
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "104,000");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    let p = shown(&rt.state).cloned().unwrap_or_else(|| panic!("a person"));
    assert_eq!((p.name.as_str(), p.frequency, p.salaries.len()), ("Alex", Frequency::EveryTwoWeeks, 1));
    assert_eq!(p.salaries[0].from, demo::today());
    // No lines yet: all of it is taken home, and the page says so.
    assert_eq!(name_of(&rt, "pay/take-home"), "Take-home a year: $104,000.00");
    assert!(shows_text(&rt.accessibility_json(), "No taxes or deductions yet"));

    // The payslip, line after line: Command-Enter saves each and stays for the next.
    rt.click("pay/add-line");
    frames(&mut rt, 3);
    let stay = || KeyEvent { key: Key::Enter, mods: Mods::CMD };
    for (name, rate) in [("Federal tax", "14"), ("State tax", "4.5"), ("Social Security", "6.2%")] {
        type_text(&mut rt, name);
        for _ in 0..3 {
            press(&mut rt, Key::Tab); // comes off (a tax), percentage or amount, the percent
        }
        type_text(&mut rt, rate);
        rt.key(stay());
        frames(&mut rt, 3);
        assert_eq!(focused_key(&rt).as_deref(), Some("input"), "focus is back in Name");
    }
    assert!(shows_text(&rt.accessibility_json(), "Added Social Security · 6.2% of taxable pay. 3 lines added."));
    // A before-tax amount each payday, then Enter saves it and closes.
    rt.update(|s, _| {
        if let Some(f) = &mut s.pay.line_form {
            f.kind = LineKind::BeforeTax;
            f.percent = false;
        }
    });
    frames(&mut rt, 2);
    type_text(&mut rt, "Health insurance");
    rt.update(|_, tx| tx.focus("pay/line-form/amount", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "85");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(rt.state.pay.line_form.is_none());
    let p = shown(&rt.state).cloned().unwrap_or_else(|| panic!("a person"));
    let lines: Vec<(&str, LineKind, Value)> = p.lines.iter().map(|l| (l.name.as_str(), l.kind, l.value)).collect();
    assert_eq!(
        lines,
        [
            ("Federal tax", LineKind::Tax, Value::Percent(1_400)),
            ("State tax", LineKind::Tax, Value::Percent(450)),
            ("Social Security", LineKind::Tax, Value::Percent(620)),
            ("Health insurance", LineKind::BeforeTax, Value::Amount(usd(85))),
        ]
    );
    // Taxable pay 104,000 − 2,210 = 101,790; taxes 24.7% of it, line by line.
    let b = p.breakdown(usd(104_000), 2026);
    assert_eq!(b.taxable, usd(101_790));
    assert_eq!(b.take_home, usd(101_790) - Money::from_cents(1_425_060 + 458_055 + 631_098));
    assert_eq!(name_of(&rt, "pay/net"), format!("Take-home pay: {} a year", b.take_home.format(crate::model::MoneyFmt::visible("$"))));
    assert_eq!(name_of(&rt, "pay/paycheck"), format!("Each payday: {}", p.per_period(b.take_home).format(crate::model::MoneyFmt::visible("$"))));
    assert_eq!(name_of(&rt, "pay/taxable"), "Taxable pay: $101,790.00 a year");

    rt.state.flush();
    let back = saved(&dir.0, "Home");
    assert_eq!(back.pay, rt.state.data.pay);
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn a_couples_page_has_a_household_total_and_a_switch() {
    let mut rt = couple();
    let d = &rt.state.data;
    let h = d.household(demo::today());
    rt.click("pay/household-toggle");
    frames(&mut rt, 2);
    assert!(rt.state.pay.household_details);
    assert_eq!(name_of(&rt, "pay/household-salary"), format!("Household salaries: {}", h.salary.format(crate::model::MoneyFmt::visible("$"))));
    assert_eq!(name_of(&rt, "pay/household-take-home"), format!("Household take-home: {}", h.total().format(crate::model::MoneyFmt::visible("$"))));
    assert_eq!(name_of(&rt, "pay/take-home"), "Take-home a year: $70,043.67", "the payslip worked by hand in the model's tests");
    assert_eq!(name_of(&rt, "pay/paycheck"), "Each payday: $2,693.99");
    // The coming years: the 2028 promotion and the bonuses on top.
    let alex = shown(&rt.state).cloned().unwrap_or_else(|| panic!("alex"));
    for y in alex.outlook(demo::today(), super::YEARS_AHEAD) {
        assert_eq!(name_of(&rt, &format!("pay/year-{}", y.year)), format!("{}: salary {}, take-home {}", y.year, y.salary.format(crate::model::MoneyFmt::visible("$")), y.total().format(crate::model::MoneyFmt::visible("$"))));
    }
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "with 1 year set on its own"));
    assert!(shows_text(&tree, "not tax advice"));
    assert!(node(&tree, "pay/salary-2024-01-15").is_some(), "past salaries are kept with their dates");
    // The other person.
    rt.click("pay/people/segment1");
    frames(&mut rt, 2);
    let sam = shown(&rt.state).cloned().unwrap_or_else(|| panic!("sam"));
    assert_eq!(sam.name, "Sam");
    let take_home = sam.breakdown(usd(68_400), 2026).take_home;
    assert_eq!(name_of(&rt, "pay/take-home"), format!("Take-home a year: {}", take_home.format(crate::model::MoneyFmt::visible("$"))));
    assert_eq!(name_of(&rt, "pay/paycheck"), format!("Each payday: {}", sam.per_period(take_home).format(crate::model::MoneyFmt::visible("$"))));
    assert!(shows_text(&rt.accessibility_json(), "paid monthly"));
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn what_if_runs_the_same_lines_over_another_salary() {
    let mut rt = couple();
    rt.update(|_, tx| tx.focus("pay/what-if", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "120,000");
    let alex = shown(&rt.state).cloned().unwrap_or_else(|| panic!("alex"));
    let b = alex.breakdown(usd(120_000), 2026);
    assert_eq!(b.after_tax, usd(520), "the fixed amounts stay");
    let more = b.take_home - Money::from_cents(7_004_367);
    assert_eq!(name_of(&rt, "pay/what-if-result"), format!("What if: take-home {} a year, {} more than now", b.take_home.format(crate::model::MoneyFmt::visible("$")), more.format_whole(crate::model::MoneyFmt::visible("$"))));
    type_text(&mut rt, "x");
    assert!(shows_text(&rt.accessibility_json(), "Enter a number, like 1,234.50."), "what can't be a salary is said, not computed");
    assert_eq!(rt.state.data.person(alex.id).and_then(|p| p.salary_on(demo::today())).map(|s| s.annual), Some(usd(104_000)), "nothing is saved by trying");
}

#[test]
fn a_salary_change_keeps_the_old_one_with_its_date() {
    let mut rt = couple();
    rt.click("pay/change-salary");
    frames(&mut rt, 3);
    type_text(&mut rt, "110000");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(rt.state.pay.salary_form.is_none());
    let alex = shown(&rt.state).cloned().unwrap_or_else(|| panic!("alex"));
    assert_eq!(alex.salaries.len(), 4);
    assert_eq!(alex.salary_on(demo::today()).map(|s| (s.annual, s.from)), Some((usd(110_000), demo::today())));
    assert_eq!(name_of(&rt, "pay/salary"), "Salary: $110,000.00");
    assert!(node(&rt.accessibility_json(), "pay/salary-2026-03-01").is_some(), "the one before is still listed");
    // An empty amount is refused.
    rt.click("pay/change-salary");
    frames(&mut rt, 3);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.pay.salary_form.is_some() && shows_text(&rt.accessibility_json(), "Enter an amount"));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    // A past salary can be removed; the last one left can't.
    rt.update(|_, tx| tx.scroll_center_in_instant("pay/page", "pay/past"));
    frames(&mut rt, 2);
    rt.click("pay/salary-2024-01-15/remove");
    frames(&mut rt, 2);
    assert_eq!(shown(&rt.state).map(|p| p.salaries.len()), Some(3));
    let mut one = runtime(App::scene(Data::new_file(), Route::Pay));
    one.update(|s, _| {
        s.edit(|d| d.add_person("Jo", Frequency::Monthly, usd(50_000), demo::today()));
        s.remove_salary(demo::today());
    });
    assert_eq!(shown(&one.state).map(|p| p.salaries.len()), Some(1));
}

#[test]
fn bonuses_and_raises_change_the_coming_years() {
    let mut rt = couple();
    let alex = shown(&rt.state).cloned().unwrap_or_else(|| panic!("alex"));
    // A one-off bonus next year, as an amount, by the form.
    rt.update(|s, _| {
        s.open_add_bonus();
        if let Some(f) = &mut s.pay.bonus_form {
            f.name.set_text("Retention");
            f.percent = false;
            f.amount.set_text("8000");
            f.once = true;
            f.year.set_text("2027");
            f.withholding.set_text("25");
        }
    });
    frames(&mut rt, 2);
    rt.click("pay/bonus-form/submit");
    frames(&mut rt, 3);
    let now = shown(&rt.state).cloned().unwrap_or_else(|| panic!("alex"));
    assert_eq!(now.bonuses.len(), alex.bonuses.len() + 1);
    let (before, after) = (alex.outlook(demo::today(), 1), now.outlook(demo::today(), 1));
    assert_eq!(after[1].bonus_net - before[1].bonus_net, usd(6_000), "8,000 less 25% withheld, in 2027 only");
    assert_eq!(after[0].bonus_net, before[0].bonus_net);
    // A bad year and a bad percentage are refused inline.
    rt.update(|s, _| {
        s.open_add_bonus();
        if let Some(f) = &mut s.pay.bonus_form {
            f.once = true;
            f.year.set_text("soon");
        }
        s.submit_bonus();
    });
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Enter a name, like Annual bonus.") && shows_text(&tree, "Enter a year, like 2027.") && shows_text(&tree, "Enter a percentage, like 6.2."));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    // Editing a bonus from its row, and removing it.
    let signing = now.bonuses.iter().find(|b| b.name == "Signing bonus").map(|b| b.id).unwrap_or_default();
    rt.update(|_, tx| tx.scroll_center_in_instant("pay/page", "pay/bonuses"));
    frames(&mut rt, 2);
    rt.click(&format!("pay/bonus-{signing}"));
    frames(&mut rt, 3);
    assert_eq!(rt.state.pay.bonus_form.as_ref().and_then(|f| f.editing), Some(signing));
    rt.click("pay/bonus-form/remove");
    frames(&mut rt, 3);
    assert!(shown(&rt.state).is_some_and(|p| p.bonuses.iter().all(|b| b.id != signing)));

    // Raises: a new usual raise carries to the years that had none of their own.
    rt.update(|s, _| s.open_raises());
    frames(&mut rt, 2);
    let form = rt.state.pay.raise_form.clone().unwrap_or_else(|| panic!("the form"));
    assert_eq!(form.years.iter().map(|(y, d)| (*y, d.value().to_owned())).collect::<Vec<_>>()[..2], [(2027, String::new()), (2028, "8".to_owned())]);
    rt.update(|s, _| {
        if let Some(f) = &mut s.pay.raise_form {
            f.usual.set_text("4");
            f.years[2].1.set_text("0");
        }
    });
    rt.click("pay/raises/submit");
    frames(&mut rt, 3);
    let p = shown(&rt.state).cloned().unwrap_or_else(|| panic!("alex"));
    assert_eq!(p.raise_bp, 400);
    assert_eq!(p.raises.iter().map(|r| (r.year, r.bp)).collect::<Vec<_>>(), [(2028, 800), (2029, 0)]);
    assert_eq!((p.raise_for(2027), p.raise_for(2030)), (400, 400), "years left alone follow the new usual raise");
    // Nonsense is refused.
    rt.update(|s, _| {
        s.open_raises();
        if let Some(f) = &mut s.pay.raise_form {
            f.usual.set_text("lots");
        }
        s.submit_raises();
    });
    frames(&mut rt, 2);
    assert!(rt.state.pay.raise_form.is_some() && shows_text(&rt.accessibility_json(), "Enter a number, like 6.5"));
}

#[test]
fn a_line_is_edited_and_removed_and_a_person_deleted_only_on_purpose() {
    let mut rt = couple();
    let alex = shown(&rt.state).cloned().unwrap_or_else(|| panic!("alex"));
    let parking = alex.lines.iter().find(|l| l.name == "Parking").map(|l| l.id).unwrap_or_default();
    rt.click(&format!("pay/line-{parking}"));
    frames(&mut rt, 3);
    let f = rt.state.pay.line_form.clone().unwrap_or_else(|| panic!("the form"));
    assert_eq!((f.editing, f.kind, f.percent, f.amount.edit.text.as_str()), (Some(parking), LineKind::AfterTax, false, "20.00"));
    assert!(node(&rt.accessibility_json(), "pay/line-form/secondary").is_none(), "no Add another when editing");
    rt.click("pay/line-form/remove");
    frames(&mut rt, 3);
    let now = shown(&rt.state).cloned().unwrap_or_else(|| panic!("alex"));
    assert_eq!(now.lines.len(), alex.lines.len() - 1);
    assert_eq!(name_of(&rt, "pay/take-home"), "Take-home a year: $70,563.67", "520 a year back");

    // Delete person: asked first, and Return is Cancel.
    rt.click("pay/edit-person");
    frames(&mut rt, 3);
    rt.click("pay/person-form/delete");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "Delete Alex's pay?"));
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.pay.people.len(), 2, "Return cancels");
    rt.update(|s, _| s.pay.delete_person = Some(alex.id));
    frames(&mut rt, 2);
    rt.click("pay/delete-person/confirm");
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.pay.people.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Sam"]);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "pay/household").is_none(), "one person: no household strip");
    assert!(node(&tree, "pay/people").is_none());
}

#[test]
fn the_payday_delta_is_the_difference_between_the_two_paychecks() {
    let mut rt = runtime(App::scene(demo_more::paid(), Route::Pay));
    rt.frame(0.0);
    let sam = rt.state.data.pay.people[1].id;
    rt.click("pay/what-if");
    frames(&mut rt, 2);
    type_text(&mut rt, "120,000");
    assert_eq!(name_of(&rt, "pay/what-if-delta"), "+$382.08");
    assert!(shows_text(&rt.accessibility_json(), "$3,068.75"));
    rt.click(&format!("pay/household-{sam}"));
    frames(&mut rt, 2);
    assert_eq!(rt.state.pay.person, Some(sam));
    assert!(rt.state.pay.what_if.edit.text.is_empty());
    assert!(rt.find("pay/what-if-delta").is_none());
    assert!(!rt.state.is_dirty());
}

#[test]
fn pay_with_deductions_above_gross_is_signed_and_explained() {
    let mut data = Data::new_file();
    let person = data.add_person("Jay", Frequency::Monthly, usd(1200), demo::today());
    data.save_pay_line(person, None, "Insurance", LineKind::BeforeTax, Value::Amount(usd(200)));
    let mut rt = runtime(App::scene(data, Route::Pay));
    rt.frame(0.0);
    assert_eq!(name_of(&rt, "pay/paycheck"), "Each payday: −$100.00");
    assert!(shows_text(&rt.accessibility_json(), "Taxes and deductions exceed gross pay."));
    rt.click("pay/how-it-works");
    frames(&mut rt, 4);
    assert_eq!(focused_key(&rt).as_deref(), Some("pay/explanation"));
}

#[test]
fn an_explicit_freeze_and_a_blank_year_survive_changing_the_usual_raise() {
    let dir = TempDir::new("pay-freeze");
    let mut d = Data::new_file();
    let id = d.add_person("Sam", Frequency::Monthly, usd(100_000), demo::today());
    let mut app = App::new(d, Some(store(&dir.0)), demo::today());
    app.route = Route::Pay;
    app.open_raises();
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.update(|_, tx| tx.focus("pay/raises/usual", false));
    frames(&mut rt, 2);
    type_text(&mut rt, "3");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "0");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    rt.state.flush();
    let reopened = saved(&dir.0, "Home");
    let p = reopened.person(id).unwrap();
    let years = p.outlook(demo::today(), 2);
    assert_eq!(years[1].salary, usd(100_000));
    assert_eq!(years[2].salary, usd(103_000));

    let mut app = App::scene(reopened, Route::Pay);
    app.open_raises();
    let f = app.pay.raise_form.as_mut().unwrap();
    assert_eq!(f.years[0].1.value(), "0");
    assert_eq!(f.years[1].1.value(), "");
    f.years[0].1.set_text("");
    assert!(app.submit_raises());
    assert_eq!(app.data.person(id).unwrap().raise_for(2027), 300);
}

#[test]
fn only_a_matching_effective_date_warns_and_replaces_one_salary() {
    let dir = TempDir::new("pay-replace");
    let mut app = App::new(demo_more::paid_typed(), Some(store(&dir.0)), demo::today());
    app.route = Route::Pay;
    let mut rt = runtime(app);
    rt.frame(0.0);
    let person = shown(&rt.state).unwrap();
    let id = person.id;
    let original = person.salaries.clone();
    let old = original[1];
    rt.click("pay/change-salary");
    frames(&mut rt, 3);
    type_text(&mut rt, "101000");
    assert!(shows_text(&rt.accessibility_json(), "Save salary"));
    assert!(!shows_text(&rt.accessibility_json(), "Replace salary"));
    // Return reaches the previous button before the date's replacement warning is drawn.
    rt.state.pay.salary_form.as_mut().unwrap().from = crate::ui::DateDraft::new(old.from);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert_eq!(shown(&rt.state).unwrap().salaries, original);
    assert!(shows_text(&tree, "Check the date and salary"));
    assert!(shows_text(&tree, "Replace salary"));
    assert!(shows_text(&tree, &format!("replace the salary of {} a year from {}", old.annual.format(crate::model::MoneyFmt::visible("$")), old.from.short())));
    rt.click("pay/salary-form/from-day");
    frames(&mut rt, 2);
    press(&mut rt, Key::Up);
    assert!(!shows_text(&rt.accessibility_json(), "Check the date and salary"));
    press(&mut rt, Key::Down);
    rt.click("pay/salary-form/submit");
    frames(&mut rt, 3);
    assert!(rt.state.pay.salary_form.is_none());
    let mut expected = original;
    expected[1].annual = usd(101_000);
    assert_eq!(shown(&rt.state).unwrap().salaries, expected);
    rt.state.flush();
    drop(rt);
    assert_eq!(saved(&dir.0, "Home").person(id).unwrap().salaries, expected);
}

#[test]
fn the_each_payday_column_adds_up_to_the_take_home_shown() {
    let mut d = Data::new_file();
    let id = d.add_person("A", Frequency::EveryTwoWeeks, Money::from_cents(7_777_777), demo::today());
    let mut lines = Vec::new();
    for (name, kind, bp) in [("401(k)", LineKind::BeforeTax, 701), ("Social Security", LineKind::Tax, 620), ("Medicare", LineKind::Tax, 145), ("State", LineKind::Tax, 433)] {
        lines.extend(d.save_pay_line(id, None, name, kind, Value::Percent(bp)));
    }
    let mut rt = runtime(App::scene(d, Route::Pay));
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    let payday = |key: String| node(&tree, &key).and_then(|n| n["children"].as_array().and_then(|c| c.iter().rev().nth(1)).and_then(|c| c["name"].as_str()).map(str::to_owned)).unwrap_or_else(|| panic!("{key}"));
    // A line is one button: what it draws is in its description, the year's amount last.
    let line = |key: String| node(&tree, &key).and_then(|n| n["description"].as_str().and_then(|d| d.rsplit(", ").nth(1)).map(str::to_owned)).unwrap_or_else(|| panic!("{key}"));
    let shown: Vec<String> = lines.iter().map(|l| line(format!("pay/line-{l}"))).collect();
    // Each rounded on its own they came to $542.96 and missed the take-home by a cent.
    assert_eq!(shown, ["\u{2212}$209.70", "\u{2212}$172.47", "\u{2212}$40.33", "\u{2212}$120.45"], "{tree}");
    assert_eq!(payday("pay/gross".into()), "$2,991.45");
    assert_eq!(payday("pay/net".into()), "$2,448.50");
    assert_eq!(payday("pay/taxable".into()), "$2,781.75");
    assert_eq!(name_of(&rt, "pay/paycheck"), "Each payday: $2,448.50");
}
