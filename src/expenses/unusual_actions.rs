//! Unusual purchases' state and what its buttons do (issue #38). The rules are
//! `model::unusual`, what is saved `model::unusual_settled`.

use std::collections::HashSet;
use std::rc::Rc;

use rune::Tx;

use super::subscription_actions::{Listed, Page as RecurringPage};
use super::unusual::{AFTER_IMPORT, OPEN};
use crate::app::App;
use crate::model::expenses::Period;
use crate::model::{BillId, Date};
use crate::model::unusual::{Finding, Review};

/// Whether the review is open over Spending, and which of its lists shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Closed,
    ToReview,
    Reviewed,
}

/// What Undo takes back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Undo {
    Right(Vec<BillId>),
    /// The payee, and the bill whose card showed.
    Hidden(String, BillId),
}

/// What was just done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub words: String,
    pub undo: Option<Undo>,
}

/// Where the page was opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum From {
    #[default]
    GoTo,
    /// Spending's button in the view row, or over the bill list: leaving goes back to it.
    Button,
    List,
    /// The line after an import: the page says when its bills are outside the period.
    Import,
}

#[derive(Default)]
pub struct State {
    pub page: Page,
    /// The suggestion whose card shows, by its bill.
    pub chosen: Option<BillId>,
    pub said: Option<Said>,
    from: From,
}

impl State {
    pub fn list<'a>(&self, r: &'a Review) -> &'a [Finding] {
        if self.page == Page::Reviewed { &r.reviewed } else { &r.to_review }
    }

    /// The one whose card shows: the chosen one while it is listed, else the first.
    pub fn selected<'a>(&self, r: &'a Review) -> Option<&'a Finding> {
        let list = self.list(r);
        list.iter().find(|f| Some(f.bill()) == self.chosen).or(list.first())
    }
}

impl App {
    /// The review of Spending's period, worked out only while its page is open and again only when
    /// the book or the period changes.
    pub fn unusual_review(&self) -> Rc<Review> {
        let period = self.expenses.choice(self.today).resolve(self.today);
        self.expenses.caches.unusual.get_or_compute((self.data_revision, period), || self.data.unusual_review(period))
    }

    /// Opened after an import with some of its bills outside Spending's period: how many of how
    /// many, and the dates they are all in.
    pub fn unusual_import_outside(&self) -> Option<(usize, usize, Period)> {
        let posted = self.import.last_post.as_ref().filter(|_| self.expenses.unusual.from == From::Import)?;
        let shown = self.expenses.choice(self.today).resolve(self.today);
        let ids: HashSet<BillId> = posted.created_bills.iter().copied().collect();
        let dates: Vec<Date> = self.data.bills.iter().filter(|b| b.amount.is_positive() && ids.contains(&b.id)).map(|b| b.date).collect();
        let n = dates.iter().filter(|d| !shown.contains(**d)).count();
        let all = Period { from: *dates.iter().min()?, to: *dates.iter().max()? };
        (n > 0).then_some((n, dates.len(), all))
    }

    /// Review unusual purchases, over Spending.
    pub fn open_unusual(&mut self, from: From, tx: &mut Tx) {
        self.close_menus();
        self.expenses.flow.close_overflow();
        self.expenses.unusual = State { page: Page::ToReview, from, ..State::default() };
        tx.scroll_to_instant("expenses/page", 0.0, 0.0);
    }

    /// `‹ Spending`: back to the button it was opened with.
    pub fn close_unusual(&mut self, tx: &mut Tx) {
        let from = std::mem::take(&mut self.expenses.unusual).from;
        // One or the other: a place asked for by its offset wins over one asked for by its key.
        if from == From::List {
            tx.scroll_center_in_instant("expenses/page", OPEN);
        } else {
            tx.scroll_to_instant("expenses/page", 0.0, 0.0);
        }
        let button = match from {
            From::GoTo => return,
            From::Button | From::List => OPEN,
            From::Import => AFTER_IMPORT,
        };
        let by_keys = tx.by_keys();
        tx.focus_when_shown(button, by_keys);
    }

    pub fn set_unusual_page(&mut self, page: Page) {
        let from = self.expenses.unusual.from;
        self.expenses.unusual = State { page, from, ..State::default() };
    }

