//! Subscriptions' state and what its buttons do (issue #36). The arithmetic is
//! `model::subscription_report`, the saved records and their steps `model::subscriptions`.

use std::rc::Rc;

use rune::Tx;
use rune_kit::SelectState;

use super::recurring::date_words;
use super::reminder_form::ReminderForm;
use crate::app::App;
use crate::model::subscription_report::{Entry, Report, Track};
use crate::model::subscriptions::{Phase, Stage, Step};
use crate::model::{BillId, Date, SubscriptionId};
use crate::ui::{DateDraft, TextDraft};

/// Recurring bills' two pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Reminders,
    Subscriptions,
}

/// Which saved ones the table lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Listed {
    #[default]
    Active,
    Archived,
    Dismissed,
}

/// What was just done, and the record Undo forgets (a confirmation's or a dismissal's).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub words: String,
    pub undo: Option<SubscriptionId>,
}

/// The lengths Pause offers, in months; past the last, a date the person picks.
pub const LENGTHS: [i32; 4] = [1, 2, 3, 6];

#[derive(Clone, Debug)]
pub struct PauseForm {
    pub id: SubscriptionId,
    /// Which of [`LENGTHS`], or the one after them: a date.
    pub length: usize,
    pub date: DateDraft,
}

impl PauseForm {
    /// The day it resumes, when what is chosen is a day after today.
    pub fn until(&self, today: Date) -> Option<Date> {
        match LENGTHS.get(self.length) {
            Some(n) => Some(today.add_months(*n)),
            None => self.date.date().filter(|d| *d > today),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Dialog {
    /// A suggestion's evidence, by its last bill.
    Review(BillId),
    Bills(SubscriptionId),
    Pause(PauseForm),
    Archive { id: SubscriptionId, ended: DateDraft },
}

#[derive(Default)]
pub struct State {
    pub page: Page,
    pub listed: Listed,
    pub listed_menu: SelectState,
    pub chosen: Option<SubscriptionId>,
    pub dialog: Option<Dialog>,
    pub said: Option<Said>,
}

impl State {
    /// The list the table shows: Active when the one chosen has emptied.
    pub fn shown<'a>(&self, r: &'a Report) -> (Listed, &'a [Entry]) {
        match self.listed {
            Listed::Archived if !r.archived.is_empty() => (Listed::Archived, &r.archived),
            Listed::Dismissed if !r.dismissed.is_empty() => (Listed::Dismissed, &r.dismissed),
            _ => (Listed::Active, &r.current),
        }
    }

    /// The one whose price history shows: the chosen one while it is listed, else the first.
    pub fn selected<'a>(&self, r: &'a Report) -> Option<&'a Entry> {
        let list = self.shown(r).1;
        list.iter().find(|e| Some(e.id) == self.chosen).or(list.first())
    }
}

impl App {
    /// The page, worked out again only when the book or the day changes.
    pub fn subscriptions(&self) -> Rc<Report> {
        self.expenses.caches.subscriptions.get_or_compute((self.data_revision, self.today), || self.data.subscription_report(self.today))
    }

    fn suggestion(&self, bill: BillId) -> Option<Track> {
        self.subscriptions().possible.iter().find(|t| t.last().is_some_and(|c| c.bill == bill)).cloned()
    }

    pub fn subscription_entry(&self, id: SubscriptionId) -> Option<Entry> {
        let r = self.subscriptions();
        r.current.iter().chain(&r.archived).chain(&r.dismissed).find(|e| e.id == id).cloned()
    }

    /// Keeps a suggestion as a subscription, or as one never to suggest again.
    pub fn settle_suggestion(&mut self, bill: BillId, stage: Stage) {
        let Some(t) = self.suggestion(bill) else { return };
        let id = self.edit(|d| d.add_subscription(&t.payee, t.every, t.charges.iter().map(|c| c.bill).collect(), stage));
        let ui = &mut self.expenses.subscriptions;
        ui.dialog = None;
        let words = if stage == Stage::Active {
            (ui.listed, ui.chosen) = (Listed::Active, Some(id));
            let linked = self.data.subscription(id).is_some_and(|s| s.reminder.is_some());
            format!("{} is a subscription now.{}", t.payee, if linked { " Your reminder for it is linked." } else { "" })
        } else {
            format!("{} won\u{2019}t be suggested again.", t.payee)
        };
        self.expenses.subscriptions.said = Some(Said { words, undo: Some(id) });
    }

    pub fn undo_settled_suggestion(&mut self) {
        if let Some(Said { undo: Some(id), .. }) = self.expenses.subscriptions.said.take() {
            self.edit(|d| d.forget_subscription(id));
        }
    }

    /// Takes a step, and says what it did. A reminder it could have is linked first, so a pause
    /// or an archive reaches it as its dialog says.
    fn step_subscription(&mut self, id: SubscriptionId, step: Step) {
        let today = self.today;
        let Some(e) = self.subscription_entry(id) else { return };
        let found = e.reminder_like.filter(|_| matches!(step, Step::Pause { .. } | Step::Archive { .. }));
        let taken = self.edit(|d| {
            if let Some(r) = found { d.link_subscription_reminder(id, r); }
            d.step_subscription(id, step, today)
        });
        if !taken {
            return;
        }
        let name = &e.track.payee;
        let words = match step {
            Step::Pause { until } => format!("{name} is paused until {}.", until.short()),
            Step::Resume => format!("{name} is active again."),
            Step::Archive { ended } if matches!(e.phase, Phase::Archived { .. }) => format!("{name} ended on {}.", ended.short()),
            Step::Archive { .. } => format!("{name} is in Archived now."),
            Step::Restore if e.reminder.and_then(|r| self.data.reminder(r)).is_some_and(|r| r.paused) => format!("{name} is active again. Its reminder is still paused."),
            Step::Restore => format!("{name} is active again."),
        };
        let ui = &mut self.expenses.subscriptions;
        ui.dialog = None;
        ui.said = Some(Said { words, undo: None });
        if step == Step::Restore {
            (ui.listed, ui.chosen) = (Listed::Active, Some(id));
        }
    }

