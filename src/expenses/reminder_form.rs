//! The reminder dialogs (B3): Repeat a bill / New reminder / Edit reminder (25, 73), the
//! review of a bill already logged (27) or the choice of one (Use existing), and Delete
//! reminder.

use rune::{El, Tx, col, el, row, text};
use rune_kit::{Kit, Select, SelectOption, SelectState, TextInput};

use super::recurring::date_words;
use super::summary::category_label;
use crate::app::App;
use crate::model::reminders::{EVERY, Reminder, every_choice};
use crate::model::subscriptions::ReminderState;
use crate::model::{AccountId, BillId, CategoryId, Date, ReminderId, SubscriptionId, payees};
use crate::ui::{ConfirmDialog, DateDraft, DateInput, FormDialog, LabeledInput, TextDraft, badges, theme};

/// The reminder form's state.
#[derive(Clone, Debug, Default)]
pub struct ReminderForm {
    pub editing: Option<ReminderId>,
    /// The bill it repeats (Repeat), shown as the summary.
    pub seed: Option<BillId>,
    /// The subscription a new one is for (Add reminder there): saving links them.
    pub subscription: Option<SubscriptionId>,
    pub payee: TextDraft,
    pub category: Option<CategoryId>,
    pub category_menu: SelectState,
    pub category_error: Option<String>,
    pub debt: Option<AccountId>,
    pub debt_menu: SelectState,
    /// An archived or removed debt on a reminder being resumed (B3, account lifecycle).
    pub debt_error: Option<String>,
    pub every: u8,
    pub every_menu: SelectState,
    pub first: DateDraft,
    pub fill: bool,
    pub fill_menu: SelectState,
    pub paused: bool,
    /// Another reminder already covers this bill.
    pub duplicate: Option<(ReminderId, Date)>,
}

fn form(s: &mut App) -> &mut ReminderForm {
    s.expenses.reminder_form.get_or_insert_with(ReminderForm::default)
}

/// The match review (27) or the choice of a bill (Use existing).
#[derive(Clone, Debug, Default)]
pub struct Matching {
    pub reminder: ReminderId,
    pub occurrence: u32,
    /// Choosing from every eligible bill (Use existing), not reviewing the month's matches.
    pub choose: bool,
    pub chosen: Option<BillId>,
    pub search: rune::TextEdit,
    pub error: Option<String>,
}

impl App {
    /// New reminder: an empty form dated today, monthly.
    pub fn open_new_reminder(&mut self, tx: &mut Tx) {
        self.forget_skip_undo();
        self.expenses.reminder_form = Some(ReminderForm { every: 1, first: DateDraft::new(self.today), fill: true, ..ReminderForm::default() });
        tx.focus_when_shown("expenses/reminder/payee", true);
    }

    /// Repeat: the form seeded from `bill`, first reminder a month after it.
    pub fn open_repeat_bill(&mut self, bill: BillId, tx: &mut Tx) {
        self.forget_skip_undo();
        let Some(b) = self.data.bill(bill).cloned() else { return };
        self.expenses.reminder_form = Some(ReminderForm {
            seed: Some(bill),
            payee: TextDraft::new(&b.payee),
            category: Some(b.category),
            debt: b.debt,
            every: 1,
            first: DateDraft::new(b.date.add_months(1)),
            fill: true,
            ..ReminderForm::default()
        });
        tx.focus_when_shown("expenses/reminder/every-trigger", true);
    }

    /// Edit reminder: its payee, category, debt, repeat, next reminder and prefill.
    pub fn open_edit_reminder(&mut self, id: ReminderId, tx: &mut Tx) {
        self.forget_skip_undo();
        let Some(r) = self.data.reminder(id).cloned() else { return };
        self.expenses.reminder_form = Some(ReminderForm {
            editing: Some(id),
            seed: None,
            payee: TextDraft::new(&r.payee),
            category: Some(r.category),
            debt: r.debt,
            every: r.every,
            first: DateDraft::new(self.data.reminder_next(&r).1),
            fill: r.fill_amount,
            paused: r.paused,
            ..ReminderForm::default()
        });
        tx.focus_when_shown("expenses/reminder/payee", true);
    }

