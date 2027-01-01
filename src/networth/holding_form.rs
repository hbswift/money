//! The holding dialog (add and edit) and "Remove holding?".
//!
//! A holding is a stock or fund (a ticker and shares), a coin (picked from the bundled list,
//! which shows its CoinGecko id, and how many), physical metal (which, and its weight in troy
//! ounces or grams), or anything else (a name and an amount). The first three can be given a
//! value today as well, used until prices are refreshed. Under the fields the dialog says
//! what the account will have left unallocated, or by how much its holdings will exceed its
//! balance: that is allowed, not refused, because the usual cause is a balance out of date.
//! "Add another" (Command-Enter) saves and stays for the next, keeping the kind.
//!
//! Keys: `networth/holding` (`/submit`, `/secondary`, `/cancel`), `…/kind`, `…/ticker`,
//! `…/name`, `…/shares`, `…/value`, `…/after`, `…/remove`; `networth/remove-holding`.

use crate::instant::PickNow;
use crate::ui::edits::OffWhenLocked;
use rune::{El, Tx, col, row, text};
use rune_kit::{Field, Kit, SegmentedControl, Select, SelectAppearance, SelectOption, SelectState};

use crate::app::App;
use crate::model::coins::{COINS, picker_label};
use crate::model::holdings::{Holding, HoldingInput, Kind, Metal, Quantity, WeightUnit, parse_ticker};
use crate::model::{AccountId, HoldingId, Money};
use crate::ui::{AmountDraft, AmountField, ConfirmDialog, FormDialog, LabeledInput, TextDraft};

/// What the form is adding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FormKind {
    #[default]
    Ticker,
    Coin,
    Metal,
    Other,
}

impl FormKind {
    const ALL: [FormKind; 4] = [FormKind::Ticker, FormKind::Coin, FormKind::Metal, FormKind::Other];
}

/// The form's state while the dialog is open.
#[derive(Clone, Debug)]
pub struct HoldingForm {
    pub account: AccountId,
    /// The holding being edited; `None` when adding.
    pub editing: Option<HoldingId>,
    pub kind: FormKind,
    pub ticker: TextDraft,
    pub name: TextDraft,
    /// Shares, coins, or the metal's weight.
    pub shares: TextDraft,
    pub value: AmountDraft,
    /// The coin's CoinGecko id.
    pub coin: String,
    pub coin_menu: SelectState,
    pub metal: Metal,
    pub metal_menu: SelectState,
    pub unit: WeightUnit,
    /// Holdings added since the dialog opened ("Add another"), oldest first.
    pub added: Vec<HoldingId>,
    /// The total cost of the position (optional).
    pub cost: AmountDraft,
    /// The quantity when the form opened (a change asks to check the cost).
    pub opened_quantity: Option<Quantity>,
}

impl Default for HoldingForm {
    fn default() -> HoldingForm {
        HoldingForm {
            account: AccountId::default(),
            editing: None,
            kind: FormKind::Ticker,
            ticker: TextDraft::default(),
            name: TextDraft::default(),
            shares: TextDraft::number(""),
            value: AmountDraft::default(),
            coin: "bitcoin".to_owned(),
            coin_menu: SelectState::default(),
            metal: Metal::Gold,
            metal_menu: SelectState::default(),
            unit: WeightUnit::TroyOunce,
            added: Vec::new(),
            cost: AmountDraft::default(),
            opened_quantity: None,
        }
    }
}

impl HoldingForm {
    pub fn new(account: AccountId) -> HoldingForm {
        HoldingForm { account, ..HoldingForm::default() }
    }

    /// A new holding in `account`, starting on what the account most likely holds.
    pub fn for_account(a: &crate::model::Account) -> HoldingForm {
        let kind = if a.category == crate::model::AccountCategory::Crypto { FormKind::Coin } else { FormKind::Ticker };
        HoldingForm { kind, ..HoldingForm::new(a.id) }
    }

