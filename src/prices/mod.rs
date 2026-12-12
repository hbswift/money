//! "Refresh prices": the button, the consent, the banner that says what happened, and undo.
//! This is the app's only network access: only on the button, never in the background,
//! sending the ticker symbols and coin ids of the book's holdings and nothing else. What a
//! fetched price does to the book is `model::prices`; where it comes from is `source.rs`.
//!
//! States: asking for consent (once per book for each service, naming what it would be
//! sent, before anything goes to it; and, for a file that doesn't say its currency, which of
//! `model::currency`'s list it is: the same list as Settings, never free text),
//! refreshing (can be stopped), done (what changed, with Undo while nothing has been edited
//! since), and the failures: offline, refused for now, some symbols not found. The button
//! rests for a minute after a refresh.
//!
//! Keys: `prices/refresh` (the button), `prices/banner` (`/stop`, `/undo`, `/dismiss`),
//! `prices/consent` (the currency list, when it is asked: `prices/consent/currency`, its
//! trigger `prices/consent/currency-trigger`, a row `prices/consent/currency-option-{CODE}`).

pub mod source;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod more_tests;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Field, Kit, Select, SelectAppearance, SelectOption, SelectState};

pub use source::Source;

use crate::app::App;
use crate::books::lock::clock_words;
use crate::model::currency::{CURRENCIES, Currency};
use crate::model::prices::{Answer, Ask, QuoteError, Report, Service, Undo};
use crate::ui::{FormDialog, buttons, icons};

/// How long the button rests after a refresh, in seconds.
pub const REST: u64 = 60;

