//! What the Retirement test is told: the people's ages, spending, inflation, the end age, the
//! scenario that grows the accounts until then, growth afterwards, and the rates of tax. Each
//! field is a dial: what is typed applies as soon as it can be used, and what can't be is
//! refused under the field while the last good value stands.
//!
//! Keys: `retirement/inputs`, fields `retirement/in/{age-0,retire-0,age-1,retire-1,spend,
//! inflation,end-age,growth,income-tax,gains-tax}`, `retirement/in/scenario`,
//! `retirement/add-partner`, `retirement/remove-partner`.

use rune::{El, TextEdit, Tx, col, row, text};
use rune_kit::{Field, Kit, Select, SelectAppearance, SelectOption, TextInput};

use crate::app::App;
use crate::model::pay::parse_percent;
use crate::model::projection::{format_rate, parse_rate};
use crate::model::retire::{Retiree, Retirement};
use crate::model::{Money, ScenarioId};
use crate::ui::theme::tabular;
use crate::ui::{buttons, section};

/// A field being typed in, and why what it holds can't be used.
#[derive(Clone, Debug, Default)]
pub struct Cell {
    pub edit: TextEdit,
    pub error: Option<String>,
}

/// Which field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// A person's age now (0: you, 1: your partner).
    Age(usize),
    RetireAge(usize),
    Spend,
    Inflation,
    EndAge,
    Growth,
    IncomeTax,
    GainsTax,
}

impl Input {
    fn key(self) -> String {
        match self {
            Input::Age(i) => format!("retirement/in/age-{i}"),
            Input::RetireAge(i) => format!("retirement/in/retire-{i}"),
            Input::Spend => "retirement/in/spend".to_owned(),
            Input::Inflation => "retirement/in/inflation".to_owned(),
            Input::EndAge => "retirement/in/end-age".to_owned(),
            Input::Growth => "retirement/in/growth".to_owned(),
            Input::IncomeTax => "retirement/in/income-tax".to_owned(),
            Input::GainsTax => "retirement/in/gains-tax".to_owned(),
        }
    }
}

/// What a field shows for the saved inputs (empty for what hasn't been given yet).
pub fn shown(r: &Retirement, input: Input, this_year: i32) -> String {
    let person = |i: usize| r.people.get(i);
    match input {
        Input::Age(i) => person(i).map(|p| (this_year - p.born).max(0).to_string()).unwrap_or_default(),
        Input::RetireAge(i) => person(i).map(|p| p.retire_age.to_string()).unwrap_or_default(),
        Input::Spend if r.monthly_spend.is_zero() => String::new(),
        Input::Spend => r.monthly_spend.format_plain(),
        Input::Inflation => format_rate(r.inflation_bp),
        Input::EndAge => r.end_age.to_string(),
        Input::Growth => format_rate(r.growth_after_bp),
        Input::IncomeTax => format_rate(r.income_tax_bp),
        Input::GainsTax => format_rate(r.gains_tax_bp),
    }
}

fn whole(text: &str, lo: u32, hi: u32, what: &str) -> Result<u32, String> {
    match text.trim().parse::<u32>() {
        Ok(n) if (lo..=hi).contains(&n) => Ok(n),
        _ => Err(format!("Enter {what} from {lo} to {hi}.")),
    }
}

