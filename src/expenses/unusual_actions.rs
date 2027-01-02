//! Unusual purchases' state and what its buttons do (issue #38). The rules are
//! `model::unusual`, what is saved `model::unusual_settled`.

use std::rc::Rc;

use rune::Tx;

use super::subscription_actions::Page as RecurringPage;
use super::unusual::OPEN;
use crate::app::App;
use crate::model::BillId;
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
    Hidden(String),
}

/// What was just done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub words: String,
    pub undo: Option<Undo>,
}

#[derive(Default)]
pub struct State {
    pub page: Page,
    /// The suggestion whose card shows, by its bill.
    pub chosen: Option<BillId>,
    pub said: Option<Said>,
    /// Opened from the button under the bill list: leaving goes back to it.
    from_list: bool,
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

    /// Review unusual purchases, over Spending.
    pub fn open_unusual(&mut self, from_list: bool, tx: &mut Tx) {
        self.close_menus();
        self.expenses.flow.close_overflow();
        self.expenses.unusual = State { page: Page::ToReview, from_list, ..State::default() };
        tx.scroll_to_instant("expenses/page", 0.0, 0.0);
    }

    /// `‹ Spending`: back to the button it was opened with.
    pub fn close_unusual(&mut self, tx: &mut Tx) {
        let from_list = std::mem::take(&mut self.expenses.unusual).from_list;
        if !from_list {
            return tx.scroll_to_instant("expenses/page", 0.0, 0.0);
        }
        tx.scroll_center_in_instant("expenses/page", OPEN);
        let by_keys = tx.by_keys();
        tx.focus_when_shown(OPEN, by_keys);
    }

    pub fn set_unusual_page(&mut self, page: Page) {
        let from_list = self.expenses.unusual.from_list;
        self.expenses.unusual = State { page, from_list, ..State::default() };
    }

    /// Settles the suggestion known by `bill`, and shows the next one.
    fn settle_unusual(&mut self, bill: BillId, settle: impl FnOnce(&mut App, &Finding) -> Said) {
        let review = self.unusual_review();
        let list = self.expenses.unusual.list(&review);
        let Some(i) = list.iter().position(|f| f.bill() == bill) else { return };
        let next = list.get(i + 1).or(i.checked_sub(1).and_then(|i| list.get(i))).map(Finding::bill);
        let said = settle(self, &list[i]);
        self.expenses.unusual.chosen = next;
        self.expenses.unusual.said = Some(said);
    }

    pub fn unusual_looks_right(&mut self, bill: BillId) {
        self.settle_unusual(bill, |s, f| {
            s.edit(|d| d.mark_right(&f.bills));
            Said { words: format!("{} is under Reviewed.", s.unusual_name(f)), undo: Some(Undo::Right(f.bills.clone())) }
        });
    }

    pub fn hide_unusual_payee(&mut self, bill: BillId) {
        self.settle_unusual(bill, |s, f| {
            let payee = s.unusual_name(f);
            s.edit(|d| d.hide_unusual_payee(&payee));
            Said { words: format!("Bills from {payee} won\u{2019}t be listed."), undo: Some(Undo::Hidden(payee)) }
        });
    }

    /// Takes Looks right back.
    pub fn review_unusual_again(&mut self, bill: BillId) {
        self.settle_unusual(bill, |s, f| {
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
            Some(Undo::Hidden(payee)) => self.edit(|d| d.show_unusual_payee(&payee)),
            None => {}
        }
    }

    /// The payee as its bill has it, or its category for a bill without one.
    pub(super) fn unusual_name(&self, f: &Finding) -> String {
        let Some(b) = self.data.bill(f.bill()) else { return String::new() };
        let payee = crate::model::payees::tidy(&b.payee);
        if payee.is_empty() { super::summary::bill_category_summary(&self.data, b) } else { payee }
    }

    /// Recurring bills › Subscriptions, on the charge `bill` is one of when it is there.
    pub fn show_unusual_subscription(&mut self, bill: BillId, tx: &mut Tx) {
        self.set_expenses_view(super::View::Recurring);
        self.set_recurring_page(RecurringPage::Subscriptions);
        tx.scroll_to_instant("expenses/page", 0.0, 0.0);
        let report = self.subscriptions();
        let all = report.current.iter().chain(&report.archived).chain(&report.dismissed);
        if let Some(e) = all.into_iter().find(|e| e.track.charges.iter().any(|c| c.bill == bill)) {
            self.show_subscription(e.id, tx);
        }
    }
}
