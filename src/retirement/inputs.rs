//! What the Retirement test is told: the people's ages, spending, inflation, the end age, the
//! scenario that grows the accounts until then, growth afterwards, and the rates of tax. Each
//! field previews a valid draft. Invalid text leaves the answer and the book at the
//! value from before the edit.
//!
//! Keys: `retirement/inputs`, fields `retirement/in/{age-0,retire-0,age-1,retire-1,spend,
//! inflation,end-age,growth,income-tax,gains-tax}`, `retirement/in/scenario`,
//! `retirement/add-partner`, `retirement/remove-partner`.

use rune::{Cursor, El, Key, KeyEvent, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Field, Kit, Select, SelectAppearance, SelectOption, TextInput};

use crate::app::App;
use crate::model::pay::parse_percent;
use crate::model::projection::{format_rate, parse_rate};
use crate::model::retire::{MAX_RETIRE_AGE, Retiree, Retirement};
use crate::model::{Money, ScenarioId};
use crate::ui::{icons, theme};
use crate::ui::theme::tabular;

/// A field being typed in, and why what it holds can't be used.
#[derive(Clone, Debug, Default)]
pub struct Cell {
    pub edit: TextEdit,
    pub error: Option<String>,
    /// The spending field as its last change left it (`ui::grouping::draw` keeps it).
    pub prior: crate::ui::grouping::Prior,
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
        // No comma in the text: the field draws its grouping (`ui::grouping`).
        Input::Spend => r.monthly_spend.format_plain_signed().trim_end_matches(".00").to_owned(),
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
            let age = whole(typed, 1, MAX_RETIRE_AGE, "an age")?;
            if let Some(p) = person(r, i, this_year) {
                p.born = this_year - age as i32;
            }
        }
        Input::RetireAge(i) => {
            let age = whole(typed, 1, MAX_RETIRE_AGE, "an age")?;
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
            let mut cell = Cell { edit: TextEdit::new(current), error: None, prior: Default::default() };
            if input == Input::Spend {
                crate::ui::grouping::draw(&mut cell.edit, &mut cell.prior);
            }
            cells.push((input, cell));
            cells.len() - 1
        }
    };
    &mut cells[i].1
}

impl App {
    pub(super) fn retirement_preview(&self) -> &Retirement {
        self.retirement.preview.as_ref().map_or(&self.data.retire, |(_, r)| r)
    }

    /// Preview a valid edit without persisting intermediate digits.
    pub fn retirement_typed(&mut self, input: Input) {
        // A stepper click preserves focus and may precede the other field's blur.
        if let Some((prior, _)) = self.retirement.preview
            && prior != input
        {
            self.retirement_committed(prior);
        }
        let (symbol, year) = (self.currency_symbol().to_owned(), self.today.year());
        let hidden = self.hide_amounts;
        if input == Input::Spend {
            let c = slot(self, input);
            crate::ui::draw_masked(&mut c.edit, &mut c.prior, hidden, true);
        }
        let typed = slot(self, input).edit.text.clone();
        let mut r = self.data.retire.clone();
        let result = apply(&mut r, input, &typed, &symbol, year);
        slot(self, input).error = result.err();
        self.retirement.preview = slot(self, input).error.is_none().then_some((input, r));
        self.retirement.hover = None;
    }

    /// Puts `text` in a field as if typed (scenes and tests).
    pub fn retirement_type(&mut self, input: Input, text: &str) {
        slot(self, input).edit.replace_text(text);
        self.retirement_typed(input);
    }

    /// Leaving a field: a valid one goes back to showing the saved value.
    pub fn retirement_committed(&mut self, input: Input) {
        if let Some((_, r)) = self.retirement.preview.take_if(|(which, _)| *which == input)
            && r != self.data.retire
        {
            self.edit(|d| d.retire = r);
        }
        self.retirement.cells.retain(|(x, c)| *x != input || c.error.is_some());
    }

    pub(crate) fn finish_retirement_inputs(&mut self) {
        if let Some((which, _)) = self.retirement.preview {
            self.retirement_committed(which);
        }
        self.retirement.cells.clear();
    }

    /// Changes the inputs (the pickers, ticks and buttons).
    pub fn set_retirement(&mut self, f: impl FnOnce(&mut Retirement)) {
        let mut r = self.retirement.preview.take().map_or_else(|| self.data.retire.clone(), |(_, p)| p);
        f(&mut r);
        if r != self.data.retire {
            self.edit(|d| d.retire = r);
            self.retirement.hover = None;
            self.retirement_tidy();
        }
    }
}

