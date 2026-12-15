//! Where prices come from: the app's only network access. [`Source`] is the seam: [`Online`]
//! is the real one (asked only when "Refresh prices" is pressed, off the UI thread), `Canned`
//! answers from a list for tests. Scenes, snaps and tests never have the real one: only
//! `main` gives the app an [`Online`].
//!
//! Two services, and exactly what each is sent:
//!
//! - **Yahoo Finance's chart endpoint**, one request per ticker
//!   (`https://query1.finance.yahoo.com/v8/finance/chart/<symbol>`): the ticker symbols of
//!   stocks and funds, and the futures symbols of metals (`GC=F`, `SI=F`, `PL=F`, `PA=F`).
//!   `query1` and `query2` are the same service; when the first refuses (HTTP 429) the second
//!   is asked, and used for the rest of that refresh.
//! - **CoinGecko's simple price**, one request for every coin
//!   (`https://api.coingecko.com/api/v3/simple/price?ids=…&vs_currencies=…`): the coins' ids
//!   and the book's currency code. Coins therefore succeed or fail together.
//!
//! Both are free and can change, refuse or go away. Every way they can fail is an answer
//! here, never a panic. The shapes they answer with are in `fixtures/` (real answers, captured
//! on 2026-12-11 and trimmed), which the tests read.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Deserialize;
use serde_json::value::RawValue;

use crate::model::prices::{Answer, Ask, Price, Quote, QuoteError};

/// Something that can price a list of symbols and coins. `currency` is the book's code (what
/// coins are priced in); `stop` is checked between requests.
pub trait Source: Send + Sync {
    fn fetch(&self, asks: &[Ask], currency: &str, stop: &AtomicBool) -> Vec<Answer>;
}

/// Answers from a list; anything not in it is unknown. For tests.
#[cfg(test)]
#[derive(Clone, Default)]
pub struct Canned(pub Vec<Answer>);

#[cfg(test)]
impl Source for Canned {
    fn fetch(&self, asks: &[Ask], _: &str, stop: &AtomicBool) -> Vec<Answer> {
        asks.iter()
            .map(|ask| {
                let result = if stop.load(Ordering::Relaxed) {
                    Err(QuoteError::Stopped)
                } else {
                    self.0.iter().find(|(a, _)| a == ask).map_or(Err(QuoteError::Unknown), |(_, r)| r.clone())
                };
                (ask.clone(), result)
            })
            .collect()
    }
}

/// The two hosts of Yahoo Finance's chart endpoint, in the order they are asked.
pub const YAHOO_HOSTS: [&str; 2] = ["query1.finance.yahoo.com", "query2.finance.yahoo.com"];
/// CoinGecko's host.
pub const COINGECKO_HOST: &str = "api.coingecko.com";

/// Yahoo refuses clients that don't say they are a browser.
const USER_AGENT: &str = "Mozilla/5.0";

