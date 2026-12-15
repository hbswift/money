//! Refreshing prices: what a fetched price does to holdings, balances and the day's snapshot.
//! Pure: the fetching itself is `crate::prices` (the app's only network access, on a button).
//!
//! - A holding with a ticker and a price **in the book's currency** is worth its shares times
//!   the price from then on. One priced in another currency keeps its typed value (the quote
//!   is kept, so the screen can say why); converting is a later feature.
//! - A refresh that priced something is **the day's snapshot** (one per date: a later refresh
//!   the same day replaces the earlier one, keeping its note). In it:
//!   - a balance **typed by hand that day stands**: the account keeps it, whatever its
//!     holdings came to;
//!   - any other account with a repriced holding moves by what its holdings moved
//!     (`balance + Σ(new value − old value)`: repriced holdings plus an unallocated part the
//!     refresh leaves alone);
//!   - every other account is carried forward at its last balance and marked so, not shown as
//!     a change of zero.
//! - A refresh that priced nothing makes no snapshot, and neither does one that moved no
//!   recorded balance (it priced only accounts that have no balance yet), unless the day
//!   already has a snapshot.
//! - A refresh can be undone: the snapshot and the holdings go back to what they were.

mod decimal;
pub use decimal::Price;

use serde::{Deserialize, Serialize};

use super::holdings::Holding;
use super::{Account, AccountId, Balance, Data, Date, HoldingId, Money, Snapshot};

/// How a balance came to be in a snapshot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum By {
    /// Typed by hand (every balance before price refreshes existed).
    #[default]
    Typed,
    /// In "Update balances", left at the amount the form offered: recorded, not typed.
    Kept,
    /// Worked out by a price refresh.
    Priced,
    /// Carried forward by a price refresh: the account's last balance, unchanged.
    Carried,
}

impl By {
    pub fn is_typed(&self) -> bool {
        *self == By::Typed
    }
}

/// What a snapshot's balances say about how it was recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordedBy {
    Typed,
    Refresh,
    /// Typed, then prices refreshed the same day.
    Both,
}

impl RecordedBy {
    pub fn label(self) -> &'static str {
        match self {
            RecordedBy::Typed => "Typed",
            RecordedBy::Refresh => "Price refresh",
            RecordedBy::Both => "Typed, then prices refreshed",
        }
    }
}

impl Snapshot {
    pub fn recorded_by(&self) -> RecordedBy {
        let refreshed = self.balances.iter().any(|b| matches!(b.by, By::Priced | By::Carried));
        let typed = self.balances.iter().any(|b| matches!(b.by, By::Typed | By::Kept));
        match (refreshed, typed) {
            (true, true) => RecordedBy::Both,
            (true, false) => RecordedBy::Refresh,
            _ => RecordedBy::Typed,
        }
    }

    /// How `account`'s balance came to be here.
    pub fn by(&self, account: AccountId) -> Option<By> {
        self.balances.iter().find(|b| b.account == account).map(|b| b.by)
    }
}

/// A price as fetched: what one share (or coin, or ounce) costs, in which currency, and when
/// it was quoted (seconds since 1970).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    pub price: Price,
    pub currency: String,
    pub at: i64,
}

/// Why a symbol has no price.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuoteError {
    /// The service doesn't know the symbol.
    Unknown,
    /// No connection, or the service didn't answer.
    Offline,
    /// The service refused: too many requests.
    RateLimited,
    /// It answered with something that isn't a price.
    Unreadable,
    /// The refresh was stopped before this one was asked for.
    Stopped,
}

impl QuoteError {
    pub fn words(&self) -> &'static str {
        match self {
            QuoteError::Unknown => "not found",
            QuoteError::Offline => "no answer (offline?)",
            QuoteError::RateLimited => "refused for now (too many requests)",
            QuoteError::Unreadable => "an answer Money couldn't read",
            QuoteError::Stopped => "not asked (stopped)",
        }
    }
}

/// What to ask a price service for. Only this ever leaves the Mac.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Ask {
    /// A ticker, as Yahoo Finance writes it (a metal's futures symbol is one).
    Ticker(String),
    /// A coin, by its CoinGecko id.
    Coin(String),
}

impl Ask {
    /// The symbol or id as sent.
    pub fn symbol(&self) -> &str {
        match self {
            Ask::Ticker(s) | Ask::Coin(s) => s,
        }
    }

