//! Pay: each person's salary, the taxes and deductions that come off it (the user's own
//! lines, copied from a payslip, and for a person with a filing status the federal and state
//! income tax worked out from the bundled tables), take-home pay per year and per pay period,
//! bonuses, and the coming years under a raise. A page of its own: nothing here feeds
//! Projections or Expenses.
//!
//! The page shows one person at a time (a switch in the toolbar when there are several) under
//! a household total: their salary and take-home; the lines as a small payslip from gross to
//! take-home; "what if my salary were"; bonuses; the coming years; past salaries. Every figure
//! comes from `model::pay` and `model::pay_tax`; an estimate, not tax advice, and the page
//! says so, with what the tables do and don't work out (`tax.rs`).

mod forms;
mod future;
mod line_forms;
mod person;
mod tax;
#[cfg(test)]
mod tax_tests;
#[cfg(test)]
mod tests;

use rune::{Cx, El, Tx, row, text};
use rune_kit::{Kit, SegmentedControl, Select, SelectState};

pub use forms::{PersonForm, RaiseForm, SalaryForm};
pub use line_forms::{BonusForm, LineForm};

use crate::app::{App, Route, Scene};
use crate::model::pay::Person;
use crate::model::tax_tables::Filing;
use crate::model::{Data, Money, PersonId, demo};
use crate::ui::theme::{CARD_LABEL, TILE_FIGURE};
use crate::ui::{AmountDraft, EmptyState, MoneyText, Screen, TopBar, buttons, card, icons, page};

/// Years ahead the "Coming years" table shows.
pub const YEARS_AHEAD: u32 = 5;

/// Pay's transient view state.
#[derive(Default)]
pub struct Ui {
    /// The person shown (the first when unset or gone).
    pub person: Option<PersonId>,
    pub people_menu: SelectState,
    pub person_form: Option<PersonForm>,
    pub salary_form: Option<SalaryForm>,
    pub line_form: Option<LineForm>,
    pub bonus_form: Option<BonusForm>,
    pub raise_form: Option<RaiseForm>,
    /// A person waiting for "Delete?" to be confirmed.
    pub delete_person: Option<PersonId>,
    /// "What if my salary were": the amount being tried.
    pub what_if: AmountDraft,
}

impl Ui {
    /// Whether one of Pay's dialogs is open (menu commands wait).
    pub fn dialog_open(&self) -> bool {
        self.person_form.is_some()
            || self.salary_form.is_some()
            || self.line_form.is_some()
            || self.bonus_form.is_some()
            || self.raise_form.is_some()
            || self.delete_person.is_some()
    }
}

/// The person the page shows.
pub fn shown(s: &App) -> Option<&Person> {
    let people = &s.data.pay.people;
    s.pay.person.and_then(|id| people.iter().find(|p| p.id == id)).or(people.first())
}

fn paid_scene(s: &mut App) {
    *s = App::scene(crate::model::demo_more::paid(), Route::Pay);
}

/// The couple's page with the first person's filing status and state set otherwise.
fn tax_scene(s: &mut App, filing: Option<Filing>, state: &str) {
    paid_scene(s);
    if let Some(p) = s.data.pay.people.first_mut() {
        p.set_tax_setup(filing, state);
    }
}

