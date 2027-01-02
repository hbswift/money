//! Add event / Edit event, and Delete "{name}"?: a name, an account, which way the money goes,
//! the amount, and the month or months.

use rune::{El, Tx, el, icon, row, text};
use rune_kit::{Field, Kit, SegmentedControl, Select, SelectOption, SelectState};

use super::month_field::{MonthField, Pick};
use crate::app::App;
use crate::instant::PickNow;
use crate::model::life_events::{EventErrors, EventInput, Flow, When, YearMonth};
use crate::model::{AccountId, Date, LifeEventId};
use crate::ui::edits::OffWhenLocked;
use crate::ui::{AmountDraft, AmountField, ConfirmDialog, FormDialog, LabeledInput, TextDraft, icons, theme};

/// How often, as the form asks it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Once,
    Monthly,
    MonthlyUntil,
}

const REPEATS: [(Repeat, &str); 3] = [(Repeat::Once, "Once"), (Repeat::Monthly, "Every month"), (Repeat::MonthlyUntil, "Every month until")];

/// One of the form's two months.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    First,
    Last,
}

/// The event form while open.
#[derive(Clone, Debug, Default)]
pub struct EventForm {
    pub editing: Option<LifeEventId>,
    pub name: TextDraft,
    pub account: Option<AccountId>,
    pub account_menu: SelectState,
    pub flow: Flow,
    pub amount: AmountDraft,
    pub repeat: Repeat,
    pub first: Option<YearMonth>,
    /// Kept while another way to repeat is chosen.
    pub last: Option<YearMonth>,
    /// The month popover that is open, and the month in it.
    pub month: Option<(End, YearMonth)>,
    pub errors: EventErrors,
}

impl App {
    /// The month a new event starts with: next month, or the nearest one the projection has.
    fn next_event_month(&self) -> Option<YearMonth> {
        let (earliest, latest) = self.data.life_event_months()?;
        let month = self.today.first_of_month().add_months(1).clamp(earliest, latest);
        Some((month.year(), month.month()))
    }

    /// Add event (`None`) or Edit event.
    pub fn open_event_form(&mut self, editing: Option<LifeEventId>) {
        let mut f = EventForm { editing, first: self.next_event_month(), ..EventForm::default() };
        if let Some(e) = editing.and_then(|id| self.data.life_event(id)) {
            f.name = TextDraft::new(&e.name);
            f.account = Some(e.account);
            f.flow = e.flow;
            f.amount = super::goals::draft(Some(e.amount));
            f.first = Some(e.when.first());
            f.last = e.when.last().filter(|_| !matches!(e.when, When::Once(_)));
            f.repeat = match e.when {
                When::Once(_) => Repeat::Once,
                When::From(_) => Repeat::Monthly,
                When::Between { .. } => Repeat::MonthlyUntil,
            };
        }
        self.projections.life.form = Some(f);
    }

    /// Save event / Save changes. Says which control to go to when a field has to be put right.
    pub fn save_event_form(&mut self) -> Option<&'static str> {
        let sym = self.currency_symbol().to_owned();
        let f = self.projections.life.form.as_mut()?;
        // Tab can leave an open month popover: its month is taken or left before anything is saved.
        if let Some((end, _)) = f.month {
            return Some(match end { End::First => "projections/life/first/month-done", End::Last => "projections/life/last/month-done" });
        }
        let typed = f.amount.parse(&sym, false);
        let blank = f.amount.edit.text.trim().is_empty();
        let first = f.first.unwrap_or_default();
        let when = match f.repeat {
            Repeat::Once => When::Once(first),
            Repeat::Monthly => When::From(first),
            Repeat::MonthlyUntil => When::Between { first, last: f.last.unwrap_or(first) },
        };
        let input = EventInput { name: f.name.edit.text.clone(), account: f.account, flow: f.flow, amount: typed.as_ref().ok().copied(), when };
        let mut errors = self.data.check_life_event(&input, f.editing);
        if let (false, Err(e)) = (blank, typed) {
            errors.amount = Some(e.to_string());
        }
        if f.repeat == Repeat::MonthlyUntil && f.last.is_none() {
            errors.last = Some("Choose the last month.".into());
        }
        f.name.error = errors.name.clone();
        f.amount.error = errors.amount.clone();
        if errors != EventErrors::default() {
            let fields = [
                (&errors.name, "projections/life/name"),
                (&errors.account, "projections/life/account-trigger"),
                (&errors.amount, "projections/life/amount"),
                (&errors.first, "projections/life/first/month"),
                (&errors.last, "projections/life/last/month"),
            ];
            let wrong = fields.into_iter().find(|(e, _)| e.is_some()).map(|(_, key)| key);
            f.errors = errors;
            return wrong;
        }
        let editing = f.editing;
        self.projections.life.form = None;
        self.edit(|d| match editing {
            Some(id) => d.update_life_event(id, &input),
            None => { d.add_life_event(&input); }
        });
        None
    }

    pub fn delete_event_now(&mut self) {
        let Some(id) = self.projections.life.deleting.take() else { return };
        self.projections.life.form = None;
        self.edit(|d| d.delete_life_event(id));
    }
}

