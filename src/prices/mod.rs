//! "Refresh prices": the button, the first-time consent, the banner that says what happened,
//! and undo. This is the app's only network access: only on the button, never in the
//! background, sending the ticker symbols of the book's holdings and nothing else. What a
//! fetched price does to the book is `model::prices`; where it comes from is `source.rs`.
//!
//! States: asking for consent (once per book), refreshing (can be stopped), done (what
//! changed, with Undo), and the failures: offline, refused for now, some symbols not found.
//! The button rests for a minute after a refresh.
//!
//! Keys: `prices/refresh` (the button), `prices/banner` (`/stop`, `/undo`, `/dismiss`),
//! `prices/consent` (`/code`).

pub mod source;
#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use rune::{El, Tx, col, icon, row, text};
use rune_kit::Kit;

pub use source::Source;

use crate::app::App;
use crate::books::lock::clock_words;
use crate::model::prices::{Answer, Ask, QuoteError, Report, Undo};
use crate::ui::{FormDialog, LabeledInput, TextDraft, buttons, icons};

/// How long the button rests after a refresh, in seconds.
pub const REST: u64 = 60;

/// What the refresh is doing.
#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    /// The first time in this book: what is sent and to whom, and the book's currency.
    Consent { code: Box<TextDraft> },
    /// Asking the service; `stop` ends it after the request under way.
    Running { stop: Arc<AtomicBool>, asked: usize },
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
    /// The button: asks for consent the first time in this book, then refreshes.
    pub fn refresh_prices(&mut self) {
        if self.prices.running() || self.is_locked() || self.data.price_asks().is_empty() || self.vault_now() < self.prices.rest_until {
            return;
        }
        if !self.data.settings.price_consent {
            self.prices.state = State::Consent { code: Box::new(TextDraft::new(&self.data.currency_code())) };
            return;
        }
        self.start_refresh();
    }

    /// "Refresh prices" in the consent dialog: remembers the consent and the currency in the
    /// book, then refreshes.
    pub fn confirm_price_consent(&mut self) {
        let State::Consent { code } = &mut self.prices.state else { return };
        let typed = code.value().to_uppercase();
        if typed.len() != 3 || !typed.chars().all(|c| c.is_ascii_alphabetic()) {
            code.error = Some("Enter the currency's three-letter code, like USD.".into());
            return;
        }
        self.edit(|d| {
            d.settings.price_consent = true;
            d.settings.currency_code = typed;
        });
        self.start_refresh();
    }

    fn start_refresh(&mut self) {
        let asks = self.data.price_asks();
        let Some(source) = self.price_source.clone() else {
            // No way to ask (a scene, a test without a source): say so rather than pretend.
            let failed = asks.iter().map(|a| (a.symbol().to_owned(), QuoteError::Offline)).collect();
            self.prices.state = State::Done(Box::new(Report { asked: asks.len(), failed, ..Report::default() }));
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        let (inbox, flag, waker) = (self.prices.inbox.clone(), stop.clone(), self.waker());
        let currency = self.data.currency_code();
        let n = asks.len();
        let spawned = std::thread::Builder::new().name("money-prices".into()).spawn(move || {
            let answers = source.fetch(&asks, &currency, &flag);
            *inbox.lock().unwrap_or_else(PoisonError::into_inner) = Some(answers);
            if let Some(w) = waker {
                w();
            }
        });
        if spawned.is_ok() {
            self.prices.state = State::Running { stop, asked: n };
        }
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
        let Some(answers) = self.prices.inbox.lock().unwrap_or_else(PoisonError::into_inner).take() else { return false };
        if !self.prices.running() || self.is_locked() {
            return false;
        }
        let today = self.today;
        let (report, undo) = self.edit(|d| d.apply_prices(today, &answers));
        self.prices.undo = report.snapshot.then_some(undo);
        self.prices.rest_until = self.vault_now() + REST;
        self.prices.state = State::Done(Box::new(report));
        // The headline and the table follow the newest snapshot again.
        self.networth.compare.from = None;
        self.networth.compare.to = None;
        true
    }

    /// Puts back what the last refresh changed.
    pub fn undo_refresh(&mut self) {
        if let Some(undo) = self.prices.undo.take() {
            self.edit(|d| d.undo_prices(undo));
            self.prices.state = State::Idle;
        }
    }

    pub fn dismiss_prices(&mut self) {
        if !self.prices.running() {
            self.prices.state = State::Idle;
            self.prices.undo = None;
        }
    }
}