    /// Save reminder / Save changes, or the errors under their fields.
    pub fn save_reminder(&mut self) {
        let today = self.today;
        let known: Vec<CategoryId> = self.data.categories.iter().map(|c| c.id).collect();
        let seed_date = self.expenses.reminder_form.as_ref().and_then(|f| f.seed).and_then(|b| self.data.bill(b)).map(|b| b.date);
        // An active reminder can't pay an archived or removed debt.
        let debt_off = self.expenses.reminder_form.as_ref().and_then(|f| (!f.paused).then_some(f.debt).flatten())
            .and_then(|d| match self.data.account(d) {
                None => Some("Choose an available debt or None."),
                Some(a) if a.archived => Some("The account is archived. Choose another debt or None before resuming."),
                Some(_) => None,
            });
        let Some(f) = &mut self.expenses.reminder_form else { return };
        f.duplicate = None;
        f.debt_error = debt_off.map(str::to_owned);
        let payee = payees::tidy(f.payee.value());
        // A long name its bills have is kept; only one typed here is held to the limit.
        let kept = f.seed.is_some() || f.editing.and_then(|id| self.data.reminder(id)).is_some_and(|r| r.payee == payee);
        f.payee.error = if payee.is_empty() { Some("Enter a payee.".into()) } else if !kept && payee.chars().count() > 80 { Some("Use at most 80 characters.".into()) } else { None };
        let category = f.category.filter(|c| known.contains(c));
        f.category_error = category.is_none().then(|| "Choose a category.".into());
        let first = f.first.validate();
        if let (Some(d), Some(seed)) = (first, seed_date)
            && d <= seed
        {
            f.first.error = Some("Choose a reminder after the last bill.".into());
        }
        let leaves = f.editing.filter(|id| self.data.reminder_leaves(*id, &payee, f.debt));
        // A date its subscription's pause covers is never due: it would say one date and mean another.
        let pauses = self.data.subscriptions.iter().filter(|_| leaves.is_none())
            .find(|s| f.subscription == Some(s.id) || f.editing.is_some() && s.reminder == f.editing).map(|s| s.pauses.as_slice());
        if let Some(p) = first.and_then(|d| pauses.unwrap_or_default().iter().find(|p| p.covers(d))) {
            f.first.error = Some(format!("It\u{2019}s paused then. Choose {} or later.", p.until.short()));
        }
        if f.payee.error.is_some() || f.category_error.is_some() || f.first.error.is_some() || f.debt_error.is_some() {
            return;
        }
        let (Some(category), Some(first)) = (category, first) else { return };
        let (editing, debt, every, fill, paused, seed, subscription) = (f.editing, f.debt, f.every, f.fill, f.paused, f.seed, f.subscription);
        // The same payee, category, repeat and date as an active reminder: never merged.
        let dup = self.data.reminders.iter().find(|r| Some(r.id) != editing && !r.paused && payees::key(&r.payee) == payees::key(&payee)
            && r.category == category && r.every == every && self.data.reminder_next(r).1 == first).map(|r| (r.id, first));
        if dup.is_some() {
            if let Some(f) = &mut self.expenses.reminder_form { f.duplicate = dup; }
            return;
        }
        match editing {
            Some(id) => {
                let resume = self.data.reminder(id).is_some_and(|r| r.paused) && !paused;
                self.edit(|d| {
                    // A new date starts the schedule again there, whatever a pause covered after it.
                    let same = d.reminder(id).is_some_and(|r| d.reminder_next(r).1 == first);
                    if let Some(id) = leaves { d.unlink_reminder(id, if same { first.max(today) } else { first }); }
                    let Some((next, proposed)) = d.reminder(id).map(|r| (d.reminder_next(r).1, d.reminder_resumes(r, today))) else { return };
                    let Some(r) = d.reminder_mut(id) else { return };
                    r.payee = payee;
                    r.category = category;
                    r.debt = debt;
                    r.fill_amount = fill;
                    r.paused = paused;
                    // Resumed on the date proposed (the original schedule's first on or after
                    // today): the schedule and its day of the month stay, the months paused are
                    // passed over (`Reminder::resume`).
                    if resume && r.every == every && first == proposed {
                        r.resume(today);
                        return;
                    }
                    // A new repeat or next date changes the unanswered occurrences only
                    // (`Reminder::reschedule`): every answer is kept with its bill.
                    if r.every != every || next != first || resume {
                        let anchor = if resume && first < today { first_on_or_after(first, every, today) } else { first };
                        r.reschedule(every, anchor);
                    }
                });
            }
            None => {
                self.edit(|d| {
                    let id = ReminderId(d.new_id());
                    d.reminders.push(Reminder { id, payee, category, debt, seed, every, anchor: first, paused: false, fill_amount: fill, resolved: Vec::new(), earlier: Vec::new() });
                    if let Some(s) = subscription { d.link_subscription_reminder(s, id); }
                });
            }
        }
        self.expenses.reminder_form = None;
    }