    pub fn edit(h: &Holding) -> HoldingForm {
        HoldingForm {
            account: h.account,
            editing: Some(h.id),
            kind: match h.kind() {
                Kind::Ticker => FormKind::Ticker,
                Kind::Coin => FormKind::Coin,
                Kind::Metal(_) => FormKind::Metal,
                Kind::Other => FormKind::Other,
            },
            coin: if h.coin.is_empty() { "bitcoin".to_owned() } else { h.coin.clone() },
            metal: h.metal.unwrap_or(Metal::Gold),
            unit: h.unit,
            ticker: TextDraft::new(&h.ticker),
            name: TextDraft::new(&h.name),
            shares: TextDraft::number(&if h.quantity.is_zero() { String::new() } else { h.quantity.plain() }),
            value: AmountDraft::new((!h.value.is_zero()).then_some(h.value)),
            cost: AmountDraft::grouped(h.cost),
            opened_quantity: Some(h.quantity),
            ..HoldingForm::default()
        }
    }

    /// The field focus starts on (and returns to after "Add another").
    pub fn first_field(&self) -> &'static str {
        match self.kind {
            FormKind::Ticker => "networth/holding/ticker",
            FormKind::Coin | FormKind::Metal => "networth/holding/shares",
            FormKind::Other => "networth/holding/name",
        }
    }

    /// Ready for the next holding: the kind (and the coin, metal and unit) kept, the rest
    /// cleared.
    fn next(&mut self) {
        *self = HoldingForm {
            account: self.account,
            kind: self.kind,
            coin: self.coin.clone(),
            metal: self.metal,
            unit: self.unit,
            added: std::mem::take(&mut self.added),
            ..HoldingForm::default()
        };
    }

    /// Keep showing the price that produced the rounded value while editing a priced
    /// holding. Recompute from the typed amounts if the symbol, weight or amounts change.
    fn quoted_price<'a>(&self, s: &'a App, quantity: Quantity, value: Money) -> Option<&'a crate::model::prices::Price> {
        let h = s.data.holding(self.editing?)?;
        let same = match h.kind() {
            Kind::Ticker => self.ticker.value().eq_ignore_ascii_case(&h.ticker),
            Kind::Coin => self.coin == h.coin,
            Kind::Metal(m) => self.metal == m && self.unit == h.unit,
            Kind::Other => false,
        };
        if !same || h.quantity != quantity || h.value != value {
            return None;
        }
        h.applied_quote(&s.data.currency_code())
    }

    /// What the form would add to the account's holdings, as far as it can be read while
    /// typing (zero for an amount that isn't one yet).
    fn typed_value(&self, symbol: &str) -> Money {
        self.value.parse(symbol, false).unwrap_or_default()
    }
}

fn form(s: &mut App) -> &mut HoldingForm {
    s.networth.holding.get_or_insert_with(HoldingForm::default)
}

impl App {
    pub fn open_add_holding(&mut self, account: AccountId, tx: &mut Tx) {
        let f = self.data.account(account).map_or_else(|| HoldingForm::new(account), HoldingForm::for_account);
        tx.focus_when_shown(f.first_field(), false);
        self.networth.holding = Some(f);
    }

    pub fn open_edit_holding(&mut self, id: HoldingId, tx: &mut Tx) {
        if let Some(h) = self.data.holding(id) {
            let f = HoldingForm::edit(h);
            tx.focus_when_shown(f.first_field(), false);
            self.networth.holding = Some(f);
        }
    }

    /// Validates the form; if it's good, saves the holding and closes the dialog. Returns the
    /// holding's id, or `None` with the errors shown.
    pub fn submit_holding(&mut self) -> Option<HoldingId> {
        self.save_holding(false)
    }

