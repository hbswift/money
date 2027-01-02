//! Recurring bills (B3): Expenses' third view. What is usually logged by now (one reminder
//! at a time, with Skip once, Use existing or Review, and Log bill), and the reminders
//! themselves. A reminder never counts as a bill and never adds one: Log bill opens the
//! ordinary bill form prefilled, and only a bill saved there (or one already logged, chosen
//! deliberately) answers it.
//!
//! The arithmetic is `model::reminders`; the forms are `reminder_form.rs`.

use rune::{Align, Cx, El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, Select, SelectOption, TextInput};

use super::bill_form::{BillForm, FIRST_FIELD};
use super::summary::category_label;
use crate::app::App;
use crate::model::reminders::{Reminder, every_words};
use crate::model::subscriptions::ReminderState;
use crate::model::{AccountId, BillId, CategoryId, Date, Money, ReminderId, payees};
use crate::ui::{EmptyState, Screen, TopBar, badges, buttons, icons, page_gapped, theme};

/// The line that says what just happened (Skipped …, with Undo).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub words: String,
    /// A skip that Undo takes back: the reminder, the occurrence and the date it was made
    /// for (Undo checks it). Gone at the next reminder action and on leaving the view.
    pub undo: Option<(ReminderId, u32, Date)>,
    /// A skip's line: said on Recurring bills only, until dismissed (Spending shows what a
    /// bill's edit or delete did, never a skip).
    pub skipped: bool,
}

impl Status {
    pub fn said(words: String) -> Status {
        Status { words, undo: None, skipped: false }
    }
}

/// Which reminders the table lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    Active,
    Paused,
    All,
}

/// `Nov 20` this year, `Jan 5, 2027` another.
pub fn date_words(d: Date, today: Date) -> String {
    if d.year() == today.year() { format!("{} {}", d.month_short(), d.day()) } else { d.short() }
}

/// What a reminder's second line names: its debt, or its category.
fn subject(s: &App, r: &Reminder) -> String {
    match r.debt {
        Some(debt) => s.data.debt_label(debt),
        None => category_label(&s.data, r.category),
    }
}

impl App {
    /// The pending occurrence the well shows.
    fn chosen_pending(&self) -> Option<(ReminderId, u32, Date)> {
        let pending = self.data.pending_reminders(self.today);
        let pick = self.expenses.pending_pick;
        pending.iter().copied().find(|p| Some(p.0) == pick).or_else(|| pending.first().copied())
    }

    /// Skip once: this occurrence only, with Undo.
    pub fn skip_reminder(&mut self, id: ReminderId, i: u32) {
        let payee = self.data.reminder(id).map(|r| (r.payee.clone(), r.date_of(i)));
        if self.edit(|d| d.resolve_reminder(id, i, None))
            && let Some((payee, date)) = payee
        {
            self.expenses.status = Some(Status { words: format!("Skipped {payee} for {}.", date_words(date, self.today)), undo: Some((id, i, date)), skipped: true });
            self.expenses.pending_pick = None;
        }
    }

    pub fn undo_skip(&mut self) {
        if let Some(Status { undo: Some((id, i, on)), .. }) = self.expenses.status.take() {
            self.edit(|d| d.unskip_reminder(id, i, on));
        }
    }

    /// Another reminder action, or leaving Recurring bills: the last skip can no longer be
    /// undone (its line stays until dismissed).
    pub(crate) fn forget_skip_undo(&mut self) {
        if let Some(st) = &mut self.expenses.status {
            st.undo = None;
        }
    }

    /// Log bill: the ordinary bill form prefilled from the reminder (or the match review
    /// first when a bill already logged may be the one).
    pub fn log_reminder_bill(&mut self, id: ReminderId, i: u32, tx: &mut Tx) {
        self.forget_skip_undo();
        let Some(r) = self.data.reminder(id).cloned() else { return };
        if !self.data.reminder_matches(&r, i).is_empty() {
            self.open_reminder_match(id, i, false);
            return;
        }
        self.open_reminder_bill(id, i, tx);
    }