    /// Settles the suggestion known by `bill`, and shows the next one: its buttons too, where the
    /// focus stays, when its card is taller than the last.
    fn settle_unusual(&mut self, bill: BillId, tx: &mut Tx, settle: impl FnOnce(&mut App, &Finding) -> Said) {
        let review = self.unusual_review();
        let list = self.expenses.unusual.list(&review);
        let Some(i) = list.iter().position(|f| f.bill() == bill) else { return };
        let next = list.get(i + 1).or(i.checked_sub(1).and_then(|i| list.get(i))).map(Finding::bill);
        let said = settle(self, &list[i]);
        self.expenses.unusual.chosen = next;
        self.expenses.unusual.said = Some(said);
        tx.scroll_into_view_in("expenses/page", "expenses/unusual/actions");
    }

    pub fn unusual_looks_right(&mut self, bill: BillId, tx: &mut Tx) {
        self.settle_unusual(bill, tx, |s, f| {
            s.edit(|d| d.mark_right(&f.bills));
            Said { words: format!("{} is under Reviewed.", s.unusual_name(f)), undo: Some(Undo::Right(f.bills.clone())) }
        });
    }

    pub fn hide_unusual_payee(&mut self, bill: BillId, tx: &mut Tx) {
        self.settle_unusual(bill, tx, |s, f| {
            let payee = s.unusual_name(f);
            s.edit(|d| d.hide_unusual_payee(&payee));
            Said { words: format!("Bills from {payee} won\u{2019}t be listed."), undo: Some(Undo::Hidden(payee, f.bill())) }
        });
    }

    /// Takes Looks right back.
    pub fn review_unusual_again(&mut self, bill: BillId, tx: &mut Tx) {
        self.settle_unusual(bill, tx, |s, f| {
            s.edit(|d| d.unmark_right(&f.bills));
            Said { words: format!("{} is under To review again.", s.unusual_name(f)), undo: None }
        });
    }

    pub fn show_unusual_payee(&mut self, payee: &str) {
        self.edit(|d| d.show_unusual_payee(payee));
        self.expenses.unusual.said = Some(Said { words: format!("Bills from {payee} can be listed again."), undo: None });
    }

    pub fn undo_unusual(&mut self) {
        match self.expenses.unusual.said.take().and_then(|said| said.undo) {
            Some(Undo::Right(bills)) => {
                self.edit(|d| d.unmark_right(&bills));
                self.expenses.unusual.chosen = bills.last().copied();
            }
            Some(Undo::Hidden(payee, bill)) => {
                self.edit(|d| d.show_unusual_payee(&payee));
                self.expenses.unusual.chosen = Some(bill);
            }
            None => {}
        }
    }

    /// The payee as its bill has it, or its category for a bill without one.
    pub(super) fn unusual_name(&self, f: &Finding) -> String {
        let Some(b) = self.data.bill(f.bill()) else { return String::new() };
        let payee = crate::model::payees::tidy(&b.payee);
        if payee.is_empty() { super::summary::bill_category_summary(&self.data, b) } else { payee }
    }

    /// Whether the Subscriptions page has the charge `bill` is one of. It leaves out one that
    /// ended long ago.
    pub(super) fn is_on_subscriptions(&self, bill: BillId) -> bool {
        let report = self.subscriptions();
        let saved = report.current.iter().chain(&report.archived).chain(&report.dismissed).map(|e| &e.track);
        saved.chain(&report.possible).any(|t| t.charges.iter().any(|c| c.bill == bill))
    }

    /// Recurring bills › Subscriptions, on the charge `bill` is one of, saved or suggested.
    pub fn show_unusual_subscription(&mut self, bill: BillId, tx: &mut Tx) {
        self.set_expenses_view(super::View::Recurring);
        self.set_recurring_page(RecurringPage::Subscriptions);
        let report = self.subscriptions();
        let all = report.current.iter().chain(&report.archived).chain(&report.dismissed);
        if let Some(e) = all.into_iter().find(|e| e.track.charges.iter().any(|c| c.bill == bill)) {
            return self.show_subscription(e.id, tx);
        }
        self.expenses.subscriptions.listed = Listed::Active;
        if let Some(last) = report.possible.iter().find(|t| t.charges.iter().any(|c| c.bill == bill)).and_then(|t| t.last()) {
            tx.scroll_into_view_in("expenses/page", format!("expenses/subscriptions/possible-{}", last.bill));
        }
    }
}
