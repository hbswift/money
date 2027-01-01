//! Headless tests for the income tax Pay works out from the tables: a filing status and a
//! state chosen in the person form by keyboard and by mouse, the lines appearing, clearing
//! them, the saved file, a file without the fields, what if and the coming years, and each
//! note the page gives.

use rune::{Key, KeyEvent, Mods, Runtime};

use super::shown;
use crate::app::{App, Route};
use crate::model::tax_tables::Filing;
use crate::model::{Data, Money, demo, demo_more};
use crate::testutil::{TempDir, boxed_runtime_at, frames, node, press, runtime, saved, settle, shows_text, start, store, type_text};

fn tall(app: App) -> Box<Runtime<App>> {
    let mut rt = boxed_runtime_at(app, (1180.0, 1900.0));
    rt.frame(0.0);
    rt
}

/// The scene `name`, on a window tall enough to show the whole page.
fn scene(name: &str) -> Box<Runtime<App>> {
    let mut app = App::scene(Data::new_file(), Route::Pay);
    let build = super::SCENES.iter().find(|(n, _)| *n == name).map(|(_, f)| *f).unwrap_or_else(|| panic!("no scene {name}"));
    build(&mut app);
    tall(app)
}

fn name_of(rt: &Runtime<App>, key: &str) -> String {
    let tree = rt.accessibility_json();
    node(&tree, key).and_then(|n| n["name"].as_str()).unwrap_or_else(|| panic!("{key} isn't shown")).to_owned()
}

fn shown_key(rt: &Runtime<App>, key: &str) -> bool {
    node(&rt.accessibility_json(), key).is_some()
}

/// Chooses in the focused select by typing the start of an option (Down opens it).
fn choose(rt: &mut Runtime<App>, prefix: &str) {
    frames(rt, 90); // type-ahead joins keys typed within about a second
    press(rt, Key::Down);
    frames(rt, 30);
    type_text(rt, prefix);
    press(rt, Key::Enter);
    frames(rt, 30);
}

/// Picks `option` of the select `key` with the mouse (scrolling its list to the row first).
fn pick(rt: &mut Runtime<App>, key: &str, option: &str) {
    rt.click(&format!("{key}-trigger"));
    frames(rt, 30);
    let (list, row) = (format!("{key}-content"), format!("{key}-option-{option}"));
    let at = row.clone();
    rt.update(move |_, tx| tx.scroll_center_in_instant(list, at));
    frames(rt, 3);
    rt.click(&row);
    frames(rt, 30);
}