/// What the refresh is doing.
#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    /// Before a service is first asked in this book: what is sent and to whom (`services`:
    /// the ones not agreed to yet). A book whose file doesn't say its currency is asked for
    /// it too, from the list (`currency`: the one chosen so far; `missing`: Refresh prices
    /// was pressed with none chosen); with no service to agree to, that is all it asks.
    Consent { currency: Option<&'static Currency>, menu: SelectState, missing: bool, services: Vec<Service> },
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
    /// The button: asks first when the refresh would contact a service this book hasn't
    /// agreed to (or the book's currency isn't known), then refreshes.
    pub fn refresh_prices(&mut self) {
        if self.prices.running() || self.is_locked() || self.data.price_asks().is_empty() || self.vault_now() < self.prices.rest_until {
            return;
        }
        let services = self.data.services_to_ask();
        // The currency is asked for whenever the book doesn't say it: the list starts on
        // what its symbol suggests, when that settles it; never acted on unseen.
        if !services.is_empty() || !self.data.has_currency_code() {
            let currency = Currency::for_symbol(self.data.symbol());
            self.prices.state = State::Consent { currency, menu: SelectState::default(), missing: false, services };
            return;
        }
        self.start_refresh();
    }

    /// "Refresh prices" in the consent dialog: remembers the consent to the services it named
    /// (and, for a book that didn't say, the currency chosen), then refreshes.
    pub fn confirm_price_consent(&mut self) {
        let State::Consent { currency, services, missing, .. } = &mut self.prices.state else { return };
        // A book that has its currency keeps it: the dialog didn't ask.
        let chosen = match (self.data.currency(), *currency) {
            (Some(_), _) => None,
            (None, Some(picked)) => Some(picked),
            (None, None) => {
                *missing = true;
                return;
            }
        };
        let services = std::mem::take(services);
        self.edit(|d| {
            d.agree_to(&services);
            if let Some(currency) = chosen {
                d.set_currency(currency);
            }
        });
        self.start_refresh();
    }

    /// The consent's currency list: the row chosen.
    pub fn choose_consent_currency(&mut self, code: &str) {
        if let State::Consent { currency, missing, .. } = &mut self.prices.state
            && let Some(picked) = Currency::by_code(code)
        {
            *currency = Some(picked);
            *missing = false;
        }
    }

    fn start_refresh(&mut self) {
        let asks = self.data.price_asks();
        // Never without the owner's word for every service it would reach, or without the
        // currency the prices are asked in: the button asks for both first.
        if !self.data.services_to_ask().is_empty() || !self.data.has_currency_code() {
            self.prices.state = State::Idle;
            return;
        }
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
        if spawned.is_ok() {
            self.prices.state = State::Running { stop, asked: n, currency };
        }
    }

    /// Settings' off switch: every service is asked about again, and a refresh under way
    /// stops (the request already out finishes; no other is made).
    pub fn withdraw_price_consent(&mut self) {
        self.stop_refresh();
        self.edit(|d| d.withdraw_price_consent());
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
        // Whatever was repriced can be put back, snapshot or no snapshot.
        self.prices.undo = (!report.priced.is_empty()).then_some(undo);
        self.prices.rest_until = self.vault_now() + REST;
        self.prices.state = State::Done(Box::new(report));
        // The headline and the table follow the newest snapshot again.
        self.networth.compare.from = None;
        self.networth.compare.to = None;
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
    let (glyph, ink, words, notes, actions): (&'static rune::Icon, rune::Color, String, Vec<String>, Vec<El>) = match &s.prices.state {
        State::Idle | State::Consent { .. } => return None,
        State::Running { asked, .. } => {
            let stop = small("Stop").on_press(|s: &mut App, _: &mut Tx| s.stop_refresh()).build(k).key("prices/banner/stop");
            (&icons::REFRESH, k.c.text_muted, format!("Asking for {asked} price{}\u{2026}", if *asked == 1 { "" } else { "s" }), Vec::new(), vec![stop])
        }
        State::Done(r) => {
            let (headline, notes, good) = summary(s, r);
            let mut actions = Vec::new();
            if s.can_undo_refresh() {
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

/// The consent: exactly what is sent, to whom, and what never is. It names the services this
/// book hasn't agreed to yet and what each would be sent. A book whose file doesn't say its
/// currency is asked for it from the list; with no service to agree to, that is all it asks.
pub fn consent_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let State::Consent { currency, menu, missing, services } = &s.prices.state else { return };
    let asks = s.data.price_asks();
    let of = |service: Service| -> Vec<String> { asks.iter().filter(|a: &&Ask| a.service() == service).map(|a| a.symbol().to_owned()).collect() };
    let para = |t: String| text(t).font(k.ty.ui).color(k.c.text_base).wrap();
    // Exactly what goes to whom, service by service: only the ones being agreed to now.
    let mut sent: Vec<El> = Vec::new();
    for service in services {
        let symbols = of(*service);
        let plural = if symbols.len() == 1 { "" } else { "s" };
        sent.push(match service {
            Service::Yahoo => para(format!(
                "Sent to Yahoo Finance ({}): {} symbol{plural}, and nothing else: {}.",
                source::YAHOO_HOSTS.join(" or "),
                symbols.len(),
                listed(&symbols)
            ))
            .key("prices/consent/sent"),
            Service::CoinGecko => para(format!(
                "Sent to CoinGecko ({}): {} coin id{plural} and this book's currency code, and nothing else: {}.",
                source::COINGECKO_HOST,
                symbols.len(),
                listed(&symbols)
            ))
            .key("prices/consent/sent-coins"),
        });
    }
    // Only for a book that doesn't say: the same list as Settings, so nothing outside it
    // can be entered here.
    let field = s.data.currency().is_none().then(|| {
        let options = CURRENCIES.iter().map(|x| SelectOption::new(x.code, x.label()));
        let pick = Select::options("prices/consent/currency", options)
            .appearance(SelectAppearance::Field)
            .fill()
            .label("This book's currency")
            .placeholder("Choose a currency")
            .invalid(*missing)
            .current(currency.map(|x| x.code))
            .open_state(menu, |s: &mut App| {
                if !matches!(s.prices.state, State::Consent { .. }) {
                    s.prices.state = State::Consent { currency: None, menu: SelectState::default(), missing: false, services: Vec::new() };
                }
                match &mut s.prices.state {
                    State::Consent { menu, .. } => menu,
                    // Unreachable: set just above.
                    _ => &mut s.settings.currency_menu,
                }
            })
            // As in Settings: the list opens on the row chosen so far, not at its top.
            .on_toggle_tx(|s: &mut App, tx: &mut Tx| {
                if let State::Consent { currency: Some(chosen), .. } = &s.prices.state {
                    tx.scroll_center_in_instant("prices/consent/currency-content", format!("prices/consent/currency-option-{}", chosen.code));
                }
            })
            .on_choose(|s: &mut App, code: &str, _: &mut Tx| s.choose_consent_currency(code))
            .build(k, layer)
            .key("prices/consent/currency-trigger");
        Field::new()
            .label("This book's currency")
            .control(pick)
            .suffix("Amounts in this book are then written with its symbol. A price in another currency is not converted: that holding keeps the value you typed.")
            .error_opt(missing.then_some("Choose this book's currency."))
            .build(k)
    });
    let book = s.book_name();
    let agreed: Vec<String> = Service::ALL.into_iter().filter(|x| s.data.agreed_to(*x)).map(|x| x.label().to_owned()).collect();
    let naming: Vec<String> = services.iter().map(|x| x.label().to_owned()).collect();
    let (title, about) = if services.is_empty() {
        (
            "What is this book's currency?",
            format!("Prices are asked for and compared in the currency of \u{201c}{book}\u{201d}, and its file doesn't say which that is. Nothing new is sent: the same services as before."),
        )
    } else if agreed.is_empty() {
        (
            "Refresh prices from the internet?",
            format!("Until now nothing in \u{201c}{book}\u{201d} has left this Mac. Refreshing prices is the one exception, and only when you press the button."),
        )
    } else {
        (
            "Refresh prices from another service?",
            format!("So far refreshing prices in \u{201c}{book}\u{201d} has asked only {}. The book now holds something priced by {}, which hasn't been asked before. Only when you press the button.", listed(&agreed), listed(&naming)),
        )
    };
    let mut d = FormDialog::new("prices/consent", title).open(true).width(480.0).description(about);
    if !services.is_empty() {
        d = d
            .field(col().w_full().gap(8.0).children(sent))
            .field(para("Never sent: how much of anything you hold, any amount or balance, account names, or anything else in the book. As with any website, each service sees this Mac's internet address.".into()))
            .field(para("These services are free and not guaranteed: a price can be wrong, and they can refuse or stop working. Prices show when they were quoted, and a refresh can be undone.".into()));
    }
    if let Some(field) = field {
        d = d.field(field);
    }
    d.cancel_label("Not now")
        .submit("Refresh prices", |s: &mut App, _: &mut Tx| s.confirm_price_consent())
        .on_cancel(|s: &mut App, _: &mut Tx| s.prices.state = State::Idle)
        .build(k, layer);
}
