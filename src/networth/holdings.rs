//! The distribution of an account across its holdings. The ring and the
//! table always use the same order, colours and denominator. Sorting is a
//! view choice only. A balance stays authoritative until explicitly updated.

use rune::{Align, Color, Cursor, El, Tx, col, el, row, text};
use rune_kit::{Kit, Select};

use crate::app::App;
use crate::model::holdings::{Allocation, Holding, Kind};
use crate::model::Account;
use crate::ui::graphics::ring;
use crate::ui::theme::{self, tabular};
use crate::ui::{EmptyState, MoneyText, icons, percent};

const SHARES_W: f32 = 74.0;
const PRICE_W: f32 = 78.0;
const SHARE_W: f32 = 64.0;
const VALUE_W: f32 = 96.0;
const GAP: f32 = 12.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    #[default]
    Value,
    Name,
    Added,
}

fn sort(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let labels = ["By value", "By name", "As added"];
    let current = match s.networth.holding_order { Order::Value => 0, Order::Name => 1, Order::Added => 2 };
    let mut look = k.clone();
    look.c.text_base = k.c.text_muted;
    Select::new("networth/holdings/order", &labels)
        .label("Sort holdings")
        .current(Some(labels[current]))
        .open_state(&s.networth.order_menu, |s: &mut App| &mut s.networth.order_menu)
        .on_choose(|s: &mut App, chosen: &str, _: &mut Tx| {
            s.networth.holding_order = match chosen { "By name" => Order::Name, "As added" => Order::Added, _ => Order::Value };
        })
        .build(&look, layer).mr(-4.0)
}

/// Holdings or Cost and gain: how the holdings are listed, for this visit.
fn view_select(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let labels = ["Holdings", "Cost and gain"];
    let mut quiet = k.clone();
    quiet.c.text_base = k.c.text_muted;
    Select::new("networth/holdings/view", &labels).label("Holdings view")
        .current(Some(if s.networth.cost_view { "Cost and gain" } else { "Holdings" }))
        .open_state(&s.networth.cost_menu, |s: &mut App| &mut s.networth.cost_menu)
        .on_choose(|s: &mut App, chosen: &str, tx: &mut Tx| {
            s.networth.cost_view = chosen == "Cost and gain";
            s.land_switch(tx);
        })
        .build(&quiet, layer).mr(-4.0)
}

fn unallocated_ink(k: &Kit) -> Color {
    theme::pair(k, "#dce3ec", "#6d7f97")
}

/// Which columns fit.
#[derive(Clone, Copy)]
struct Fit {
    price: bool,
    shares: bool,
    mixed_units: bool,
}

fn section_title(n: usize) -> String {
    match n {
        0 => "No holdings".to_owned(),
        1 => "1 holding".to_owned(),
        n => format!("{n} holdings"),
    }
}

