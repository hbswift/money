//! What an account holds: one bar for the whole account, a row per holding in the same order
//! and shade, the worked-out Unallocated row, and a total equal to the balance. Holdings that
//! come to more than the balance are flagged in amber, with one button to record their total
//! as today's balance.
//!
//! Keys: `networth/holdings`, rows `networth/holding-{id}` (press: edit), `networth/holdings/
//! unallocated`, `…/over`, `…/total`, `…/over-note`, `…/set-balance`, `…/empty-add`.

use rune::{Align, Color, Cursor, El, Tx, col, el, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::holdings::{Allocation, Holding, Kind};
use crate::model::Account;
use crate::ui::graphics::split_bar;
use crate::ui::theme::{book_ink, tabular, tint};
use crate::ui::{EmptyState, MoneyText, icons, percent, section};

const SHARES_W: f32 = 96.0;
const PRICE_W: f32 = 96.0;
const SHARE_W: f32 = 76.0;
const VALUE_W: f32 = 116.0;

/// The shade of the `i`-th holding: the book's colour, stepping fainter and coming round.
fn shade(book: Color, i: usize) -> Color {
    let alpha = [1.0, 0.72, 0.5, 0.34, 0.22][i % 5];
    Color { a: book.a * alpha, ..book }
}

fn unallocated_ink(k: &Kit) -> Color {
    k.c.border_strong
}

/// Which columns fit.
#[derive(Clone, Copy)]
struct Fit {
    price: bool,
    shares: bool,
}

pub fn section_title(n: usize) -> String {
    match n {
        0 => "No holdings".to_owned(),
        1 => "1 holding".to_owned(),
        n => format!("{n} holdings"),
    }
}

pub fn view(s: &App, k: &Kit, a: &Account, width: f32) -> El {
    let (d, sym) = (&s.data, s.symbol());
    let id = a.id;
    let holdings: Vec<&Holding> = d.holdings_of(id).collect();
    if holdings.is_empty() {
        let mut empty = EmptyState::new(
            "No holdings yet",
            "Add the funds, shares or other things this account holds to see what it is made of. Or leave it: an account without holdings works exactly as it always has.",
        )
        .icon(&icons::NET_WORTH);
        if !a.archived {
            empty = empty.action("networth/holdings/empty-add", "Add holding", move |s: &mut App, tx: &mut Tx| s.open_add_holding(id, tx));
        }
        return empty.build(k).key("networth/holdings");
    }
    let al = d.allocation(id);
    let book = book_ink(k, s.book_color());
    let fit = Fit { price: width >= 720.0, shares: width >= 560.0 };
    // The bar is the balance; when the holdings come to more, they are drawn to scale inside
    // it and the overshoot is the amber piece at the end.
    let fits = 1.0 - al.share(al.over);
    let mut parts: Vec<(f64, Color)> = holdings.iter().enumerate().map(|(i, h)| (al.share(h.value) * fits, shade(book, i))).collect();
    if al.unallocated.is_positive() {
        parts.push((al.share(al.unallocated), unallocated_ink(k)));
    }
    if al.is_over() {
        parts.push((al.share(al.over), k.c.warning.fg));
    }
    let mut body = col().w_full().gap(12.0);
    if al.is_over() {
        body = body.child(over_note(s, k, a, &al));
    }
    body = body.child(split_bar(&parts, 10.0));
    let mut table = col().w_full().child(head(k, fit));
    for (i, h) in holdings.iter().enumerate() {
        table = table.child(holding_row(s, k, fit, h, &al, shade(book, i)));
    }
    let dash = |w: f32| text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w(w);
    let plain_row = |key: &str, swatch: Color, name: &str, note: &str, amount: El, share: String, said: String| {
        let mut r = row()
            .key(key.to_owned())
            .w_full()
            .h(32.0)
            .gap(12.0)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .label(said)
            .child(lead(k, swatch, name, note));
        if fit.shares {
            r = r.child(dash(SHARES_W));
        }
        if fit.price {
            r = r.child(dash(PRICE_W));
        }
        r.child(text(share).font(tabular(k.ty.ui)).color(k.c.text_muted).align(Align::End).w(SHARE_W)).child(amount.w(VALUE_W))
    };
    if al.is_over() {
        // The overshoot has its own row, in amber, instead of a negative Unallocated.
        let amount = text(format!("+{}", al.over.format(sym))).font(tabular(k.ty.ui)).color(k.c.warning.fg).align(Align::End);
        table = table.child(plain_row(
            "networth/holdings/over",
            k.c.warning.fg,
            "More than the balance",
            "the holdings come to more",
            amount,
            String::new(),
            format!("The holdings come to {} more than the balance", al.over.format(sym)),
        ));
    } else {
        table = table.child(plain_row(
            "networth/holdings/unallocated",
            unallocated_ink(k),
            "Unallocated",
            "the rest of the balance",
            MoneyText::new(al.unallocated, sym).style(tabular(k.ty.ui)).build(k),
            percent(al.share(al.unallocated)),
            format!("Unallocated: {}", al.unallocated.format(sym)),
        ));
    }
    // The total is the balance: the account's truth.
    let mut total = row()
        .key("networth/holdings/total")
        .w_full()
        .h(34.0)
        .gap(12.0)
        .items_center()
        .fill(tint(k))
        .label(format!("{}: {}", a.name, al.balance.format(sym)))
        .child(lead(k, Color { a: 0.0, ..book }, &a.name, "its balance").min_w(0.0));
    if fit.shares {
        total = total.child(el().w(SHARES_W));
    }
    if fit.price {
        total = total.child(el().w(PRICE_W));
    }
    total = total
        .child(text(if al.is_over() { String::new() } else { "100%".to_owned() }).font(tabular(k.ty.ui_medium)).color(k.c.text_muted).align(Align::End).w(SHARE_W))
        .child(MoneyText::new(al.balance, sym).style(tabular(k.ty.ui_medium)).build(k).w(VALUE_W));
    table = table.child(total);
    body = body.child(table).child(
        text("Unallocated is worked out for you: the balance less the holdings. Recording a new balance changes it.")
            .font(k.ty.small)
            .color(k.c.text_muted)
            .wrap(),
    );
    // The date and time of the prices is always shown.
    let mut facts = section_title(holdings.len());
    if let Some(at) = d.prices_as_of(id) {
        facts.push_str(&format!(" \u{b7} prices from {}", crate::books::lock::clock_words(at.max(0) as u64, s.vault_now())));
    }
    // Physical metal: what its price is, and isn't.
    let metals: Vec<_> = holdings.iter().filter_map(|h| h.metal).collect();
    if !metals.is_empty() {
        body = body.child(text(super::holding_form::metal_note(&metals)).font(k.ty.small).color(k.c.text_muted).wrap().key("networth/holdings/metal-note"));
    }
    let count = text(facts).font(k.ty.small).color(k.c.text_muted).single_line().key("networth/holdings/facts");
    section(k, "networth/holdings", "Holdings", Some(count), body)
}

/// A row's first cell: a swatch in the bar's shade, the name, and a muted note.
fn lead(k: &Kit, swatch: Color, name: &str, note: &str) -> El {
    let mut r = row()
        .grow(1.0)
        .w(0.0)
        .min_w(0.0)
        .gap(8.0)
        .items_center()
        .child(el().w(10.0).h(10.0).radius(3.0).fill(swatch).a11y_hidden())
        // A ticker or a coin's symbol stays whole; the note beside it gives way first.
        .child(text(name.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().shrink().min_w(44.0));
    if !note.is_empty() {
        r = r.child(text(note.to_owned()).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().shrink_by(4.0).min_w(0.0));
    }
    r
}

fn head(k: &Kit, fit: Fit) -> El {
    let h = |t: &str, w: f32| text(t.to_owned()).font(k.ty.small).color(k.c.text_muted).w(w).align(Align::End).single_line();
    let mut r = row()
        .w_full()
        .py(6.0)
        .gap(12.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(text("Holding").font(k.ty.small).color(k.c.text_muted).grow(1.0).w(0.0).min_w(0.0));
    if fit.shares {
        r = r.child(h("Held", SHARES_W));
    }
    if fit.price {
        r = r.child(h("Price", PRICE_W));
    }
    r.child(h("Of account", SHARE_W)).child(h("Value", VALUE_W))
}

/// `$291.40` for a price worked out from the value and the shares (or the one fetched).
fn price_words(p: f64, sym: &str) -> String {
    Holding::price_words(p, sym)
}

fn holding_row(s: &App, k: &Kit, fit: Fit, h: &Holding, al: &Allocation, swatch: Color) -> El {
    let sym = s.symbol();
    let id = h.id;
    // A price in another currency than the book's isn't converted: the holding says so.
    let foreign = h.quote.as_ref().filter(|q| q.currency != s.data.currency_code()).map(|q| format!("priced in {}, not converted", q.currency));
    // A coin says its name and its CoinGecko id; metal that it is the physical thing.
    let described = match h.kind() {
        Kind::Ticker => h.name.clone(),
        Kind::Coin => match crate::model::coins::coin(&h.coin) {
            Some((_, name)) => format!("{name} \u{b7} CoinGecko id {}", h.coin),
            None => format!("CoinGecko id {}", h.coin),
        },
        Kind::Metal(m) if h.name.is_empty() => format!("physical \u{b7} priced from {} futures", m.symbol()),
        Kind::Metal(m) => format!("{} \u{b7} priced from {} futures", h.name, m.symbol()),
        Kind::Other => String::new(),
    };
    let note = foreign.as_deref().unwrap_or(&described);
    let cell = |t: String, w: f32| text(t).font(tabular(k.ty.ui)).color(k.c.text_base).align(Align::End).w(w).single_line();
    let dash = |w: f32| text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w(w);
    let mut r = row()
        .key(format!("networth/holding-{id}"))
        .w_full()
        .h(32.0)
        .gap(12.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .hover_fill(k.c.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true)
        .label(format!("{}, {}", h.label(), h.value.format(sym)))
        .help("Edit holding")
        .on_press(move |s: &mut App, tx: &mut Tx| s.open_edit_holding(id, tx))
        .child(lead(k, swatch, h.label(), note));
    if fit.shares {
        r = r.child(if h.quantity.is_zero() { dash(SHARES_W) } else { cell(h.quantity_words(), SHARES_W) });
    }
    if fit.price {
        r = r.child(match h.price(&s.data.currency_code()) {
            Some(p) => cell(price_words(p, sym), PRICE_W),
            None => dash(PRICE_W),
        });
    }
    let value = if h.is_priced() && h.value.is_zero() {
        text("No value yet").font(k.ty.ui).color(k.c.text_muted).align(Align::End).w(VALUE_W).single_line()
    } else {
        MoneyText::new(h.value, sym).style(tabular(k.ty.ui)).build(k).w(VALUE_W)
    };
    r.child(text(percent(al.share(h.value))).font(tabular(k.ty.ui)).color(k.c.text_muted).align(Align::End).w(SHARE_W)).child(value)
}

/// What the over-allocated note says. `recorded`: the date of the account's latest balance;
/// with none recorded yet there is no balance to be "more than".
pub fn over_words(al: &Allocation, sym: &str, recorded: Option<String>) -> String {
    match recorded {
        Some(on) => format!(
            "The holdings come to {}, {} more than the balance of {} recorded on {on}. If the holdings are right, the balance is out of date. Net worth keeps using the balance until you change it.",
            al.allocated.format(sym),
            al.over.format(sym),
            al.balance.format(sym)
        ),
        None => format!(
            "The holdings come to {}, but this account has no balance recorded yet, so Net worth doesn't count it. The button records that total as today's balance.",
            al.allocated.format(sym)
        ),
    }
}

/// Amber: the holdings come to more than the balance, why that usually is, and the one-button
/// fix.
fn over_note(s: &App, k: &Kit, a: &Account, al: &Allocation) -> El {
    let sym = s.symbol();
    let id = a.id;
    let words = over_words(al, sym, s.data.balance_history(id).last().map(|(d, _)| d.short()));
    let fix = rune_kit::Button::new(format!("Record {} as today's balance", al.allocated.format(sym)))
        .variant(rune_kit::ButtonVariant::Neutral)
        .control_size(rune_kit::ControlSize::Small)
        .on_press(move |s: &mut App, _: &mut Tx| s.set_balance_to_holdings(id))
        .build(k)
        .key("networth/holdings/set-balance");
    col()
        .key("networth/holdings/over-note")
        .w_full()
        .gap(10.0)
        .px(14.0)
        .py(12.0)
        .radius(k.radius.md)
        .fill(k.c.warning.bg)
        .border(1.0, k.c.warning.border)
        .role("status")
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_start()
                .child(rune::icon(&icons::WARNING, 16.0).color(k.c.warning.fg).mt(1.0))
                .child(text(words).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).shrink().min_w(0.0)),
        )
        .child(row().pl(24.0).child(fix))
}