    /// The bill form for occurrence `i` of reminder `id`, skipping any match review.
    pub fn open_reminder_bill(&mut self, id: ReminderId, i: u32, tx: &mut Tx) {
        self.forget_skip_undo();
        let Some(r) = self.data.reminder(id).cloned() else { return };
        let last = self.data.last_logged(&r).cloned();
        let mut f = BillForm::new(r.date_of(i), Some(r.category));
        f.payee = crate::ui::TextDraft::new(&r.payee);
        f.debt = r.debt.filter(|d| self.data.account(*d).is_some_and(|a| !a.archived));
        f.from = Some((id, i));
        if let Some(b) = &last {
            f.tags = super::tag_input::TagsDraft::of(&b.tags);
        }
        let monthly = r.every == 1;
        f.hint = Some(match (&last, r.fill_amount) {
            (Some(b), true) if r.debt.is_some() => format!("Last bill on {}  \u{b7}  Check the full payment, including interest.", date_words(b.date, self.today)),
            (Some(b), true) if monthly => format!("Last bill on {}  \u{b7}  Check this month\u{2019}s amount.", date_words(b.date, self.today)),
            (Some(b), true) => format!("Last bill on {}  \u{b7}  Check the amount.", date_words(b.date, self.today)),
            _ if r.debt.is_some() => "Enter the full payment, including interest.".into(),
            _ => "Enter the amount on this bill.".into(),
        });
        if r.fill_amount && let Some(b) = &last {
            f.amount = crate::ui::AmountDraft::new(Some(b.amount));
            let n = f.amount.edit.text.len();
            f.amount.edit.set_selection(0, n);
        }
        self.expenses.form = Some(f);
        tx.focus_when_shown("expenses/bill/amount", true);
        let _ = FIRST_FIELD;
    }

    /// Routes reminder feedback to Calendar when acting from Cash flow › Calendar, else Expenses.
    pub(super) fn set_reminder_status(&mut self, msg: String, tx: Option<&mut Tx>) {
        if self.route == crate::app::Route::CashFlow && self.cashflow.view == crate::cashflow::View::Calendar {
            self.cashflow.calendar.undo = None;
            self.cashflow.calendar.status = Some(msg);
            if let Some(tx) = tx {
                tx.scroll_into_view_in("cashflow/page", "cashflow/calendar/summary");
                tx.scroll_into_view_in("cashflow/page", "cashflow/calendar/status-bar");
            }
        } else {
            self.expenses.status = Some(Status::said(msg));
        }
    }

    /// A bill saved from a reminder: answers its occurrence when it is a charge on the
    /// reminder's debt; says why not otherwise.
    pub(super) fn answer_reminder(&mut self, rid: ReminderId, i: u32, bill: BillId, amount: Money, debt: Option<AccountId>, tx: Option<&mut Tx>) {
        let Some(r) = self.data.reminder(rid).cloned() else { return };
        if !amount.is_positive() {
            let msg = if self.hide_amounts { "Entry recorded. The reminder is still open." } else { "Refund recorded. The reminder is still open." };
            self.set_reminder_status(msg.to_owned(), tx);
            return;
        }
        if r.debt.is_some() && r.debt != debt {
            let name = r.debt.map(|d| self.data.debt_label(d)).unwrap_or_default();
            self.set_reminder_status(format!("Bill saved. The {name} reminder is still open."), tx);
            return;
        }
        self.edit(|d| d.resolve_reminder(rid, i, Some(bill)));
        self.expenses.pending_pick = None;
        self.focus_recorded_calendar_bill(bill, tx);
    }

    /// Use this bill: occurrence `i` answered by a bill already logged (and linked to the
    /// reminder's debt when it pays none).
    pub fn use_bill_for_reminder(&mut self, rid: ReminderId, i: u32, bill: BillId) {
        self.use_bill_for_reminder_tx(rid, i, bill, None);
    }

    pub fn use_bill_for_reminder_tx(&mut self, rid: ReminderId, i: u32, bill: BillId, tx: Option<&mut Tx>) {
        let Some(r) = self.data.reminder(rid).cloned() else { return };
        let Some(b) = self.data.bill(bill).cloned() else {
            if let Some(m) = &mut self.expenses.matching {
                m.error = Some("That bill is no longer available. Choose another bill.".into());
            }
            return;
        };
        if self.data.bill_resolves_any(bill, None) || (b.debt.is_some() && b.debt != r.debt) {
            if let Some(m) = &mut self.expenses.matching {
                m.error = Some("That bill is no longer available. Choose another bill.".into());
            }
            return;
        }
        let link = |d: &mut crate::model::Data| {
            if b.debt.is_none() && r.debt.is_some()
                && let Some(x) = d.bills.iter_mut().find(|x| x.id == bill)
            {
                x.debt = r.debt;
            }
        };
        // Linking the bill may replace an amount entered in Saved vs grew: asked first, as
        // every other edit that links a bill (B4).
        let mut trial = self.data.clone();
        link(&mut trial);
        let then = crate::networth::link_question::Then::UseBill { reminder: rid, occurrence: i, bill };
        let Some(links) = self.links_settled(then, &trial) else { return };
        self.clear_replaced_drafts(&links);
        self.edit(|d| {
            link(d);
            d.resolve_link_changes(&links);
            d.resolve_reminder(rid, i, Some(bill))
        });
        self.expenses.matching = None;
        self.expenses.pending_pick = None;
        // Used from Cash flow's review of missing loans: the review goes once nothing is left.
        self.settle_loan_reviews();
        self.focus_recorded_calendar_bill(bill, tx);
    }
}

