//! Holdings: what an account is made of. A holding is a ticker and a number of shares, or,
//! without a ticker, a name and an amount. Holdings are the account's current make-up, not
//! part of each snapshot: a snapshot keeps recording one balance per account.
//!
//! The account's balance stays the truth. Whatever the holdings don't account for is
//! **Unallocated**, worked out, never typed, and never shown negative: holdings that come to
//! more than the balance leave the account *over-allocated* by the difference until its
//! balance or its holdings are corrected (`Data::set_balance_to_holdings` records the
//! holdings' total as today's balance).

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::prices::Price;
use super::{AccountId, Data, Date, HoldingId, MASK, Money, MoneyFmt};

/// Preserve the original decimal token through display and comparisons. A
/// manually entered statement only supplies the total and quantity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UnitPrice<'a> {
    Quoted(&'a Price),
    Statement(f64),
}

impl UnitPrice<'_> {
    pub fn words(self, fmt: MoneyFmt<'_>) -> String {
        match self {
            Self::Quoted(price) => price.words(fmt),
            Self::Statement(price) => Holding::price_words(price, fmt),
        }
    }

    pub fn positive(self) -> bool {
        match self {
            Self::Quoted(price) => !price.is_zero(),
            Self::Statement(price) => price.is_finite() && price > 0.0,
        }
    }

    pub fn to_eight_places(self) -> u128 {
        match self {
            Self::Quoted(price) => price.to_eight_places(),
            Self::Statement(price) => (price * 1e8).round() as u128,
        }
    }
}

/// A number of shares (or coins, or ounces): fixed point with eight decimal places, so
/// fractional shares and satoshis are exact. Saved as a decimal string (`"12.5"`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Quantity(i64);

const SCALE: i64 = 100_000_000;
/// The most that may be typed: ten billion. With eight decimals an `i64` holds a little over
/// ninety-two billion, so this leaves room and nothing typed can overflow.
const MAX_WHOLE: i64 = 10_000_000_000;

impl Quantity {
    pub const ZERO: Quantity = Quantity(0);

    pub fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub fn to_f64(self) -> f64 {
        self.0 as f64 / SCALE as f64
    }

    /// Parses what people type: `62`, `12.5`, `1,250.75`, `0.00042`. Not negative, at most
    /// eight decimal places, at most ten billion.
    pub fn parse(text: &str) -> Result<Quantity, String> {
        const TOO_MANY: &str = "That's too many: at most 10,000,000,000.";
        match Quantity::read(text)? {
            q if q.0 > MAX_WHOLE * SCALE => Err(TOO_MANY.to_owned()),
            q => Ok(q),
        }
    }

    /// [`Quantity::parse`] without the typing limit: anything that fits (what a file may
    /// hold). Checked throughout: a number too large is an error, never a wrapped value.
    fn read(text: &str) -> Result<Quantity, String> {
        const TOO_MANY: &str = "That's too many: at most 10,000,000,000.";
        let t = text.trim();
        if t.is_empty() {
            return Err("Enter how many.".to_owned());
        }
        let (whole, frac) = t.split_once('.').unwrap_or((t, ""));
        // A comma is only ever a thousands separator, in its place (`1,250`): `0,05` is not
        // five, and `1,5` is not fifteen.
        let whole = match super::money::whole_digits(whole) {
            Ok(digits) => digits,
            Err(super::ParseMoneyError::BadGrouping) => return Err("Use a point for decimals, like 0.05. Commas only separate thousands (1,250).".to_owned()),
            Err(_) => return Err("Enter a number, like 62 or 12.5.".to_owned()),
        };
        if frac.contains(',') {
            return Err("Use a point for decimals, like 0.05. Commas only separate thousands (1,250).".to_owned());
        }
        let whole = whole.as_str();
        let digits = |p: &str| p.chars().all(|c| c.is_ascii_digit());
        if (whole.is_empty() && frac.is_empty()) || !digits(whole) || !digits(frac) {
            return Err("Enter a number, like 62 or 12.5.".to_owned());
        }
        if frac.len() > 8 {
            return Err("Use at most eight decimal places.".to_owned());
        }
        let whole: i64 = if whole.is_empty() { 0 } else { whole.parse().map_err(|_| TOO_MANY.to_owned())? };
        let frac: i64 = if frac.is_empty() { 0 } else { format!("{frac:0<8}").parse().map_err(|_| "Enter a number, like 62 or 12.5.".to_owned())? };
        whole.checked_mul(SCALE).and_then(|w| w.checked_add(frac)).map(Quantity).ok_or_else(|| TOO_MANY.to_owned())
    }

