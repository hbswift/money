//! The holding dialog (add and edit) and "Remove holding?".
//!
//! A holding with a ticker is a number of shares, and optionally what they are worth today
//! (from a statement). One without is a name and an amount. Under the fields the dialog says
//! what the account will have left unallocated, or by how much its holdings will exceed its
//! balance: that is allowed, not refused, because the usual cause is a balance out of date.
//! "Add another" (Command-Enter) saves and stays for the next, keeping the kind.
//!
//! Keys: `networth/holding` (`/submit`, `/secondary`, `/cancel`), `…/kind`, `…/ticker`,
//! `…/name`, `…/shares`, `…/value`, `…/after`, `…/remove`; `networth/remove-holding`.

use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Field, Kit, SegmentedControl};

use crate::app::App;
use crate::model::holdings::{Holding, HoldingInput, Quantity, parse_ticker};
use crate::model::{AccountId, HoldingId, Money};
use crate::ui::{AmountDraft, AmountField, ConfirmDialog, FormDialog, LabeledInput, TextDraft};

/// The form's state while the dialog is open.
#[derive(Clone, Debug, Default)]
pub struct HoldingForm {
    pub account: AccountId,
    /// The holding being edited; `None` when adding.
    pub editing: Option<HoldingId>,
    /// A stock or fund (a ticker and shares) rather than a name and an amount.
    pub with_ticker: bool,
    pub ticker: TextDraft,
    pub name: TextDraft,
    pub shares: TextDraft,
    pub value: AmountDraft,
    /// Holdings added since the dialog opened ("Add another"), oldest first.
    pub added: Vec<HoldingId>,
}

impl HoldingForm {
    pub fn new(account: AccountId) -> HoldingForm {
        HoldingForm { account, with_ticker: true, ..HoldingForm::default() }
    }

    pub fn edit(h: &Holding) -> HoldingForm {
        HoldingForm {
            account: h.account,
            editing: Some(h.id),
            with_ticker: h.has_ticker(),
            ticker: TextDraft::new(&h.ticker),
            name: TextDraft::new(&h.name),
            shares: TextDraft::new(&if h.quantity.is_zero() { String::new() } else { h.quantity.plain() }),
            value: AmountDraft::new((!h.value.is_zero()).then_some(h.value)),
            added: Vec::new(),
        }
    }

    /// The field focus starts on (and returns to after "Add another").
    pub fn first_field(&self) -> &'static str {
        if self.with_ticker { "networth/holding/ticker" } else { "networth/holding/name" }
    }

    /// Ready for the next holding: the kind is kept, the rest cleared.
    fn next(&mut self) {
        *self = HoldingForm { account: self.account, with_ticker: self.with_ticker, added: std::mem::take(&mut self.added), ..HoldingForm::default() };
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
        let f = HoldingForm::new(account);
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
        let symbol = self.symbol().to_owned();
        let f = self.networth.holding.as_mut()?;
        let input = if f.with_ticker {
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
            let shares = match Quantity::parse(&f.shares.edit.text) {
                Ok(q) if q.is_zero() => {
                    f.shares.error = Some("Enter how many shares.".to_owned());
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
            // The value is optional: a ticker without one is worth nothing until it's typed
            // (or, once prices can be refreshed, priced).
            let value = if f.value.edit.text.trim().is_empty() {
                f.value.error = None;
                Some(Money::ZERO)
            } else {
                f.value.validate(&symbol, false)
            };
            HoldingInput { ticker: ticker?, quantity: shares?, value: value?, name: f.name.value().to_owned() }
        } else {
            let name = f.name.require("Enter a name for the holding.");
            let value = f.value.validate(&symbol, false);
            HoldingInput { name: name?, value: value?, ticker: String::new(), quantity: Quantity::ZERO }
        };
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
        }
    }

    /// Records the holdings' total as the account's balance today.
    pub fn set_balance_to_holdings(&mut self, account: AccountId) {
        let today = self.today;
        self.edit(|d| d.set_balance_to_holdings(account, today));
        // The headline and the table follow the newest snapshot again.
        self.networth.compare.from = None;
        self.networth.compare.to = None;
    }
}