    /// Review / Use existing
    pub fn open_reminder_match(&mut self, id: ReminderId, i: u32, choose: bool) {
        self.forget_skip_undo();
        let chosen = self.data.reminder(id).and_then(|r| {
            let m = self.data.reminder_matches(r, i);
            (m.len() == 1 && !choose).then(|| m[0].id)
        });
        self.expenses.matching = Some(Matching { reminder: id, occurrence: i, choose, chosen, ..Matching::default() });
    }

    /// Delete reminder, confirmed.
    pub fn confirm_delete_reminder(&mut self) {
        if let Some(id) = self.expenses.delete_reminder.take() {
            self.edit(|d| d.delete_reminder(id));
            self.expenses.reminder_form = None;
        }
    }
}

/// The first anchored date on or after `today`, stepping `every` months from `from`.
fn first_on_or_after(from: Date, every: u8, today: Date) -> Date {
    let mut i = 0;
    while from.add_months(i * i32::from(every)) < today && i < 10_000 {
        i += 1;
    }
    from.add_months(i * i32::from(every))
}

/// `short`: a window too short for five candidate rows in Use an existing bill with the
/// question and its consequence still in view (the smallest window): three are shown.
pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>, short: bool) {
    reminder_dialog(s, k, layer);
    match_dialog(s, k, layer, short);
    if let Some(r) = s.expenses.delete_reminder.and_then(|id| s.data.reminder(id)) {
        ConfirmDialog::new("expenses/delete-reminder", "Delete this reminder?", format!("The reminder for {} will stop. Every bill you logged will stay in Expenses.", r.payee))
            .width(420.0)
            .open(true)
            .cancel_is_default()
            .confirm("Delete reminder", |s: &mut App, _: &mut Tx| s.confirm_delete_reminder())
            .on_cancel(|s: &mut App, _: &mut Tx| s.expenses.delete_reminder = None)
            .build(k, layer);
    }
}