/// The toolbar's "Refresh prices", for a book that holds something with a ticker.
pub fn button(s: &App, k: &Kit) -> Option<El> {
    if s.data.price_asks().is_empty() {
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
            .on_press(|s: &mut App, _: &mut Tx| s.refresh_prices())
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
        let when = r.as_of.map(|at| format!(", quoted {}", clock_words(at.max(0) as u64, s.vault_now()))).unwrap_or_default();
        (format!("{} of {} prices refreshed{when} \u{b7} saved as today's snapshot", r.answered, r.asked), true)
    };
    if !r.failed.is_empty() && r.sole_failure().is_none() {
        let each: Vec<String> = r.failed.iter().map(|(sym, e)| format!("{sym}: {}", e.words())).collect();
        notes.push(format!("Not priced: {}. Those holdings keep the value they had.", each.join("; ")));
    }
    if !r.other_currency.is_empty() {
        let each: Vec<String> = r.other_currency.iter().map(|(id, cur)| format!("{} (priced in {cur})", name(*id))).collect();
        notes.push(format!("Left as typed, not converted to {}: {}.", d.currency_code(), listed(&each)));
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
    let (glyph, ink, words, notes, actions): (&'static rune::Icon, rune::Color, String, Vec<String>, Vec<El>) = match &s.prices.state {
        State::Idle | State::Consent { .. } => return None,
        State::Running { asked, .. } => {
            let stop = small("Stop").on_press(|s: &mut App, _: &mut Tx| s.stop_refresh()).build(k).key("prices/banner/stop");
            (&icons::REFRESH, k.c.text_muted, format!("Asking for {asked} price{}\u{2026}", if *asked == 1 { "" } else { "s" }), Vec::new(), vec![stop])
        }
        State::Done(r) => {
            let (headline, notes, good) = summary(s, r);
            let mut actions = Vec::new();
            if s.prices.undo.is_some() {
                actions.push(small("Undo").on_press(|s: &mut App, _: &mut Tx| s.undo_refresh()).build(k).key("prices/banner/undo"));
            }
            actions.push(small("Dismiss").on_press(|s: &mut App, _: &mut Tx| s.dismiss_prices()).build(k).key("prices/banner/dismiss"));
            let (glyph, ink) = if good && notes.is_empty() { (&icons::OK_CIRCLE, crate::ui::gain(k)) } else { (&icons::WARNING, k.c.warning.fg) };
            (glyph, ink, headline, notes, actions)
        }
    };
    let mut lines = col().grow(1.0).w(0.0).min_w(0.0).gap(3.0).child(text(words).font(k.ty.ui_medium).color(k.c.text_base).wrap());
    for n in notes {
        lines = lines.child(text(n).font(k.ty.ui).color(k.c.text_muted).wrap());
    }
    Some(
        row()
            .key("prices/banner")
            .w_full()
            .gap(10.0)
            .px(16.0)
            .py(10.0)
            .items_start()
            .radius(k.radius.lg)
            .fill(crate::ui::theme::card_fill(k))
            .border(1.0, k.c.border_weak)
            .role("status")
            .child(icon(glyph, 16.0).color(ink).mt(2.0))
            .child(lines)
            .children(actions),
    )
}

/// The first-time consent: exactly what is sent, to whom, and what never is.
pub fn consent_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let State::Consent { code } = &s.prices.state else { return };
    let asks = s.data.price_asks();
    let of = |coins: bool| -> Vec<String> { asks.iter().filter(|a: &&Ask| a.is_coin() == coins).map(|a| a.symbol().to_owned()).collect() };
    let (tickers, coins) = (of(false), of(true));
    let para = |t: String| text(t).font(k.ty.ui).color(k.c.text_base).wrap();
    // Exactly what goes to whom, service by service.
    let mut sent: Vec<El> = Vec::new();
    if !tickers.is_empty() {
        sent.push(
            para(format!(
                "Sent to Yahoo Finance ({}): {} symbol{}, and nothing else: {}.",
                source::YAHOO_HOSTS.join(" or "),
                tickers.len(),
                if tickers.len() == 1 { "" } else { "s" },
                listed(&tickers)
            ))
            .key("prices/consent/sent"),
        );
    }
    if !coins.is_empty() {
        sent.push(
            para(format!(
                "Sent to CoinGecko ({}): {} coin id{} and this book's currency code, and nothing else: {}.",
                source::COINGECKO_HOST,
                coins.len(),
                if coins.len() == 1 { "" } else { "s" },
                listed(&coins)
            ))
            .key("prices/consent/sent-coins"),
        );
    }
    let field = LabeledInput::new(code, "This book's currency")
        .help("Its three-letter code. A price in another currency is not converted: that holding keeps the value you typed.")
        .key("prices/consent/code")
        .build(k, |s: &mut App| {
            if !matches!(s.prices.state, State::Consent { .. }) {
                s.prices.state = State::Consent { code: Box::default() };
            }
            match &mut s.prices.state {
                State::Consent { code } => code,
                // Unreachable: set just above.
                _ => &mut s.expenses.category_form.name,
            }
        });
    FormDialog::new("prices/consent", "Refresh prices from the internet?")
        .open(true)
        .width(480.0)
        .description(format!("Until now nothing in \u{201c}{}\u{201d} has left this Mac. Refreshing prices is the one exception, and only when you press the button.", s.book_name()))
        .field(col().w_full().gap(8.0).children(sent))
        .field(para("Never sent: how much of anything you hold, any amount or balance, account names, or anything else in the book. As with any website, each service sees this Mac's internet address.".into()))
        .field(para("These services are free and not guaranteed: a price can be wrong, and they can refuse or stop working. Prices show when they were quoted, and a refresh can be undone.".into()))
        .field(field)
        .cancel_label("Not now")
        .submit("Refresh prices", |s: &mut App, _: &mut Tx| s.confirm_price_consent())
        .on_cancel(|s: &mut App, _: &mut Tx| s.prices.state = State::Idle)
        .build(k, layer);
}
