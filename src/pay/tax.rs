//! What Pay shows of the income tax worked out from the bundled tables (`model::pay_tax`):
//! the filing status and state in the person form, the notes under the payslip (what was
//! worked out and on what, that an income tax line typed by hand still counts, joint filing on
//! one pay, a state with no tax on wages, a table from another year, a state's caveats), and
//! the page's closing statement of what is and isn't worked out.
//!
//! Keys: `pay/person-form/filing`, `/state` (options `…-option-{none|single|…}`,
//! `…-option-{none|OR|…}`), `/tax-help`; `pay/tax-notes` (`/worked`, `/joint`, `/schedule`,
//! `/no-wage-tax`, `/needs-filing`, `/stand-in-{federal|state}`, `/caveat-{n}`, `/currency`);
//! `pay/estimate`, `pay/estimate-tables`.

use rune::{El, Tx, col, row, text};
use rune_kit::{Field, Kit, Select, SelectAppearance, SelectOption};

use super::forms::{PersonForm, person_form};
use crate::app::App;
use crate::model::Date;
use crate::model::pay::Person;
use crate::model::pay_tax::{IncomeTax, Level, StandIn, StateLine, filing_key, filing_named, filing_words, stand_ins};
use crate::model::tax_tables::{self, Filing};

/// The option that clears a choice.
const NONE: &str = "none";

/// What to do about a line typed by hand for a tax the tables now work out. Typed lines are
/// never altered, so one left in place is counted as well.
fn typed_too(state: bool) -> &'static str {
    if state {
        "A federal or state income tax line typed by hand still counts: remove it, or that tax is taken off twice."
    } else {
        "A federal income tax line typed by hand still counts: remove it, or that tax is taken off twice."
    }
}

/// Whether the state with this postal code taxes wages, by its latest published table.
pub fn taxes_wages(code: &str) -> bool {
    tax_tables::latest_state_year().is_some_and(|year| matches!(tax_tables::state(year, code), Ok(tax_tables::StateTax::Wages(_))))
}

/// The person form's two optional choices, side by side, with what they do under them.
pub fn setup_fields(f: &PersonForm, k: &Kit, layer: &mut Vec<El>) -> El {
    let statuses = std::iter::once(SelectOption::new(NONE, "Not set")).chain(Filing::ALL.into_iter().map(|x| SelectOption::new(filing_key(x), x.label())));
    let filing = Select::options("pay/person-form/filing", statuses).disabled(crate::ui::edits::locked())
        .appearance(SelectAppearance::Field)
        .fill()
        .label("Filing status")
        .current(Some(f.filing.map_or(NONE, filing_key)))
        .open_state(&f.filing_menu, |s: &mut App| &mut person_form(s).filing_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| person_form(s).filing = filing_named(id))
        .build(k, layer)
        .key("pay/person-form/filing-trigger");
    // By name, as the list shows them and as type-ahead finds them (the tables go by code).
    let mut names = tax_tables::state_names();
    names.sort_by_key(|(_, name)| *name);
    let states = std::iter::once(SelectOption::new(NONE, "No state")).chain(names.iter().map(|(code, name)| SelectOption::new(*code, *name)));
    let state = Select::options("pay/person-form/state", states).disabled(crate::ui::edits::locked())
        .appearance(SelectAppearance::Field)
        .fill()
        .label("State")
        .current(Some(if f.state.is_empty() { NONE } else { f.state.as_str() }))
        .open_state(&f.state_menu, |s: &mut App| &mut person_form(s).state_menu)
        // Fifty-two rows and about seven show: the list opens on the state chosen.
        .on_toggle_tx(|s: &mut App, tx: &mut Tx| {
            let chosen = person_form(s).state.clone();
            if !chosen.is_empty() {
                tx.scroll_center_in_instant("pay/person-form/state-content", format!("pay/person-form/state-option-{chosen}"));
            }
        })
        .on_choose(|s: &mut App, code: &str, _: &mut Tx| person_form(s).state = if code == NONE { String::new() } else { code.to_owned() })
        .build(k, layer)
        .key("pay/person-form/state-trigger");
    let chosen = names.iter().find(|(code, _)| *code == f.state).map(|(_, name)| *name);
    let (help, urgent) = match (f.filing, chosen) {
        (None, None) => (format!("Optional. Set these and Money works out federal and state income tax from its tables. {}", typed_too(true)), false),
        (None, Some(name)) if !taxes_wages(&f.state) => (format!("{name} has no income tax on wages. Choose a filing status to have federal income tax worked out."), true),
        (None, Some(name)) => (format!("Choose a filing status too: {name}'s income tax needs one."), true),
        (Some(_), None) => (format!("Federal income tax is worked out from Money's tables. {}", typed_too(false)), false),
        (Some(_), Some(name)) if !taxes_wages(&f.state) => {
            (format!("Federal income tax is worked out from Money's tables; {name} has no income tax on wages. {}", typed_too(false)), false)
        }
        (Some(_), Some(name)) => (format!("Federal and {name} income tax are worked out from Money's tables. {}", typed_too(true)), false),
    };
    let half = |field: El| col().grow(1.0).w(0.0).min_w(0.0).child(field);
    col()
        .w_full()
        .gap(4.0)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .items_start()
                .child(half(Field::new().label("Filing status").control(filing).build(k)))
                .child(half(Field::new().label("State").control(state).build(k))),
        )
        .child(text(help).font(k.ty.small).color(if urgent { k.c.warning.fg } else { k.c.text_muted }).wrap().key("pay/person-form/tax-help"))
}