/// `GC=F` → `GC%3DF`: a symbol as one path segment (or one query value).
pub fn path_segment(symbol: &str) -> String {
    symbol.bytes().map(|b| if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_') { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Reads one Yahoo chart response: the latest price, its currency and when it was quoted.
/// Yahoo's "no such symbol" (which arrives with HTTP 404) is [`QuoteError::Unknown`].
pub fn parse_yahoo(body: &str) -> Result<Quote, QuoteError> {
    #[derive(Deserialize)]
    struct Response { chart: Chart }
    #[derive(Deserialize)]
    struct Chart { error: Option<serde::de::IgnoredAny>, result: Option<Vec<Entry>> }
    #[derive(Deserialize)]
    struct Entry { meta: Meta }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Meta {
        regular_market_price: Price,
        currency: String,
        regular_market_time: Option<i64>,
    }

    let Response { chart } = serde_json::from_str(body).map_err(|_| QuoteError::Unreadable)?;
    if chart.error.is_some() {
        return Err(QuoteError::Unknown);
    }
    let meta = chart.result.and_then(|r| r.into_iter().next()).ok_or(QuoteError::Unreadable)?.meta;
    Ok(Quote { price: meta.regular_market_price, currency: meta.currency, at: meta.regular_market_time.unwrap_or_default() })
}

/// Reads CoinGecko's simple-price answer for `ids` in `currency`: a coin it leaves out is
/// unknown; one without a price in that currency is unreadable. Read each separately so
/// that a malformed price cannot spoil the rest of the batch.
pub fn parse_coingecko(body: &str, ids: &[String], currency: &str) -> Vec<(String, Result<Quote, QuoteError>)> {
    let coins = serde_json::from_str::<BTreeMap<String, &RawValue>>(body);
    let key = currency.to_lowercase();
    let read = |id: &str| {
        let coin = coins.as_ref().map_err(|_| QuoteError::Unreadable)?.get(id).ok_or(QuoteError::Unknown)?;
        let fields: BTreeMap<String, &RawValue> = serde_json::from_str(coin.get()).map_err(|_| QuoteError::Unreadable)?;
        let raw = fields.get(&key).ok_or(QuoteError::Unreadable)?;
        let price = serde_json::from_str(raw.get()).map_err(|_| QuoteError::Unreadable)?;
        let at = fields.get("last_updated_at").and_then(|v| v.get().parse().ok()).unwrap_or_default();
        Ok(Quote { price, currency: currency.to_uppercase(), at })
    };
    ids.iter().map(|id| (id.clone(), read(id))).collect()
}

/// What one HTTP answer means for a Yahoo symbol. `status` is the HTTP status, `body` what
/// came with it (an error status still has a body: Yahoo's 404 carries its JSON error).
pub fn read_yahoo(status: u16, body: &str) -> Result<Quote, QuoteError> {
    match status {
        200..=299 => parse_yahoo(body),
        429 => Err(QuoteError::RateLimited),
        // An unknown ticker: HTTP 404 with `chart.error` inside. Anything else on a 404 is
        // still "not found".
        404 => match parse_yahoo(body) {
            Ok(quote) => Ok(quote),
            Err(_) => Err(QuoteError::Unknown),
        },
        _ => Err(QuoteError::Unreadable),
    }
}

/// The real source: Yahoo Finance for tickers, CoinGecko for coins.
pub struct Online;

/// One GET: the status and the body, whatever the status (ureq reports 4xx and 5xx as an
/// error value whose response still has to be read), or `None` when nothing answered.
fn get(agent: &ureq::Agent, url: &str) -> Option<(u16, String)> {
    let response = match agent.get(url).set("User-Agent", USER_AGENT).set("Accept", "application/json").call() {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(ureq::Error::Transport(_)) => return None,
    };
    let status = response.status();
    Some((status, response.into_string().unwrap_or_default()))
}

/// Asks Yahoo for one symbol at `hosts[*host]` through `get` (one request: the status and
/// body, or `None` when nothing answered), moving on to the next host (for the rest of the
/// refresh) when this one refuses. Not when `stop` was set meanwhile: a refresh that was
/// stopped, or whose consent was withdrawn, makes no further request.
pub fn ask_yahoo(mut get: impl FnMut(&str) -> Option<(u16, String)>, symbol: &str, host: &mut usize, stop: &AtomicBool) -> Result<Quote, QuoteError> {
    loop {
        let url = format!("https://{}/v8/finance/chart/{}?range=1d&interval=1d", YAHOO_HOSTS[*host], path_segment(symbol));
        let answer = match get(&url) {
            Some((status, body)) => read_yahoo(status, &body),
            None => Err(QuoteError::Offline),
        };
        if answer == Err(QuoteError::RateLimited) && *host + 1 < YAHOO_HOSTS.len() && !stop.load(Ordering::Relaxed) {
            *host += 1;
            continue;
        }
        return answer;
    }
}

impl Online {

    fn coins(agent: &ureq::Agent, ids: &[String], currency: &str) -> Vec<(String, Result<Quote, QuoteError>)> {
        let all = |e: QuoteError| ids.iter().map(|id| (id.clone(), Err(e.clone()))).collect();
        let list: Vec<String> = ids.iter().map(|id| path_segment(id)).collect();
        let url = format!("https://{COINGECKO_HOST}/api/v3/simple/price?ids={}&vs_currencies={}&include_last_updated_at=true", list.join(","), path_segment(&currency.to_lowercase()));
        match get(agent, &url) {
            None => all(QuoteError::Offline),
            Some((200..=299, body)) => parse_coingecko(&body, ids, currency),
            Some((429, _)) => all(QuoteError::RateLimited),
            Some(_) => all(QuoteError::Unreadable),
        }
    }
}

impl Source for Online {
    fn fetch(&self, asks: &[Ask], currency: &str, stop: &AtomicBool) -> Vec<Answer> {
        let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(8)).timeout(Duration::from_secs(15)).build();
        let stopped = || stop.load(Ordering::Relaxed);
        // Every coin in one request.
        let ids: Vec<String> = asks.iter().filter(|a| a.is_coin()).map(|a| a.symbol().to_owned()).collect();
        let coins = if ids.is_empty() {
            Vec::new()
        } else if stopped() {
            ids.iter().map(|id| (id.clone(), Err(QuoteError::Stopped))).collect()
        } else {
            Online::coins(&agent, &ids, currency)
        };
        // Tickers one at a time. Once both hosts refuse, or two requests in a row get no
        // answer, the rest aren't tried: they would only fail the same way, slowly.
        let mut give_up: Option<QuoteError> = None;
        let (mut silent, mut host) = (0, 0);
        asks.iter()
            .map(|ask| {
                let result = match ask {
                    Ask::Coin(id) => coins.iter().find(|(c, _)| c == id).map_or(Err(QuoteError::Unknown), |(_, r)| r.clone()),
                    Ask::Ticker(_) if stopped() => Err(QuoteError::Stopped),
                    Ask::Ticker(_) if give_up.is_some() => Err(give_up.clone().unwrap_or(QuoteError::Offline)),
                    Ask::Ticker(symbol) => {
                        let r = ask_yahoo(|url| get(&agent, url), symbol, &mut host, stop);
                        match &r {
                            Err(QuoteError::RateLimited) => give_up = Some(QuoteError::RateLimited),
                            Err(QuoteError::Offline) => {
                                silent += 1;
                                if silent >= 2 {
                                    give_up = Some(QuoteError::Offline);
                                }
                            }
                            _ => silent = 0,
                        }
                        r
                    }
                };
                (ask.clone(), result)
            })
            .collect()
    }
}
