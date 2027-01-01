//! Cost and gain (B4, windows 34 and 35): a holding's optional total cost, the gain it gives
//! against the current value, and the Holdings view that lists them.

use rune::{Align, El, Tx, col, row, text};
use rune_kit::Kit;

use super::holding_form::HoldingForm;
use super::holdings::lead;
use crate::app::App;
use crate::model::holdings::{Allocation, Holding};
use crate::model::Money;
use crate::ui::{AmountField, MoneyText, theme};

/// The gain of a holding with a cost: value less cost.
pub fn gain(h: &Holding) -> Option<Money> {
    h.cost.map(|c| h.value - c)
}

/// The holding form's cost field, its help and the gain it gives.
pub fn cost_field(s: &App, k: &Kit, f: &HoldingForm) -> El {
    let sym = s.money_fmt();
    let shares = crate::model::holdings::Quantity::parse(&f.shares.edit.text).ok();
    let help = match (f.kind, shares) {
        (super::holding_form::FormKind::Ticker, Some(_)) if sym.is_hidden() => "Use the cost of the shares you still own. Update this amount if your share count changes.".to_owned(),
        (super::holding_form::FormKind::Ticker, Some(q)) if q.plain() == "1" => "Use the cost of the share you still own. Update this amount if your share count changes.".to_owned(),
        (super::holding_form::FormKind::Ticker, Some(q)) if !q.is_zero() => format!("Use the cost of all {} shares you still own. Update this amount if your share count changes.", crate::model::grouping::drawn(&q.plain())),
        _ => "Enter the total cost of what you still own. Update it if the quantity changes.".to_owned(),
    };
    let changed = f.opened_quantity.is_some() && shares != f.opened_quantity && !f.cost.edit.text.trim().is_empty();
    let help = if changed { format!("Your quantity changed. Check the cost of what you still own. {help}") } else { help };
    let field = AmountField::new(&f.cost, sym).label("Total cost basis (optional)").placeholder("0.00").help(help)
        .select_all_on_focus().key("networth/holding/cost")
        .build(k, |s: &mut App| &mut s.networth.holding.get_or_insert_with(HoldingForm::default).cost);
    let value = f.value.parse(sym.currency_symbol(), false).ok().filter(|_| !f.value.edit.text.trim().is_empty());
    let cost = f.cost.parse(sym.currency_symbol(), false).ok().filter(|c| !f.cost.edit.text.trim().is_empty() && !c.is_negative());
    let well = match (value, cost) {
        (Some(v), Some(c)) => Some(row().key("networth/holding/gain").w_full().py(12.0).px(12.0).radius(k.radius.md).fill(theme::tint(k)).role("status")
            .child(text("Unrealized gain").font(k.ty.ui).color(k.c.text_base).grow(1.0))
            .child(MoneyText::new(v - c, sym).change().style(theme::tabular(k.ty.ui_medium)).build(k))),
        (None, Some(_)) => Some(row().w_full().py(12.0).px(12.0).radius(k.radius.md).fill(theme::tint(k))
            .child(text("Enter a current value to see the gain.").font(k.ty.ui).color(k.c.text_muted))),
        _ => None,
    };
    col().w_full().gap(16.0).child(field).children(well)
}

/// The Cost and gain table: each holding's value, cost and gain, then Unallocated.
pub fn table(s: &App, k: &Kit, holdings: &[&Holding], al: &Allocation, shade: impl Fn(usize) -> rune::Color, unallocated: rune::Color) -> El {
    let sym = s.money_fmt();
    let tracks = [1.8, 0.84, 0.87, 0.95];
    let cell = |i: usize, e: El, end: bool| {
        let c = row().grow(tracks[i]).w(0.0).min_w(0.0).items_center();
        (if end { c.justify_end() } else { c }).child(e)
    };
    let small = |w: &str, end: bool| { let t = text(w.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line(); if end { t.align(Align::End).w_full() } else { t } };
    let mut t = col().key("networth/holdings/cost").w_full().role("table").label("Cost and gain")
        .child(row().w_full().h(28.0).gap(12.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(cell(0, small("Holding", false), false)).child(cell(1, small("Value", true), true))
            .child(cell(2, small("Cost basis", true), true)).child(cell(3, small("Unrealized gain", true), true)));
    let dash = || text("\u{2014}").font(k.ty.ui).color(k.c.text_faint);
    for (i, h) in holdings.iter().enumerate() {
        let (name, note) = if h.ticker.is_empty() { (h.label(), "") } else { (h.ticker.as_str(), h.name.as_str()) };
        // Anchor the help to the name, away from the right edge of the window.
        let holding = lead(k, shade(i), name, note);
        let holding = if h.cost.is_none() { holding.help("Cost basis not entered") } else { holding };
        let id = h.id;
        let label = h.label().to_owned();
        let cost_el = match h.cost {
            Some(c) => text(c.format(sym)).font(theme::tabular(k.ty.ui)).color(k.c.text_base).single_line(),
            None => crate::ui::buttons::row_edit("Add cost").on_press(move |s: &mut App, tx: &mut Tx| s.open_edit_holding_cost(id, tx)).build(k)
                .label(format!("Add cost for {label}")).key(format!("networth/holdings/add-cost-{id}")),
        };
        let gain_el = gain(h).map_or_else(dash, |g| MoneyText::new(g, sym).change().style(theme::tabular(k.ty.ui)).build(k));
        let cost = row().key(format!("networth/holdings/cost-{id}")).w_full().h(56.0).gap(12.0).items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .role("button").focusable(true).press_on_return().cursor(rune::Cursor::Pointer).hover_fill(k.c.hover)
            .label(format!("Edit cost for {}", h.label()))
            .description(if h.cost.is_none() { "Cost basis not entered".to_owned() } else { String::new() })
            .on_press(move |s: &mut App, tx: &mut Tx| s.open_edit_holding_cost(id, tx))
            .child(cell(0, holding, false))
            .child(cell(1, text(h.value.format(sym)).font(theme::tabular(k.ty.ui)).color(k.c.text_base).single_line(), true))
            .child(cell(2, cost_el, true))
            .child(cell(3, gain_el, true));
        t = t.child(k.focus_ring(crate::ui::describe_row(cost), 2.0, 1.0));
    }
    if !sym.is_hidden() && al.unallocated.is_positive() {
        t = t.child(row().key("networth/holdings/cost-unallocated").w_full().h(56.0).gap(12.0).items_center()
            .child(cell(0, lead(k, unallocated, "Unallocated", "Remaining balance"), false))
            .child(cell(1, text(al.unallocated.format(sym)).font(theme::tabular(k.ty.ui)).color(k.c.text_base), true))
            .child(cell(2, dash(), true)).child(cell(3, dash(), true)));
    }
    t
}

impl App {
    /// A row (or Add cost) of Cost and gain: Edit holding with the cost field focused.
    pub fn open_edit_holding_cost(&mut self, id: crate::model::HoldingId, tx: &mut Tx) {
        let Some(h) = self.data.holdings.iter().find(|h| h.id == id) else { return };
        self.networth.holding = Some(HoldingForm::edit(h));
        tx.focus_when_shown("networth/holding/cost", true);
    }
}