/// Applies what was typed in a field to the inputs, or says why it can't be used.
pub fn apply(r: &mut Retirement, input: Input, typed: &str, symbol: &str, this_year: i32) -> Result<(), String> {
    // A person exists from their first field on; until both of theirs are typed the other
    // holds a usual value.
    fn person(r: &mut Retirement, i: usize, this_year: i32) -> Option<&mut Retiree> {
        while r.people.len() <= i.min(1) {
            r.people.push(Retiree { name: String::new(), born: this_year - 40, retire_age: 65 });
        }
        r.people.get_mut(i)
    }
    let tax = |text: &str| parse_percent(text).and_then(|bp| if bp >= 10_000 { Err("Enter a percentage below 100.".to_owned()) } else { Ok(bp) });
    match input {
        Input::Age(i) => {
            let age = whole(typed, 1, 110, "an age")?;
            if let Some(p) = person(r, i, this_year) {
                p.born = this_year - age as i32;
            }
        }
        Input::RetireAge(i) => {
            let age = whole(typed, 1, 110, "an age")?;
            let now = r.people.get(i).map(|p| this_year - p.born);
            if now.is_some_and(|now| (age as i32) < now) {
                return Err("That age has passed: enter this year's age or later.".to_owned());
            }
            if let Some(p) = person(r, i, this_year) {
                p.retire_age = age;
            }
        }
        Input::Spend if typed.trim().is_empty() => r.monthly_spend = Money::ZERO,
        Input::Spend => r.monthly_spend = Money::parse_non_negative(typed, symbol).map_err(|e| e.to_string())?,
        Input::Inflation => {
            let bp = parse_percent(typed)?;
            if bp > 2_000 {
                return Err("Enter a rate from 0 to 20.".to_owned());
            }
            r.inflation_bp = bp;
        }
        Input::EndAge => r.end_age = whole(typed, 50, 120, "an age")?,
        Input::Growth => r.growth_after_bp = parse_rate(typed).map_err(|e| e.to_string())?,
        Input::IncomeTax => r.income_tax_bp = tax(typed)?,
        Input::GainsTax => r.gains_tax_bp = tax(typed)?,
    }
    Ok(())
}

fn slot(s: &mut App, input: Input) -> &mut Cell {
    let cells = &mut s.retirement.cells;
    let i = match cells.iter().position(|(x, _)| *x == input) {
        Some(i) => i,
        None => {
            let current = shown(&s.data.retire, input, s.today.year());
            cells.push((input, Cell { edit: TextEdit::new(current), error: None }));
            cells.len() - 1
        }
    };
    &mut cells[i].1
}

impl App {
    /// A field was typed in: what it holds applies at once if it can be used.
    pub fn retirement_typed(&mut self, input: Input) {
        let (symbol, year) = (self.symbol().to_owned(), self.today.year());
        let typed = slot(self, input).edit.text.clone();
        let mut r = self.data.retire.clone();
        let result = apply(&mut r, input, &typed, &symbol, year);
        slot(self, input).error = result.err();
        if slot(self, input).error.is_none() && r != self.data.retire {
            self.edit(|d| d.retire = r);
            self.retirement.hover = None;
        }
    }

    /// Puts `text` in a field as if typed (scenes and tests).
    pub fn retirement_type(&mut self, input: Input, text: &str) {
        slot(self, input).edit = TextEdit::new(text);
        self.retirement_typed(input);
    }

    /// Leaving a field: a valid one goes back to showing the saved value.
    pub fn retirement_committed(&mut self, input: Input) {
        self.retirement.cells.retain(|(x, c)| *x != input || c.error.is_some());
    }

    /// Changes the inputs (the pickers, ticks and buttons).
    pub fn set_retirement(&mut self, f: impl FnOnce(&mut Retirement)) {
        let mut r = self.data.retire.clone();
        f(&mut r);
        if r != self.data.retire {
            self.edit(|d| d.retire = r);
            self.retirement.hover = None;
            self.retirement_tidy();
        }
    }
}

/// One typed field: `around` is what sits before and after the text.
fn typed(s: &App, k: &Kit, input: Input, (label, placeholder): (&str, &str), (lead, trail): (Option<&str>, Option<&str>)) -> El {
    let draft = s.retirement.cells.iter().find(|(x, _)| *x == input).map(|(_, c)| c);
    let fresh;
    let edit = match draft {
        Some(c) => &c.edit,
        None => {
            fresh = TextEdit::new(shown(&s.data.retire, input, s.today.year()));
            &fresh
        }
    };
    let affix = |t: &str| text(t.to_owned()).font(k.ty.ui_compact).color(k.c.text_muted);
    let mut field = TextInput::new(edit)
        .label(label.to_owned())
        .placeholder(placeholder.to_owned())
        .width(None)
        .text_style(tabular(k.ty.ui_compact))
        .invalid(draft.is_some_and(|c| c.error.is_some()))
        .select_all_on_focus(true)
        .on_edit(move |s: &mut App| &mut slot(s, input).edit)
        .on_change(move |s: &mut App, _: &mut Tx| s.retirement_typed(input))
        .on_submit(move |s: &mut App, _: &mut Tx| s.retirement_committed(input))
        .on_blur(move |s: &mut App, _: &mut Tx| s.retirement_committed(input));
    if let Some(l) = lead {
        field = field.leading(affix(l).pl(8.0));
    }
    if let Some(t) = trail {
        field = field.trailing(affix(t).pr(8.0));
    }
    let field = Field::new().label(label.to_owned()).control(field.build(k).key(input.key())).error_opt(draft.and_then(|c| c.error.clone())).build(k);
    col().grow(1.0).w(0.0).min_w(0.0).child(field)
}