fn reminder_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(f) = &s.expenses.reminder_form else { return };
    let editing = f.editing.is_some();
    let title = if editing { "Edit reminder" } else if f.seed.is_some() { "Repeat a bill" } else { "New reminder" };
    let mut dialog = FormDialog::new("expenses/reminder", title).in_book(s, k).width(457.0).open(true)
        .privacy(f.seed.and_then(|_| crate::ui::privacy::dialog_notice(s, k, "expenses/reminder")));
    if let Some((id, date)) = f.duplicate {
        dialog = dialog.field(crate::ui::Banner::Warning.row(k, true).key("expenses/reminder/duplicate").role("alert")
            .child(text(format!("There\u{2019}s already a reminder for this bill on {}.", date_words(date, s.today))).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
            .child(crate::ui::buttons::section_action("Show reminder").on_press(move |s: &mut App, tx: &mut Tx| s.open_edit_reminder(id, tx)).build(k).key("expenses/reminder/show-duplicate")));
    }
    if let Some(b) = f.seed.and_then(|id| s.data.bill(id)) {
        let badge_name = category_label(&s.data, b.category);
        let name = super::summary::bill_category_summary(&s.data, b);
        dialog = dialog.field(row().key("expenses/reminder/summary").w_full().gap(8.0).items_center().py(12.0).px(12.0).radius(12.0).fill(theme::tint(k))
            .child(badges::bill(k, &badge_name, &b.payee).disc(32.0))
            .child(col().grow(1.0).w(0.0).min_w(0.0)
                .child(text(b.payee.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                .child(text(format!("{name}  \u{b7}  {}", b.date.short())).font(k.ty.small).color(k.c.text_muted).single_line().truncate()))
            .child(text(b.amount.format(s.money_fmt())).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base)));
    } else {
        dialog = dialog.field(LabeledInput::new(&f.payee, "Payee").placeholder("Enter a payee").key("expenses/reminder/payee")
            .build(k, |s: &mut App| &mut form(s).payee));
        let options: Vec<SelectOption> = s.data.categories.iter().filter(|c| !c.archived || Some(c.id) == f.category)
            .map(|c| SelectOption::new(c.id.to_string(), category_label(&s.data, c.id))).collect();
        let current = f.category.map(|c| c.to_string());
        let mut field = col().w_full().gap(4.0)
            .child(text("Category").font(k.ty.ui_medium).color(k.c.text_base))
            .child(Select::options("expenses/reminder/category", &options).disabled(crate::ui::edits::locked()).appearance(rune_kit::SelectAppearance::Field).fill().label("Category").placeholder("Choose a category")
                .invalid(f.category_error.is_some()).current(current.as_deref())
                .open_state(&f.category_menu, |s: &mut App| &mut form(s).category_menu)
                .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
                    let f = form(s);
                    f.category = id.parse().ok().map(CategoryId);
                    f.category_error = None;
                })
                .build(k, layer).w_full());
        if let Some(e) = &f.category_error {
            field = field.child(text(e.clone()).font(k.ty.small).color(k.c.danger.fg).role("alert"));
        }
        dialog = dialog.field(field);
    }
    // A subscription's reminder pays no debt: one that does is never linked to it.
    if f.subscription.is_none() && let Some(debt) = super::bill_form::debt_select(s, k, layer, f.debt, &f.debt_menu, true, "expenses/reminder/debt", |s: &mut App| &mut form(s).debt_menu, |s: &mut App, id| { let f = form(s); f.debt = id; f.debt_error = None; }) {
        dialog = dialog.field(col().w_full().gap(4.0)
            .child(row().gap(4.0).child(text("Pays debt").font(k.ty.ui_medium).color(k.c.text_base)).child(text("(optional)").font(k.ty.ui).color(k.c.text_muted)))
            .child(debt.w_full())
            .child(text("The link carries over to each bill you confirm.").font(k.ty.small).color(k.c.text_muted))
            .children(f.debt_error.clone().map(|e| text(e).font(k.ty.small).color(k.c.danger.fg).role("alert").wrap())));
    }
    if f.editing.is_some_and(|id| s.data.reminder_leaves(id, f.payee.value(), f.debt)) {
        dialog = dialog.field(text("It won\u{2019}t pause or stop with its subscription any more.").key("expenses/reminder/leaves").font(k.ty.small).color(k.c.text_base).wrap());
    }
    let every: Vec<SelectOption> = EVERY.iter().map(|n| SelectOption::new(n.to_string(), every_choice(*n))).collect();
    let current = f.every.to_string();
    let repeat = col().grow(1.0).w(0.0).gap(4.0)
        .child(text("Repeat").font(k.ty.ui_medium).color(k.c.text_base))
        .child(Select::options("expenses/reminder/every", &every).disabled(crate::ui::edits::locked()).appearance(rune_kit::SelectAppearance::Field).fill().label("Repeat").current(Some(&current))
            .open_state(&f.every_menu, |s: &mut App| &mut form(s).every_menu)
            .on_choose(|s: &mut App, id: &str, _: &mut Tx| form(s).every = id.parse().unwrap_or(1))
            .build(k, layer).w_full().key("expenses/reminder/every-trigger"));
    let date = col().grow(1.0).w(0.0).gap(4.0)
        .child(text(if editing { "Next reminder" } else { "First reminder" }).font(k.ty.ui_medium).color(k.c.text_base))
        .child(DateInput::new(&f.first).inline(true).label(if editing { "Next reminder" } else { "First reminder" }).key("expenses/reminder/first")
            .build(k, layer, |s: &mut App| &mut form(s).first));
    dialog = dialog.field(row().w_full().gap(16.0).items_start().child(repeat).child(date));
    let fills = [SelectOption::new("fill", "Fill in the last amount"), SelectOption::new("blank", "Leave the amount blank")];
    let has_last = f.seed.is_some() || f.editing.and_then(|id| s.data.reminder(id)).is_some_and(|r| s.data.last_logged(r).is_some());
    let fill_help = match (f.fill, has_last) {
        (true, true) => "The amount will be selected so you can type over it.",
        (true, false) => "There\u{2019}s no last amount yet. Enter it when you log the first bill.",
        (false, _) => "Type the amount from each bill when you log it.",
    };
    dialog = dialog.field(col().w_full().gap(4.0)
        .child(text("When I log a bill").font(k.ty.ui_medium).color(k.c.text_base))
        .child(Select::options("expenses/reminder/fill", &fills).disabled(crate::ui::edits::locked()).appearance(rune_kit::SelectAppearance::Field).fill().label("When I log a bill").current(Some(if f.fill { "fill" } else { "blank" }))
            .open_state(&f.fill_menu, |s: &mut App| &mut form(s).fill_menu)
            .on_choose(|s: &mut App, id: &str, _: &mut Tx| form(s).fill = id == "fill")
            .build(k, layer).w_full())
        .child(text(fill_help).font(k.ty.small).color(k.c.text_muted).wrap()));
    if let Some(id) = f.editing {
        let pause = crate::ui::buttons::row_edit(if f.paused { "Resume reminder" } else { "Pause reminder" })
            .on_press(|s: &mut App, _: &mut Tx| {
                // Resuming proposes the first date of the original schedule on or after today,
                // shown in Next reminder before Save.
                let today = s.today;
                let proposal = s.expenses.reminder_form.as_ref().and_then(|f| f.editing).and_then(|id| s.data.reminder(id)).map(|r| s.data.reminder_resumes(r, today));
                let f = form(s);
                f.paused = !f.paused;
                if !f.paused && let Some(d) = proposal {
                    f.first = DateDraft::new(d);
                }
            })
            .build(k).key("expenses/reminder/pause");
        let delete = crate::ui::buttons::build_danger(
            crate::ui::buttons::row_danger("Delete")
                .on_press(move |s: &mut App, _: &mut Tx| s.expenses.delete_reminder = Some(id)),
            k,
        ).key("expenses/reminder/delete");
        // Paused with its subscription: that is where the pause is changed.
        let with = s.data.reminder(id).and_then(|r| match s.data.reminder_state(r, s.today) {
            _ if s.data.reminder_leaves(id, f.payee.value(), f.debt) => None,
            ReminderState::PausedUntil(d) => Some(format!("Paused with its subscription until {}. Change that in Subscriptions.", d.short())),
            _ => None,
        });
        dialog = dialog.field(row().w_full().gap(8.0).items_center().child(match with {
            Some(words) => text(words).key("expenses/reminder/paused-with").font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0),
            None => pause,
        }).child(delete));
    }
    dialog = dialog.field(text("This date is a reminder to log the bill. Money never adds a bill automatically.").font(k.ty.small).color(k.c.text_muted).wrap());
    dialog.submit(if editing { "Save changes" } else { "Save reminder" }, |s: &mut App, tx: &mut Tx| {
        s.save_reminder();
        if s.expenses.reminder_form.as_ref().is_some_and(|f| f.duplicate.is_some()) {
            tx.scroll_into_view("expenses/reminder/duplicate");
        }
    })
        .on_cancel(|s: &mut App, _: &mut Tx| s.expenses.reminder_form = None)
        .build(k, layer);
}