    /// "Add another" (and Command-Enter): saves and keeps the dialog open for the next.
    pub fn submit_holding_and_stay(&mut self, tx: &mut Tx) {
        if self.save_holding(true).is_some()
            && let Some(f) = &self.networth.holding
        {
            tx.focus(f.first_field(), true);
        }
    }

    /// The same without a `Tx`, for scenes and tests.
    pub fn submit_holding_and_stay_plain(&mut self) -> Option<HoldingId> {
        self.save_holding(true)
    }

    fn save_holding(&mut self, stay: bool) -> Option<HoldingId> {
        let symbol = self.currency_symbol().to_owned();
        let f = self.networth.holding.as_mut()?;
        // How many: shares, coins or weight. Not for a plain name and amount.
        let quantity = |f: &mut HoldingForm, missing: &str| match Quantity::parse(&f.shares.edit.text) {
            Ok(q) if q.is_zero() => {
                f.shares.error = Some(missing.to_owned());
                None
            }
            Ok(q) => {
                f.shares.error = None;
                Some(q)
            }
            Err(e) => {
                f.shares.error = Some(e);
                None
            }
        };
        // The value is optional for what a refresh can price: without one it is worth nothing
        // until it's typed or priced.
        let optional_value = |f: &mut HoldingForm| {
            if f.value.edit.text.trim().is_empty() {
                f.value.error = None;
                Some(Money::ZERO)
            } else {
                f.value.validate(&symbol, false)
            }
        };
        let input = match f.kind {
            FormKind::Ticker => {
                let ticker = match parse_ticker(&f.ticker.edit.text) {
                    Ok(t) => {
                        f.ticker.error = None;
                        Some(t)
                    }
                    Err(e) => {
                        f.ticker.error = Some(e);
                        None
                    }
                };
                let shares = quantity(f, "Enter how many shares.");
                let value = optional_value(f);
                HoldingInput { ticker: ticker?, quantity: shares?, value: value?, name: f.name.value().to_owned(), ..Default::default() }
            }
            FormKind::Coin => {
                let coins = quantity(f, "Enter how many coins.");
                let value = optional_value(f);
                HoldingInput { coin: f.coin.clone(), quantity: coins?, value: value?, ..Default::default() }
            }
            FormKind::Metal => {
                let weight = quantity(f, "Enter its weight.");
                let value = optional_value(f);
                HoldingInput { metal: Some(f.metal), unit: f.unit, quantity: weight?, value: value?, name: f.name.value().to_owned(), ..Default::default() }
            }
            FormKind::Other => {
                let name = f.name.require("Enter a name for the holding.");
                let value = f.value.validate(&symbol, false);
                HoldingInput { name: name?, value: value?, ..Default::default() }
            }
        };
        let cost = if f.cost.edit.text.trim().is_empty() {
            f.cost.error = None;
            Some(None)
        } else {
            match f.cost.validate(&symbol, true) {
                Some(m) if m.is_negative() => {
                    f.cost.error = Some("Enter a positive amount.".into());
                    None
                }
                Some(m) => Some(Some(m)),
                None => None,
            }
        };
        let input = HoldingInput { cost: cost?, ..input };
        let account = f.account;
        match f.editing {
            Some(id) => {
                self.edit(|d| d.update_holding(id, input));
                self.networth.holding = None;
                Some(id)
            }
            None => {
                let id = self.edit(|d| d.add_holding(account, input));
                match &mut self.networth.holding {
                    Some(f) if stay => {
                        f.added.push(id);
                        f.next();
                    }
                    _ => self.networth.holding = None,
                }
                Some(id)
            }
        }
    }

    /// Asks to remove the holding in the dialog.
    pub fn ask_remove_holding(&mut self) {
        self.networth.delete_holding = self.networth.holding.take().and_then(|f| f.editing);
    }

    /// Removes the holding awaiting confirmation; its value goes back to Unallocated.
    pub fn confirm_remove_holding(&mut self) {
        if let Some(id) = self.networth.delete_holding.take() {
            self.edit(|d| d.delete_holding(id));
            self.clear_stale_holding_kind();
        }
    }

