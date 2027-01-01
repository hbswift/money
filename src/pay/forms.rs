//! Pay's dialogs about a person: add / edit (name, how often they're paid, for a new person
//! their salary, and the optional filing status and state that have income tax worked out
//! from the tables: `super::tax::setup_fields`), change salary (the amount and the date it
//! takes effect), raises (the usual one and each coming year's), and "Delete this person?".
//!
//! Keys: `pay/person-form` (`/name`, `/frequency`, `/salary`, `/filing`, `/state`, `/tax-help`,
//! `/delete`), `pay/salary-form` (`/amount`, `/from`), `pay/raises` (`/usual`,
//! `/year-{year}`), `pay/delete-person`.

use rune::{El, Tx, col, row, text};
use rune_kit::{Field, Kit, Select, SelectAppearance, SelectState};

use super::YEARS_AHEAD;
use crate::app::App;
use crate::model::PersonId;
use crate::model::pay::{Frequency, Salary};
use crate::model::projection::{format_rate, parse_rate};
use crate::model::tax_tables::Filing;
use crate::ui::{AmountDraft, AmountField, ConfirmDialog, DateDraft, DateInput, FormDialog, LabeledInput, TextDraft};

#[derive(Clone, Debug, Default)]
pub struct PersonForm {
    /// The person being edited; `None` when adding.
    pub editing: Option<PersonId>,
    pub name: TextDraft,
    pub frequency: Frequency,
    pub frequency_menu: SelectState,
    /// A new person's salary.
    pub salary: AmountDraft,
    /// The filing status, when income tax is to be worked out from the tables.
    pub filing: Option<Filing>,
    pub filing_menu: SelectState,
    /// The state's postal code; empty: none.
    pub state: String,
    pub state_menu: SelectState,
}

#[derive(Clone, Debug, Default)]
pub struct SalaryForm {
    pub person: PersonId,
    pub amount: AmountDraft,
    /// The date the salary takes effect.
    pub from: DateDraft,
}

#[derive(Clone, Debug, Default)]
pub struct RaiseForm {
    pub person: PersonId,
    /// The raise applied at the start of each year.
    pub usual: TextDraft,
    /// An explicit rate for a year, or empty to follow the usual rate.
    pub years: Vec<(i32, TextDraft)>,
}

pub(super) fn person_form(s: &mut App) -> &mut PersonForm {
    s.pay.person_form.get_or_insert_with(PersonForm::default)
}

fn salary_form(s: &mut App) -> &mut SalaryForm {
    s.pay.salary_form.get_or_insert_with(SalaryForm::default)
}

fn raise_form(s: &mut App) -> &mut RaiseForm {
    s.pay.raise_form.get_or_insert_with(RaiseForm::default)
}

/// The draft of `year`'s raise (a throwaway one if a late event finds the form gone).
fn year_draft(s: &mut App, year: i32) -> &mut TextDraft {
    let f = raise_form(s);
    let i = match f.years.iter().position(|(y, _)| *y == year) {
        Some(i) => i,
        None => {
            f.years.push((year, TextDraft::default()));
            f.years.len() - 1
        }
    };
    &mut f.years[i].1
}

impl App {
    pub fn open_add_person(&mut self) {
        self.pay.person_form = Some(PersonForm::default());
    }

    pub fn open_edit_person(&mut self, id: PersonId) {
        if let Some(p) = self.data.person(id) {
            let state = p.tax_state().map(|(code, _)| code.to_owned()).unwrap_or_default();
            self.pay.person_form = Some(PersonForm { editing: Some(id), name: TextDraft::new(&p.name), frequency: p.frequency, filing: p.filing, state, ..PersonForm::default() });
        }
    }