#[test]
fn a_filing_status_and_a_state_are_chosen_by_keyboard_and_the_tax_is_worked_out_and_saved() {
    let dir = TempDir::new("pay-tax");
    let mut rt = runtime(App::new(Data::new_file(), Some(store(&dir.0)), demo::today()));
    rt.frame(0.0);
    rt.key(KeyEvent { key: Key::Command('6'), mods: Mods::CMD });
    frames(&mut rt, 2);
    rt.click("pay/empty-add");
    frames(&mut rt, 3);
    type_text(&mut rt, "Jo");
    press(&mut rt, Key::Tab); // how often
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "60,000");
    press(&mut rt, Key::Tab); // filing status
    choose(&mut rt, "Si");
    assert_eq!(rt.state.pay.person_form.as_ref().and_then(|f| f.filing), Some(Filing::Single));
    assert!(shows_text(&rt.accessibility_json(), "Federal income tax is worked out from Money's tables."));
    press(&mut rt, Key::Tab); // state
    choose(&mut rt, "Or");
    assert_eq!(rt.state.pay.person_form.as_ref().map(|f| f.state.as_str()), Some("OR"));
    assert!(shows_text(&rt.accessibility_json(), "Federal and Oregon income tax are worked out from Money's tables."));
    press(&mut rt, Key::Enter); // the dialog's default button, from the keyboard throughout
    frames(&mut rt, 3);
    assert!(rt.state.pay.person_form.is_none());
    let p = shown(&rt.state).cloned().unwrap_or_else(|| panic!("a person"));
    assert_eq!((p.name.as_str(), p.filing, p.state.as_str()), ("Jo", Some(Filing::Single), "OR"));

    // The two lines, worked by hand in `model/pay_tax_tests.rs`: 60,000 − 16,100 through the
    // federal brackets is 5,020; Oregon's on 57,090, less its credit, 4,420.38.
    assert_eq!(name_of(&rt, "pay/worked-federal"), "Federal income tax, worked out from the 2026 tables, $5,020.00 a year");
    assert_eq!(name_of(&rt, "pay/worked-state"), "Oregon income tax, worked out from the 2026 table, $4,420.38 a year");
    assert_eq!(name_of(&rt, "pay/taxable"), "Taxable pay: $60,000.00 a year");
    assert_eq!(name_of(&rt, "pay/take-home"), "Take-home a year: $50,559.62");
    assert_eq!(name_of(&rt, "pay/net"), "Take-home pay: $50,559.62 a year");
    assert_eq!(name_of(&rt, "pay/paycheck"), "Each payday: $1,944.60", "26 paydays");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "for a single filer, on Jo's pay alone, after the standard deduction and whatever deduction, exemption or credit the state's own table gives"));
    assert!(shows_text(&tree, "A federal or state income tax line typed by hand still counts"));
    assert!(shows_text(&tree, "Only the income tax worked out from the tables comes off so far."));
    assert!(shows_text(&tree, "single \u{b7} Oregon"), "said under the name");
    assert!(!shows_text(&tree, "joint filer"), "nothing about joint filing for a single filer");
    // They aren't lines: nothing to press, nothing in the person's lines.
    assert!(p.lines.is_empty());
    assert_ne!(node(&tree, "pay/worked-federal").and_then(|n| n["role"].as_str()), Some("button"));

    // Saved with the book, and read back.
    rt.state.flush();
    let back = saved(&dir.0, "Home");
    assert_eq!(back.pay, rt.state.data.pay);
    let text = std::fs::read_to_string(crate::books::folder::book_path(&dir.0, "Home")).unwrap_or_default();
    assert!(text.contains("\"filing\"") && text.contains("\"single\"") && text.contains("\"state\"") && text.contains("\"OR\""), "{text}");
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn set_by_mouse_on_a_typed_payslip_then_cleared_the_page_is_as_it_was() {
    let before = demo_more::paid_typed();
    let mut rt = tall(App::scene(before.clone(), Route::Pay));
    assert_eq!(name_of(&rt, "pay/take-home"), "Take-home a year: $70,043.67");
    assert!(!shown_key(&rt, "pay/worked-federal") && !shown_key(&rt, "pay/tax-notes") && !shown_key(&rt, "pay/estimate-tables"));
    assert!(shows_text(&rt.accessibility_json(), "Set a filing status under Edit Alex and Money works out federal income tax"), "the page says what it could work out");

    rt.click("pay/edit-person");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "Optional. Set these and Money works out federal and state income tax"));
    // A state alone can't be worked out, and the form says so before it is saved.
    pick(&mut rt, "pay/person-form/state", "OR");
    assert!(shows_text(&rt.accessibility_json(), "Choose a filing status too: Oregon's income tax needs one."));
    pick(&mut rt, "pay/person-form/filing", "married_joint");
    rt.click("pay/person-form/submit");
    frames(&mut rt, 3);
    let alex = shown(&rt.state).cloned().unwrap_or_else(|| panic!("alex"));
    assert_eq!((alex.filing, alex.state.as_str()), (Some(Filing::MarriedJoint), "OR"));
    // Nobody's typed lines are touched: the typed federal and state tax are still there, so
    // the tax is counted twice until they are removed, and the page says what to do.
    assert_eq!(alex.lines, before.pay.people[0].lines);
    assert_eq!(name_of(&rt, "pay/worked-federal"), "Federal income tax, worked out from the 2026 tables, $7,106.00 a year");
    assert_eq!(name_of(&rt, "pay/worked-state"), "Oregon income tax, worked out from the 2026 table, $6,701.38 a year");
    assert_eq!(name_of(&rt, "pay/take-home"), "Take-home a year: $56,236.29", "70,043.67 − 7,106 − 6,701.38");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "A federal or state income tax line typed by hand still counts: remove it, or that tax is taken off twice."));
    assert!(shows_text(&tree, "a joint filer's tax is understated when the spouse also earns"));
    assert!(shows_text(&tree, "no itemizing, no other credits, no dependents, no local taxes"));
    assert!(shows_text(&tree, "phase-outs or recapture"));
    assert!(shows_text(&tree, "Oregon's figures are the Tax Foundation's table as of Jan 1, 2026"));
    // The typed percentages are still of taxable pay.
    let federal = alex.lines.iter().find(|l| l.name == "Federal tax").map(|l| l.id).unwrap_or_default();
    assert!(name_of(&rt, &format!("pay/line-{federal}")).ends_with("$13,377.00 a year"));

    // Cleared again: today's page, to the cent, and the same data.
    rt.click("pay/edit-person");
    frames(&mut rt, 3);
    let f = rt.state.pay.person_form.clone().unwrap_or_else(|| panic!("the form"));
    assert_eq!((f.filing, f.state.as_str()), (Some(Filing::MarriedJoint), "OR"), "the form opens on what is set");
    pick(&mut rt, "pay/person-form/filing", "none");
    pick(&mut rt, "pay/person-form/state", "none");
    rt.click("pay/person-form/submit");
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.pay, before.pay);
    assert_eq!(name_of(&rt, "pay/take-home"), "Take-home a year: $70,043.67");
    assert_eq!(name_of(&rt, "pay/paycheck"), "Each payday: $2,693.99");
    assert!(!shown_key(&rt, "pay/worked-federal") && !shown_key(&rt, "pay/worked-state") && !shown_key(&rt, "pay/tax-notes"));
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn a_file_from_before_the_fields_opens_as_it_always_did() {
    let dir = TempDir::new("pay-tax-old");
    {
        let mut old = App::new(demo_more::paid_typed(), Some(store(&dir.0)), demo::today());
        old.edit(|_| {});
        old.flush();
    }
    let path = crate::books::folder::book_path(&dir.0, "Home");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(text.contains("\"pay\"") && !text.contains("\"filing\"") && !text.contains("\"state\""), "a person with nothing set is saved as before");
    let mut rt = runtime(start(&dir.0, Some("Home")));
    rt.frame(0.0);
    settle(&mut rt);
    rt.key(KeyEvent { key: Key::Command('6'), mods: Mods::CMD });
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.pay, demo_more::paid_typed().pay);
    assert_eq!(name_of(&rt, "pay/take-home"), "Take-home a year: $70,043.67");
    assert!(!shown_key(&rt, "pay/worked-federal"));
    // A code that is no state's, written by hand, is "not set" on the page and in the form.
    rt.update(|s, _| {
        s.edit(|d| {
            if let Some(p) = d.pay.people.first_mut() {
                p.state = "ZZ".to_owned();
            }
        });
    });
    frames(&mut rt, 2);
    assert_eq!(name_of(&rt, "pay/take-home"), "Take-home a year: $70,043.67");
    rt.click("pay/edit-person");
    frames(&mut rt, 3);
    assert_eq!(rt.state.pay.person_form.as_ref().map(|f| f.state.as_str()), Some(""));
    rt.click("pay/person-form/submit");
    frames(&mut rt, 3);
    assert_eq!(shown(&rt.state).map(|p| p.state.as_str()), Some("ZZ"), "left as it was: nothing was chosen");
}