/// What the account will look like once this holding is saved.
fn after(s: &App, k: &Kit, f: &HoldingForm) -> El {
    let (d, sym) = (&s.data, s.symbol());
    let name = d.account(f.account).map(|a| a.name.clone()).unwrap_or_default();
    let balance = d.latest_balance(f.account).unwrap_or_default();
    // When editing, the holding's saved value is replaced by what's typed.
    let was = f.editing.and_then(|id| d.holding(id)).map(|h| h.value).unwrap_or_default();
    let al = d.allocation_with(f.account, balance, f.typed_value(sym) - was);
    let (words, warn) = if al.is_over() {
        (
            format!(
                "{name}'s balance is {}; with this its holdings come to {}. You can {} it anyway: the account is marked over-allocated until its balance or its holdings are corrected, and net worth won't change.",
                balance.format(sym),
                al.allocated.format(sym),
                if f.editing.is_some() { "save" } else { "add" }
            ),
            true,
        )
    } else {
        (format!("{name} after this: {} of {} left unallocated.", al.unallocated.format(sym), balance.format(sym)), false)
    };
    let mut e = text(words).font(k.ty.ui).color(k.c.text_base).wrap().w_full();
    if warn {
        e = e.px(12.0).py(10.0).radius(k.radius.md).fill(k.c.warning.bg);
    } else {
        e = e.color(k.c.text_muted);
    }
    e.key("networth/holding/after").role("status")
}

/// Mounts the holding dialog and its remove confirmation in `layer` while they're open.
pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if let Some(f) = &s.networth.holding {
        dialog(s, k, layer, f);
    }
    if let Some(h) = s.networth.delete_holding.and_then(|id| s.data.holding(id)) {
        ConfirmDialog::new(
            "networth/remove-holding",
            format!("Remove \u{201c}{}\u{201d}?", h.label()),
            format!("Its {} goes back to Unallocated. The account's balance doesn't change.", h.value.format(s.symbol())),
        )
        .open(true)
        .confirm("Remove holding", |s: &mut App, _: &mut Tx| s.confirm_remove_holding())
        .on_cancel(|s: &mut App, _: &mut Tx| s.networth.delete_holding = None)
        .build(k, layer);
    }
}

fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>, f: &HoldingForm) {
    let sym = s.symbol();
    let account = s.data.account(f.account);
    let editing = f.editing.is_some();
    let mut d = FormDialog::new("networth/holding", if editing { "Edit holding" } else { "Add holding" }).open(true).width(440.0);
    if let Some(a) = account {
        d = d.description(match a.place() {
            Some(p) => format!("In {}, at {p}.", a.name),
            None => format!("In {}.", a.name),
        });
    }
    if !editing {
        let kind = SegmentedControl::new(&["A stock or fund", "Something without a ticker"], Some(usize::from(!f.with_ticker)))
            .label("What it is")
            .width(None)
            .on_pick(|s: &mut App, i: usize, tx: &mut Tx| {
                let f = form(s);
                f.with_ticker = i == 0;
                tx.focus_when_shown(f.first_field(), false);
            })
            .build(k)
            .key("networth/holding/kind");
        d = d.field(Field::new().label("What it is").control(kind).build(k));
    }
    let name = |label: &str, placeholder: &str| {
        LabeledInput::new(&f.name, label).placeholder(placeholder).key("networth/holding/name").build(k, |s: &mut App| &mut form(s).name)
    };
    if f.with_ticker {
        let ticker = LabeledInput::new(&f.ticker, "Ticker")
            .placeholder("VTI")
            .help("As Yahoo Finance writes it: VTI, BRK-B.")
            .key("networth/holding/ticker")
            .build(k, |s: &mut App| &mut form(s).ticker);
        let shares = LabeledInput::new(&f.shares, "Shares").placeholder("62").key("networth/holding/shares").build(k, |s: &mut App| &mut form(s).shares);
        // What one share comes to, once both are typed.
        let per = Quantity::parse(&f.shares.edit.text).ok().filter(|q| !q.is_zero()).zip(f.value.parse(sym, false).ok().filter(|v| !v.is_zero()));
        let help = match per {
            Some((q, v)) => format!("{} a share. From your statement.", Money::from_units_f64(v.to_units_f64() / q.to_f64()).format(sym)),
            None => "Optional. What the shares are worth today, from your statement.".to_owned(),
        };
        let value = AmountField::new(&f.value, sym).label("Value today").help(help).key("networth/holding/value").build(k, |s: &mut App| &mut form(s).value);
        d = d
            .field(row().w_full().gap(12.0).items_start().child(col().grow(1.0).w(0.0).child(ticker)).child(col().grow(1.0).w(0.0).child(shares)))
            .field(value)
            .field(name("Name", "Optional: Vanguard Total Stock Market ETF"));
    } else {
        let value = AmountField::new(&f.value, sym).label("Amount").key("networth/holding/value").build(k, |s: &mut App| &mut form(s).value);
        d = d.field(name("Name", "Money market fund")).field(value);
    }
    d = d.field(after(s, k, f));
    if editing {
        let remove = Button::new("Remove holding\u{2026}")
            .variant(ButtonVariant::Danger)
            .control_size(ControlSize::Regular)
            .on_press(|s: &mut App, _: &mut Tx| s.ask_remove_holding())
            .build(k)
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