fn bill_card(s: &App, k: &Kit, id: BillId, chosen: bool, pick: bool) -> El {
    let Some(b) = s.data.bill(id) else { return el() };
    let badge_name = category_label(&s.data, b.category);
    let name = super::summary::bill_category_summary(&s.data, b);
    let mut card = row().key(format!("expenses/match/bill-{id}")).w_full().gap(8.0).items_center().py(12.0).px(12.0).radius(12.0)
        .fill(if chosen && pick { theme::selected(k) } else { theme::tint(k) })
        .label(format!("{}, {}, {}, {}", b.payee, b.date.short(), name, b.amount.format(s.money_fmt())))
        .child(badges::bill(k, &badge_name, &b.payee).disc(32.0))
        .child(col().grow(1.0).w(0.0).min_w(0.0)
            .child(text(b.payee.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
            .child(text(format!("{name}  \u{b7}  {}", b.date.short())).font(k.ty.small).color(k.c.text_muted).single_line().truncate()))
        .child(text(b.amount.format(s.money_fmt())).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base));
    if pick {
        card = card.role("radio").a11y_selected(chosen).focusable(true).cursor(rune::Cursor::Pointer)
            .on_press(move |s: &mut App, _: &mut Tx| if let Some(m) = &mut s.expenses.matching { m.chosen = Some(id); m.error = None; });
        if !chosen {
            card = card.hover_fill(k.c.hover).press_fill(k.c.pressed);
        }
        // Inside the list's scroll: the ring is drawn within the card.
        card = k.focus_ring(card, 2.0, -2.0);
    }
    card
}

fn match_dialog(s: &App, k: &Kit, layer: &mut Vec<El>, short: bool) {
    let Some(m) = &s.expenses.matching else { return };
    let Some(r) = s.data.reminder(m.reminder) else { return };
    let due = r.date_of(m.occurrence);
    let (rid, i) = (m.reminder, m.occurrence);
    let matches: Vec<BillId> = s.data.reminder_matches(r, i).iter().map(|b| b.id).collect();
    let mut dialog;
    if !m.choose {
        let month = due.month_long();
        dialog = FormDialog::new("expenses/match", "Use the bill you logged?").in_book(s, k).width(470.0).open(true)
            .privacy(crate::ui::privacy::dialog_notice(s, k, "expenses/match"))
            .field(text(format!("You already logged a {} bill in {month}. Is this the one you meant?", r.payee)).font(k.ty.ui).color(k.c.text_base).wrap());
        if matches.len() > 1 {
            dialog = dialog.field(text("Choose the bill that belongs to this reminder.").font(k.ty.small).color(k.c.text_muted));
            let list = col().w_full().gap(8.0).role("radiogroup").children(matches.iter().map(|id| bill_card(s, k, *id, m.chosen == Some(*id), true)));
            dialog = dialog.field(list);
        } else if let Some(id) = matches.first() {
            dialog = dialog.field(bill_card(s, k, *id, true, false));
        }
        let mut consequence = format!("Using this bill clears the {} reminder and leaves your spending unchanged.", date_words(due, s.today));
        if let (Some(debt), Some(b)) = (r.debt, m.chosen.and_then(|id| s.data.bill(id))) && b.debt.is_none() {
            consequence = format!("{consequence} This also links the bill to {}.", s.data.debt_label(debt));
        }
        dialog = dialog.field(text(consequence).font(k.ty.ui).color(k.c.text_muted).wrap())
            .secondary("Add a different bill", move |s: &mut App, tx: &mut Tx| {
                s.expenses.matching = None;
                s.open_reminder_bill(rid, i, tx);
            });
    } else {
        let query = payees::key(&m.search.text);
        // Worked out once a frame, not once a bill (a book holds thousands).
        let resolving = s.data.resolving_bills();
        let mut pool: Vec<&crate::model::Bill> = s.data.bills.iter()
            .filter(|b| b.amount.is_positive() && !resolving.contains(&b.id) && (b.debt.is_none() || b.debt == r.debt))
            .filter(|b| query.is_empty() || payees::key(&b.payee).contains(&query))
            .collect();
        pool.sort_by(|a, b| {
            let same = |x: &crate::model::Bill| x.date.year() == due.year() && x.date.month() == due.month();
            same(b).cmp(&same(a)).then(b.date.cmp(&a.date)).then(b.id.cmp(&a.id))
        });
        let search = TextInput::new(&m.search).label("Find a payee").placeholder("Find a payee").leading_icon(&crate::ui::icons::SEARCH).width(None)
            .on_edit(|s: &mut App| &mut s.expenses.matching.get_or_insert_with(Matching::default).search)
            .build(k).key("expenses/match/search");
        dialog = FormDialog::new("expenses/match", "Use an existing bill").in_book(s, k).width(470.0).open(true).privacy(crate::ui::privacy::dialog_notice(s, k, "expenses/match")).field(search);
        if pool.is_empty() {
            dialog = dialog.field(col().w_full().gap(4.0).items_center().py(16.0)
                .child(text("No matching bills").font(k.ty.ui_medium).color(k.c.text_base))
                .child(text("Try another payee or log the bill yourself.").font(k.ty.small).color(k.c.text_muted))
                .child(crate::ui::buttons::row_edit("Log bill").on_press(move |s: &mut App, tx: &mut Tx| {
                    s.expenses.matching = None;
                    s.open_reminder_bill(rid, i, tx);
                }).build(k).key("expenses/match/log")));
        } else {
            // Every candidate, built only while in view.
            let ids: std::rc::Rc<Vec<BillId>> = std::rc::Rc::new(pool.iter().map(|b| b.id).collect());
            let (keys, kit) = (ids.clone(), k.clone());
            let rows = col().key("expenses/match/bills").w_full().gap(8.0).role("radiogroup").label("Bills").growth(rune::GrowthSpec::default())
                .virtual_rows(ids.len(), 55.0,
                    move |_: &App, i| keys.get(i).map_or_else(|| format!("expenses/match/row-{i}"), |id| format!("expenses/match/bill-{id}")).into(),
                    move |s: &App, i| {
                        let Some(id) = ids.get(i).copied() else { return el() };
                        let chosen = s.expenses.matching.as_ref().is_some_and(|m| m.chosen == Some(id));
                        bill_card(s, &kit, id, chosen, true)
                    });
            let visible = pool.len().min(if short { 3 } else { 5 });
            dialog = dialog.field(rune::el().w_full().h((visible as f32) * 63.0).scroll(rune::ScrollSpec::default()).child(rows));
        }
        // What is chosen counts only while the search still shows it.
        let shown = m.chosen.filter(|id| pool.iter().any(|b| b.id == *id));
        if let Some(b) = shown.and_then(|id| s.data.bill(id)) {
            dialog = dialog.field(text(format!("Use {} on {} for the {} reminder on {}?", b.payee, b.date.short(), r.payee, due.short())).font(k.ty.ui).color(k.c.text_base).wrap()
                .key("expenses/match/question"));
            // The same consequence the month's review states (B3): the bill gains the link.
            if let Some(debt) = r.debt.filter(|_| b.debt.is_none()) {
                dialog = dialog.field(text(format!("This also links the bill to {}.", s.data.debt_label(debt))).font(k.ty.ui).color(k.c.text_muted).wrap()
                    .key("expenses/match/links"));
            }
        }
    }
    if let Some(e) = &m.error {
        dialog = dialog.field(text(e.clone()).font(k.ty.small).color(k.c.danger.fg).role("alert"));
    }
    let chosen = if m.choose {
        let query = payees::key(&m.search.text);
        m.chosen.filter(|id| s.data.bill(*id).is_some_and(|b| query.is_empty() || payees::key(&b.payee).contains(&query)))
    } else {
        m.chosen
    };
    dialog.submit_enabled(chosen.is_some())
        .submit("Use this bill", move |s: &mut App, tx: &mut Tx| if let Some(b) = chosen { s.use_bill_for_reminder_tx(rid, i, b, Some(tx)) })
        .on_cancel(|s: &mut App, _: &mut Tx| s.expenses.matching = None)
        .build(k, layer);
}