    /// Records the holdings' total as the account's balance today.
    pub fn set_balance_to_holdings(&mut self, account: AccountId) {
        let today = self.today;
        self.edit(|d| d.set_balance_to_holdings(account, today));
        // The headline and the table follow the newest snapshot again.
        self.networth.reset_snapshot_picks();
    }
}

/// What the account will look like once this holding is saved.
fn after(s: &App, k: &Kit, f: &HoldingForm) -> El {
    let (d, sym) = (&s.data, s.money_fmt());
    let name = d.account(f.account).map(|a| a.name.clone()).unwrap_or_default();
    let balance = d.latest_balance(f.account).unwrap_or_default();
    // When editing, the holding's saved value is replaced by what's typed.
    let was = f.editing.and_then(|id| d.holding(id)).map(|h| h.value).unwrap_or_default();
    let al = d.allocation_with(f.account, balance, f.typed_value(s.currency_symbol()) - was);
    let (words, warn) = if sym.is_hidden() {
        (format!("{name} after this: {} left unallocated. Net worth won\u{2019}t change.", crate::model::MASK), false)
    } else if al.is_over() {
        (
            format!(
                "{name} has a balance of {}. Holdings would total {}, leaving it over-allocated. You can {} it anyway. Net worth won't change.",
                balance.format(sym),
                al.allocated.format(sym),
                if f.editing.is_some() { "save" } else { "add" }
            ),
            true,
        )
    } else {
        (format!("{name} after this: {} of {} left unallocated.", al.unallocated.format(sym), balance.format(sym)), false)
    };
    let note = text(words.clone()).font(k.ty.ui).wrap().w_full();
    let e = if warn {
        crate::ui::Banner::Warning.row(k, true).label(words).child(note.color(k.c.text_base).a11y_hidden())
    } else {
        note.color(k.c.text_muted)
    };
    e.key("networth/holding/after").role("status")
}

/// Mounts the holding dialog and its remove confirmation in `layer` while they're open.
pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if let Some(f) = &s.networth.holding {
        dialog(s, k, layer, f);
    }
    if let Some(h) = s.networth.delete_holding.and_then(|id| s.data.holding(id)) {
        let mut d = ConfirmDialog::new(
            "networth/remove-holding",
            format!("Remove \u{201c}{}\u{201d}?", h.label()),
            format!("Its {} goes back to Unallocated. The account's balance doesn't change.{}", h.value.format(s.money_fmt()), if h.cost.is_some() { " Its cost basis will also be removed." } else { "" }),
        ).open(true);
        if let Some(body) = crate::ui::privacy::dialog_notice(s, k, "networth/remove-holding") { d = d.body(body); }
        d.confirm("Remove holding", |s: &mut App, _: &mut Tx| s.confirm_remove_holding())
            .on_cancel(|s: &mut App, _: &mut Tx| s.networth.delete_holding = None).build(k, layer);
    }
}

fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>, f: &HoldingForm) {
    let sym = s.money_fmt();
    let editing = f.editing.is_some();
    let mut d = FormDialog::new("networth/holding", if editing { "Edit holding" } else { "Add holding" }).open(true).width(440.0).privacy(crate::ui::privacy::dialog_notice(s, k, "networth/holding"));
    if let Some(a) = s.data.account(f.account) {
        d = d.description(match a.place() {
            Some(p) => format!("In {}, at {p}.", a.name),
            None => format!("In {}.", a.name),
        });
    }
    if !editing {
        let at = FormKind::ALL.iter().position(|x| *x == f.kind);
        let kind = SegmentedControl::new(&["Ticker", "Crypto", "Metal", "Other"], at).off_when_locked()
            .label("What it is")
            .width(None)
            .on_pick_now(|s: &mut App, i: usize, tx: &mut Tx| {
                let f = form(s);
                f.kind = FormKind::ALL.get(i).copied().unwrap_or_default();
                f.shares.error = None;
                tx.focus_when_shown(f.first_field(), false);
            })
            .build(&crate::ui::theme::segments(k))
            .key("networth/holding/kind");
        d = d.field(Field::new().label("What it is").control(kind).build(k));
    }
    let name = |label: &str, placeholder: &str| {
        LabeledInput::new(&f.name, label).placeholder(placeholder).key("networth/holding/name").build(k, |s: &mut App| &mut form(s).name)
    };
    let amount_of = |label: &str, placeholder: &str| LabeledInput::new(&f.shares, label).number().masked(s.hide_amounts).placeholder(placeholder).key("networth/holding/shares").build(k, |s: &mut App| &mut form(s).shares);
    // What one share, coin or ounce comes to, once both are typed.
    // A very small holding may be worth zero cents. The editor opens with a
    // blank value in this case, but the quoted unit price still applies.
    let value = if f.value.edit.text.trim().is_empty() { Some(Money::ZERO) } else { f.value.parse(sym.currency_symbol(), false).ok() };
    let per = Quantity::parse(&f.shares.edit.text).ok().filter(|q| !q.is_zero()).zip(value);
    let value_today = |each: &str, unit: fn(f64) -> f64| {
        let help = if let Some(price) = per.and_then(|(q, v)| f.quoted_price(s, q, v)) {
            format!("{} {each}. From the last price refresh.", price.words(sym))
        } else if let Some((q, v)) = per && !v.is_zero() {
            format!("{} {each}. From your statement, until prices are refreshed.", Holding::price_words(v.to_units_f64() / unit(q.to_f64()), sym))
        } else {
            "Optional. What it is worth today; a refresh replaces it with the quantity times the price.".to_owned()
        };
        let input = AmountField::new(&f.value, sym).label("Value today").help(help).key("networth/holding/value").build(k, |s: &mut App| &mut form(s).value);
        col().w_full().gap(8.0).child(input).child(after(s, k, f))
    };
    let pair = |a: El, b: El| row().w_full().gap(12.0).items_start().child(col().grow(1.0).w(0.0).child(a)).child(col().grow(1.0).w(0.0).child(b));
    match f.kind {
        FormKind::Ticker => {
            let ticker = LabeledInput::new(&f.ticker, "Ticker")
                .placeholder("VTI")
                .help("As Yahoo Finance writes it: VTI, BRK-B.")
                .key("networth/holding/ticker")
                .build(k, |s: &mut App| &mut form(s).ticker);
            d = d.field(pair(ticker, amount_of("Shares", "62"))).field(value_today("a share", |q| q)).field(name("Name", "Optional: Vanguard Total Stock Market ETF"));
        }
        FormKind::Coin => {
            // The bundled list; each line ends in the CoinGecko id, which is what is stored
            // and what a refresh asks for.
            let options: Vec<SelectOption> = COINS.iter().map(|(_, _, id)| SelectOption::new(*id, picker_label(id))).collect();
            let coin = Select::options("networth/holding/coin", &options).disabled(crate::ui::edits::locked())
                .appearance(SelectAppearance::Field)
                .fill()
                .label("Coin")
                .current(Some(f.coin.as_str()))
                .open_state(&f.coin_menu, |s: &mut App| &mut form(s).coin_menu)
                .on_choose(|s: &mut App, id: &str, _: &mut Tx| form(s).coin = id.to_owned())
                .build(k, layer)
                .key("networth/holding/coin-trigger");
            let note = format!("Priced by CoinGecko as \u{201c}{}\u{201d}. Where it is kept (an exchange, a hardware wallet) is the account's \u{201c}Held at\u{201d}.", f.coin);
            d = d.field(Field::new().label("Coin").control(coin).build(k)).field(amount_of("How many", "0.05"))
                .field(value_today("a coin", |q| q)).field(text(note).font(k.ty.small).color(k.c.text_muted).wrap());
        }
        FormKind::Metal => {
            let labels: Vec<&str> = Metal::ALL.iter().map(|m| m.label()).collect();
            let metal = Select::new("networth/holding/metal", &labels).disabled(crate::ui::edits::locked())
                .appearance(SelectAppearance::Field)
                .fill()
                .label("Metal")
                .current(Some(f.metal.label()))
                .open_state(&f.metal_menu, |s: &mut App| &mut form(s).metal_menu)
                .on_choose(|s: &mut App, label: &str, _: &mut Tx| {
                    if let Some(m) = Metal::ALL.into_iter().find(|m| m.label() == label) {
                        form(s).metal = m;
                    }
                })
                .build(k, layer)
                .key("networth/holding/metal-trigger");
            let unit = SegmentedControl::new(&["Troy ounces", "Grams"], Some(usize::from(f.unit == WeightUnit::Gram))).off_when_locked()
                .label("Weighed in")
                .width(None)
                .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| form(s).unit = if i == 1 { WeightUnit::Gram } else { WeightUnit::TroyOunce })
                .build(&crate::ui::theme::segments(k))
                .key("networth/holding/unit");
            let u = f.unit;
            let each = if u == WeightUnit::Gram { "a troy ounce (31.1 g)" } else { "a troy ounce" };
            d = d
                .field(pair(Field::new().label("Metal").control(metal).build(k), amount_of("Weight", "10")))
                .field(Field::new().label("Weighed in").control(unit).build(k))
                .field(value_today(each, if u == WeightUnit::Gram { |q| WeightUnit::Gram.troy_ounces(q) } else { |q| q }))
                .field(text(metal_note(&[f.metal])).font(k.ty.small).color(k.c.text_muted).wrap().key("networth/holding/metal-note"));
        }
        FormKind::Other => {
            let value = AmountField::new(&f.value, sym).label("Amount").key("networth/holding/value").build(k, |s: &mut App| &mut form(s).value);
            d = d.field(name("Name", "Money market fund")).field(value).field(after(s, k, f));
        }
    }
    d = d.field(super::holding_cost::cost_field(s, k, f));
    if editing {
        let remove = crate::ui::buttons::build_danger(
            crate::ui::buttons::form_danger("Remove holding")
                .on_press(|s: &mut App, _: &mut Tx| s.ask_remove_holding()),
            k,
        )
        .key("networth/holding/remove");
        d = d.field(row().w_full().pt(12.0).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak).child(remove));
        d = d.submit("Save", |s: &mut App, _: &mut Tx| {
            s.submit_holding();
        });
    } else {
        d = d
            .submit("Add holding", |s: &mut App, _: &mut Tx| {
                s.submit_holding();
            })
            .secondary("Add another", |s: &mut App, tx: &mut Tx| s.submit_holding_and_stay(tx));
        if let Some(last) = f.added.last().and_then(|id| s.data.holding(*id)) {
            let n = f.added.len();
            let what = format!("{} \u{b7} {}", last.label(), last.value.format(sym));
            let line = if n == 1 { format!("Added {what}.") } else { format!("Added {what}. {n} holdings added.") };
            d = d.saved(Some(line)).cancel_label("Done");
        }
    }
    d.on_cancel(|s: &mut App, _: &mut Tx| s.networth.holding = None).build(k, layer);
}

/// What the screen says wherever physical metal is priced.
pub fn metal_note(metals: &[Metal]) -> String {
    let mut symbols: Vec<&str> = metals.iter().map(|m| m.symbol()).collect();
    symbols.dedup();
    format!(
        "Priced from the front-month futures price at Yahoo Finance ({}, per troy ounce): close to, but not, the spot price. Coins and small bars sell for more than their metal, a premium Money doesn't know. Type the value instead if you prefer.",
        symbols.join(", ")
    )
}