fn form(s: &mut App) -> &mut EventForm {
    s.projections.life.form.get_or_insert_with(Default::default)
}

fn account_field(s: &App, k: &Kit, layer: &mut Vec<El>, f: &EventForm) -> El {
    let mut options: Vec<SelectOption> = s.data.active_accounts().map(|a| SelectOption::new(a.id.to_string(), a.name.clone())).collect();
    // The account it has stays in the list once archived. A deleted one can't be kept.
    if let Some(a) = f.account.and_then(|id| s.data.account(id)).filter(|a| a.archived) {
        options.push(SelectOption::new(a.id.to_string(), format!("{} (Archived)", a.name)));
    }
    let current = f.account.filter(|id| s.data.account(*id).is_some()).map(|id| id.to_string());
    let select = Select::options("projections/life/account", &options).appearance(rune_kit::SelectAppearance::Field).fill()
        .disabled(crate::ui::edits::locked()).label("Account").placeholder("Choose…").current(current.as_deref())
        .open_state(&f.account_menu, |s: &mut App| &mut form(s).account_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            let f = form(s);
            f.account = id.parse().ok().map(AccountId);
            f.errors.account = None;
        })
        .build(k, layer);
    Field::new().label("Account").control(select).error_opt(f.errors.account.as_deref()).build(k)
}

fn month(s: &App, k: &Kit, layer: &mut Vec<El>, f: &EventForm, end: End, label: &str) -> El {
    let (key, value, error) = match end {
        End::First => ("projections/life/first", f.first, &f.errors.first),
        End::Last => ("projections/life/last", f.last, &f.errors.last),
    };
    let (earliest, latest) = s.data.life_event_months().map_or((s.today.year(), s.today.year() + 40), |(a, b)| (a.year(), b.year()));
    let draft = f.month.filter(|(open, _)| *open == end).map(|(_, m)| m);
    let field = MonthField { key, label, value, none: "No month", draft, years: (earliest, latest), clear: false }
        .build(k, layer, move |s: &mut App, pick| {
            let next = s.next_event_month().unwrap_or((s.today.year(), s.today.month()));
            let real = |m: &YearMonth| Date::new(m.0, m.1, 1).is_some();
            let f = form(s);
            let value = match end { End::First => &mut f.first, End::Last => &mut f.last };
            match pick {
                Pick::Toggle => f.month = if f.month.is_some_and(|(open, _)| open == end) { None } else { Some((end, value.filter(real).or(f.first.filter(real)).unwrap_or(next))) },
                Pick::Draft(m) => f.month = Some((end, m)),
                Pick::Done => {
                    *value = f.month.take().map(|(_, m)| m).or(*value);
                    (f.errors.first, f.errors.last) = (None, None);
                }
                Pick::Clear | Pick::Close => f.month = None,
            }
        });
    Field::new().label(label).control(field).error_opt(error.as_deref()).build(k).grow(1.0).w(0.0)
}