fn pair(a: El, b: El) -> El {
    row().w_full().gap(12.0).items_start().child(a).child(b)
}

fn group(k: &Kit, title: &str) -> El {
    text(title.to_owned()).font(k.ty.small_medium).color(k.c.text_muted).pt(6.0)
}

pub fn card(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let r = &s.data.retire;
    let sym = s.symbol();
    let mut c = col()
        .w_full()
        .gap(12.0)
        .child(pair(typed(s, k, Input::Age(0), ("Your age", "42"), (None, None)), typed(s, k, Input::RetireAge(0), ("Retire at", "62"), (None, None))));
    if r.people.len() > 1 {
        c = c
            .child(pair(typed(s, k, Input::Age(1), ("Partner's age", "40"), (None, None)), typed(s, k, Input::RetireAge(1), ("Retires at", "60"), (None, None))))
            .child(row().child(
                buttons::section_action("Remove partner")
                    .on_press(|s: &mut App, _: &mut Tx| s.set_retirement(|r| {
                        r.people.truncate(1);
                        // Their income lines go with them: left behind, a pension "from 65"
                        // would be read at the remaining person's age.
                        r.incomes.retain(|i| i.person == 0);
                    }))
                    .build(k)
                    .key("retirement/remove-partner"),
            ));
    } else if !r.people.is_empty() {
        let add = |s: &mut App, _: &mut Tx| {
            let year = s.today.year();
            s.set_retirement(|r| {
                let like = r.people.first().cloned().unwrap_or(Retiree { name: String::new(), born: year - 40, retire_age: 65 });
                r.people.push(like);
            });
        };
        c = c.child(row().child(buttons::section_add("Add a partner").on_press(add).build(k).key("retirement/add-partner")));
    }
    c = c
        .child(pair(
            typed(s, k, Input::Spend, ("Spending a month", "5,000"), (Some(sym), None)),
            typed(s, k, Input::Inflation, ("Inflation a year", "3"), (None, Some("%"))),
        ))
        .child(text("In today's money, for the household. It rises with inflation; results are shown in today's money.").font(k.ty.small).color(k.c.text_muted).wrap());
    // Growth: a Projections scenario until retirement, one rate after it.
    let options: Vec<SelectOption> = s.data.scenarios.iter().map(|x| SelectOption::new(x.id.to_string(), x.name.clone())).collect();
    let current = s.data.retirement_scenario().map(|x| x.id.to_string());
    let scenario = Select::options("retirement/in/scenario", &options)
        .appearance(SelectAppearance::Field)
        .fill()
        .label("Until retirement, grow as")
        .current(current.as_deref())
        .open_state(&s.retirement.scenario_menu, |s: &mut App| &mut s.retirement.scenario_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            let id = id.parse().ok().map(ScenarioId);
            s.set_retirement(|r| r.scenario = id);
        })
        .build(k, layer)
        .key("retirement/in/scenario-trigger");
    c = c
        .child(group(k, "Growth"))
        .child(Field::new().label("Until retirement, grow as").control(scenario).suffix("A Projections scenario: its rates and monthly amounts, so the two pages agree.").build(k))
        .child(pair(
            typed(s, k, Input::Growth, ("After retirement", "4"), (None, Some("%"))),
            typed(s, k, Input::EndAge, ("Money lasts until", "95"), (Some("age"), None)),
        ))
        .child(group(k, "Tax when money is taken out, federal and state together"))
        .child(pair(
            typed(s, k, Input::IncomeTax, ("Taxed as income", "22"), (None, Some("%"))),
            typed(s, k, Input::GainsTax, ("Taxed on gains", "15"), (None, Some("%"))),
        ))
        .child(text("A 401(k) or IRA is taxed as income; a brokerage account on its gains; a Roth, an HSA and cash not at all. Money has no tax tables: these are your own rates.").font(k.ty.small).color(k.c.text_muted).wrap());
    section(k, "retirement/inputs", "What to test", None, c)
}
