//! "Refresh prices": the button, the banner that says what happened, and undo. This is the
//! app's only network access: only on the button, never in the background, sending the
//! ticker symbols and coin ids of the book's holdings and nothing else. What a fetched price
//! does to the book is `model::prices`; where it comes from is `source.rs`.
//!
//! **Settings' Prices switch decides** (per book, off until the owner turns it on): the
//! button is there only while it is on, and turning it on is the agreement to both services
//! (Yahoo Finance for tickers and metals, CoinGecko for coins), so nothing is asked when the
//! button is pressed. The one question left is for a book whose file doesn't say its
//! currency: which of `model::currency`'s list it is (the same list as Settings, never free
//! text), asked before anything is sent.
//!
//! States: asking for the currency, refreshing (can be stopped), done (what changed, with
//! Undo while nothing has been edited since), and the failures: offline, refused for now,
//! some symbols not found. The button rests for a minute after a refresh.
//!
//! Keys: `prices/refresh` (the button), `prices/banner` (`/stop`, `/undo`, `/dismiss`),
//! `prices/currency` (the dialog; its list `prices/currency/pick`, its trigger
//! `prices/currency/pick-trigger`, a row `prices/currency/pick-option-{CODE}`).

pub mod source;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod more_tests;
#[cfg(test)]
mod decimal_tests;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Field, Kit, Select, SelectAppearance, SelectOption, SelectState};

pub use source::Source;

use crate::app::App;
use crate::books::lock::clock_words;
use crate::model::currency::{CURRENCIES, Currency};
use crate::model::prices::{Answer, QuoteError, Report, Service, Undo};
use crate::ui::{Banner, FormDialog, buttons, icons};

/// How long the button rests after a refresh, in seconds.
pub const REST: u64 = 60;

/// What the refresh is doing.
#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    /// The book's file doesn't say its currency: which of the list is it? (`currency`: the
    /// one chosen so far; `missing`: Refresh prices was pressed with none chosen.)
    AskCurrency { currency: Option<&'static Currency>, menu: SelectState, missing: bool },
    /// Asking the service; `stop` ends it after the request under way. `currency`: the
    /// book's currency code it was started with, which the answers are applied in.
    Running { stop: Arc<AtomicBool>, asked: usize, currency: String },
    /// What happened, until dismissed or the next refresh.
    Done(Box<Report>),
}

/// The refresh's transient state.
#[derive(Default)]
pub struct Ui {
    pub state: State,
    /// How to put back what the last refresh changed (while its banner is up).
    pub undo: Option<Undo>,
    /// When the button may be pressed again (seconds since 1970).
    pub rest_until: u64,
    /// Where the fetching thread leaves its answers.
    inbox: Arc<Mutex<Option<Vec<Answer>>>>,
}

impl Ui {
    pub fn running(&self) -> bool {
        matches!(self.state, State::Running { .. })
    }
}

impl App {
    /// The button. Only while Settings' Prices switch is on for the book. A book whose
    /// file doesn't say its currency is asked for it first, then the refresh starts.
    pub fn refresh_prices(&mut self) {
        if !self.data.prices_on() || self.prices.running() || self.is_locked() || self.data.price_asks().is_empty() || self.vault_now() < self.prices.rest_until {
            return;
        }
        // The list starts on what the book's symbol suggests, when that settles it; never
        // acted on unseen.
        if !self.data.has_currency_code() {
            let currency = Currency::for_symbol(self.data.symbol());
            self.prices.state = State::AskCurrency { currency, menu: SelectState::default(), missing: false };
            return;
        }
        self.start_refresh();
    }

    /// "Refresh prices" in the currency dialog: stores the currency chosen (code and symbol),
    /// then refreshes.
    pub fn confirm_price_currency(&mut self) {
        let State::AskCurrency { currency, missing, .. } = &mut self.prices.state else { return };
        // A book that has its currency keeps it.
        let chosen = match (self.data.currency(), *currency) {
            (Some(_), _) => None,
            (None, Some(picked)) => Some(picked),
            (None, None) => {
                *missing = true;
                return;
            }
        };
        if let Some(currency) = chosen {
            self.edit(|d| d.set_currency(currency));
        }
        self.start_refresh();
    }