    /// Validates the person form; if it's good, saves and closes it. Returns the person's id.
    pub fn submit_person(&mut self) -> Option<PersonId> {
        let symbol = self.currency_symbol().to_owned();
        let today = self.today;
        let f = self.pay.person_form.as_mut()?;
        let name = f.name.require("Enter a name.");
        if let Some(n) = &name
            && n.chars().count() > 40
        {
            f.name.error = Some("Use at most 40 characters.".to_owned());
            return None;
        }
        let (editing, frequency, filing, state) = (f.editing, f.frequency, f.filing, f.state.clone());
        let id = match editing {
            Some(id) => {
                let name = name?;
                self.edit(|d| {
                    if let Some(p) = d.person_mut(id) {
                        p.name = name;
                        p.frequency = frequency;
                        p.filing = filing;
                        // A code the tables don't know (a file from elsewhere) shows as "No
                        // state" and is left as it is unless a state is chosen here.
                        if !state.is_empty() || p.tax_state().is_some() {
                            p.set_tax_setup(filing, &state);
                        }
                    }
                });
                id
            }
            None => {
                let salary = f.salary.validate(&symbol, false);
                let (name, salary) = (name?, salary?);
                self.edit(|d| {
                    let id = d.add_person(&name, frequency, salary, today);
                    if let Some(p) = d.person_mut(id) {
                        p.set_tax_setup(filing, &state);
                    }
                    id
                })
            }
        };
        self.pay.person_form = None;
        self.pay.person = Some(id);
        Some(id)
    }

    pub fn ask_delete_person(&mut self) {
        self.pay.delete_person = self.pay.person_form.take().and_then(|f| f.editing);
    }

    /// Deletes the person awaiting confirmation, with their lines, bonuses and salaries.
    pub fn confirm_delete_person(&mut self) {
        if let Some(id) = self.pay.delete_person.take() {
            self.edit(|d| d.delete_person(id));
            self.pay.person = None;
            self.pay.what_if = AmountDraft::default();
        }
    }

    pub fn open_change_salary(&mut self) {
        let Some(p) = super::shown(self) else { return };
        self.pay.salary_form = Some(SalaryForm { person: p.id, amount: AmountDraft::default(), from: DateDraft::new(self.today) });
    }

    /// Only replace the entry whose date and amount the dialog showed.
    fn submit_salary(&mut self, warned: Option<Salary>) -> bool {
        let symbol = self.currency_symbol().to_owned();
        let Some(f) = self.pay.salary_form.as_mut() else { return false };
        let amount = f.amount.validate(&symbol, false);
        let from = f.from.validate();
        let (Some(amount), Some(from)) = (amount, from) else { return false };
        let person = f.person;
        if self.data.person(person).and_then(|p| p.salaries.iter().find(|s| s.from == from)).copied() != warned {
            f.from.error = Some("Check the date and salary, then try again.".into());
            return false;
        }
        self.edit(|d| {
            if let Some(p) = d.person_mut(person) {
                p.set_salary(from, amount);
            }
        });
        self.pay.salary_form = None;
        true
    }

    /// Removes a past salary (never the last one left).
    pub fn remove_salary(&mut self, from: crate::model::Date) {
        let Some(id) = super::shown(self).map(|p| p.id) else { return };
        self.edit(|d| {
            if let Some(p) = d.person_mut(id)
                && p.salaries.len() > 1
            {
                p.salaries.retain(|x| x.from != from);
            }
        });
    }

    pub fn open_raises(&mut self) {
        let Some(p) = super::shown(self) else { return };
        let first = self.today.year() + 1;
        let years = (first..first + YEARS_AHEAD as i32).map(|year| {
            let own = p.raises.iter().find(|r| r.year == year);
            (year, own.map(|r| TextDraft::new(&format_rate(r.bp))).unwrap_or_default())
        }).collect();
        self.pay.raise_form = Some(RaiseForm { person: p.id, usual: TextDraft::new(&format_rate(p.raise_bp)), years });
    }