pub fn view(s: &App, k: &Kit, a: &Account, width: f32, layer: &mut Vec<El>) -> El {
    let (d, sym) = (&s.data, s.money_fmt());
    let id = a.id;
    let mut holdings: Vec<&Holding> = d.holdings_of(id).collect();
    if holdings.is_empty() {
        let mut empty = EmptyState::new(
            "No holdings yet",
            "Add shares, funds or other holdings to see how this balance is split. Holdings are optional.",
        )
        .icon(&icons::NET_WORTH);
        if !a.archived {
            empty = empty.action("networth/holdings/empty-add", "Add holding", move |s: &mut App, tx: &mut Tx| s.open_add_holding(id, tx));
        }
        return empty.build(k).key("networth/holdings");
    }
    let al = d.allocation(id);
    match s.networth.holding_order {
        Order::Value => holdings.sort_by_key(|h| std::cmp::Reverse(h.value)),
        Order::Name => holdings.sort_by_cached_key(|h| h.label().to_lowercase()),
        Order::Added => {}
    }
    let side_by_side = width >= 806.0;
    let size = if width >= 886.0 { 218.0 } else { 176.0 };
    let graphic_w = if side_by_side { size + 16.0 } else { width };
    let table_w = if side_by_side { width - graphic_w - 32.0 } else { width };
    let fit = Fit {
        price: table_w >= 526.0,
        shares: table_w >= 446.0,
        mixed_units: holdings.iter().any(|h| !matches!(h.kind(), Kind::Ticker)),
    };
    let mut parts: Vec<_> = holdings.iter().enumerate().map(|(i, h)| (al.share(h.value), crate::ui::series_color(k, i))).collect();
    if al.unallocated.is_positive() || al.whole().is_zero() {
        parts.push((if al.whole().is_zero() { 1.0 } else { al.share(al.unallocated) }, unallocated_ink(k)));
    }
    let count = section_title(holdings.len());
    let mut header = row().w_full().items_center().gap(8.0)
        .child(text("Holdings").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"));
    if let Some(at) = d.prices_as_of(id) {
        let words = format!("{count} · prices from {}", crate::books::lock::clock_words(at.max(0) as u64, s.vault_now()));
        header = header.child(text(words.clone()).font(k.ty.small).color(k.c.text_muted).wrap().min_w(0.0).shrink()
            .key("networth/holdings/facts").help(words));
    }
    let cost = s.networth.cost_view;
    header = header.child(el().grow(1.0));
    if !cost {
        header = header.child(sort(s, k, layer));
    }
    header = header.child(view_select(s, k, layer));
    let mut body = col().key("networth/holdings").w_full().gap(8.0).child(header);
    if al.is_over() && !sym.is_hidden() {
        body = body.child(over_note(s, k, a, &al));
    }
    let mut table = if cost {
        super::holding_cost::table(s, k, &holdings, &al, |i| crate::ui::series_color(k, i), unallocated_ink(k))
    } else {
        col().child(head(k, fit))
    };
    if !cost {
        for (i, h) in holdings.iter().enumerate() {
            table = table.child(holding_row(s, k, fit, h, &al, crate::ui::series_color(k, i)));
        }
    }
    let dash = |w: f32| text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w(w);
    let plain_row = |key: &str, swatch: Color, name: &str, note: &str, amount: El, share: String, said: String| {
        let mut r = row()
            .key(key.to_owned())
            .w_full()
            .h(56.0)
            .pr(4.0)
            .gap(GAP)
            .items_center()
            .label(said)
            .child(lead(k, swatch, name, note));
        if fit.shares {
            r = r.child(dash(SHARES_W));
        }
        if fit.price {
            r = r.child(dash(PRICE_W));
        }
        r.child(text(share).font(tabular(k.ty.ui)).color(k.c.text_muted).align(Align::End).w(SHARE_W)).child(amount.w(VALUE_W).truncate().single_line())
    };
    if cost {
        // Cost and gain lists Unallocated itself.
    } else if sym.is_hidden() {
        table = table.child(plain_row(
            "networth/holdings/unallocated",
            unallocated_ink(k),
            "Balance difference",
            "Holdings vs. balance",
            MoneyText::new(al.unallocated, sym).compact_if_huge().style(tabular(k.ty.ui_medium)).build(k),
            crate::model::MASK.to_owned(),
            format!("Balance difference: {}", crate::model::MASK),
        ));
    } else if al.is_over() {
        // The overshoot has its own row, in amber, instead of a negative Unallocated.
        let ink = if sym.is_hidden() { k.c.text_muted } else { k.c.warning.fg };
        let amount = text(sym.format_prefixed("+", al.over)).font(tabular(k.ty.ui)).color(ink).align(Align::End);
        table = table.child(plain_row(
            "networth/holdings/over",
            k.c.warning.fg,
            "More than the balance",
            "Excess holdings",
            amount,
            String::new(),
            format!("The holdings come to {} more than the balance", al.over.format(sym)),
        ));
    } else {
        table = table.child(plain_row(
            "networth/holdings/unallocated",
            unallocated_ink(k),
            "Unallocated",
            "Remaining balance",
            MoneyText::new(al.unallocated, sym).compact_if_huge().style(tabular(k.ty.ui_medium)).build(k),
            percent(al.share(al.unallocated), sym),
            format!("Unallocated: {}", al.unallocated.format(sym)),
        ));
    }
    // A normal ring shows the share of the recorded balance. With excess
    // holdings the weights use the total of the holdings. State that explicitly.
    let (top, caption) = if al.is_over() {
        (al.allocated.format_compact(sym), "in holdings".to_owned())
    } else if al.whole().is_zero() {
        ("—".to_owned(), count)
    } else {
        (percent(al.share(al.allocated), sym), format!("in {count}"))
    };
    let chart = if sym.is_hidden() {
        col().w(graphic_w).center().pb(if side_by_side { 0.0 } else { 4.0 })
            .child(crate::ui::privacy::chart_hidden_sized(k, "networth/holdings/total", format!("{} holdings", a.name), size, size))
    } else {
        col().w(graphic_w).center().pb(if side_by_side { 0.0 } else { 4.0 })
            .key("networth/holdings/total").label(format!("{}: {}", a.name, al.balance.format(sym)))
            .child(col().size(size, size).center()
                .child(ring(&parts, size, size * 0.114).absolute(0.0, 0.0))
                .child(text(top).font(if size < 200.0 { theme::display(20.0) } else { theme::TILE_FIGURE }).color(if al.is_over() { k.c.warning.fg } else { k.c.text_base })
                    .max_w(size * 0.72).single_line().truncate())
                .child(text(caption).font(k.ty.small).color(k.c.text_muted).mt(4.0)))
    };
    let layout = if side_by_side {
        row().w_full().items_center().gap(32.0).child(chart).child(table.w(0.0).min_w(0.0).grow(1.0))
    } else {
        col().w_full().gap(12.0).child(chart).child(table.w_full())
    };
    let explanation = if cost {
        "Gain is current value less the cost you entered for what you still own. A dash means no cost was entered."
    } else if !sym.is_hidden() && al.is_over() {
        "Weights show each holding’s share of the total value of the holdings."
    } else {
        "Unallocated is the difference between the recorded balance and the value of your holdings."
    };
    body = body.child(layout).child(row().w_full().items_center().px(16.0).py(12.0).min_h(44.0).gap(8.0).mt(4.0)
        .radius(k.radius.lg).fill(theme::tint(k)).child(rune::icon(&icons::INFO, 16.0).color(k.c.text_muted))
        .child(text(explanation).font(theme::TOOLBAR_SUBTITLE).color(k.c.text_muted).wrap().shrink().min_w(0.0)));
    // Physical metal: what its price is, and isn't.
    let metals: Vec<_> = holdings.iter().filter_map(|h| h.metal).collect();
    if !metals.is_empty() {
        body = body.child(text(super::holding_form::metal_note(&metals)).font(k.ty.small).color(k.c.text_muted).wrap().key("networth/holdings/metal-note"));
    }
    body
}

pub(super) fn lead(k: &Kit, swatch: Color, name: &str, note: &str) -> El {
    let mut words = col().min_w(0.0).w(0.0).grow(1.0)
        .child(text(name.to_owned()).font(theme::CARD_LABEL).color(k.c.text_base).single_line().truncate());
    if !note.is_empty() {
        words = words.child(text(note.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line().truncate().help(note.to_owned()));
    }
    row().grow(1.0).w(0.0).min_w(0.0).gap(8.0).items_start()
        .child(el().size(8.0, 8.0).mt(4.0).radius(4.0).fill(swatch).a11y_hidden())
        .child(words)
}

fn head(k: &Kit, fit: Fit) -> El {
    let h = |t: &str, w: f32| text(t.to_owned()).font(k.ty.small).color(k.c.text_muted).w(w).align(Align::End).single_line();
    let mut r = row()
        .w_full()
        .h(32.0)
        .pr(4.0)
        .gap(GAP)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(text("Holding").font(k.ty.small).color(k.c.text_muted).grow(1.0).w(0.0).min_w(0.0));
    if fit.shares {
        r = r.child(h(if fit.mixed_units { "Held" } else { "Shares" }, SHARES_W));
    }
    if fit.price {
        r = r.child(h("Price", PRICE_W));
    }
    r.child(h("Weight", SHARE_W)).child(h("Value", VALUE_W))
}

fn holding_row(s: &App, k: &Kit, fit: Fit, h: &Holding, al: &Allocation, swatch: Color) -> El {
    let sym = s.money_fmt();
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
    let cell = |t: String, w: f32| text(t.clone()).font(tabular(k.ty.ui)).color(k.c.text_base)
        .align(Align::End).w(w).single_line().truncate().help(t);
    let dash = |w: f32| text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w(w);
    let mut r = row()
        .key(format!("networth/holding-{id}"))
        .w_full()
        .h(56.0)
        .pr(4.0)
        .gap(GAP)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .hover_fill(k.c.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true).press_on_return()
        .label(format!("{}, {}", h.label(), h.value.format(sym)))
        .help(if note.is_empty() { format!("Edit {}", h.label()) } else { format!("Edit {} · {note}", h.label()) })
        .description(note.to_owned())
        .on_press(move |s: &mut App, tx: &mut Tx| s.open_edit_holding(id, tx))
        .child(lead(k, swatch, h.label(), note));
    if fit.shares {
        r = r.child(if h.quantity.is_zero() { dash(SHARES_W) } else { cell(h.quantity_words(sym), SHARES_W) });
    }
    if fit.price {
        r = r.child(match h.price(&s.data.currency_code()) {
            Some(p) => cell(p.words(sym), PRICE_W),
            None => dash(PRICE_W),
        });
    }
    let value = if h.is_priced() && h.value.is_zero() {
        text("No value yet").font(k.ty.ui).color(k.c.text_muted).align(Align::End).w(VALUE_W).single_line()
    } else {
        MoneyText::new(h.value, sym).compact_if_huge().style(tabular(k.ty.ui_medium)).column(k, VALUE_W)
    };
    let r = r.child(text(percent(al.share(h.value), sym)).font(tabular(k.ty.ui)).color(k.c.text_muted).align(Align::End).w(SHARE_W)).child(value);
    k.focus_ring(crate::ui::describe_row(r), 2.0, 1.0)
}

/// What the over-allocated note says. `recorded`: the date of the account's latest balance;
/// with none recorded yet there is no balance to be "more than".
pub fn over_words(al: &Allocation, sym: crate::model::MoneyFmt<'_>, recorded: Option<String>) -> String {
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
    let sym = s.money_fmt();
    let id = a.id;
    let words = over_words(al, sym, s.data.balance_history(id).last().map(|(d, _)| d.short()));
    let fix = rune_kit::Button::new(format!("Record {} as today's balance", al.allocated.format(sym))).disabled(crate::ui::edits::locked())
        .variant(rune_kit::ButtonVariant::Neutral)
        .control_size(rune_kit::ControlSize::Small)
        .on_press(move |s: &mut App, _: &mut Tx| s.set_balance_to_holdings(id))
        .build(k)
        .key("networth/holdings/set-balance");
    crate::ui::Banner::Warning.surface(k, col(), false)
        .key("networth/holdings/over-note")
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_start()
                .child(rune::icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
                .child(text(words).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).shrink().min_w(0.0)),
        )
        .child(row().pl(24.0).child(fix))
}