    pub fn is_coin(&self) -> bool {
        matches!(self, Ask::Coin(_))
    }

    /// The service it is sent to.
    pub fn service(&self) -> Service {
        match self {
            Ask::Ticker(_) => Service::Yahoo,
            Ask::Coin(_) => Service::CoinGecko,
        }
    }
}

/// One answer.
pub type Answer = (Ask, Result<Quote, QuoteError>);

/// What a refresh did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// How many symbols were asked for, and how many came back with a price.
    pub asked: usize,
    pub answered: usize,
    /// Holdings repriced (new value, old value).
    pub priced: Vec<(HoldingId, Money, Money)>,
    /// Holdings whose price is in another currency than the book's (left as typed).
    pub other_currency: Vec<(HoldingId, String)>,
    /// Symbols without a price, and why.
    pub failed: Vec<(String, QuoteError)>,
    /// Accounts whose balance moved (new, old), and those whose typed balance stood.
    pub moved: Vec<(AccountId, Money, Money)>,
    pub stood: Vec<AccountId>,
    /// The day's snapshot was made or replaced (false: nothing was priced).
    pub snapshot: bool,
    /// The newest quote time among what was priced.
    pub as_of: Option<i64>,
    /// The book's currency code the prices were applied in.
    pub currency: String,
}

impl Report {
    /// The one reason when nothing at all came back.
    pub fn sole_failure(&self) -> Option<&QuoteError> {
        let first = self.failed.first().map(|(_, e)| e)?;
        (self.answered == 0 && self.failed.iter().all(|(_, e)| e == first)).then_some(first)
    }
}

/// What a refresh changed, to put back.
#[derive(Clone, Debug, PartialEq)]
pub struct Undo {
    pub date: Date,
    /// The day's snapshot as it was (`None`: there was none).
    pub snapshot: Option<Snapshot>,
    pub holdings: Vec<Holding>,
    /// The holdings and the day's snapshot as the refresh left them: undoing is only offered
    /// (and only done) while they are still exactly that, so it never wipes a later edit.
    pub after: (Vec<Holding>, Option<Snapshot>),
    /// The snapshots of later days as the refresh found them. A balance recorded for a later
    /// day since (the next morning, with the banner still up) starts from the refreshed
    /// figures: undoing under it would leave that balance and put the holdings back, and
    /// the next refresh would count the same gain twice.
    pub later: Vec<Snapshot>,
}

/// A price service: who a refresh asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Service {
    /// Yahoo Finance: tickers, and metals' futures symbols.
    Yahoo,
    /// CoinGecko: coins, with the book's currency code.
    CoinGecko,
}

impl Service {
    pub const ALL: [Service; 2] = [Service::Yahoo, Service::CoinGecko];

    /// The name it is saved under in the book.
    pub fn id(self) -> &'static str {
        match self {
            Service::Yahoo => "yahoo",
            Service::CoinGecko => "coingecko",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Service::Yahoo => "Yahoo Finance",
            Service::CoinGecko => "CoinGecko",
        }
    }
}

impl Account {
    /// Whether this account's holdings are priced by a refresh: an active asset's. An
    /// archived account's aren't, nor a debt's (its page shows no holdings).
    pub fn holds_priced(&self) -> bool {
        !self.archived && !self.is_liability()
    }
}

impl Holding {
    /// What a price service is asked for this holding, if anything.
    pub fn ask(&self) -> Option<Ask> {
        match self.kind() {
            super::holdings::Kind::Ticker => Some(Ask::Ticker(self.ticker.clone())),
            super::holdings::Kind::Coin => Some(Ask::Coin(self.coin.clone())),
            super::holdings::Kind::Metal(m) => Some(Ask::Ticker(m.symbol().to_owned())),
            super::holdings::Kind::Other => None,
        }
    }
}

impl Data {
    /// Whether the book says what its currency is (one of `model::currency`'s list). A
    /// refresh asks until it does; nothing is sent in a currency the book didn't name.
    pub fn has_currency_code(&self) -> bool {
        self.currency().is_some()
    }

    /// The book's currency as a code (`USD`): what fetched prices are compared with. Empty
    /// for a file that doesn't say.
    pub fn currency_code(&self) -> String {
        self.settings.currency_code.trim().to_uppercase()
    }