    /// Save typed rates even if they happen to match the usual one today.
    pub fn submit_raises(&mut self) -> bool {
        let Some(f) = self.pay.raise_form.as_mut() else { return false };
        let mut ok = true;
        let mut read = |d: &mut TextDraft| match parse_rate(&d.edit.text) {
            Ok(bp) => {
                d.error = None;
                Some(bp)
            }
            Err(e) => {
                d.error = Some(e.to_string());
                ok = false;
                None
            }
        };
        let usual = read(&mut f.usual);
        let mut exceptions = Vec::new();
        for (year, draft) in &mut f.years {
            if draft.value().is_empty() {
                draft.error = None;
            } else if let Some(rate) = read(draft) {
                exceptions.push((*year, rate));
            }
        }
        let (true, Some(usual)) = (ok, usual) else { return false };
        let person = f.person;
        // The dialog only edits the five years it displays.
        if let Some(p) = self.data.person(person) {
            exceptions.extend(p.raises.iter().filter(|r| !f.years.iter().any(|(y, _)| *y == r.year)).map(|r| (r.year, r.bp)));
        }
        self.edit(|d| {
            if let Some(p) = d.person_mut(person) {
                p.set_raises(usual, exceptions);
            }
        });
        self.pay.raise_form = None;
        true
    }
}