/// Headless scenes for this screen (`--scene <name>`).
pub const SCENES: &[Scene] = &[
    ("pay", paid_scene),
    ("pay-empty", |s| *s = App::scene(Data::new_file(), Route::Pay)),
    ("pay-second", |s| {
        // The second person of a couple's book.
        paid_scene(s);
        s.pay.person = s.data.pay.people.get(1).map(|p| p.id);
    }),
    ("pay-typed", |s| {
        // Nobody has a filing status: every tax is a typed line, as before the tables.
        *s = App::scene(crate::model::demo_more::paid_typed(), Route::Pay);
    }),
    ("pay-tax-caveats", |s| {
        // A head of household in California: the state's single schedule, and its caveat.
        tax_scene(s, Some(Filing::HeadOfHousehold), "CA");
    }),
    ("pay-tax-no-state-tax", |s| tax_scene(s, Some(Filing::Single), "TX")),
    ("pay-tax-needs-filing", |s| tax_scene(s, None, "OR")),
    ("pay-tax-next-year", |s| {
        // January 2027: the federal tables are bundled, the states' not published yet.
        paid_scene(s);
        s.today = crate::model::Date::new(2027, 1, 15).unwrap_or(s.today);
    }),
    ("pay-person-state", |s| {
        paid_scene(s);
        if let Some(id) = shown(s).map(|p| p.id) {
            s.open_edit_person(id);
        }
        if let Some(f) = &mut s.pay.person_form {
            f.state_menu.open();
        }
    }),
    ("pay-one", |s| {
        // One person, no lines yet: everything is taken home until some are added.
        let mut d = Data::new_file();
        d.add_person("Jordan", crate::model::pay::Frequency::Monthly, Money::from_cents(7_200_000), demo::today());
        *s = App::scene(d, Route::Pay);
    }),
    ("pay-what-if", |s| {
        paid_scene(s);
        s.pay.what_if.edit = rune::TextEdit::new("120,000");
    }),
    ("pay-add-person", |s| {
        *s = App::scene(Data::new_file(), Route::Pay);
        s.open_add_person();
    }),
    ("pay-edit-person", |s| {
        paid_scene(s);
        if let Some(id) = shown(s).map(|p| p.id) {
            s.open_edit_person(id);
        }
    }),
    ("pay-salary", |s| {
        paid_scene(s);
        s.open_change_salary();
        if let Some(f) = &mut s.pay.salary_form {
            f.amount.edit = rune::TextEdit::new("110,000");
        }
    }),
    ("pay-line", |s| {
        paid_scene(s);
        s.open_add_line();
        if let Some(f) = &mut s.pay.line_form {
            f.name.edit = rune::TextEdit::new("HSA");
            f.kind = crate::model::pay::LineKind::BeforeTax;
            f.percent = false;
            f.amount.edit = rune::TextEdit::new("75");
        }
    }),
    ("pay-line-invalid", |s| {
        paid_scene(s);
        s.open_add_line();
        if let Some(f) = &mut s.pay.line_form {
            f.rate.edit = rune::TextEdit::new("140");
        }
        s.submit_line(false);
    }),
    ("pay-bonus", |s| {
        paid_scene(s);
        let first = shown(s).and_then(|p| p.bonuses.first().map(|b| b.id));
        if let Some(id) = first {
            s.open_edit_bonus(id);
        }
    }),
    ("pay-raises", |s| {
        paid_scene(s);
        s.open_raises();
    }),
    ("pay-delete-person", |s| {
        paid_scene(s);
        s.pay.delete_person = shown(s).map(|p| p.id);
    }),
];

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    forms::dialogs(s, k, layer);
    line_forms::dialogs(s, k, layer);
    let bar = TopBar::new("Pay");
    let add_person = buttons::secondary("Add person").icon(&icons::PLUS).on_press(|s: &mut App, _: &mut Tx| s.open_add_person()).build(k).key("pay/add-person");
    let Some(p) = shown(s) else {
        let empty = EmptyState::new(
            "No pay yet",
            "Add a person and their salary, then the taxes and deductions from a payslip, to see take-home pay each year and each payday, and what a raise or a bonus does to it.",
        )
        .icon(&icons::PAY)
        .action("pay/empty-add", "Add person", |s: &mut App, _: &mut Tx| s.open_add_person())
        .build(k);
        return bar.subtitle("Salaries and take-home pay").over(page(k, "pay", [empty]));
    };
    let people = &s.data.pay.people;
    let subtitle = match people.len() {
        1 => "Take-home pay \u{b7} an estimate, not tax advice".to_owned(),
        n => format!("{n} people \u{b7} an estimate, not tax advice"),
    };
    let add_line = buttons::primary("Add line").icon(&icons::PLUS).on_press(|s: &mut App, _: &mut Tx| s.open_add_line()).build(k).key("pay/add-line");
    let mut bar = bar.subtitle(subtitle);
    if people.len() > 1 {
        bar = bar.scope(switch(s, k, layer, p));
    }
    let bar = bar.action(add_person).action(add_line);
    let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
    let width = crate::ui::page_width(cx.window_size().0, sidebar);
    let mut sections = Vec::new();
    if people.len() > 1 {
        sections.push(household(s, k));
    }
    sections.push(person::summary(s, k, p, width));
    sections.push(person::lines(s, k, p, width));
    sections.push(person::what_if(s, k, p));
    sections.push(future::bonuses(s, k, p, width));
    sections.push(future::years(s, k, p, width));
    sections.push(future::past(s, k, p));
    let now = p.salary_on(s.today).map(|x| p.breakdown(x.annual, s.today.year())).unwrap_or_default();
    sections.push(tax::about(k, p, &now.income_tax));
    bar.over(page(k, "pay", sections))
}

