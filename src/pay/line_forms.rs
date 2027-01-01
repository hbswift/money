//! Pay's dialogs for a line (a tax or a deduction) and for a bonus: add, edit, remove.
//!
//! A line is a name, when it comes off (before tax, as a tax, after tax) and a percentage or
//! an amount per payday. "Add another" (Command-Enter) saves and stays for the next line of
//! the payslip, keeping when it comes off and whether it is a percentage.
//!
//! Keys: `pay/line-form` (`/name`, `/kind`, `/how`, `/rate`, `/amount`, `/remove`),
//! `pay/bonus-form` (`/name`, `/how`, `/rate`, `/amount`, `/when`, `/year`, `/withholding`,
//! `/remove`).

use crate::instant::PickNow;
use crate::ui::edits::OffWhenLocked;
use rune::{El, Tx, col, row};
use rune_kit::{Field, Kit, SegmentedControl, Select, SelectAppearance, SelectState};

use super::person::pct;
use crate::app::App;
use crate::model::pay::{Bonus, LineKind, Value, parse_percent};
use crate::model::projection::format_rate;
use crate::model::{BonusId, PayLineId, PersonId};
use crate::ui::{AmountDraft, AmountField, FormDialog, LabeledInput, TextDraft};

#[derive(Clone, Debug)]
pub struct LineForm {
    pub person: PersonId,
    /// The line being edited; `None` when adding.
    pub editing: Option<PayLineId>,
    pub name: TextDraft,
    pub kind: LineKind,
    pub kind_menu: SelectState,
    /// A percentage rather than an amount per payday.
    pub percent: bool,
    pub rate: TextDraft,
    pub amount: AmountDraft,
    /// Lines added since the dialog opened ("Add another").
    pub added: Vec<PayLineId>,
}