    pub fn open_pause(&mut self, id: SubscriptionId) {
        let Some(e) = self.subscription_entry(id) else { return };
        let (length, date) = match e.phase {
            Phase::Paused(p) => (LENGTHS.len(), p.until),
            _ => (0, self.today.add_months(1)),
        };
        self.expenses.subscriptions.dialog = Some(Dialog::Pause(PauseForm { id, length, date: DateDraft::new(date) }));
    }

    /// Pauses it, or says under the date why it can't.
    pub fn submit_pause(&mut self) {
        let today = self.today;
        let Some(Dialog::Pause(f)) = &mut self.expenses.subscriptions.dialog else { return };
        let Some(until) = f.until(today) else {
            if f.date.validate().is_some() {
                f.date.error = Some("Choose a date after today.".into());
            }
            return;
        };
        let id = f.id;
        self.step_subscription(id, Step::Pause { until });
    }

    pub fn resume_subscription(&mut self, id: SubscriptionId) {
        self.step_subscription(id, Step::Resume);
    }

    pub fn restore_subscription(&mut self, id: SubscriptionId) {
        self.step_subscription(id, Step::Restore);
    }

    /// Archive, or Change date for an archived one: the day it ended, from its last bill.
    pub fn open_archive(&mut self, id: SubscriptionId) {
        let Some(e) = self.subscription_entry(id) else { return };
        let ended = match e.phase {
            Phase::Archived { ended } => ended,
            _ => e.track.last().map_or(self.today, |c| c.date),
        };
        self.expenses.subscriptions.dialog = Some(Dialog::Archive { id, ended: DateDraft::new(ended) });
    }

    /// Archives it, or says under the date why it can't.
    pub fn submit_archive(&mut self) {
        let Some(Dialog::Archive { id, .. }) = self.expenses.subscriptions.dialog else { return };
        let first = self.subscription_entry(id).and_then(|e| e.track.charges.first().map(|c| c.date));
        let today = self.today;
        let Some(Dialog::Archive { ended: draft, .. }) = &mut self.expenses.subscriptions.dialog else { return };
        let Some(ended) = draft.validate() else { return };
        draft.error = match first {
            _ if ended > today => Some("Choose today or an earlier day.".into()),
            Some(first) if ended < first => Some(format!("Its first bill is dated {}. Choose that day or later.", first.short())),
            _ => None,
        };
        if draft.error.is_some() {
            return;
        }
        self.step_subscription(id, Step::Archive { ended });
    }

    /// A dismissed one may be suggested again.
    pub fn suggest_again(&mut self, id: SubscriptionId) {
        let Some(e) = self.subscription_entry(id) else { return };
        self.edit(|d| d.forget_subscription(id));
        self.expenses.subscriptions.said = Some(Said { words: format!("{} can be suggested again.", e.track.payee), undo: None });
    }

    /// Add reminder: the reminder form filled in from the last charge, first due on the next one.
    /// Saving it links it.
    pub fn open_subscription_reminder(&mut self, id: SubscriptionId, tx: &mut Tx) {
        let Some(e) = self.subscription_entry(id) else { return };
        let (Some(last), Some(next)) = (e.track.last(), e.next) else { return };
        self.expenses.reminder_form = Some(ReminderForm {
            seed: Some(last.bill),
            subscription: Some(id),
            payee: TextDraft::new(&e.track.payee),
            category: Some(e.track.category),
            every: e.track.every,
            first: DateDraft::new(next),
            fill: true,
            ..ReminderForm::default()
        });
        tx.focus_when_shown("expenses/reminder/every-trigger", true);
    }

    pub fn link_subscription_reminder(&mut self, id: SubscriptionId) {
        let Some(e) = self.subscription_entry(id) else { return };
        let Some(r) = e.reminder_like else { return };
        self.edit(|d| d.link_subscription_reminder(id, r));
        let next = self.data.reminder(r).map(|r| date_words(self.data.reminder_next(r).1, self.today)).unwrap_or_default();
        self.expenses.subscriptions.said = Some(Said { words: format!("{} uses your reminder for {next}.", e.track.payee), undo: None });
    }

    /// Shows subscription `id` and its price history, whichever list it is in.
    pub fn show_subscription(&mut self, id: SubscriptionId, tx: &mut Tx) {
        let Some(e) = self.subscription_entry(id) else { return };
        let ui = &mut self.expenses.subscriptions;
        ui.listed = match e.phase {
            Phase::Archived { .. } => Listed::Archived,
            Phase::Dismissed => Listed::Dismissed,
            Phase::Active | Phase::Paused(_) => Listed::Active,
        };
        ui.chosen = Some(id);
        tx.scroll_into_view_in("expenses/page", "expenses/subscriptions/detail");
    }

    pub fn set_recurring_page(&mut self, page: Page) {
        self.forget_skip_undo();
        self.expenses.subscriptions.page = page;
        self.expenses.subscriptions.said = None;
    }
}