    /// Everything a refresh would ask for, each once, in order: exactly what is sent.
    pub fn price_asks(&self) -> Vec<Ask> {
        let mut asks: Vec<Ask> = self.holdings.iter().filter(|h| self.account(h.account).is_some_and(Account::holds_priced)).filter_map(Holding::ask).collect();
        asks.sort();
        asks.dedup();
        asks
    }

    /// The services a refresh would contact now: those its asks go to.
    pub fn price_services(&self) -> Vec<Service> {
        let mut services: Vec<Service> = self.price_asks().iter().map(Ask::service).collect();
        services.sort();
        services.dedup();
        services
    }

    /// Whether the book's file names `service` as allowed.
    fn allows(&self, service: Service) -> bool {
        self.settings.price_consent && self.settings.price_services.iter().any(|s| s == service.id())
    }

    /// Settings' Prices switch: whether Refresh prices is on for this book. Off unless the
    /// owner switched it on, and on means every service ([`Service::ALL`]): the switch is the
    /// agreement to both, so nothing is asked afterwards.
    ///
    /// It is read from the two fields books have always had (`price_consent` and the
    /// services it names), with no migration: a file from before the switch is on only if it
    /// had agreed to *every* service. One that had agreed to Yahoo Finance alone, or carries
    /// only the older bare flag (which named no service), reads as off, so nothing is ever
    /// sent to a service the book hadn't agreed to: its owner turns the switch on.
    pub fn prices_on(&self) -> bool {
        Service::ALL.into_iter().all(|s| self.allows(s))
    }

    /// Turns the Prices switch on (every service allowed) or off (none).
    pub fn set_prices_on(&mut self, on: bool) {
        self.settings.price_services.clear();
        if on {
            self.settings.price_services.extend(Service::ALL.into_iter().map(|s| s.id().to_owned()));
        }
        self.settings.price_consent = on;
    }

    /// The Prices switch on, with the book's currency `code` stored (scenes and tests start
    /// from this).
    pub fn allow_prices_in(&mut self, code: &str) {
        self.set_prices_on(true);
        self.settings.currency_code = code.to_owned();
    }

    /// The Prices switch off (also what an imported book starts with).
    pub fn withdraw_price_consent(&mut self) {
        self.set_prices_on(false);
    }

    /// Whether `undo` may still be used: the holdings and that day's snapshot are exactly what
    /// the refresh left, and no amount entered in Saved vs grew hangs on a snapshot or a
    /// balance undoing would remove.
    pub fn can_undo_prices(&self, undo: &Undo) -> bool {
        self.holdings == undo.after.0 && self.snapshot_on(undo.date) == undo.after.1.as_ref() && self.snapshots.iter().filter(|s| s.date > undo.date).eq(undo.later.iter()) && !self.paid_in_hangs_on(undo)
    }

    /// Whether an entered amount between snapshots needs the day's snapshot as the refresh
    /// left it: the snapshot itself when undoing removes it, else a balance it adds.
    fn paid_in_hangs_on(&self, undo: &Undo) -> bool {
        let Some(day) = self.snapshot_on(undo.date) else { return false };
        self.paid_in.iter().filter(|p| p.from == day.id || p.to == day.id).any(|p| match &undo.snapshot {
            None => true,
            Some(before) => before.balance(p.account).is_none(),
        })
    }

    /// Applies fetched prices on `today` (see the module docs). `currency`: the book's
    /// currency code the refresh was started with (what was sent to the service): never a
    /// guess made now, and with none nothing is applied. Returns what happened and how to
    /// undo it.
    pub fn apply_prices(&mut self, today: Date, answers: &[Answer], currency: &str) -> (Report, Undo) {
        let (report, mut undo) = self.reprice(today, answers, &currency.trim().to_uppercase());
        undo.after = (self.holdings.clone(), self.snapshot_on(today).cloned());
        undo.later = self.snapshots.iter().filter(|s| s.date > today).cloned().collect();
        (report, undo)
    }