impl Default for LineForm {
    fn default() -> LineForm {
        LineForm {
            person: PersonId::default(),
            editing: None,
            name: TextDraft::default(),
            kind: LineKind::Tax,
            kind_menu: SelectState::default(),
            percent: true,
            rate: TextDraft::default(),
            amount: AmountDraft::default(),
            added: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct BonusForm {
    pub person: PersonId,
    pub editing: Option<BonusId>,
    pub name: TextDraft,
    /// A percentage of salary rather than an amount.
    pub percent: bool,
    pub rate: TextDraft,
    pub amount: AmountDraft,
    /// Paid in one year only.
    pub once: bool,
    pub year: TextDraft,
    pub withholding: TextDraft,
}

impl Default for BonusForm {
    fn default() -> BonusForm {
        BonusForm {
            person: PersonId::default(),
            editing: None,
            name: TextDraft::default(),
            percent: true,
            rate: TextDraft::default(),
            amount: AmountDraft::default(),
            once: false,
            year: TextDraft::default(),
            withholding: TextDraft::new("22"),
        }
    }
}

fn line_form(s: &mut App) -> &mut LineForm {
    s.pay.line_form.get_or_insert_with(LineForm::default)
}

fn bonus_form(s: &mut App) -> &mut BonusForm {
    s.pay.bonus_form.get_or_insert_with(BonusForm::default)
}

/// A percentage field's value, or `None` with the reason under it.
fn read_percent(d: &mut TextDraft) -> Option<i32> {
    match parse_percent(&d.edit.text) {
        Ok(bp) => {
            d.error = None;
            Some(bp)
        }
        Err(e) => {
            d.error = Some(e);
            None
        }
    }
}

impl App {
    pub fn open_add_line(&mut self) {
        if let Some(p) = super::shown(self) {
            self.pay.line_form = Some(LineForm { person: p.id, ..LineForm::default() });
        }
    }

    pub fn open_edit_line(&mut self, id: PayLineId) {
        let Some((p, l)) = super::shown(self).and_then(|p| p.lines.iter().find(|l| l.id == id).map(|l| (p, l))) else { return };
        let mut f = LineForm { person: p.id, editing: Some(id), name: TextDraft::new(&l.name), kind: l.kind, ..LineForm::default() };
        match l.value {
            Value::Percent(bp) => f.rate = TextDraft::new(&format_rate(bp)),
            Value::Amount(m) => {
                f.percent = false;
                f.amount = AmountDraft::new(Some(m));
            }
        }
        self.pay.line_form = Some(f);
    }

    /// Validates the line form; if it's good, saves the line and closes the dialog, or with
    /// `stay` keeps it open for the next line (when it comes off and the percentage/amount
    /// choice kept, the rest cleared).
    pub fn submit_line(&mut self, stay: bool) -> Option<PayLineId> {
        let symbol = self.currency_symbol().to_owned();
        let f = self.pay.line_form.as_mut()?;
        let name = f.name.require("Enter a name, like Social Security.");
        let value = if f.percent { read_percent(&mut f.rate).map(Value::Percent) } else { f.amount.validate(&symbol, false).map(Value::Amount) };
        let (name, value) = (name?, value?);
        let (person, editing, kind) = (f.person, f.editing, f.kind);
        let id = self.edit(|d| d.save_pay_line(person, editing, &name, kind, value))?;
        match &mut self.pay.line_form {
            Some(f) if stay && editing.is_none() => {
                f.added.push(id);
                f.name = TextDraft::default();
                f.rate = TextDraft::default();
                f.amount = AmountDraft::default();
            }
            _ => self.pay.line_form = None,
        }
        Some(id)
    }

    pub fn remove_line(&mut self) {
        let Some(f) = self.pay.line_form.take() else { return };
        if let Some(id) = f.editing {
            self.edit(|d| {
                if let Some(p) = d.person_mut(f.person) {
                    p.lines.retain(|l| l.id != id);
                }
            });
        }
    }

    pub fn open_add_bonus(&mut self) {
        if let Some(p) = super::shown(self) {
            self.pay.bonus_form = Some(BonusForm { person: p.id, year: TextDraft::new(&self.today.year().to_string()), ..BonusForm::default() });
        }
    }

    pub fn open_edit_bonus(&mut self, id: BonusId) {
        let Some((p, b)) = super::shown(self).and_then(|p| p.bonuses.iter().find(|b| b.id == id).map(|b| (p, b))) else { return };
        let mut f = BonusForm {
            person: p.id,
            editing: Some(id),
            name: TextDraft::new(&b.name),
            once: b.year.is_some(),
            year: TextDraft::new(&b.year.unwrap_or(self.today.year()).to_string()),
            withholding: TextDraft::new(&format_rate(b.withholding_bp)),
            ..BonusForm::default()
        };
        match b.value {
            Value::Percent(bp) => f.rate = TextDraft::new(&format_rate(bp)),
            Value::Amount(m) => {
                f.percent = false;
                f.amount = AmountDraft::new(Some(m));
            }
        }
        self.pay.bonus_form = Some(f);
    }

    /// Validates the bonus form; if it's good, saves the bonus and closes the dialog.
    pub fn submit_bonus(&mut self) -> Option<BonusId> {
        let symbol = self.currency_symbol().to_owned();
        let f = self.pay.bonus_form.as_mut()?;
        let name = f.name.require("Enter a name, like Annual bonus.");
        let value = if f.percent { read_percent(&mut f.rate).map(Value::Percent) } else { f.amount.validate(&symbol, false).map(Value::Amount) };
        let year = if f.once {
            match f.year.value().parse::<i32>() {
                Ok(y) if (1900..=9999).contains(&y) => {
                    f.year.error = None;
                    Some(Some(y))
                }
                _ => {
                    f.year.error = Some("Enter a year, like 2027.".to_owned());
                    None
                }
            }
        } else {
            Some(None)
        };
        let withholding = read_percent(&mut f.withholding);
        let bonus = Bonus { id: BonusId::default(), name: name?, value: value?, year: year?, withholding_bp: withholding? };
        let (person, editing) = (f.person, f.editing);
        let id = self.edit(|d| d.save_bonus(person, editing, bonus))?;
        self.pay.bonus_form = None;
        Some(id)
    }

    pub fn remove_bonus(&mut self) {
        let Some(f) = self.pay.bonus_form.take() else { return };
        if let Some(id) = f.editing {
            self.edit(|d| {
                if let Some(p) = d.person_mut(f.person) {
                    p.bonuses.retain(|b| b.id != id);
                }
            });
        }
    }
}

/// A "Remove" button under a form's fields.
fn remove(k: &Kit, label: &str, key: &str, f: fn(&mut App)) -> El {
    let b = crate::ui::buttons::build_danger(
        crate::ui::buttons::form_danger(label.to_owned()).on_press(move |s: &mut App, _: &mut Tx| f(s)),
        k,
    )
    .key(key.to_owned());
    row().w_full().pt(12.0).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak).child(b)
}

/// Mounts the line and bonus dialogs while they're open.
pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let sym = s.money_fmt();
    if let Some(f) = &s.pay.line_form
        && let Some(p) = s.data.person(f.person)
    {
        let editing = f.editing.is_some();
        // With a filing status the tables work out income tax: the form stops suggesting it.
        let worked = p.filing.is_some();
        let name = LabeledInput::new(&f.name, "Name")
            .placeholder(if worked { "Social Security" } else { "Federal tax" })
            .key("pay/line-form/name")
            .build(k, |s: &mut App| &mut line_form(s).name);
        let kinds = [("", "Before tax"), ("", "Tax"), ("", "After tax")];
        let kind = Select::grouped("pay/line-form/kind", &kinds)
            .appearance(SelectAppearance::Field)
            .fill()
            .label("Comes off")
            .current(Some(f.kind.label()))
            .open_state(&f.kind_menu, |s: &mut App| &mut line_form(s).kind_menu)
            .on_choose(|s: &mut App, label: &str, _: &mut Tx| {
                if let Some(x) = LineKind::ALL.into_iter().find(|x| x.label() == label) {
                    line_form(s).kind = x;
                }
            })
            .build(k, layer)
            .key("pay/line-form/kind-trigger");
        let about = match f.kind {
            LineKind::BeforeTax => "Lowers taxable pay: a 401(k) contribution, a health premium, an HSA.",
            LineKind::Tax if worked && p.tax_state().is_some_and(|(code, _)| super::tax::taxes_wages(code)) => {
                "On taxable pay: Social Security, Medicare. Federal and state income tax are already worked out from the tables."
            }
            LineKind::Tax if worked && p.tax_state().is_some() => {
                "On taxable pay: Social Security, Medicare. Federal income tax is already worked out from the tables, and this state has none on wages."
            }
            LineKind::Tax if worked => "On taxable pay: state income tax, Social Security, Medicare. Federal income tax is already worked out from the tables.",
            LineKind::Tax => "On taxable pay: federal, state, Social Security, Medicare.",
            LineKind::AfterTax => "Doesn't change taxable pay: a Roth contribution, parking, union dues.",
        };
        let how = SegmentedControl::new(&["A percentage", "An amount each payday"], Some(usize::from(!f.percent))).off_when_locked()
            .label("It is")
            .width(None)
            .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| line_form(s).percent = i == 0)
            .build(&crate::ui::theme::segments(k))
            .key("pay/line-form/how");
        let value = if f.percent {
            LabeledInput::new(&f.rate, "Percent")
                .placeholder("6.2")
                .help(format!("A percentage {}.", f.kind.base()))
                .key("pay/line-form/rate")
                .build(k, |s: &mut App| &mut line_form(s).rate)
        } else {
            AmountField::new(&f.amount, sym)
                .label("Amount")
                .help(format!("Each payday, as on the payslip ({} a year).", p.frequency.per_year()))
                .key("pay/line-form/amount")
                .build(k, |s: &mut App| &mut line_form(s).amount)
        };
        let mut d = FormDialog::new("pay/line-form", if editing { "Edit line" } else { "Add a tax or deduction" })
            .open(true)
            .width(440.0)
            .privacy(crate::ui::privacy::dialog_notice(s, k, "pay/line-form"))
            .description(format!("On {}'s pay, as their payslip has it.", p.name))
            .field(name)
            .field(Field::new().label("Comes off").control(kind).suffix(about).build(k))
            .field(Field::new().label("It is").control(how).build(k))
            .field(value);
        if editing {
            d = d.field(remove(k, "Remove line", "pay/line-form/remove", App::remove_line)).submit("Save", |s: &mut App, _: &mut Tx| {
                s.submit_line(false);
            });
        } else {
            d = d
                .submit("Add line", |s: &mut App, _: &mut Tx| {
                    s.submit_line(false);
                })
                .secondary("Add another", |s: &mut App, tx: &mut Tx| {
                    if s.submit_line(true).is_some() {
                        tx.focus("pay/line-form/name", true);
                    }
                });
            if let Some(last) = f.added.last().and_then(|id| p.lines.iter().find(|l| l.id == *id)) {
                let n = f.added.len();
                let what = format!("{} \u{b7} {}", last.name, super::person::line_rate(last, sym));
                let line = if n == 1 { format!("Added {what}.") } else { format!("Added {what}. {n} lines added.") };
                d = d.saved(Some(line)).cancel_label("Done");
            }
        }
        d.on_cancel(|s: &mut App, _: &mut Tx| s.pay.line_form = None).build(k, layer);
    }
    if let Some(f) = &s.pay.bonus_form
        && let Some(p) = s.data.person(f.person)
    {
        let editing = f.editing.is_some();
        let name = LabeledInput::new(&f.name, "Name").placeholder("Annual bonus").key("pay/bonus-form/name").build(k, |s: &mut App| &mut bonus_form(s).name);
        let how = SegmentedControl::new(&["A percentage of salary", "An amount"], Some(usize::from(!f.percent))).off_when_locked()
            .label("It is")
            .width(None)
            .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| bonus_form(s).percent = i == 0)
            .build(&crate::ui::theme::segments(k))
            .key("pay/bonus-form/how");
        let value = if f.percent {
            LabeledInput::new(&f.rate, "Percent of salary")
                .placeholder("10")
                .help("It grows with the salary.")
                .key("pay/bonus-form/rate")
                .build(k, |s: &mut App| &mut bonus_form(s).rate)
        } else {
            AmountField::new(&f.amount, sym).label("Amount").help("Before anything is withheld.").key("pay/bonus-form/amount").build(k, |s: &mut App| &mut bonus_form(s).amount)
        };
        let when = SegmentedControl::new(&["Every year", "Once"], Some(usize::from(f.once))).off_when_locked()
            .label("Paid")
            .width(None)
            .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| bonus_form(s).once = i == 1)
            .build(&crate::ui::theme::segments(k))
            .key("pay/bonus-form/when");
        let withholding = LabeledInput::new(&f.withholding, "Withheld, %")
            .help(format!("The usual federal withholding rate on a bonus is {}.", pct(2_200)))
            .key("pay/bonus-form/withholding")
            .build(k, |s: &mut App| &mut bonus_form(s).withholding);
        let mut tail = row().w_full().gap(12.0).items_start().child(col().grow(1.0).w(0.0).child(withholding));
        if f.once {
            let year = LabeledInput::new(&f.year, "In the year").key("pay/bonus-form/year").build(k, |s: &mut App| &mut bonus_form(s).year);
            tail = tail.child(col().w(120.0).child(year));
        }
        let mut d = FormDialog::new("pay/bonus-form", if editing { "Edit bonus" } else { "Add bonus" })
            .open(true)
            .width(440.0)
            .privacy(crate::ui::privacy::dialog_notice(s, k, "pay/bonus-form"))
            .description(format!("On top of {}'s salary.", p.name))
            .field(name)
            .field(Field::new().label("It is").control(how).build(k))
            .field(value)
            .field(Field::new().label("Paid").control(when).build(k))
            .field(tail);
        if editing {
            d = d.field(remove(k, "Remove bonus", "pay/bonus-form/remove", App::remove_bonus));
        }
        d.submit(if editing { "Save" } else { "Add bonus" }, |s: &mut App, _: &mut Tx| {
            s.submit_bonus();
        })
        .on_cancel(|s: &mut App, _: &mut Tx| s.pay.bonus_form = None)
        .build(k, layer);
    }
}