fn segments(k: &Kit, key: &str, label: &str, labels: &[&str], at: usize, pick: impl Fn(&mut EventForm, usize) + Clone + 'static) -> El {
    SegmentedControl::new(labels, Some(at)).label(label.to_owned()).width(Some(theme::segments_width(k, labels))).scrolls(false).off_when_locked()
        .on_pick_now(move |s: &mut App, i: usize, _: &mut Tx| pick(form(s), i))
        .build(&theme::segments(k)).key(key.to_owned())
}

pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if let Some(f) = &s.projections.life.form {
        let debt = f.account.and_then(|id| s.data.account(id)).is_some_and(|a| a.is_liability());
        let name = LabeledInput::new(&f.name, "Name").placeholder("Renovate the kitchen").key("projections/life/name")
            .build(k, |s: &mut App| &mut form(s).name);
        let ways = if debt { ["Borrow more", "Extra payment"] } else { ["Withdrawal", "Deposit"] };
        let way = segments(k, "projections/life/flow", "Which way the money goes", &ways, usize::from(f.flow == Flow::Deposit),
            |f, i| f.flow = if i == 1 { Flow::Deposit } else { Flow::Withdrawal });
        let amount = AmountField::new(&f.amount, s.money_fmt()).label(if f.repeat == Repeat::Once { "Amount" } else { "Amount each month" })
            .placeholder("0.00").key("projections/life/amount").select_all_on_focus()
            .build(k, |s: &mut App| &mut form(s).amount);
        let repeat = segments(k, "projections/life/repeat", "How often", &REPEATS.map(|(_, l)| l), REPEATS.iter().position(|(r, _)| *r == f.repeat).unwrap_or(0),
            |f, i| {
                f.repeat = REPEATS.get(i).map_or(Repeat::Once, |(r, _)| *r);
                f.month = None;
                f.errors.last = None;
            });
        let months = row().w_full().gap(16.0).items_start()
            .child(month(s, k, layer, f, End::First, if f.repeat == Repeat::Once { "Month" } else { "First month" }))
            .child(if f.repeat == Repeat::MonthlyUntil { month(s, k, layer, f, End::Last, "Last month") } else { el().grow(1.0).w(0.0) });
        let hint = if debt {
            "To show where a payment comes from, add a withdrawal there."
        } else {
            "To move money between accounts, add an event for each one."
        };
        let hint = row().w_full().gap(8.0).items_start()
            .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted))
            .child(text(hint).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0));
        let mut d = FormDialog::new("projections/life/form", if f.editing.is_some() { "Edit event" } else { "Add event" })
            .in_book(s, k).width(467.0).open(true)
            .privacy(crate::ui::privacy::dialog_notice(s, k, "projections/life/form"))
            .field(name)
            .field(account_field(s, k, layer, f))
            .field(row().w_full().child(way))
            .field(amount)
            .field(row().w_full().child(repeat))
            .field(months)
            .field(hint)
            .submit(if f.editing.is_some() { "Save changes" } else { "Save event" }, |s: &mut App, tx: &mut Tx| {
                if let Some(field) = s.save_event_form() {
                    crate::ui::reveal_invalid_in_dialog(tx, "projections/life/form", None, field, field);
                }
            })
            .on_cancel(|s: &mut App, _: &mut Tx| s.projections.life.form = None);
        if let Some(id) = f.editing {
            d = d.preview(row().child(crate::ui::buttons::build_danger(
                crate::ui::buttons::row_danger("Delete").on_press(move |s: &mut App, _: &mut Tx| s.projections.life.deleting = Some(id)),
                k,
            ).key("projections/life/form/delete")));
        }
        d.build(k, layer);
    }
    if let Some(e) = s.projections.life.deleting.and_then(|id| s.data.life_event(id)) {
        ConfirmDialog::new("projections/life/delete", format!("Delete \u{201c}{}\u{201d}?", e.name), "Only this event will be removed. To leave it out for now, switch it off instead.")
            .width(420.0).open(true).cancel_is_default()
            .confirm("Delete event", crate::instant::switching(|s: &mut App, _: &mut Tx| s.delete_event_now()))
            .on_cancel(|s: &mut App, _: &mut Tx| s.projections.life.deleting = None)
            .build(k, layer);
    }
}