    /// The currency dialog's list: the row chosen.
    pub fn choose_price_currency(&mut self, code: &str) {
        if let State::AskCurrency { currency, missing, .. } = &mut self.prices.state
            && let Some(picked) = Currency::by_code(code)
        {
            *currency = Some(picked);
            *missing = false;
        }
    }

    fn start_refresh(&mut self) {
        let asks = self.data.price_asks();
        // Never with the switch off, or without the currency the prices are asked in.
        if !self.data.prices_on() || !self.data.has_currency_code() {
            self.prices.state = State::Idle;
            return;
        }
        let of = |service: Service| asks.iter().filter(|a| a.service() == service).count();
        let asking = format!("{} symbol(s) of Yahoo Finance and {} coin(s) of CoinGecko, in {}", of(Service::Yahoo), of(Service::CoinGecko), self.data.currency_code());
        let Some(source) = self.price_source.clone() else {
            // No way to ask (a scene, a test without a source): say so rather than pretend.
            let failed = asks.iter().map(|a| (a.symbol().to_owned(), QuoteError::Offline)).collect();
            self.prices.state = State::Done(Box::new(Report { asked: asks.len(), failed, ..Report::default() }));
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        let (inbox, flag, waker) = (self.prices.inbox.clone(), stop.clone(), self.waker());
        // The stored code (the guard above saw to it that there is one), not a guess.
        let currency = self.data.settings.currency_code.trim().to_uppercase();
        let sent = currency.clone();
        let n = asks.len();
        let spawned = std::thread::Builder::new().name("money-prices".into()).spawn(move || {
            let answers = source.fetch(&asks, &sent, &flag);
            *inbox.lock().unwrap_or_else(PoisonError::into_inner) = Some(answers);
            if let Some(w) = waker {
                w();
            }
        });
        match spawned {
            Ok(_) => {
                self.log.line("prices", format!("refresh started for \u{201c}{}\u{201d}: asking for {asking}", self.book_name()));
                self.prices.state = State::Running { stop, asked: n, currency };
            }
            Err(e) => self.log.line("prices", format!("the refresh couldn't be started ({e})")),
        }
    }

    /// Settings' Prices switch. On is the owner's word for both services; off stops a refresh
    /// under way (no other request is made, and what the one already out answers is dropped:
    /// nothing is repriced or recorded in a book whose switch is off) and takes the button
    /// away.
    pub fn set_prices_on(&mut self, on: bool) {
        if on == self.data.prices_on() {
            return;
        }
        if !on {
            self.stop_refresh();
            if matches!(self.prices.state, State::AskCurrency { .. } | State::Running { .. }) {
                self.prices.state = State::Idle;
                // The fetching thread still holds the old inbox: its late answer lands there,
                // where nothing reads it.
                self.prices.inbox = Arc::default();
            }
        }
        self.log.line("prices", format!("Refresh prices switched {} for \u{201c}{}\u{201d}", if on { "on" } else { "off" }, self.book_name()));
        self.edit(|d| d.set_prices_on(on));
    }

    /// Stops a refresh: the request under way finishes, the rest aren't made.
    pub fn stop_refresh(&mut self) {
        if let State::Running { stop, .. } = &self.prices.state {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// `App::poll`: takes the fetching thread's answers and applies them. Returns whether
    /// anything changed.
    pub fn poll_prices(&mut self) -> bool {
        // While Update balances is open the answers wait: its lines were filled in before
        // them, and saving it would record those amounts over the refreshed ones as typed.
        // They are applied when the form closes (what it typed stands, the rest is repriced).
        // The same for a holding being added or edited: saving its form would write the value
        // it was opened with back over the repriced one.
        if self.networth.update.is_some() || self.networth.holding.is_some() {
            return false;
        }
        let Some(answers) = self.prices.inbox.lock().unwrap_or_else(PoisonError::into_inner).take() else { return false };
        // In the currency the refresh was started with (what the service was asked for),
        // whatever has happened to the book's symbol or code since.
        let State::Running { currency, .. } = &self.prices.state else { return false };
        let currency = currency.clone();
        if self.is_locked() {
            return false;
        }
        let today = self.today;
        let (report, undo) = self.edit(|d| d.apply_prices(today, &answers, &currency));
        // How it went, without a symbol or an amount: how many, and each kind of failure.
        let mut kinds: Vec<&str> = report.failed.iter().map(|(_, e)| e.words()).collect();
        kinds.sort_unstable();
        kinds.dedup();
        self.log.line(
            "prices",
            format!(
                "refresh done: {} asked, {} answered, {} holding(s) repriced, {} not priced{}; snapshot {}",
                report.asked,
                report.answered,
                report.priced.len(),
                report.failed.len(),
                if kinds.is_empty() { String::new() } else { format!(" ({})", kinds.join(", ")) },
                if report.snapshot { "recorded" } else { "not recorded" },
            ),
        );
        // Whatever was repriced can be put back, snapshot or no snapshot.
        self.prices.undo = (!report.priced.is_empty()).then_some(undo);
        self.prices.rest_until = self.vault_now() + REST;
        self.prices.state = State::Done(Box::new(report));
        // The headline and the table follow the newest snapshot again.
        self.networth.reset_snapshot_picks();
        self.close_empty_class_page();
        true
    }

    /// Whether the last refresh can still be undone: nothing it touched has been edited since
    /// (a holding added, balances updated that day). Otherwise undoing would wipe that edit.
    pub fn can_undo_refresh(&self) -> bool {
        self.prices.undo.as_ref().is_some_and(|u| self.data.can_undo_prices(u))
    }

    /// Puts back what the last refresh changed.
    pub fn undo_refresh(&mut self) {
        if !self.can_undo_refresh() {
            self.prices.undo = None;
            return;
        }
        if let Some(undo) = self.prices.undo.take() {
            self.edit(|d| d.undo_prices(undo));
            self.prices.state = State::Idle;
            self.networth.reset_snapshot_picks();
            self.close_empty_class_page();
        }
    }

    pub fn dismiss_prices(&mut self) {
        if !self.prices.running() {
            self.prices.state = State::Idle;
            self.prices.undo = None;
        }
    }
}

/// The toolbar's "Refresh prices": only while Settings' Prices switch is on for the book,
/// and only for a book that holds something a price can be fetched for.
pub fn button(s: &App, k: &Kit) -> Option<El> {
    if !s.data.prices_on() || s.data.price_asks().is_empty() || s.read_only() {
        return None;
    }
    let resting = s.vault_now() < s.prices.rest_until;
    let label = if s.prices.running() { "Refreshing\u{2026}" } else { "Refresh prices" };
    let help = if resting { "Just refreshed: wait a minute before asking again" } else { "Ask Yahoo Finance and CoinGecko for today's prices of your holdings" };
    Some(
        buttons::secondary(label)
            .icon(&icons::REFRESH)
            .help(help)
            .disabled(s.prices.running() || resting)
            .on_press(|s: &mut App, tx: &mut Tx| {
                s.refresh_prices();
                // Land the progress strip and the chart below it together. The currency
                // question, if needed, still opens like any other dialog.
                if s.prices.running() { tx.instant(); }
            })
            .build(k)
            .key("prices/refresh"),
    )
}

/// "VTI, BND and VXUS".
fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// What the last refresh did, in words: the headline, then anything that needs saying.
pub fn summary(s: &App, r: &Report) -> (String, Vec<String>, bool) {
    let d = &s.data;
    let name = |id| d.holding(id).map(|h| h.label().to_owned()).unwrap_or_default();
    let mut notes = Vec::new();
    let (headline, good) = if let Some(only) = r.sole_failure() {
        let why = match only {
            QuoteError::Offline => "No answer came back. Check the connection and try again; nothing was changed.",
            QuoteError::RateLimited => "The price service is refusing requests for now (too many). Try again later; nothing was changed.",
            QuoteError::Stopped => "Stopped before any price came back; nothing was changed.",
            QuoteError::Unknown => "None of these symbols was found; nothing was changed.",
            QuoteError::Unreadable => "The answer wasn't one Money could read; nothing was changed.",
        };
        (format!("No prices were refreshed. {why}"), false)
    } else if r.priced.is_empty() {
        ("No prices were refreshed, so no snapshot was made.".to_owned(), false)
    } else {
        let when = r.as_of.filter(|&at| at > 0).map(|at| format!(", latest quote {}", clock_words(at as u64, s.vault_now()))).unwrap_or_default();
        if r.snapshot {
            (format!("{} of {} prices refreshed{when} \u{b7} saved as today's snapshot", r.answered, r.asked), true)
        } else {
            // Holdings were repriced, but only in accounts with no balance recorded yet.
            notes.push("No snapshot was made: the repriced holdings are in accounts that have no balance recorded yet, so no balance moved. Record one on the account's page or with Update balances.".to_owned());
            (format!("{} of {} prices refreshed{when} \u{b7} holdings repriced, no snapshot", r.answered, r.asked), true)
        }
    };
    if !r.failed.is_empty() && r.sole_failure().is_none() {
        let each: Vec<String> = r.failed.iter().map(|(sym, e)| format!("{sym}: {}", e.words())).collect();
        notes.push(format!("Not priced: {}. Those holdings keep the value they had.", each.join("; ")));
    }
    if !r.other_currency.is_empty() {
        let each: Vec<String> = r.other_currency.iter().map(|(id, cur)| format!("{} (priced in {cur})", name(*id))).collect();
        notes.push(format!("Left as typed, not converted to {}: {}.", r.currency, listed(&each)));
    }
    if !r.stood.is_empty() {
        let each: Vec<String> = r.stood.iter().filter_map(|id| d.account(*id).map(|a| a.name.clone())).collect();
        notes.push(format!("{} kept the balance typed today; its holdings were repriced.", listed(&each)));
    }
    (headline, notes, good)
}

/// The strip above Net worth while a refresh runs and after it: what happened, Stop, Undo.
pub fn banner(s: &App, k: &Kit) -> Option<El> {
    let small = |label: &str| buttons::section_action(label.to_owned());
    let (banner, glyph, ink, words, notes, actions) = match &s.prices.state {
        State::Idle | State::AskCurrency { .. } => return None,
        State::Running { asked, .. } => {
            let stop = small("Stop").on_press(|s: &mut App, _: &mut Tx| s.stop_refresh()).build(k).key("prices/banner/stop");
            (Banner::Info, &icons::REFRESH, k.c.text_muted, format!("Asking for {asked} price{}\u{2026}", if *asked == 1 { "" } else { "s" }), Vec::new(), vec![stop])
        }
        State::Done(r) => {
            let (headline, notes, good) = summary(s, r);
            let mut actions = Vec::new();
            if s.can_undo_refresh() {
                actions.push(small("Undo").on_press(crate::instant::switching(|s: &mut App, _: &mut Tx| s.undo_refresh())).build(k).key("prices/banner/undo"));
            }
            actions.push(small("Dismiss").on_press(|s: &mut App, _: &mut Tx| s.dismiss_prices()).build(k).key("prices/banner/dismiss"));
            let (banner, glyph, ink) = if r.sole_failure() == Some(&QuoteError::Stopped) {
                (Banner::Info, &icons::INFO, k.c.icon_muted)
            } else if !good {
                (Banner::Error, &icons::X_CIRCLE, k.c.danger.fg)
            } else if r.failed.is_empty() && r.other_currency.is_empty() {
                (Banner::Info, &icons::OK_CIRCLE, crate::ui::gain(k))
            } else {
                (Banner::Warning, &icons::WARNING, k.c.warning.fg)
            };
            (banner, glyph, ink, headline, notes, actions)
        }
    };
    let mut lines = col().grow(1.0).w(0.0).min_w(0.0).gap(4.0).child(text(words).font(k.ty.ui_medium).color(k.c.text_base).wrap());
    for n in notes {
        lines = lines.child(text(n).font(k.ty.ui).color(k.c.text_muted).wrap());
    }
    Some(
        banner.row(k, false).key("prices/banner").items_start()
            .child(row().h(k.ty.ui.line_height).items_center().child(icon(glyph, 16.0).color(ink)))
            .child(lines)
            .children(actions),
    )
}

/// What Refresh prices sends and to whom, in full: what Settings' "i" beside the switch says.
pub fn statement() -> String {
    format!(
        "Money goes to the internet only when you press Refresh prices on Net worth, and only while this is on.\nIt then sends the ticker symbols of this book's holdings (and metals' futures symbols) to Yahoo Finance ({}), and its coins' ids with the book's currency code to CoinGecko ({}). Nothing else is sent: no amounts, no quantities, no names. As with any website, each service sees this Mac's internet address.\nThe services are free and not guaranteed: a price can be wrong, and they can refuse or stop working. Turning this on is your agreement to both; nothing more is asked.",
        source::YAHOO_HOSTS.join(" or "),
        source::COINGECKO_HOST
    )
}

/// For a book whose file doesn't say its currency: which of the list it is, asked before
/// anything is sent. The same list as Settings, so nothing outside it can be entered here.
pub fn currency_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let State::AskCurrency { currency, menu, missing } = &s.prices.state else { return };
    let options = CURRENCIES.iter().map(|x| SelectOption::new(x.code, x.label()));
    let pick = Select::options("prices/currency/pick", options)
        .appearance(SelectAppearance::Field)
        .fill()
        .label("This book's currency")
        .placeholder("Choose a currency")
        .invalid(*missing)
        .current(currency.map(|x| x.code))
        .open_state(menu, |s: &mut App| {
            if !matches!(s.prices.state, State::AskCurrency { .. }) {
                s.prices.state = State::AskCurrency { currency: None, menu: SelectState::default(), missing: false };
            }
            match &mut s.prices.state {
                State::AskCurrency { menu, .. } => menu,
                // Unreachable: set just above.
                _ => &mut s.settings.currency_menu,
            }
        })
        // As in Settings: the list opens on the row chosen so far, not at its top.
        .on_toggle_tx(|s: &mut App, tx: &mut Tx| {
            if let State::AskCurrency { currency: Some(chosen), .. } = &s.prices.state {
                tx.scroll_center_in_instant("prices/currency/pick-content", format!("prices/currency/pick-option-{}", chosen.code));
            }
        })
        .on_choose(|s: &mut App, code: &str, _: &mut Tx| s.choose_price_currency(code))
        .build(k, layer)
        .key("prices/currency/pick-trigger");
    let field = Field::new()
        .label("This book's currency")
        .control(pick)
        .suffix("Amounts in this book are then written with its symbol. A price in another currency is not converted: that holding keeps the value you typed.")
        .error_opt(missing.then_some("Choose this book's currency."))
        .build(k);
    FormDialog::new("prices/currency", "What is this book's currency?")
        .open(true)
        .width(480.0)
        .description(format!("Prices are asked for and compared in the currency of \u{201c}{}\u{201d}, and its file doesn't say which that is.", s.book_name()))
        .field(field)
        .cancel_label("Not now")
        .submit("Refresh prices", |s: &mut App, _: &mut Tx| s.confirm_price_currency())
        .on_cancel(|s: &mut App, _: &mut Tx| s.prices.state = State::Idle)
        .build(k, layer);
}