/// "married filing jointly · Oregon": what is set for a person, for the line under their name.
pub fn setup_words(p: &Person) -> Option<String> {
    let state = p.tax_state().map(|(_, name)| name.to_owned());
    match (p.filing, state) {
        (Some(f), Some(state)) => Some(format!("{} \u{b7} {state}", f.label().to_lowercase())),
        (Some(f), None) => Some(f.label().to_lowercase()),
        (None, state) => state,
    }
}

/// `2028 to 2031 use the 2027 federal tables, the latest bundled`, for each stand-in.
pub fn stand_in_words(used: &[StandIn]) -> Vec<String> {
    used.iter().map(|x| format!("{}, {}", x.words(), x.why())).collect()
}

/// The quiet notes under the payslip, when the tables are in use (or would be, but for a
/// missing filing status).
pub fn notes(s: &App, k: &Kit, p: &Person, t: &IncomeTax, inline: bool) -> Option<El> {
    // Keep limitations specific to the selected state, tax year or currency
    // beside the payslip. Put the background explanation under How it works.
    let mut lines: Vec<(String, String)> = Vec::new();
    let mut say = |key: &str, words: String| {
        if inline != matches!(key, "worked" | "joint") {
            lines.push((format!("pay/tax-notes/{key}"), words));
        }
    };
    if let StateLine::NeedsFiling { name } = &t.state {
        let words = if p.tax_state().is_some_and(|(code, _)| !taxes_wages(code)) {
            format!("{name} is set as {}'s state and has no income tax on wages. Choose a filing status under Edit {0} to have federal income tax worked out.", p.name)
        } else {
            format!("{name} is set as {}'s state, but its income tax needs a filing status as well. Choose one under Edit {0}.", p.name)
        };
        say("needs-filing", words);
    }
    if let (Some(filing), true) = (t.filing, t.is_worked()) {
        let state = match &t.state {
            StateLine::Tax(w) => Some(w),
            _ => None,
        };
        let (what, after) = match state {
            Some(w) => (format!("Federal and {} are", w.name), "after the standard deduction and whatever deduction, exemption or credit the state's own table gives"),
            None => ("Federal income tax is".to_owned(), "after the standard deduction"),
        };
        let joint = t.federal.as_ref().and_then(|w| w.joint.as_ref());
        match joint {
            // A couple's one return (`model::pay_joint`): the couple's tax, and this person's share.
            Some(j) => {
                // The state's own deductions belong to the joint return only when the state is
                // on it too; otherwise the state is on this pay alone (the note after).
                let (what, after) = match state {
                    Some(w) if w.joint.is_some() => (format!("Federal and {} are", w.name), after),
                    _ => ("Federal income tax is".to_owned(), "after the standard deduction"),
                };
                say("worked", format!("{what} worked out from Money's tables for a couple filing jointly, on {} and {}'s pay together as one return, {after}. {} pays a {} share of the couple's tax, in proportion to taxable pay. {}", p.name, j.partner, p.name, s.money_fmt().mask_text(crate::model::income::rate_words(j.tenths)), typed_too(state.is_some())));
                if let Some(w) = state.filter(|w| w.joint.is_none()) {
                    let partner_state = s.data.joint_partner(p.id).and_then(|(partner, _)| partner.tax_state());
                    let why = if partner_state.is_some() { "has a different state" } else { "has no state set" };
                    say("joint", format!("{} is worked out on {}'s pay alone: {} {why}.", w.name, p.name, j.partner));
                }
            }
            None => {
                say("worked", format!("{what} worked out from Money's tables for {}, on {}'s pay alone, {after}. {}", filing_words(filing), p.name, typed_too(state.is_some())));
                if filing == Filing::MarriedJoint {
                    say("joint", "Worked out on one pay alone, the way an employer withholds, a joint filer's tax is understated when the spouse also earns. Money files a couple as one return only when exactly two people file jointly.".to_owned());
                }
            }
        }
        if let (Some(_), Some((_, name)), Filing::MarriedSeparate | Filing::HeadOfHousehold) = (state, p.tax_state(), filing) {
            say("schedule", format!("{name}'s table has a single and a joint schedule only: {} uses the single one.", filing.label().to_lowercase()));
        }
        if let StateLine::NoWageTax { name, .. } = &t.state {
            say("no-wage-tax", format!("{name} has no income tax on wages, so Money works out no state line."));
        }
        for used in stand_ins(std::slice::from_ref(t)) {
            let key = match used.level {
                Level::Federal => "stand-in-federal",
                Level::State => "stand-in-state",
            };
            say(key, format!("{}, {}.", used.words(), used.why()));
        }
        if let (Some(w), Some((code, name))) = (state, p.tax_state()) {
            let year = u16::try_from(w.table_year).unwrap_or_default();
            for (i, caveat) in tax_tables::caveats(year, code).into_iter().filter(|c| !c.state.is_empty()).enumerate() {
                say(&format!("caveat-{i}"), format!("About {name}'s {year} table: {}", caveat.text));
            }
        }
        if let Some(currency) = s.data.currency().filter(|c| c.code != "USD") {
            say("currency", format!("The tables are in US dollars: this book's amounts ({}) are read as US dollars.", currency.code));
        }
    }
    if lines.is_empty() {
        return None;
    }
    let texts = lines.into_iter().map(|(key, words)| text(words).font(k.ty.small).color(k.c.text_muted).wrap().key(key));
    Some(col().key(if inline { "pay/tax-alerts" } else { "pay/tax-notes" }).w_full().gap(4.0).children(texts))
}