/// Whose pay shows: names side by side for a few people, a menu for more.
fn switch(s: &App, k: &Kit, layer: &mut Vec<El>, shown: &Person) -> El {
    let people = &s.data.pay.people;
    let names: Vec<&str> = people.iter().map(|p| p.name.as_str()).collect();
    let at = people.iter().position(|p| p.id == shown.id);
    if people.len() <= 4 {
        return SegmentedControl::new(&names, at)
            .label("Person")
            .fit()
            .on_pick(|s: &mut App, i: usize, _: &mut Tx| s.show_person_at(i))
            .build(k)
            .key("pay/people");
    }
    // Names can repeat; the menu's values are positions.
    let options: Vec<rune_kit::SelectOption> = people.iter().enumerate().map(|(i, p)| rune_kit::SelectOption::new(i.to_string(), p.name.clone())).collect();
    let current = at.map(|i| i.to_string());
    Select::options("pay/people", &options)
        .label("Person")
        .current(current.as_deref())
        .open_state(&s.pay.people_menu, |s: &mut App| &mut s.pay.people_menu)
        .on_choose(|s: &mut App, i: &str, _: &mut Tx| {
            if let Ok(i) = i.parse() {
                s.show_person_at(i);
            }
        })
        .build(k, layer)
}

/// One labelled figure of a strip.
pub(super) fn figure(k: &Kit, sym: &str, key: &str, label: &str, m: Money, under: String) -> El {
    rune::col()
        .key(key.to_owned())
        .label(format!("{label}: {}", m.format(sym)))
        .grow(1.0)
        .w(0.0)
        .min_w(0.0)
        .gap(2.0)
        .px(24.0)
        .child(text(label.to_owned()).font(CARD_LABEL).color(k.c.text_muted).single_line().truncate())
        .child(MoneyText::new(m, sym).whole().compact_if_huge().style(TILE_FIGURE).align_start().build(k).shrink().truncate())
        .child(text(under).font(k.ty.ui).color(k.c.text_muted).wrap().shrink().min_w(0.0))
}

pub(super) fn rule(k: &Kit) -> El {
    rune::el().w(1.0).h(64.0).fill(k.c.border_weak).a11y_hidden()
}

/// Everyone's pay this year, added up.
fn household(s: &App, k: &Kit) -> El {
    let sym = s.symbol();
    let h = s.data.household(s.today);
    let n = s.data.pay.people.len();
    let month = Money::from_cents((h.total().cents() + 6) / 12);
    let bonus = if h.bonus_net.is_zero() { "after taxes and deductions".to_owned() } else { format!("with {} of bonuses after withholding", h.bonus_net.format_whole(sym)) };
    let strip = row()
        .key("pay/household")
        .w_full()
        .py(16.0)
        .items_center()
        .child(figure(k, sym, "pay/household-salary", "Household salaries", h.salary, format!("{n} people, {}", s.today.year())))
        .child(rule(k))
        .child(figure(k, sym, "pay/household-take-home", "Household take-home", h.total(), bonus))
        .child(rule(k))
        .child(figure(k, sym, "pay/household-month", "A month", month, "a twelfth of the year's take-home".into()));
    card(k).child(strip)
}

impl App {
    fn show_person_at(&mut self, i: usize) {
        if let Some(p) = self.data.pay.people.get(i) {
            self.pay.person = Some(p.id);
            self.pay.what_if = AmountDraft::default();
        }
    }
}