    fn reprice(&mut self, today: Date, answers: &[Answer], currency: &str) -> (Report, Undo) {
        let undo = Undo { date: today, snapshot: self.snapshot_on(today).cloned(), holdings: self.holdings.clone(), after: (Vec::new(), None), later: Vec::new() };
        // Holdings of archived accounts and of debts (an account changed into a loan keeps
        // them, hidden) aren't asked for, and aren't repriced by an answer that came for
        // another account's holding of the same thing.
        let skipped: Vec<AccountId> = self.accounts.iter().filter(|a| !a.holds_priced()).map(|a| a.id).collect();
        let mut report = Report { asked: answers.len(), answered: answers.iter().filter(|(_, r)| r.is_ok()).count(), currency: currency.to_owned(), ..Report::default() };
        report.failed = answers.iter().filter_map(|(a, r)| r.as_ref().err().map(|e| (a.symbol().to_owned(), e.clone()))).collect();
        // Without the currency the prices were asked in there is nothing to compare them
        // with: nothing is touched.
        if currency.is_empty() {
            return (report, undo);
        }
        // Reprice the holdings; what each account's holdings moved by.
        let mut deltas: Vec<(AccountId, Money)> = Vec::new();
        for h in &mut self.holdings {
            if skipped.contains(&h.account) {
                continue;
            }
            let Some(quote) = h.ask().and_then(|ask| answers.iter().find(|(a, _)| *a == ask)).and_then(|(_, r)| r.as_ref().ok()) else { continue };
            h.quote = Some(quote.clone());
            // Exactly the book's code: Yahoo quotes London shares in `GBp` (pence), which is
            // not `GBP`, and a price in pence must never be read as pounds.
            if quote.currency != currency {
                report.other_currency.push((h.id, quote.currency.clone()));
                continue;
            }
            let value = h.quoted_value(&quote.price);
            report.priced.push((h.id, value, h.value));
            report.as_of = report.as_of.max(Some(quote.at));
            match deltas.iter_mut().find(|(a, _)| *a == h.account) {
                Some((_, d)) => *d += value - h.value,
                None => deltas.push((h.account, value - h.value)),
            }
            h.value = value;
        }
        if report.priced.is_empty() {
            return (report, undo);
        }
        // The day's snapshot.
        let existing = undo.snapshot.as_ref();
        let mut balances = Vec::new();
        for a in &self.accounts {
            let here = existing.and_then(|s| s.balances.iter().find(|b| b.account == a.id));
            let before = here.map(|b| b.amount).or_else(|| if a.archived { None } else { self.snapshots.iter().rev().filter(|s| s.date < today).find_map(|s| s.balance(a.id)) });
            let Some(before) = before else { continue };
            let delta = deltas.iter().find(|(id, _)| *id == a.id).map(|(_, d)| *d);
            let balance = match (here.map(|b| b.by), delta) {
                // Typed by hand today: it stands.
                (Some(By::Typed), d) => {
                    if d.is_some() {
                        report.stood.push(a.id);
                    }
                    Balance { account: a.id, amount: before, by: By::Typed }
                }
                (_, Some(d)) => {
                    report.moved.push((a.id, before + d, before));
                    Balance { account: a.id, amount: before + d, by: By::Priced }
                }
                (Some(by), None) => Balance { account: a.id, amount: before, by },
                (None, None) => Balance { account: a.id, amount: before, by: By::Carried },
            };
            balances.push(balance);
        }
        // Only accounts that have never had a balance were repriced: no recorded balance
        // moved, so there is nothing to record (an account with no balance stays without
        // one). A snapshot of balances all carried forward would only become "the latest"
        // and report no change since. A snapshot already on the day is kept up as before.
        if report.moved.is_empty() && existing.is_none() {
            return (report, undo);
        }
        let note = existing.map(|s| s.note.clone()).unwrap_or_default();
        self.upsert_snapshot(today, &note, balances);
        report.snapshot = true;
        (report, undo)
    }

    /// Puts back what a refresh changed, unless something was edited since
    /// ([`Data::can_undo_prices`]): then nothing is touched.
    pub fn undo_prices(&mut self, undo: Undo) {
        if !self.can_undo_prices(&undo) {
            return;
        }
        self.holdings = undo.holdings;
        match undo.snapshot {
            Some(s) => {
                self.upsert_snapshot(s.date, &s.note, s.balances);
            }
            None => {
                if let Some(id) = self.snapshot_on(undo.date).map(|s| s.id) {
                    self.delete_snapshot(id);
                }
            }
        }
    }

    /// When the newest price among an account's holdings was quoted.
    pub fn prices_as_of(&self, account: AccountId) -> Option<i64> {
        self.holdings_of(account).filter_map(|h| h.quote.as_ref().map(|q| q.at)).max()
    }
}

#[cfg(test)]
#[path = "prices_tests.rs"]
mod tests;