/// Mounts whichever of these dialogs is open.
pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let sym = s.money_fmt();
    if let Some(f) = &s.pay.person_form {
        let editing = f.editing.is_some();
        let name = LabeledInput::new(&f.name, "Name").placeholder("Alex").key("pay/person-form/name").build(k, |s: &mut App| &mut person_form(s).name);
        let labels: Vec<&str> = Frequency::ALL.iter().map(|x| x.label()).collect();
        let frequency = Select::new("pay/person-form/frequency", &labels).disabled(crate::ui::edits::locked())
            .appearance(SelectAppearance::Field)
            .fill()
            .label("Paid")
            .current(Some(f.frequency.label()))
            .open_state(&f.frequency_menu, |s: &mut App| &mut person_form(s).frequency_menu)
            .on_choose(|s: &mut App, label: &str, _: &mut Tx| {
                if let Some(x) = Frequency::ALL.into_iter().find(|x| x.label() == label) {
                    person_form(s).frequency = x;
                }
            })
            .build(k, layer)
            .key("pay/person-form/frequency-trigger");
        let mut d = FormDialog::new("pay/person-form", if editing { "Edit person" } else { "Add person" })
            .open(true)
            .width(460.0)
            .privacy((!editing).then(|| crate::ui::privacy::dialog_notice(s, k, "pay/person-form")).flatten())
            .field(name)
            .field(Field::new().label("Paid").control(frequency).build(k));
        if editing {
            d = d.field(super::tax::setup_fields(f, k, layer));
            let delete = crate::ui::buttons::build_danger(
                crate::ui::buttons::form_danger("Delete person")
                    .on_press(|s: &mut App, _: &mut Tx| s.ask_delete_person()),
                k,
            )
            .key("pay/person-form/delete");
            d = d.field(row().w_full().pt(12.0).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak).child(delete));
        } else {
            let salary = AmountField::new(&f.salary, sym)
                .label("Salary")
                .placeholder(if s.hide_amounts { "Amount" } else { "85,000" })
                .help("A year, before anything comes off.")
                .key("pay/person-form/salary")
                .build(k, |s: &mut App| &mut person_form(s).salary);
            d = d.field(salary).field(super::tax::setup_fields(f, k, layer));
        }
        d.submit(if editing { "Save" } else { "Add person" }, crate::instant::switching(|s: &mut App, _: &mut Tx| {
            s.submit_person();
        }))
        .on_cancel(|s: &mut App, _: &mut Tx| s.pay.person_form = None)
        .build(k, layer);
    }
    if let Some(f) = &s.pay.salary_form
        && let Some(p) = s.data.person(f.person)
    {
        let amount = AmountField::new(&f.amount, sym)
            .label("New salary")
            .help("A year, before anything comes off.")
            .autofocus()
            .key("pay/salary-form/amount")
            .build(k, |s: &mut App| &mut salary_form(s).amount);
        let from = DateInput::new(&f.from).label("From").key("pay/salary-form/from").build(k, layer, |s: &mut App| &mut salary_form(s).from);
        let existing = f.from.date().and_then(|date| p.salaries.iter().find(|salary| salary.from == date)).copied();
        let mut dialog = FormDialog::new("pay/salary-form", format!("Change {}'s salary", p.name))
            .open(true)
            .privacy(crate::ui::privacy::dialog_notice(s, k, "pay/salary-form"))
            .field(amount)
            .field(from);
        let action = if let Some(entry) = existing {
            let warning = format!("This will replace the salary of {} a year from {}.", entry.annual.format(sym), entry.from.short());
            dialog = dialog.field(text(warning).key("pay/salary-form/replacement").role("alert").font(k.ty.ui_medium).color(k.c.warning.fg).wrap());
            "Replace salary"
        } else {
            if let Some(now) = p.salary_on(s.today) {
                dialog = dialog.description(format!("{} a year now. Salaries on other dates are kept.", now.annual.format(sym)));
            }
            "Save salary"
        };
        dialog
            .danger_submit(existing.is_some())
            .submit(action, move |s: &mut App, _: &mut Tx| {
                s.submit_salary(existing);
            })
            .on_cancel(|s: &mut App, _: &mut Tx| s.pay.salary_form = None)
            .build(k, layer);
    }
    if let Some(f) = &s.pay.raise_form
        && let Some(p) = s.data.person(f.person)
    {
        let usual = LabeledInput::new(&f.usual, "Each year, %")
            .help("Applied at the start of every coming year.")
            .select_all_on_focus()
            .key("pay/raises/usual")
            .build(k, |s: &mut App| &mut raise_form(s).usual);
        let mut years = col().w_full().gap(8.0).child(text("A year with a raise of its own").font(k.ty.ui_medium).color(k.c.text_base));
        let mut line = row().w_full().gap(8.0).flex_wrap().items_start();
        for (year, d) in &f.years {
            let year = *year;
            let field = LabeledInput::new(d, format!("{year}, %"))
                .placeholder("Use usual")
                .select_all_on_focus()
                .key(format!("pay/raises/year-{year}"))
                .build(k, move |s: &mut App| year_draft(s, year));
            line = line.child(col().w(96.0).child(field));
        }
        years = years.child(line);
        FormDialog::new("pay/raises", format!("{}'s raises", p.name))
            .open(true)
            .width(600.0)
            .description("Leave a year blank to use the usual raise or enter 0 to freeze the salary. A percentage bonus grows with the salary.")
            .field(usual)
            .field(years)
            .submit("Save raises", |s: &mut App, _: &mut Tx| {
                s.submit_raises();
            })
            .on_cancel(|s: &mut App, _: &mut Tx| s.pay.raise_form = None)
            .build(k, layer);
    }
    if let Some(p) = s.pay.delete_person.and_then(|id| s.data.person(id)) {
        let linked = s.data.income_schedules.iter().any(|sc| sc.pay_link.is_some_and(|l| l.person == p.id));
        let msg = if linked {
            "Their salaries, lines, bonuses and raises go with it. Schedules filled from their pay stay, unlinked. This can't be undone."
        } else {
            "Their salaries, lines, bonuses and raises go with it. Nothing else in the book changes. This can't be undone."
        };
        ConfirmDialog::new(
            "pay/delete-person",
            format!("Delete {}'s pay?", p.name),
            msg,
        )
        .open(true)
        .cancel_is_default()
        .confirm("Delete person", crate::instant::switching(|s: &mut App, _: &mut Tx| s.confirm_delete_person()))
        .on_cancel(|s: &mut App, _: &mut Tx| s.pay.delete_person = None)
        .build(k, layer);
    }
}
