//! What Pay shows of the income tax worked out from the bundled tables (`model::pay_tax`):
//! the filing status and state in the person form, the notes under the payslip (what was
//! worked out and on what, that it replaces a typed federal or state line, joint filing on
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

/// The person form's two optional choices, side by side, with what they do under them.
pub fn setup_fields(f: &PersonForm, k: &Kit, layer: &mut Vec<El>) -> El {
    let statuses = std::iter::once(SelectOption::new(NONE, "Not set")).chain(Filing::ALL.into_iter().map(|x| SelectOption::new(filing_key(x), x.label())));
    let filing = Select::options("pay/person-form/filing", statuses)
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
    let state = Select::options("pay/person-form/state", states)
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
        (None, None) => ("Optional. Set these and Money works out federal and state income tax from its tables, in place of lines typed by hand.".to_owned(), false),
        (None, Some(name)) => (format!("Choose a filing status too: {name}'s income tax needs one."), true),
        (Some(_), None) => ("Federal income tax is worked out from Money's tables. It replaces a federal tax line typed by hand.".to_owned(), false),
        (Some(_), Some(name)) => (format!("Federal and {name} income tax are worked out from Money's tables. They replace federal and state tax lines typed by hand."), false),
    };
    let half = |field: El| col().grow(1.0).w(0.0).min_w(0.0).child(field);
    col()
        .w_full()
        .gap(6.0)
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
pub fn notes(s: &App, k: &Kit, p: &Person, t: &IncomeTax) -> Option<El> {
    let mut lines: Vec<(String, String)> = Vec::new();
    let mut say = |key: &str, words: String| lines.push((format!("pay/tax-notes/{key}"), words));
    if let StateLine::NeedsFiling { name } = &t.state {
        say("needs-filing", format!("{name} is set as {}'s state, but its income tax needs a filing status as well: choose one under Edit\u{2026}.", p.name));
    }
    if let (Some(filing), true) = (t.filing, t.is_worked()) {
        let state = match &t.state {
            StateLine::Tax(w) => Some(w),
            _ => None,
        };
        let (what, replace) = match state {
            Some(w) => (format!("Federal and {} are", w.name), "They replace any federal or state tax line typed by hand: don't keep one as well."),
            None => ("Federal income tax is".to_owned(), "It replaces any federal tax line typed by hand: don't keep one as well."),
        };
        say("worked", format!("{what} worked out from Money's tables for {}, on {}'s pay alone and with the standard deduction only. {replace}", filing_words(filing), p.name));
        if filing == Filing::MarriedJoint {
            say("joint", "Worked out on one pay alone, the way an employer withholds, a joint filer's tax is understated when the spouse also earns.".to_owned());
        }
        if let (Some(_), Some((_, name)), Filing::MarriedSeparate | Filing::HeadOfHousehold) = (state, p.tax_state(), filing) {
            say("schedule", format!("{name}'s table has a single and a joint schedule only: {} uses the single one.", filing.label().to_lowercase()));
        }
        if let StateLine::NoWageTax { name, .. } = &t.state {
            say("no-wage-tax", format!("{name} has no income tax on wages, so there is no state line."));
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
            say("currency", format!("The tables are in US dollars: this book's amounts ({}) are read as dollars.", currency.code));
        }
    }
    if lines.is_empty() {
        return None;
    }
    let texts = lines.into_iter().map(|(key, words)| text(words).font(k.ty.small).color(k.c.text_muted).wrap().key(key));
    Some(col().key("pay/tax-notes").w_full().gap(4.0).children(texts))
}

/// The page's closing statement: what is an estimate of what, and what the tables do and
/// don't work out for the person shown (`t`: their income tax this year).
pub fn about(k: &Kit, p: &Person, t: &IncomeTax) -> El {
    let worked = t.is_worked();
    let small = |key: &str, words: &str| text(words.to_owned()).font(k.ty.small).color(k.c.text_muted).wrap().key(key.to_owned());
    let first = if worked {
        "An estimate, not tax advice. Federal and state income tax come from the tables bundled with Money, for the filing status and state set under Edit\u{2026}. Social Security, Medicare and every other line are as typed, and a typed percentage won't follow a bracket as pay changes."
    } else {
        "An estimate from the lines you entered, not tax advice. A percentage copied from one payslip won't follow a tax bracket as pay changes: set a filing status and a state under Edit\u{2026} and Money works out federal and state income tax from its bundled tables instead. Social Security, Medicare and every other line stay as typed."
    };
    let mut out = col().w_full().gap(4.0).child(small("pay/estimate", first));
    if worked {
        let mut tables =
            "The tables take the standard deduction only: no itemizing, no credits, no dependents, no local taxes. State tables have two schedules, so married filing jointly uses the joint one and every other status the single one."
                .to_owned();
        let table_year = match &t.state {
            StateLine::Tax(w) => Some(w.table_year),
            StateLine::NoWageTax { table_year, .. } => Some(*table_year),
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