/// The Recurring bills view.
pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>, add: El, view_row: El) -> Screen {
    super::reminder_form::dialogs(s, k, layer, cx.window_size().1 < 700.0);
    let header = TopBar::new("Expenses").action(add);
    let layout = crate::ui::Layout::new(s, cx);
    let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
    let compact = crate::ui::page_width(cx.window_size().0, sidebar) < 682.0;
    if s.data.reminders.is_empty() {
        return header.fixed_row(view_row).over(page_gapped(k, layout, "expenses", theme::SECTION_GAP, empty(s, k)));
    }
    let new = buttons::primary("New reminder").icon(&icons::PLUS)
        .on_press(|s: &mut App, tx: &mut Tx| s.open_new_reminder(tx))
        .build(k).key("expenses/new-reminder");
    let mut sections = Vec::new();
    if let Some(st) = &s.expenses.status {
        sections.push(status_line(k, st));
    }
    sections.push(due(s, k, layer, compact));
    sections.push(table(s, k, layer, compact));
    sections.push(row().w_full().gap(8.0).items_start()
        .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
        .child(text("Only a bill you confirm counts toward spending. Select a reminder to edit or pause it. Skipping once leaves the next reminder in place.")
            .font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0)));
    header.action(new).fixed_row(view_row).over(page_gapped(k, layout, "expenses", if compact { 16.0 } else { theme::SECTION_GAP }, sections))
}

pub(super) fn status_line(k: &Kit, st: &Status) -> El {
    let mut line = row().key("expenses/recurring-status").w_full().gap(8.0).items_center().role("status")
        .child(text(st.words.clone()).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0));
    if st.undo.is_some() {
        line = line.child(buttons::section_action("Undo").on_press(|s: &mut App, _: &mut Tx| s.undo_skip()).build(k).key("expenses/recurring-undo"));
    }
    line.child(buttons::section_action("Dismiss").on_press(|s: &mut App, _: &mut Tx| s.expenses.status = None).build(k).key("expenses/recurring-dismiss"))
}