    /// For display: grouped (`1,250.75`), or [`MASK`] when hidden.
    pub fn format(self, fmt: MoneyFmt<'_>) -> String { if fmt.is_hidden() { MASK.to_owned() } else { self.to_string() } }

    /// For a field: plain digits, trailing zeros dropped (`62`, `12.5`), so it parses back.
    pub fn plain(self) -> String {
        let (whole, frac) = (self.0 / SCALE, self.0 % SCALE);
        if frac == 0 {
            return whole.to_string();
        }
        format!("{whole}.{}", format!("{frac:08}").trim_end_matches('0'))
    }
}

/// For reading: thousands grouped (`1,250.75`).
impl fmt::Display for Quantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let plain = self.plain();
        let (whole, frac) = plain.split_once('.').unwrap_or((&plain, ""));
        let grouped = super::group_thousands(whole.parse().unwrap_or(0));
        if frac.is_empty() { write!(f, "{grouped}") } else { write!(f, "{grouped}.{frac}") }
    }
}

impl Serialize for Quantity {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.plain())
    }
}

impl<'de> Deserialize<'de> for Quantity {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Quantity, D::Error> {
        let text = String::deserialize(d)?;
        Quantity::read(&text).map_err(serde::de::Error::custom)
    }
}

/// A precious metal held physically, priced from its front-month futures contract at Yahoo
/// (per troy ounce): close to, but not, the spot price.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metal {
    Gold,
    Silver,
    Platinum,
    Palladium,
}

impl Metal {
    pub const ALL: [Metal; 4] = [Metal::Gold, Metal::Silver, Metal::Platinum, Metal::Palladium];

    pub fn label(self) -> &'static str {
        match self {
            Metal::Gold => "Gold",
            Metal::Silver => "Silver",
            Metal::Platinum => "Platinum",
            Metal::Palladium => "Palladium",
        }
    }

    /// The futures symbol its price comes from.
    pub fn symbol(self) -> &'static str {
        match self {
            Metal::Gold => "GC=F",
            Metal::Silver => "SI=F",
            Metal::Platinum => "PL=F",
            Metal::Palladium => "PA=F",
        }
    }
}

/// What a weight of metal is measured in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeightUnit {
    #[default]
    TroyOunce,
    Gram,
}

/// Grams in a troy ounce.
pub const GRAMS_PER_TROY_OUNCE: f64 = 31.103_476_8;

impl WeightUnit {
    pub fn is_troy_ounce(&self) -> bool {
        *self == WeightUnit::TroyOunce
    }

    /// `oz t`, `g`.
    pub fn short(self) -> &'static str {
        match self {
            WeightUnit::TroyOunce => "oz t",
            WeightUnit::Gram => "g",
        }
    }

    /// A weight in this unit as troy ounces (what the price is per).
    pub fn troy_ounces(self, weight: f64) -> f64 {
        match self {
            WeightUnit::TroyOunce => weight,
            WeightUnit::Gram => weight / GRAMS_PER_TROY_OUNCE,
        }
    }
}

/// What kind of thing a holding is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A stock or fund: a ticker and shares.
    Ticker,
    /// A coin: a CoinGecko id and how many.
    Coin,
    /// Physical metal: which, and its weight.
    Metal(Metal),
    /// A name and an amount.
    Other,
}

/// One thing an account holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Holding {
    pub id: HoldingId,
    pub account: AccountId,
    /// What it is called. For a holding with a ticker this is optional (the fund's name).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The ticker as Yahoo Finance writes it (`VTI`, `BRK-B`); empty for a holding that is
    /// only a name and an amount.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ticker: String,
    /// A coin's CoinGecko id (`bitcoin`), from the bundled list (`model::coins`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub coin: String,
    /// Physical metal, with the unit its weight (`quantity`) is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metal: Option<Metal>,
    #[serde(default, skip_serializing_if = "WeightUnit::is_troy_ounce")]
    pub unit: WeightUnit,
    /// Shares, coins or weight held; zero for a holding that is only a name and an amount.
    #[serde(default, skip_serializing_if = "Quantity::is_zero_ref")]
    pub quantity: Quantity,
    /// What it is worth: as typed, or (after a price refresh) the quantity times the price.
    pub value: Money,
    /// The last price fetched for it (`model::prices`), with when it was quoted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<super::prices::Quote>,
    /// The total cost of the whole position still held (B4), when entered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<Money>,
}

impl Quantity {
    fn is_zero_ref(&self) -> bool {
        self.is_zero()
    }
}

impl Holding {
    pub fn has_ticker(&self) -> bool {
        !self.ticker.is_empty()
    }