/// The page's closing statement: what is an estimate of what, and what the tables do and
/// don't work out for the person shown (`t`: their income tax this year).
pub fn about(k: &Kit, p: &Person, t: &IncomeTax) -> El {
    let worked = t.is_worked();
    let small = |key: &str, words: &str| text(words.to_owned()).font(k.ty.small).color(k.c.text_muted).wrap().key(key.to_owned());
    let state_worked = matches!(t.state, StateLine::Tax(_));
    let first = if state_worked {
        format!("An estimate, not tax advice. Federal and state income tax come from the tables bundled with Money, for the filing status and state set under Edit {}. Social Security, Medicare and every other line are as typed, and a typed percentage won't follow a bracket as pay changes.", p.name)
    } else if worked {
        format!("An estimate, not tax advice. Federal income tax comes from the tables bundled with Money, for the filing status set under Edit {}. Social Security, Medicare and every other line are as typed, and a typed percentage won't follow a bracket as pay changes.", p.name)
    } else {
        format!("An estimate from the lines you entered, not tax advice. A percentage copied from one payslip won't follow a tax bracket as pay changes. Set a filing status under Edit {} and Money works out federal income tax from its bundled tables, and the state's too with a state that taxes wages (then remove a federal or state income tax line typed by hand, which would still count). Social Security, Medicare and every other line stay as typed.", p.name)
    };
    let mut out = col().w_full().gap(4.0).child(small("pay/estimate", &first));
    if worked {
        let mut tables = if state_worked {
            "The tables take the standard deduction and whatever deduction, personal exemption or credit a state's own table gives, nothing else: no itemizing, no other credits, no dependents, no local taxes, and none of the phase-outs or recapture some states apply at higher incomes. State tables have two schedules, so married filing jointly uses the joint one and every other status the single one."
        } else {
            "The tables take the standard deduction only: no itemizing, no credits, no dependents."
        }
        .to_owned();
        // Only a state whose table is in use: one with no tax on wages has no brackets to date.
        let table_year = match &t.state {
            StateLine::Tax(w) => Some(w.table_year),
            _ => None,
        };
        let as_of = table_year.and_then(|y| u16::try_from(y).ok()).and_then(tax_tables::state_as_of).and_then(Date::parse_iso);
        if let (Some((_, name)), Some(day)) = (p.tax_state(), as_of) {
            tables.push_str(&format!(
                " {name}'s figures are the Tax Foundation's table as of {}: for a state that sets its brackets later in the year, that can be the year before's schedule.",
                day.short()
            ));
        }
        out = out.child(small("pay/estimate-tables", &tables));
    }
    out
}
