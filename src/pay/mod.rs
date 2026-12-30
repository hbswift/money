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
mod summary;
mod what_if;
mod tax;
#[cfg(test)]
mod tax_tests;
#[cfg(test)]
mod tests;

use rune::{Cx, El, Tx, col, row};
use rune_kit::{Kit, SegmentedControl, Select, SelectState};

pub use forms::{PersonForm, RaiseForm, SalaryForm};
pub use line_forms::{BonusForm, LineForm};

use crate::instant::PickNow;
use crate::app::{App, Route, Scene};
use crate::model::pay::Person;
use crate::model::tax_tables::Filing;
use crate::model::{Data, Money, PersonId, demo};
use crate::ui::theme;
use crate::ui::{AmountDraft, EmptyState, Screen, TopBar, buttons, icons, page};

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
    pub household_details: bool,
    pub compare_taxes: bool,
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
    ("pay-household-zero", |s| {
        // Two people each taking home −$0.12 a year: the household's −$0.24 reads "$0", in the
        // ordinary ink.
        let mut d = Data::new_file();
        let from = crate::model::Date::new(2026, 1, 1).unwrap_or(demo::today());
        for name in ["Alex", "Sam"] {
            let id = d.add_person(name, crate::model::pay::Frequency::Monthly, Money::from_units(12_000), from);
            d.save_pay_line(id, None, "Parking", crate::model::pay::LineKind::AfterTax, crate::model::pay::Value::Amount(Money::from_cents(100_001)));
        }
        *s = App::scene(d, Route::Pay);
    }),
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
    ("pay-joint-states", |s| {
        // Both file jointly, Sam in California: federal tax on one return, each state on its
        // own pay.
        paid_scene(s);
        if let Some(p) = s.data.pay.people.get_mut(1) {
            p.set_tax_setup(Some(Filing::MarriedJoint), "CA");
        }
    }),
    ("pay-joint-no-state", |s| {
        // Both file jointly, Sam with no state set.
        paid_scene(s);
        if let Some(p) = s.data.pay.people.get_mut(1) {
            p.set_tax_setup(Some(Filing::MarriedJoint), "");
        }
    }),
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
    ("pay-household", |s| {
        paid_scene(s);
        s.pay.household_details = true;
    }),
    ("pay-what-if", |s| {
        paid_scene(s);
        s.pay.what_if.set_text("120000");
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
            f.amount.set_text("110000");
        }
    }),
    ("pay-replace-salary", |s| {
        paid_scene(s);
        s.open_change_salary();
        if let Some(f) = &mut s.pay.salary_form {
            f.amount.set_text("110000");
            if let Some(last) = s.data.person(f.person).and_then(|p| p.salaries.last()) {
                f.from = crate::ui::DateDraft::new(last.from);
            }
        }
    }),
    ("pay-line", |s| {
        paid_scene(s);
        s.open_add_line();
        if let Some(f) = &mut s.pay.line_form {
            f.name.set_text("HSA");
            f.kind = crate::model::pay::LineKind::BeforeTax;
            f.percent = false;
            f.amount.set_text("75");
        }
    }),
    ("pay-line-invalid", |s| {
        paid_scene(s);
        s.open_add_line();
        if let Some(f) = &mut s.pay.line_form {
            f.rate.set_text("140");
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
    let layout = crate::ui::Layout::new(s, cx);
    let bar = TopBar::new("Pay");
    let add_person = buttons::secondary("Add person").icon(&icons::PERSON).on_press(|s: &mut App, _: &mut Tx| s.open_add_person()).build(k).key("pay/add-person");
    let Some(p) = shown(s) else {
        let empty = EmptyState::new(
            "No pay yet",
            "Add a person and their salary, then the taxes and deductions from a payslip, to see take-home pay each year and each payday, and what a raise or a bonus does to it.",
        )
        .icon(&icons::PAY)
        .action("pay/empty-add", "Add person", |s: &mut App, _: &mut Tx| s.open_add_person())
        .build(k);
        return bar.subtitle("Salaries and take-home pay").over(page(k, layout, "pay", [empty]));
    };
    let people = &s.data.pay.people;
    let subtitle = format!("{} estimate", s.today.year());
    let add_line = buttons::primary("Add line").icon(&icons::PLUS).on_press(|s: &mut App, _: &mut Tx| s.open_add_line()).build(k).key("pay/add-line");
    let mut bar = bar.subtitle(subtitle);
    if people.len() > 1 {
        bar = bar.scope(switch(s, k, layer, p));
    }
    let bar = bar.action(add_person).action(add_line);
    let width = layout.width;
    let now = p.salary_on(s.today).map(|x| s.data.pay_breakdown(p, x.annual, s.today.year(), s.today)).unwrap_or_default();
    let payday = summary::payday(s, k, p, &now, layout);
    let lines = person::lines(s, k, p, &now, layout);
    if layout.wide() {
        let left_w = ((width - layout.gap()) / 2.0).floor();
        let right_w = width - left_w - layout.gap();
        let paired = layout.expansive() && people.len() > 1;
        let tile_w = if paired { (right_w - layout.gap()) * 0.5 } else { right_w };
        let trial = what_if::build(s, k, p, &now, tile_w);
        let side = if paired {
            layout.columns(trial, tile_w, summary::household(s, k, tile_w))
        } else {
            col().gap(layout.gap()).child(trial).children((people.len() > 1).then(|| summary::household(s, k, tile_w)))
        };
        let mut left = col().gap(layout.gap()).child(lines).child(future::bonuses(s, k, p, left_w, layout));
        let mut right = col().gap(layout.gap()).child(side).child(future::years(s, k, p, right_w, layout));
        let past = future::past(s, k, p);
        if paired { right = right.child(past); } else { left = left.child(past); }
        left = left.child(person::explanation(s, k, p, &now));
        return bar.over(layout.page(k, "pay", layout.gap(), [payday, layout.columns(left, left_w, right)]));
    }
    let wide = width >= 834.0;
    let side_w = if wide { (width / 3.0).clamp(289.0, 376.0) } else { width };
    let mut side = col().gap(layout.gap()).w(side_w).child(what_if::build(s, k, p, &now, side_w));
    if people.len() > 1 { side = side.child(summary::household(s, k, side_w)); }
    let middle = if wide {
        row().w_full().items_start().gap(32.0).child(lines.grow(1.0).w(0.0).min_w(0.0)).child(side)
    } else {
        col().w_full().gap(layout.gap()).child(lines.w_full()).child(side)
    };
    let mut sections = vec![payday, middle];
    sections.push(future::bonuses(s, k, p, width, layout));
    sections.push(future::years(s, k, p, width, layout));
    sections.push(future::past(s, k, p));
    sections.push(person::explanation(s, k, p, &now));
    bar.over(page(k, layout, "pay", sections))
}

/// Whose pay shows: names side by side for a few people, a menu for more.
fn switch(s: &App, k: &Kit, layer: &mut Vec<El>, shown: &Person) -> El {
    let people = &s.data.pay.people;
    let names: Vec<&str> = people.iter().map(|p| p.name.as_str()).collect();
    let at = people.iter().position(|p| p.id == shown.id);
    let longest = names.iter().map(|name| rune::text::measure(name, &[], k.ty.ui_medium, None).0).fold(0.0f32, f32::max);
    let slot = (longest.ceil() + 24.0).max(52.0);
    if people.len() <= 4 && slot * people.len() as f32 <= 256.0 {
        return SegmentedControl::new(&names, at)
            .label("Person")
            .segment_size(slot, 32.0)
            .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| s.show_person_at(i))
            .build(&theme::segments(k))
            .key("pay/people");
    }
    // Names can repeat; the menu's values are positions.
    let options: Vec<rune_kit::SelectOption> = people.iter().enumerate().map(|(i, p)| rune_kit::SelectOption::new(i.to_string(), p.name.clone())).collect();
    let current = at.map(|i| i.to_string());
    Select::options("pay/people", &options)
        .label("Person")
        .current(current.as_deref())
        .open_state(&s.pay.people_menu, |s: &mut App| &mut s.pay.people_menu)
        .on_toggle_tx(move |_: &mut App, tx: &mut Tx| {
            if let Some(at) = at { tx.scroll_center_in_instant("pay/people-content", format!("pay/people-option-{at}")); }
        })
        .on_choose(|s: &mut App, i: &str, tx: &mut Tx| {
            if let Ok(i) = i.parse() {
                s.show_person_at(i);
            }
            s.land_switch(tx);
        })
        .build(k, layer).max_w(250.0)
}

impl App {
    pub(crate) fn show_person_at(&mut self, i: usize) {
        if let Some(p) = self.data.pay.people.get(i) {
            self.pay.person = Some(p.id);
            self.pay.what_if = AmountDraft::default();
        }
    }
}