/// "Usually logged by now": one pending reminder in a tinted well, or what comes next.
fn due(s: &App, k: &Kit, layer: &mut Vec<El>, compact: bool) -> El {
    let pending = s.data.pending_reminders(s.today);
    let state = |r: &Reminder| s.data.reminder_state(r, s.today);
    let mut head = row().w_full().min_h(28.0).gap(8.0).items_center()
        .child(text("Usually logged by now").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"));
    if pending.len() > 1 {
        let options: Vec<SelectOption> = pending.iter().enumerate()
            .map(|(n, p)| SelectOption::new(p.0.to_string(), format!("{} of {}", n + 1, pending.len()))).collect();
        let current = s.chosen_pending().map(|p| p.0.to_string());
        head = head.child(Select::options("expenses/pending-pick", &options).label("Reminder to review")
            .current(current.as_deref())
            .open_state(&s.expenses.pending_menu, |s: &mut App| &mut s.expenses.pending_menu)
            .on_choose(|s: &mut App, id: &str, _: &mut Tx| s.expenses.pending_pick = id.parse().ok().map(ReminderId))
            .build(k, layer));
    }
    head = head.child(el().grow(1.0)).child(text(s.today.short()).font(k.ty.ui).color(k.c.text_muted));
    let well = row().key("expenses/due").w_full().min_h(if compact { 61.0 } else { 67.0 }).gap(8.0).items_center()
        .py(if compact { 12.0 } else { 16.0 }).px(crate::ui::SECTION_PAD).radius(k.radius.lg).fill(theme::tint(k));
    let body = match s.chosen_pending() {
        Some((id, i, date)) => {
            let Some(r) = s.data.reminder(id) else { return head };
            let matches = s.data.reminder_matches(r, i);
            let second = match (matches.first(), s.data.last_logged(r)) {
                (Some(b), _) => format!("{}  \u{b7}  A {} bill may match", subject(s, r), date_words(b.date, s.today)),
                (None, Some(b)) => format!("{}  \u{b7}  Last logged {} for {}", subject(s, r), date_words(b.date, s.today), b.amount.format(s.money_fmt())),
                (None, None) => format!("{}  \u{b7}  Due {}", subject(s, r), date_words(date, s.today)),
            };
            let name = category_label(&s.data, r.category);
            let payee = r.payee.clone();
            let skip = buttons::row_edit("Skip once")
                .on_press(move |s: &mut App, _: &mut Tx| s.skip_reminder(id, i)).build(k)
                .label(format!("Skip {payee} on {}", date_words(date, s.today))).key("expenses/due/skip");
            let other = if matches.is_empty() {
                rune_kit::Button::new("Use existing").variant(rune_kit::ButtonVariant::Neutral).control_size(rune_kit::ControlSize::Small).disabled(crate::ui::edits::locked())
                    .on_press(move |s: &mut App, _: &mut Tx| s.open_reminder_match(id, i, true)).build(k)
                    .label(format!("Use an existing bill for {payee}")).key("expenses/due/existing")
            } else {
                rune_kit::Button::new("Review").variant(rune_kit::ButtonVariant::Neutral).control_size(rune_kit::ControlSize::Small).disabled(crate::ui::edits::locked())
                    .on_press(move |s: &mut App, _: &mut Tx| s.open_reminder_match(id, i, false)).build(k)
                    .label(format!("Review a possible match for {payee}")).key("expenses/due/review")
            };
            let log = rune_kit::Button::new("Log bill").variant(rune_kit::ButtonVariant::Contrast).control_size(rune_kit::ControlSize::Small).icon(&icons::PLUS)
                .disabled(crate::ui::edits::locked())
                .on_press(move |s: &mut App, tx: &mut Tx| s.log_reminder_bill(id, i, tx)).build(k)
                .label(format!("Log {} bill", r.payee)).key("expenses/due/log");
            let lead = row().grow(1.0).w(0.0).min_w(0.0).gap(8.0).items_center()
                .child(badges::bill(k, &name, &r.payee).disc(if compact { 24.0 } else { 32.0 }))
                .child(col().min_w(0.0).shrink()
                    .child(text(r.payee.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                    .child(text(second).font(k.ty.small).color(k.c.text_muted).single_line().truncate()));
            let actions = row().gap(8.0).items_center().child(skip).child(other).child(log);
            if compact {
                let _ = well;
                return col().w_full().gap(8.0).child(head).child(col().key("expenses/due").w_full().gap(8.0).py(12.0).px(crate::ui::SECTION_PAD).radius(k.radius.lg).fill(theme::tint(k))
                    .child(lead.w_full()).child(row().w_full().justify_end().child(actions)));
            }
            well.child(lead).child(actions)
        }
        None => {
            let next = s.data.reminders.iter().filter(|r| state(r) == ReminderState::Active).map(|r| (s.data.reminder_next(r).1, r)).min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.payee.cmp(&b.1.payee)));
            let mut lines = col().gap(4.0).child(text("Nothing to log today").font(k.ty.ui_medium).color(k.c.text_base));
            match next {
                Some((d, r)) => lines = lines.child(text(format!("Next reminder \u{b7} {} on {}", r.payee, date_words(d, s.today))).font(k.ty.small).color(k.c.text_muted)),
                None => lines = lines.child(buttons::section_action("Show paused reminders")
                    .on_press(|s: &mut App, _: &mut Tx| s.expenses.reminder_filter = Filter::Paused).build(k).key("expenses/due/show-paused")),
            }
            well.child(lines)
        }
    };
    col().w_full().gap(8.0).child(head).child(body)
}

/// The reminders table.
fn table(s: &App, k: &Kit, layer: &mut Vec<El>, compact: bool) -> El {
    let filter = s.expenses.reminder_filter;
    let shown: Vec<&Reminder> = s.data.reminders.iter().filter(|r| match filter {
        Filter::Active => s.data.reminder_state(r, s.today) == ReminderState::Active,
        Filter::Paused => s.data.reminder_state(r, s.today) != ReminderState::Active,
        Filter::All => true,
    }).collect();
    let options = [SelectOption::new("active", "Active"), SelectOption::new("paused", "Paused"), SelectOption::new("all", "All reminders")];
    let current = match filter { Filter::Active => "active", Filter::Paused => "paused", Filter::All => "all" };
    let mut quiet = k.clone();
    quiet.c.text_base = k.c.text_muted;
    let status = Select::options("expenses/reminder-filter", &options).label("Reminder status").current(Some(current))
        .open_state(&s.expenses.reminder_filter_menu, |s: &mut App| &mut s.expenses.reminder_filter_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            s.expenses.reminder_filter = match id { "paused" => Filter::Paused, "all" => Filter::All, _ => Filter::Active };
        })
        .build(&quiet, layer).mr(-4.0);
    let head = row().w_full().min_h(28.0).gap(8.0).items_center()
        .child(text("Reminders").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
        .child(text(shown.len().to_string()).font(k.ty.ui).color(k.c.text_muted))
        .child(el().grow(1.0)).child(status);
    let tracks: &[f32] = if compact { &[1.7, 1.0, 0.86, 1.0] } else { &[1.7, 1.0, 0.9, 0.75, 1.1] };
    let chevron = 20.0;
    let cell = |w: f32, child: El, end: bool| {
        let c = row().grow(w).w(0.0).min_w(0.0).items_center();
        (if end { c.justify_end() } else { c }).child(child)
    };
    let small = |w: &str| text(w.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line();
    let mut header = row().w_full().h(32.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(cell(tracks[0], small("Payee"), false))
        .child(cell(tracks[1], small("Repeats"), false));
    if !compact {
        header = header.child(cell(tracks[2], small("Last logged"), false));
    }
    header = header.child(cell(tracks[tracks.len() - 2], small("Last bill"), true))
        .child(cell(tracks[tracks.len() - 1], small("Next reminder"), true))
        .child(el().w(chevron));
    let row_h = if compact { 48.0 } else { 56.0 };
    let mut body = col().key("expenses/reminders").w_full().role("table").label("Reminders").child(header);
    for (i, &r) in shown.iter().enumerate() {
        let name = category_label(&s.data, r.category);
        let last = s.data.last_logged(r);
        let (_, next) = s.data.reminder_next(r);
        let state = s.data.reminder_state(r, s.today);
        let due = state == ReminderState::Active && next <= s.today;
        let id = r.id;
        let font = k.ty.ui;
        let next_words = match state {
            ReminderState::Active => date_words(next, s.today),
            ReminderState::Paused => "Paused".to_owned(),
            ReminderState::PausedUntil(d) if compact => format!("Until {}", date_words(d, s.today)),
            ReminderState::PausedUntil(d) => format!("Paused until {}", date_words(d, s.today)),
        };
        let mut line = row().key(format!("expenses/reminder-{}", r.id)).w_full().h(row_h).items_center()
            .role("button").focusable(true).press_on_return().cursor(rune::Cursor::Pointer).hover_fill(k.c.hover).press_fill(k.c.pressed)
            .label(format!("Edit reminder for {}", r.payee))
            .on_press(move |s: &mut App, tx: &mut Tx| s.open_edit_reminder(id, tx))
            .child(cell(tracks[0], row().gap(12.0).items_center().min_w(0.0)
                .child(badges::bill(k, &name, &r.payee).disc(24.0))
                .child(col().min_w(0.0).shrink()
                    .child(text(r.payee.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                    .child(text(subject(s, r)).font(k.ty.small).color(k.c.text_muted).single_line().truncate())), false))
            .child(cell(tracks[1], text(every_words(r.every)).font(font).color(k.c.text_muted).single_line(), false));
        if !compact {
            line = line.child(cell(tracks[2], text(last.map_or_else(|| "\u{2014}".to_owned(), |b| date_words(b.date, s.today))).font(font).color(k.c.text_muted).single_line(), false));
        }
        line = line
            .child(cell(tracks[tracks.len() - 2], text(last.map_or_else(|| "\u{2014}".to_owned(), |b| b.amount.format(s.money_fmt()))).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base).single_line(), true))
            .child(cell(tracks[tracks.len() - 1], text(next_words).font(theme::tabular(if due { k.ty.ui_medium } else { font }))
                .color(if due { k.c.text_accent } else if state != ReminderState::Active { k.c.text_muted } else { k.c.text_base }).single_line().align(Align::End), true))
            .child(row().w(chevron).justify_end().child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted)));
        body = body.child(theme::row_rule(k, k.focus_ring(crate::ui::describe_row(line), 2.0, -2.0), i + 1 == shown.len()));
    }
    col().w_full().gap(8.0).child(head).child(body)
}

/// No reminders yet (24): what they are, New reminder, and recent bills to repeat.
fn empty(s: &App, k: &Kit) -> Vec<El> {
    let state = EmptyState::new("No recurring bills yet", "Make a reminder from a bill you log often. You\u{2019}ll see it here and on Overview. You decide whether to add each bill.")
        .icon(&icons::EXPENSES).short()
        .action_icon(&icons::PLUS)
        .action("expenses/recurring-empty-new", "New reminder", |s: &mut App, tx: &mut Tx| s.open_new_reminder(tx))
        .build(k).key("expenses/recurring-empty");
    if s.data.bills.is_empty() {
        return vec![state];
    }
    let search = TextInput::new(&s.expenses.suggest_search).width(Some(184.0)).height(32.0).label("Find a payee")
        .placeholder("Find a payee").leading_icon(&icons::SEARCH).leading_icon_size(16.0)
        .on_edit(|s: &mut App| &mut s.expenses.suggest_search).build(k).key("expenses/suggest-search");
    let head = row().w_full().min_h(28.0).gap(8.0).items_center()
        .child(text("Start with a bill").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
        .child(search);
    let small = |w: &str| text(w.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line();
    let mut list = col().key("expenses/suggestions").w_full().role("table").label("Start with a bill")
        .child(row().w_full().h(31.0).gap(12.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(row().grow(2.0).w(0.0).child(small("Payee")))
            .child(row().grow(1.0).w(0.0).child(small("Last logged")))
            .child(row().grow(1.0).w(0.0).justify_end().child(small("Amount")))
            .child(el().w(114.0)));
    let choices = suggestions(s);
    for (i, &id) in choices.iter().enumerate() {
        let Some(b) = s.data.bill(id) else { continue };
        let badge_name = category_label(&s.data, b.category);
        let name = super::summary::bill_category_summary(&s.data, b);
        let line = row().w_full().h(55.0).gap(12.0).items_center()
            .child(row().grow(2.0).w(0.0).min_w(0.0).gap(12.0).items_center()
                .child(badges::bill(k, &badge_name, &b.payee).disc(24.0))
                .child(col().min_w(0.0).shrink()
                    .child(text(b.payee.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                    .child(text(name).font(k.ty.small).color(k.c.text_muted).single_line().truncate())))
            .child(row().grow(1.0).w(0.0).child(text(b.date.short()).font(k.ty.ui).color(k.c.text_muted)))
            .child(row().grow(1.0).w(0.0).justify_end().child(text(b.amount.format(s.money_fmt())).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base)))
            .child(row().w(114.0).justify_end().child(rune_kit::Button::new("Repeat").variant(rune_kit::ButtonVariant::Neutral).control_size(rune_kit::ControlSize::Small)
                .disabled(crate::ui::edits::locked())
                .on_press(move |s: &mut App, tx: &mut Tx| s.open_repeat_bill(id, tx)).build(k)
                .label(format!("Repeat {} bill", b.payee)).key(format!("expenses/repeat-{id}"))));
        list = list.child(theme::row_rule(k, line, i + 1 == choices.len()));
    }
    vec![state, col().w_full().gap(8.0).child(head).child(list)]
}

/// The bills offered to repeat: the latest positive bill of each payee and category, those
/// opened in this session first (most recent first), then newest first; narrowed by the
/// payee search.
pub fn suggestions(s: &App) -> Vec<BillId> {
    let query = payees::key(&s.expenses.suggest_search.text);
    let mut latest: Vec<(String, CategoryId, BillId, Date)> = Vec::new();
    for b in s.data.bills.iter().filter(|b| b.amount.is_positive() && !payees::key(&b.payee).is_empty()) {
        let k = payees::key(&b.payee);
        match latest.iter_mut().find(|x| x.0 == k && x.1 == b.category) {
            Some(x) if (b.date, b.id) > (x.3, x.2) => { x.2 = b.id; x.3 = b.date; }
            Some(_) => {}
            None => latest.push((k, b.category, b.id, b.date)),
        }
    }
    latest.retain(|x| query.is_empty() || x.0.contains(&query));
    let seen = &s.expenses.seen_bills;
    latest.sort_by(|a, b| {
        let pa = seen.iter().rposition(|x| x.0 == a.0 && x.1 == a.1);
        let pb = seen.iter().rposition(|x| x.0 == b.0 && x.1 == b.1);
        pb.cmp(&pa).then(b.3.cmp(&a.3)).then(a.0.cmp(&b.0))
    });
    latest.into_iter().map(|x| x.2).collect()
}
