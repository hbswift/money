//! Where prices come from: the app's only network access. [`Source`] is the seam: [`Yahoo`] is
//! the real one (asked only when "Refresh prices" is pressed, off the UI thread, sending the
//! ticker symbols and nothing else), [`Canned`] answers from a list for tests. Scenes, snaps
//! and tests never have the real one: only `main` gives the app a [`Yahoo`].
//!
//! Yahoo's chart endpoint (`https://query1.finance.yahoo.com/v8/finance/chart/<symbol>`) is
//! unofficial: it can change, refuse (HTTP 429) or go away. Every way it can fail is an answer
//! here, never a panic. The response shape is in [`parse_yahoo`]'s tests.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::model::prices::{Answer, Ask, Quote, QuoteError};

/// Something that can price a list of symbols. `stop` is checked between requests.
pub trait Source: Send + Sync {
    fn fetch(&self, asks: &[Ask], stop: &AtomicBool) -> Vec<Answer>;
}

/// Answers from a list; a symbol not in it is unknown. For tests.
#[cfg(test)]
#[derive(Clone, Default)]
pub struct Canned(pub Vec<Answer>);

#[cfg(test)]
impl Source for Canned {
    fn fetch(&self, asks: &[Ask], stop: &AtomicBool) -> Vec<Answer> {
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

/// Yahoo Finance's chart endpoint.
pub struct Yahoo;

/// Who is asked, for the consent dialog and Settings.
pub const YAHOO_HOST: &str = "query1.finance.yahoo.com";

/// Yahoo answers 429 to clients that don't look like a browser.
const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15";

/// `GC=F` → `GC%3DF`: a symbol as one path segment.
pub fn path_segment(symbol: &str) -> String {
    symbol.bytes().map(|b| if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_') { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Reads one chart response: the latest price, its currency and when it was quoted.
pub fn parse_yahoo(body: &str) -> Result<Quote, QuoteError> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|_| QuoteError::Unreadable)?;
    let chart = v.get("chart").ok_or(QuoteError::Unreadable)?;
    if chart.get("error").is_some_and(|e| !e.is_null()) {
        return Err(QuoteError::Unknown);
    }
    let meta = chart.get("result").and_then(|r| r.get(0)).and_then(|r| r.get("meta")).ok_or(QuoteError::Unreadable)?;
    let price = meta.get("regularMarketPrice").and_then(serde_json::Value::as_f64).filter(|p| p.is_finite() && *p >= 0.0).ok_or(QuoteError::Unreadable)?;
    let currency = meta.get("currency").and_then(serde_json::Value::as_str).ok_or(QuoteError::Unreadable)?.to_owned();
    let at = meta.get("regularMarketTime").and_then(serde_json::Value::as_i64).unwrap_or(0);
    Ok(Quote { price, currency, at })
}

impl Yahoo {
    fn one(agent: &ureq::Agent, symbol: &str) -> Result<Quote, QuoteError> {
        let url = format!("https://{YAHOO_HOST}/v8/finance/chart/{}?range=1d&interval=1d", path_segment(symbol));
        match agent.get(&url).set("User-Agent", USER_AGENT).set("Accept", "application/json").call() {
            Ok(response) => {
                let body = response.into_string().map_err(|_| QuoteError::Unreadable)?;
                parse_yahoo(&body)
            }
            Err(ureq::Error::Status(429, _)) => Err(QuoteError::RateLimited),
            Err(ureq::Error::Status(404, response)) => {
                // Yahoo's "no such symbol" is a 404 with its usual JSON error inside.
                match response.into_string().map(|b| parse_yahoo(&b)) {
                    Ok(Err(QuoteError::Unknown)) | Err(_) => Err(QuoteError::Unknown),
                    Ok(other) => other,
                }
            }
            Err(ureq::Error::Status(..)) => Err(QuoteError::Unreadable),
            Err(ureq::Error::Transport(_)) => Err(QuoteError::Offline),
        }
    }
}

impl Source for Yahoo {
    fn fetch(&self, asks: &[Ask], stop: &AtomicBool) -> Vec<Answer> {
        let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(8)).timeout(Duration::from_secs(15)).build();
        let mut out = Vec::with_capacity(asks.len());
        // Once the service refuses, or two requests in a row get no answer, the rest aren't
        // tried: they would only fail the same way, slowly.
        let mut give_up: Option<QuoteError> = None;
        let mut silent = 0;
        for ask in asks {
            let result = if stop.load(Ordering::Relaxed) {
                Err(QuoteError::Stopped)
            } else if let Some(e) = &give_up {
                Err(e.clone())
            } else {
                let Ask::Ticker(symbol) = ask;
                let r = Yahoo::one(&agent, symbol);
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
            };
            out.push((ask.clone(), result));
        }
        out
    }
}