/// The steppers and arrow keys share the same bounds as typing an age.
/// Start from the last valid value if the field is mid-edit.
fn step(s: &mut App, input: Input, up: bool) {
    let r = s.retirement_preview();
    let year = s.today.year();
    let (lo, hi, initial) = match input {
        Input::EndAge => (50, 120, 95),
        Input::Age(_) => (1, MAX_RETIRE_AGE as i32, 40),
        Input::RetireAge(i) => (r.people.get(i).map_or(40, |p| (year - p.born).max(1)), MAX_RETIRE_AGE as i32, 65),
        _ => return,
    };
    if lo > hi { return; }
    let current = shown(r, input, year).parse::<i32>().unwrap_or(initial);
    let value = (current + if up { 1 } else { -1 }).clamp(lo, hi);
    let focused = slot(s, input).edit.focused;
    s.retirement_type(input, &value.to_string());
    if !focused {
        s.retirement_committed(input);
    }
    let edit = &mut slot(s, input).edit;
    edit.focused = focused;
    edit.set_caret(edit.text.len());
}

fn arrows(k: &Kit, input: Input, name: &str) -> El {
    let arrow = |up: bool| {
        let (glyph, action) = if up { (&icons::CHEVRON_UP, "Increase") } else { (&icons::CHEVRON_DOWN, "Decrease") };
        row().key(format!("{}/{}", input.key(), if up { "up" } else { "down" }))
            .role("button").label(format!("{action} {name}")).preserve_focus_on_press(true)
            .cursor(Cursor::Pointer).size(24.0, 16.0).items_center().justify_center().radius(4.0)
            .hover_fill(k.c.hover).on_press(move |s: &mut App, _: &mut Tx| step(s, input, up))
            .child(icon(glyph, 12.0).color(k.c.icon_muted).mt(if up { 4.0 } else { -4.0 }))
    };
    col().child(arrow(true)).child(arrow(false))
}

/// Labels, help and invalid input use the kit field so assistive
/// technology gets the same error as the one displayed below the input.
fn labeled(k: &Kit, name: &str, control: El, error: Option<String>) -> El {
    let mut label = k.clone();
    label.ty.ui_medium = k.ty.small_medium;
    label.c.text_base = k.c.text_muted;
    Field::new().label(name.to_owned()).control(control).error_opt(error).build(&label)
}

fn typed(s: &App, k: &Kit, input: Input, label: &str, placeholder: &str) -> El {
    let grouped = input == Input::Spend;
    let hidden = grouped && s.hide_amounts;
    let draft = s.retirement.cells.iter().find(|(x, _)| *x == input).map(|(_, c)| c);
    let fresh;
    let raw_edit = match draft {
        Some(c) => &c.edit,
        None => {
            fresh = TextEdit::new(shown(s.retirement_preview(), input, s.today.year()));
            &fresh
        }
    };
    let mut view_edit = None;
    let edit = crate::ui::masked_edit(raw_edit, hidden, grouped, &mut view_edit);
    let on_changed = move |s: &mut App, tx: &mut Tx| {
        s.retirement_typed(input);
        // On narrow screens the first answer grows above the field being edited.
        tx.scroll_center_unless_visible_in_instant("retirement/page", input.key());
    };
    let affix = |t: &str| text(t.to_owned()).font(k.ty.ui).color(k.c.text_muted).single_line();
    let style = tabular(theme::CARD_LABEL);
    let mut field = TextInput::new(edit).disabled(crate::ui::edits::locked())
        .label(label.to_owned()).placeholder(placeholder.to_owned())
        .width(None).height(32.0).caret_color(theme::blue(k))
        .text_style(style);
    if grouped {
        field = crate::ui::apply_numeric_mask(
            field,
            &raw_edit.text,
            hidden,
            true,
            move |s: &mut App| crate::ui::sync_mask(&mut slot(s, input).edit, hidden, true),
            on_changed,
        );
    }
    field = field
        .invalid(draft.is_some_and(|c| c.error.is_some()))
        .select_all_on_focus(true)
        .on_edit(move |s: &mut App| crate::ui::sync_mask(&mut slot(s, input).edit, hidden, grouped))
        .on_change(on_changed)
        .on_submit(move |s: &mut App, _: &mut Tx| s.retirement_committed(input))
        .on_blur(move |s: &mut App, _: &mut Tx| s.retirement_committed(input));
    let mut look = k.clone();
    if matches!(input, Input::RetireAge(_)) { look.c.text_base = k.c.text_accent; }
    field = match input {
        Input::Spend if !hidden => field.leading(crate::ui::symbol_before(k, s.money_fmt(), &raw_edit.text, style).single_line().pl(4.0)),
        Input::Spend => field,
        Input::Growth => field.trailing(affix("% per year").pr(4.0)),
        Input::Age(_) | Input::RetireAge(_) | Input::EndAge => field
            .description("Use the up and down arrows to change the age by one year.")
            .trailing(arrows(k, input, label))
            .on_key(move |s: &mut App, ev: &KeyEvent, _: &mut Tx| {
                if !matches!(ev.key, Key::Up | Key::Down) { return false; }
                step(s, input, ev.key == Key::Up);
                true
            }),
        _ => field.trailing(affix("%").pr(4.0)),
    };
    labeled(k, label, field.build(&look).key(input.key()), draft.and_then(|c| c.error.clone()))
        .on_key_preview(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            if ev.key != Key::Escape { return false; }
            s.retirement.cells.retain(|(which, _)| *which != input);
            s.retirement.preview = None;
            tx.blur();
            true
        })
}