    pub fn kind(&self) -> Kind {
        match self.metal {
            Some(m) => Kind::Metal(m),
            None if !self.coin.is_empty() => Kind::Coin,
            None if self.has_ticker() => Kind::Ticker,
            None => Kind::Other,
        }
    }

    /// Whether a refresh can price it (anything but a plain name and amount).
    pub fn is_priced(&self) -> bool {
        self.kind() != Kind::Other
    }

    /// The short name rows lead with: the ticker, the coin's symbol, the metal, else the name.
    pub fn label(&self) -> &str {
        match self.kind() {
            Kind::Ticker => &self.ticker,
            Kind::Coin => super::coins::coin(&self.coin).map_or(self.coin.as_str(), |(symbol, _)| symbol),
            Kind::Metal(m) => m.label(),
            Kind::Other => &self.name,
        }
    }

    /// What a price multiplies: shares, coins, or troy ounces (grams converted).
    pub fn priced_quantity(&self) -> f64 {
        match self.metal {
            Some(_) => self.unit.troy_ounces(self.quantity.to_f64()),
            None => self.quantity.to_f64(),
        }
    }

    /// Work from the stored quantity and quote, including the conversion from grams. Use
    /// the same test on reopening to decide whether the quote still explains the value.
    pub fn quoted_value(&self, price: &Price) -> Money {
        price.value(self.quantity.0 as u64, self.metal.is_some() && self.unit == WeightUnit::Gram)
    }

    /// The fetched price while it still gives the stored value. Dividing a rounded value
    /// back by the quantity can misstate it (half a share at 2.01 reads 2.02 from 1.01).
    pub fn applied_quote(&self, currency: &str) -> Option<&Price> {
        let q = self.quote.as_ref()?;
        (q.currency == currency && self.quoted_value(&q.price) == self.value).then_some(&q.price)
    }

    /// A fetched unit price is still known when a tiny holding rounds to zero cents.
    /// Otherwise work the price out from the value, when both it and the quantity are known.
    pub fn price(&self, currency: &str) -> Option<UnitPrice<'_>> {
        if self.quantity.is_zero() {
            return None;
        }
        self.applied_quote(currency).map(UnitPrice::Quoted)
            .or_else(|| (!self.value.is_zero()).then(|| UnitPrice::Statement(self.value.to_units_f64() / self.priced_quantity())))
    }

    /// A price for reading: `$291.40`, and for one under a unit as many decimals as show four
    /// figures of it, up to eight (`$0.0149`, `$0.00001234`, a coin's), where rounding to the
    /// cent would read `$0.01` or `$0.00`.
    pub fn price_words(price: f64, fmt: MoneyFmt<'_>) -> String {
        if fmt.is_hidden() { return MASK.to_owned(); }
        let symbol = fmt.currency_symbol();
        if price <= 0.0 || price >= 1.0 { return Money::from_units_f64(price).format(fmt); }
        let places = ((-price.log10()).ceil() as usize + 3).clamp(2, 8);
        let digits = format!("{price:.places$}");
        if digits.trim_matches(['0', '.']).is_empty() { return format!("under {symbol}0.00000001"); }
        // Trailing zeros go, but never the cents: `0.5` is `$0.50`.
        let (whole, frac) = digits.split_once('.').unwrap_or((&digits, ""));
        let frac = frac.trim_end_matches('0');
        format!("{symbol}{whole}.{frac:0<2}")
    }

    /// How much is held, for reading: `62`, `0.05`, `5 oz t`, `250 g`.
    pub fn quantity_words(&self, fmt: MoneyFmt<'_>) -> String {
        if fmt.is_hidden() { return MASK.to_owned(); }
        match self.metal {
            Some(_) => format!("{} {}", self.quantity, self.unit.short()),
            None => self.quantity.to_string(),
        }
    }
}

/// What the holding form produces.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HoldingInput {
    pub name: String,
    pub ticker: String,
    pub quantity: Quantity,
    pub value: Money,
    pub coin: String,
    pub metal: Option<Metal>,
    pub unit: WeightUnit,
    /// The total cost of the position (B4), when entered.
    pub cost: Option<Money>,
}

/// A ticker as stored: trimmed and upper-cased. `Err` says why it can't be one.
pub fn parse_ticker(text: &str) -> Result<String, String> {
    let t = text.trim().to_uppercase();
    if t.is_empty() {
        return Err("Enter a ticker, like VTI.".to_owned());
    }
    if t.chars().count() > 15 || !t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '=' | '^')) {
        return Err("A ticker is letters and digits, as Yahoo Finance writes it: VTI, BRK-B.".to_owned());
    }
    Ok(t)
}