#[test]
fn the_demo_couple_what_if_and_the_coming_years_follow_the_tables() {
    let mut rt = scene("pay");
    // Alex: the couple's one return, the worked example of `model/pay_joint.rs`.
    assert_eq!(name_of(&rt, "pay/worked-federal"), "Federal income tax, worked out from the 2026 tables, Alex's 59.6% share of the joint return's $17,609.08 with Sam, $10,495.33 a year");
    assert_eq!(name_of(&rt, "pay/worked-state"), "Oregon income tax, worked out from the 2026 table, Alex's 59.6% share of the joint return's $12,368.23 with Sam, $7,371.69 a year");
    assert_eq!(name_of(&rt, "pay/take-home"), "Take-home a year: $69,853.40");
    assert_eq!(name_of(&rt, "pay/paycheck"), "Each payday: $2,686.67");
    assert!(name_of(&rt, "pay/tax-notes/worked").starts_with("Federal and Oregon income tax are worked out from Money's tables for a couple filing jointly, on Alex and Sam's pay together as one return"));
    assert!(name_of(&rt, "pay/tax-notes/worked").contains("Alex pays a 59.6% share of the couple's tax, in proportion to taxable pay."));
    assert!(!shown_key(&rt, "pay/tax-notes/joint"), "no warning that one pay understates the tax: it doesn't");
    let alex = shown(&rt.state).cloned().unwrap_or_else(|| panic!("alex"));
    assert!(alex.lines.iter().all(|l| !l.name.contains("Federal") && !l.name.contains("State")), "the demo doesn't count a tax twice");
    let h = rt.state.data.household(demo::today());
    assert_eq!(name_of(&rt, "pay/household-take-home"), format!("Household take-home: {}", h.total().format(crate::model::MoneyFmt::visible("$"))));
    // The coming years: each year's own table where there is one, and it says where not.
    for y in rt.state.data.pay_outlook(&alex, demo::today(), super::YEARS_AHEAD) {
        assert_eq!(name_of(&rt, &format!("pay/year-{}", y.year)), format!("{}: salary {}, take-home {}", y.year, y.salary.format(crate::model::MoneyFmt::visible("$")), y.total().format(crate::model::MoneyFmt::visible("$"))));
    }
    assert_eq!(
        name_of(&rt, "pay/years/tables"),
        "Income tax follows each year's tables where there are any: 2028 to 2031 use the 2027 federal tables, the latest bundled; 2027 to 2031 use the 2026 state table, the latest published. Brackets are never guessed ahead; a bonus keeps its own withholding."
    );
    assert!(!shown_key(&rt, "pay/tax-notes/stand-in-state"), "this year's own tables: nothing to say under the payslip");

    // What if 120,000: taxable 110,590, Sam's 64,764 as it is; the couple's federal tax
    // 20,917.88 of which Alex's share 13,192.22, Oregon 13,684.23 of which 8,630.19;
    // take-home 110,590 − 13,192.22 − 8,630.19 − 6,856.58 − 1,603.56 − 520 = 79,787.45.
    rt.update(|_, tx| tx.focus("pay/what-if", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "120,000");
    assert_eq!(rt.state.data.pay_breakdown(&alex, Money::from_cents(12_000_000), 2026, demo::today()).take_home, Money::from_cents(7_978_745));
    assert_eq!(name_of(&rt, "pay/what-if-result"), "What if: take-home $79,787.45 a year, $9,934 more than now");
    assert_eq!(name_of(&rt, "pay/what-if-tax"), "Federal income tax $13,192 a year (now $10,495); Oregon income tax $8,630 a year (now $7,372).");

    assert!(rt.find("pay/tax-comparison").is_none());
    rt.click("pay/compare-taxes");
    frames(&mut rt, 2);
    assert!(name_of(&rt, "pay/tax-comparison").contains("Federal income tax $13,192"));

    // Sam, the rest of the couple's tax.
    rt.click("pay/people/segment1");
    frames(&mut rt, 2);
    assert_eq!(name_of(&rt, "pay/worked-federal"), "Federal income tax, worked out from the 2026 tables, Sam's 40.4% share of the joint return's $17,609.08 with Alex, $7,113.75 a year");
    assert_eq!(name_of(&rt, "pay/worked-state"), "Oregon income tax, worked out from the 2026 table, Sam's 40.4% share of the joint return's $12,368.23 with Alex, $4,996.54 a year");
    assert_eq!(name_of(&rt, "pay/take-home"), "Take-home a year: $47,699.26");
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn the_page_says_what_was_and_wasnt_worked_out() {
    // Next January: the federal tables for 2027 are bundled, the states' aren't published.
    let rt = scene("pay-tax-next-year");
    assert!(name_of(&rt, "pay/worked-federal").starts_with("Federal income tax, worked out from the 2027 tables"));
    assert!(name_of(&rt, "pay/worked-state").starts_with("Oregon income tax, worked out from the 2026 table"));
    assert_eq!(name_of(&rt, "pay/tax-notes/stand-in-state"), "2027 uses the 2026 state table, the latest published.");
    assert!(!shown_key(&rt, "pay/tax-notes/stand-in-federal"));
    assert!(name_of(&rt, "pay/years/tables").contains("2028 to 2032 use the 2027 federal tables, the latest bundled; 2027 to 2032 use the 2026 state table"));

    // A state with no tax on wages: a note, not a $0 row.
    let rt = scene("pay-tax-no-state-tax");
    assert!(shown_key(&rt, "pay/worked-federal") && !shown_key(&rt, "pay/worked-state"));
    assert_eq!(name_of(&rt, "pay/tax-notes/no-wage-tax"), "Texas has no income tax on wages, so Money works out no state line.");
    assert!(name_of(&rt, "pay/tax-notes/worked").starts_with("Federal income tax is worked out from Money's tables for a single filer, on Alex's pay alone, after the standard deduction. A federal income tax line"));
    assert!(!shown_key(&rt, "pay/tax-notes/joint"));
    // The closing statement speaks of what was worked out for this person: no state here.
    assert!(name_of(&rt, "pay/estimate").contains("Federal income tax comes from the tables"));
    assert_eq!(name_of(&rt, "pay/estimate-tables"), "The tables take the standard deduction only: no itemizing, no credits, no dependents.");
    // With a state's table in use it names the state's allowances and what isn't computed.
    let rt = scene("pay");
    assert!(name_of(&rt, "pay/estimate").contains("Federal and state income tax come from the tables"));
    assert!(name_of(&rt, "pay/estimate-tables").contains("whatever deduction, personal exemption or credit a state's own table gives, nothing else"));

    // A state without a filing status: nothing is worked out, and the page says why.
    let rt = scene("pay-tax-needs-filing");
    assert!(!shown_key(&rt, "pay/worked-federal") && !shown_key(&rt, "pay/worked-state") && !shown_key(&rt, "pay/tax-notes/worked"));
    assert_eq!(name_of(&rt, "pay/tax-notes/needs-filing"), "Oregon is set as Alex's state, but its income tax needs a filing status as well. Choose one under Edit Alex.");

    // A head of household in California: the single schedule, and what is known about the table.
    let rt = scene("pay-tax-caveats");
    assert_eq!(name_of(&rt, "pay/tax-notes/schedule"), "California's table has a single and a joint schedule only: head of household uses the single one.");
    assert!(name_of(&rt, "pay/tax-notes/caveat-0").starts_with("About California's 2026 table: These are California's tax year 2025 brackets"));
    assert!(shows_text(&rt.accessibility_json(), "California's figures are the Tax Foundation's table as of Jan 1, 2026"));

    // A book in another currency is told the tables are in dollars.
    let mut app = App::scene(demo_more::paid(), Route::Pay);
    app.set_currency("EUR");
    let rt = tall(app);
    assert_eq!(name_of(&rt, "pay/tax-notes/currency"), "The tables are in US dollars: this book's amounts (EUR) are read as US dollars.");

    // Nobody set: none of it, and the page as before.
    let rt = scene("pay-typed");
    assert!(!shown_key(&rt, "pay/tax-notes") && !shown_key(&rt, "pay/years/tables") && !shown_key(&rt, "pay/worked-federal"));
    assert_eq!(name_of(&rt, "pay/take-home"), "Take-home a year: $70,043.67");
}

#[test]
fn the_forms_help_follows_what_is_worked_out_for_the_person() {
    let help = |rt: &Runtime<App>| name_of(rt, "pay/person-form/tax-help");
    let line_help = |rt: &mut Runtime<App>| {
        rt.click("pay/add-line");
        frames(rt, 3);
        let tree = rt.accessibility_json();
        press(rt, Key::Escape);
        frames(rt, 30);
        tree
    };

    // A filing status and a state that taxes wages: both are worked out.
    let mut rt = scene("pay");
    assert!(shows_text(&line_help(&mut rt), "Federal and state income tax are already worked out from the tables."));
    rt.click("pay/edit-person");
    frames(&mut rt, 3);
    assert_eq!(help(&rt), "Federal and Oregon income tax are worked out from Money's tables. A federal or state income tax line typed by hand still counts: remove it, or that tax is taken off twice.");

    // A state with no tax on wages: federal only, and nothing suggests typing a state line.
    let mut rt = scene("pay-tax-no-state-tax");
    let tree = line_help(&mut rt);
    assert!(shows_text(&tree, "Federal income tax is already worked out from the tables, and this state has none on wages."));
    assert!(!shows_text(&tree, "state income tax, Social Security"));
    rt.click("pay/edit-person");
    frames(&mut rt, 3);
    assert_eq!(help(&rt), "Federal income tax is worked out from Money's tables; Texas has no income tax on wages. A federal income tax line typed by hand still counts: remove it, or that tax is taken off twice.");
    // Without a filing status Texas is never said to have an income tax, in the form or on the page.
    pick(&mut rt, "pay/person-form/filing", "none");
    assert_eq!(help(&rt), "Texas has no income tax on wages. Choose a filing status to have federal income tax worked out.");
    rt.click("pay/person-form/submit");
    frames(&mut rt, 3);
    assert_eq!(name_of(&rt, "pay/tax-notes/needs-filing"), "Texas is set as Alex's state and has no income tax on wages. Choose a filing status under Edit Alex to have federal income tax worked out.");
    // The page's general invitation promises a state's income tax only of a state that taxes
    // wages, and names the typed lines to remove as the federal or state income tax ones (a
    // local income tax line, which Money doesn't work out, stays).
    let invitation = name_of(&rt, "pay/estimate");
    assert!(invitation.contains("Money works out federal income tax from its bundled tables, and the state's too with a state that taxes wages"));
    assert!(invitation.contains("then remove a federal or state income tax line typed by hand") && !invitation.contains("any income tax line"));

    // A filing status and no state: the state's income tax is still the person's to type.
    rt.click("pay/edit-person");
    frames(&mut rt, 3);
    pick(&mut rt, "pay/person-form/filing", "single");
    pick(&mut rt, "pay/person-form/state", "none");
    assert_eq!(help(&rt), "Federal income tax is worked out from Money's tables. A federal income tax line typed by hand still counts: remove it, or that tax is taken off twice.");
    rt.click("pay/person-form/submit");
    frames(&mut rt, 3);
    assert!(shows_text(&line_help(&mut rt), "On taxable pay: state income tax, Social Security, Medicare. Federal income tax is already worked out from the tables."));
}

#[test]
fn a_joint_return_whose_states_differ_says_what_the_state_is_worked_out_on() {
    for (sam_state, why) in [("CA", "Sam has a different state."), ("", "Sam has no state set.")] {
        let mut d = demo_more::paid();
        let sam = d.pay.people[1].id;
        d.person_mut(sam).unwrap_or_else(|| panic!("sam")).set_tax_setup(Some(Filing::MarriedJoint), sam_state);
        let rt = tall(App::scene(d, Route::Pay));
        let worked = name_of(&rt, "pay/tax-notes/worked");
        // Federal tax is the couple's return; Oregon is on Alex's pay alone, so the state's own
        // deductions aren't the joint return's.
        assert!(worked.starts_with("Federal income tax is worked out from Money's tables for a couple filing jointly, on Alex and Sam's pay together as one return, after the standard deduction. Alex pays"), "{worked}");
        assert!(!worked.contains("the state's own table gives"), "{worked}");
        assert_eq!(name_of(&rt, "pay/tax-notes/joint"), format!("Oregon income tax is worked out on Alex's pay alone: {why}"));
        // The line under the payslip doesn't call the state's tax joint either.
        let tree = rt.accessibility_json();
        assert!(shows_text(&tree, "Money works out federal income tax on Alex’s and Sam’s pay together, as one joint return, and shows Alex’s share of it; Oregon income tax is on Alex’s pay alone."), "{tree}");
        assert!(!shows_text(&tree, "Money works out income tax on Alex’s and Sam’s pay together"));
    }
}