fn pair(a: El, b: El) -> El {
    let cell = |field| col().grow(1.0).w(0.0).min_w(0.0).child(field);
    row().w_full().gap(12.0).items_start().child(cell(a)).child(cell(b))
}

fn group(k: &Kit, title: &str) -> El {
    col().w_full().gap(16.0)
        .child(el().w_full().h(1.0).fill(k.c.border_base))
        .child(text(title.to_owned()).font(theme::CARD_LABEL).color(k.c.text_base).role("heading"))
}

fn heading(s: &App, k: &Kit) -> El {
    let mut head = row().w_full().gap(4.0).items_center()
        .child(text("Your plan").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0));
    if !s.retirement_preview().people.is_empty() {
        let remove = s.retirement_preview().people.len() > 1;
        let key = if remove { "retirement/remove-partner" } else { "retirement/add-partner" };
        let words = if remove { "Remove partner" } else { "Add partner" };
        let button = row().key(key).role("button").label(words).press_on_return().focusable(true)
            .cursor(Cursor::Pointer).radius(k.radius.sm).hover_fill(k.c.hover)
            .child(text(words).font(k.ty.ui_medium).color(k.c.text_accent).single_line())
            .on_press(move |s: &mut App, _: &mut Tx| s.set_retirement(|r| {
                if remove {
                    r.people.truncate(1);
                    // A pension from their 65th birthday mustn't switch to yours.
                    r.incomes.retain(|i| i.person == 0);
                } else if let Some(like) = r.people.first().cloned() {
                    r.people.push(like);
                }
            }));
        head = head.child(k.focus_ring(button, 2.0, 1.0));
    }
    head
}

fn scenario(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let options: Vec<SelectOption> = s.data.scenarios.iter().map(|x| SelectOption::new(x.id.to_string(), x.name.clone())).collect();
    let current = s.data.retirement_scenario().map(|x| x.id.to_string());
    let trigger = Select::options("retirement/in/scenario", &options).disabled(crate::ui::edits::locked())
        .appearance(SelectAppearance::Field).fill()
        .label("Before retirement").current(current.as_deref())
        .open_state(&s.retirement.scenario_menu, |s: &mut App| &mut s.retirement.scenario_menu)
        .on_toggle_tx(|s: &mut App, tx: &mut Tx| {
            if let Some(sc) = s.data.retirement_scenario() {
                tx.scroll_center_in_instant("retirement/in/scenario-content", format!("retirement/in/scenario-option-{}", sc.id));
            }
        })
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            s.set_retirement(|r| r.scenario = id.parse().ok().map(ScenarioId));
        })
        .build(k, layer).key("retirement/in/scenario-trigger").h(32.0)
        .help("Uses each account’s growth rate and monthly amount from Projections");
    labeled(k, "Before retirement", trigger, None)
}

pub fn card(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let mut look = theme::inset_controls(k);
    look.ty.ui_compact = theme::CARD_LABEL;
    let field = |input, name, hint| typed(s, &look, input, name, hint);
    let mut c = theme::inset_panel(k).key("retirement/inputs").gap(16.0)
        .child(heading(s, k))
        .child(pair(field(Input::Age(0), "Your age", "42"), field(Input::RetireAge(0), "Retire at", "65")));
    if s.retirement_preview().people.len() > 1 {
        c = c.child(pair(field(Input::Age(1), "Partner’s age", "40"), field(Input::RetireAge(1), "Retires at", "60")));
    }
    c.child(field(Input::Spend, "Monthly spending", "5,000"))
        .child(pair(field(Input::Inflation, "Inflation", "3"), field(Input::EndAge, "Plan to age", "95")))
        .child(group(k, "Growth"))
        .child(scenario(s, &look, layer))
        .child(field(Input::Growth, "After retirement", "4"))
        .child(group(k, "Withdrawal tax rates"))
        .child(pair(field(Input::IncomeTax, "Income", "22"), field(Input::GainsTax, "Capital gains", "15")))
        .child(text("Use your combined federal and state rates for each type of withdrawal.")
            .font(k.ty.small).color(k.c.text_muted).wrap())
}