/// How an account's balance divides between its holdings and the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allocation {
    /// The account's latest recorded balance (zero with none).
    pub balance: Money,
    /// The holdings' values added up.
    pub allocated: Money,
    /// The balance less the holdings; never negative.
    pub unallocated: Money,
    /// By how much the holdings exceed the balance; zero when they don't.
    pub over: Money,
    pub holdings: usize,
}

impl Allocation {
    /// What shares are measured against: the balance, or the holdings' total when that is
    /// more (so the parts of the bar never add up to over 100%).
    pub fn whole(&self) -> Money {
        self.balance.max(self.allocated)
    }

    /// `part` as a fraction of [`Allocation::whole`] (zero when there is nothing).
    pub fn share(&self, part: Money) -> f64 {
        let whole = self.whole().to_units_f64();
        if whole > 0.0 { (part.to_units_f64() / whole).clamp(0.0, 1.0) } else { 0.0 }
    }

    pub fn is_over(&self) -> bool {
        self.over.is_positive()
    }
}

impl Data {
    pub fn holding(&self, id: HoldingId) -> Option<&Holding> {
        self.holdings.iter().find(|h| h.id == id)
    }

    /// The account's holdings, in the order they were added. None for an account that is now
    /// a debt: what it held when it was an asset stays in the file (and is back if it is made
    /// an asset again) but counts in no figure, its page, an allocation, a refresh or
    /// Retirement. (Holdings across accounts and a refresh skip debts on their own.)
    pub fn holdings_of(&self, account: AccountId) -> impl Iterator<Item = &Holding> {
        let asset = self.account(account).is_some_and(|a| !a.is_liability());
        self.holdings.iter().filter(move |h| asset && h.account == account)
    }

    /// How the account's latest balance divides between its holdings and the rest.
    pub fn allocation(&self, account: AccountId) -> Allocation {
        let balance = self.latest_balance(account).unwrap_or_default();
        self.allocation_with(account, balance, Money::ZERO)
    }

    /// [`Data::allocation`] against `balance`, with `extra` more allocated: what a form shows
    /// before the holding being typed is added.
    pub fn allocation_with(&self, account: AccountId, balance: Money, extra: Money) -> Allocation {
        let allocated: Money = self.holdings_of(account).map(|h| h.value).sum::<Money>() + extra;
        let rest = balance - allocated;
        Allocation {
            balance,
            allocated,
            unallocated: rest.max(Money::ZERO),
            over: (allocated - balance).max(Money::ZERO),
            holdings: self.holdings_of(account).count(),
        }
    }

    /// Adds a holding to `account`. Returns its id.
    pub fn add_holding(&mut self, account: AccountId, input: HoldingInput) -> HoldingId {
        let id = HoldingId(self.new_id());
        let HoldingInput { name, ticker, quantity, value, coin, metal, unit, cost } = input;
        self.holdings.push(Holding { id, account, name: name.trim().to_owned(), ticker, coin, metal, unit, quantity, value, quote: None, cost });
        id
    }

    /// Replaces a holding's fields. False when there is no such holding.
    pub fn update_holding(&mut self, id: HoldingId, input: HoldingInput) -> bool {
        let Some(h) = self.holdings.iter_mut().find(|h| h.id == id) else { return false };
        h.name = input.name.trim().to_owned();
        if h.ticker != input.ticker || h.coin != input.coin || h.metal != input.metal {
            // Another ticker, coin or metal: the old one's price isn't this one's.
            h.quote = None;
        }
        h.ticker = input.ticker;
        h.coin = input.coin;
        h.metal = input.metal;
        h.unit = input.unit;
        h.quantity = input.quantity;
        h.value = input.value;
        h.cost = input.cost;
        true
    }

    /// Removes a holding (its value goes back to Unallocated). False when there is none.
    pub fn delete_holding(&mut self, id: HoldingId) -> bool {
        let before = self.holdings.len();
        self.holdings.retain(|h| h.id != id);
        self.holdings.len() != before
    }

    /// Records the holdings' total as the account's balance on `today`: the one-button answer
    /// to an over-allocated account whose balance is out of date. Nothing happens for an
    /// account without holdings.
    pub fn set_balance_to_holdings(&mut self, account: AccountId, today: Date) -> bool {
        let a = self.allocation(account);
        if a.holdings == 0 {
            return false;
        }
        self.record_balance(today, account, a.allocated);
        true
    }

    /// The account's balance in every snapshot that records it, oldest first.
    pub fn balance_history(&self, account: AccountId) -> Vec<(Date, Money)> {
        self.snapshots.iter().filter_map(|s| s.balance(account).map(|b| (s.date, b))).collect()
    }
}

#[cfg(test)]
#[path = "holdings_tests.rs"]
mod tests;
