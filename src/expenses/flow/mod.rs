//! Spending Flow: one total on the left splitting into category ribbons on the right.
//!
//! All arithmetic and single-scale ribbon packing live in `model::flow`. This module lays out
//! the diagram; `canvas` draws the ribbons and hit-tests them, and `detail` lays out net
//! refunds, the no-positive-streams state, and the "More categories" overflow list.

mod canvas;
mod detail;

use std::rc::Rc;

use rune::{Align, Color, Cursor, El, Key, KeyEvent, Mods, Tx, col, el, icon, row, text};
use rune_kit::{Kit, SegmentedControl};

use self::canvas::{ribbons, swatch};
use self::detail::{no_positive_view, overflow_key, overflow_view, refund_key, refund_section, region_summary, source_column, source_min_height};
use crate::app::App;
use crate::instant::PickNow;
use crate::model::book::plural;
use crate::model::expenses::Scope;
use crate::model::flow::{FlowItem, FlowKind, pack_ribbons};
use crate::model::periods::{is_whole_month, range_words};
use crate::model::spending::Window;
use crate::model::{CategoryId, Data, Date};
use crate::ui::layout::{text_width, widest_figure};
use crate::ui::{MoneyText, badges, icons, theme};

/// Which Flow list a row or ribbon was activated from, so Escape returns to the same row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowSource {
    Diagram,
    Refund,
    Overflow,
}

/// Transient UI state for Spending's Flow view (session-only, never saved).
pub struct State {
    /// Whether By category shows Flow instead of Bars.
    pub on: bool,
    /// Whether the overflow list ("N more categories") is open.
    pub overflow: bool,
    /// Where Utilities only was entered from in Flow, so Escape returns there.
    pub utilities_drill: Option<RowSource>,
    /// Hovered ribbon or row.
    pub hover: Option<FlowKind>,
    /// Whether `hover` came from the ribbon canvas (so leaving a row doesn't clear canvas hover and vice versa).
    pub(super) hover_on_canvas: bool,
    /// Keyboard-focused row (only set when focus ring is visible).
    pub focus: Option<FlowKind>,
    /// Category filter opened from a Flow row, so Escape focuses and scrolls that row back into view.
    pub category_from: Option<(CategoryId, RowSource)>,
    /// Last rendered row cap (`max_rows_for`), so `back_step` agrees with the view.
    max_rows: std::cell::Cell<usize>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            on: false,
            overflow: false,
            utilities_drill: None,
            hover: None,
            hover_on_canvas: false,
            focus: None,
            category_from: None,
            max_rows: std::cell::Cell::new(9),
        }
    }
}

/// How many positive rows Flow draws before folding the rest into "More categories".
pub fn max_rows_for(layout: crate::ui::Layout) -> usize {
    if layout.width < 682.0 { 8 } else if layout.roomy() { 12 } else { 9 }
}

impl State {
    pub(crate) fn clear_hover(&mut self) {
        self.hover = None;
        self.hover_on_canvas = false;
    }

    /// Closes the overflow list and clears transient hover/focus highlights.
    pub fn close_overflow(&mut self) {
        self.overflow = false;
        self.clear_hover();
        self.focus = None;
    }
}

/// The Bars / Flow segmented control in By category's heading.
pub fn mode_switch(s: &App, k: &Kit) -> El {
    let labels = ["Bars", "Flow"];
    SegmentedControl::new(&labels, Some(usize::from(s.expenses.flow.on)))
        .label("Category view")
        .width(Some(theme::segments_width(k, &labels)))
        .on_pick_now(|s: &mut App, i: usize, tx: &mut Tx| s.switch_expenses_flow(i == 1, tx))
        .build(&theme::segments(k))
        .key("expenses/by-category-mode")
}

/// The By category heading bar shown above Flow.
pub fn header(s: &App, k: &Kit) -> El {
    row().key("expenses/flow/header").w_full().min_h(32.0).items_center().gap(8.0)
        .child(text("By category").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
        .child(mode_switch(s, k))
}

fn row_key(kind: FlowKind) -> String {
    match kind {
        FlowKind::Category(id) => format!("expenses/flow/cat-{id}"),
        FlowKind::Utilities => "expenses/flow/utilities".to_owned(),
        FlowKind::More => "expenses/flow/more".to_owned(),
    }
}

/// Period caption shown under the left total: `Through Nov 20`, `November 2026`, `2025`, or the
/// date range.
fn period_caption(d: &Data, w: &Window, scope: Scope, today: Date) -> String {
    if let Some(year) = w.year() {
        if w.to_date && !d.bills_in(w.full, scope).any(|b| b.date > today) {
            return format!("Through {}", super::summary::day(today));
        }
        return year.to_string();
    }
    if is_whole_month(w.full) {
        return format!("{} {}", w.full.from.month_long(), w.full.from.year());
    }
    range_words(w.full)
}

pub(super) fn item_spoken(item: &FlowItem, sym: crate::model::MoneyFmt<'_>, has_refunds: bool) -> String {
    let action = match item.kind {
        FlowKind::Utilities => "Show utility categories",
        FlowKind::More => "Show categories",
        FlowKind::Category(_) => "Show bills",
    };
    let of = if has_refunds { "of positive categories" } else { "of spending" };
    format!("{}, {}, {} {of}, {}, {action}", item.label, item.amount.format(sym), sym.mask_text(item.share_words()), plural(item.bills, "bill"))
}

/// Full-width Flow section for Spending (diagram, refund line, or overflow list).
pub fn section(s: &App, d: &Data, k: &Kit, w: &Window, layout: crate::ui::Layout) -> El {
    let page_w = layout.width;
    let tiny = page_w < 682.0;
    let roomy = layout.roomy();
    let max_rows = max_rows_for(layout);
    s.expenses.flow.max_rows.set(max_rows);
    let mut flow = d.spending_flow(w.full, s.expenses.scope, max_rows);
    let sym = s.money_fmt();
    if sym.is_hidden() { detail::fold_refunds_for_privacy(d, w.full, s.expenses.scope, &mut flow, max_rows); }

    if s.expenses.flow.overflow && !flow.overflow.is_empty() {
        return overflow_view(s, k, &flow, tiny, roomy);
    }

    let caption = period_caption(d, w, s.expenses.scope, s.today);
    let has_refunds = !flow.refunds.is_empty();
    let region_label = region_summary(s, &flow, &caption, sym);

    if flow.items.is_empty() {
        return no_positive_view(s, k, &flow, &caption, &region_label, page_w, tiny);
    }

    let min_row = if tiny { 32.0 } else if roomy { 43.0 } else { 36.0 };
    let gap = if tiny { 8.0 } else if roomy { 16.0 } else { 12.0 };
    let name_font = if tiny { k.ty.ui_medium } else if roomy { theme::SECTION_TITLE } else { theme::CARD_LABEL };
    let total_size = if tiny { 24.0 } else if roomy { theme::HEADLINE.size } else { 32.0 };
    let amount_font = theme::tabular(name_font);
    let share_font = theme::tabular(if tiny { k.ty.small } else { k.ty.ui });
    let amount_w = widest_figure(flow.items.iter().map(|i| MoneyText::new(i.amount, sym).compact_if_huge().shown()), amount_font)
        .max(if tiny { 64.0 } else { 76.0 });
    let share_w = text_width("100.0%", share_font) + 2.0;
    let icon_room = if tiny { 0.0 } else if roomy { 40.0 } else { 32.0 };
    let chev_w = 12.0;
    let min_name_w = if tiny { 90.0 } else if roomy { 150.0 } else { 108.0 };
    let row_px = if tiny { 4.0 } else { 8.0 };
    let row_gap = if tiny { 4.0 } else { 8.0 };
    let right_min = 8.0 + 2.0 * row_px + icon_room + min_name_w + 3.0 * row_gap + amount_w + share_w + chev_w;
    let right_base: f32 = if tiny { 252.0 } else if roomy { 444.0 } else { 342.0 };
    let min_ribbon_w: f32 = if tiny { 56.0 } else { 100.0 };
    let right_w = right_base.max(right_min)
        .min((page_w * 0.56).min((page_w - 96.0 - min_ribbon_w).max(160.0))).round();

    let left_base: f32 = if tiny { 152.0 } else if roomy { 302.0 } else { 206.0 };
    let left_w = left_base.min((page_w - right_w - min_ribbon_w).max(96.0)).round();
    let ribbon_w = (page_w - left_w - right_w).max(min_ribbon_w);
    let avail_name_w = (right_w - 8.0 - 2.0 * row_px - icon_room - 3.0 * row_gap - amount_w - share_w - chev_w).max(40.0);

    let refund_h = if !has_refunds { 0.0 } else if tiny { 64.0 } else { 52.0 };
    let base_h = if tiny { 368.0 } else if roomy { layout.size(554.0, 620.0) } else { 378.0 };
    let cap_h = match flow.items.len() {
        1 => base_h.min(200.0),
        2 => base_h.min(280.0),
        _ => base_h,
    };
    let left_h = source_min_height(s, k, &flow, &caption, left_w, total_size);
    let chart_h = (cap_h - refund_h).max(flow.items.len() as f32 * min_row + 4.0).max(left_h);

    let cents: Vec<i64> = if sym.is_hidden() {
        vec![1; flow.items.len()]
    } else {
        flow.items.iter().map(|i| i.amount.cents()).collect()
    };
    let packed = pack_ribbons(&cents, chart_h, min_row, gap, 0.88);
    let active = s.expenses.flow.hover.or(s.expenses.flow.focus);

    let mut nav_keys: Vec<String> = flow.items.iter().map(|i| row_key(i.kind)).collect();
    nav_keys.extend(flow.refunds.iter().map(|r| refund_key(r.kind)));
    let nav_keys = Rc::new(nav_keys);

    let left = source_column(s, k, &flow, &caption, left_w, chart_h, total_size);
    let middle = if sym.is_hidden() {
        crate::ui::privacy::chart_hidden_sized(k, "expenses/flow/ribbons", "Spending flow", ribbon_w, chart_h)
    } else {
        ribbons(k, &flow.items, packed.clone(), ribbon_w, chart_h, s.expenses.flow.hover, active)
    };

    let row_h = (min_row - 1.0).max(28.0);
    let mut labels = el().key("expenses/flow/rows").w(right_w).h(chart_h);
    for (i, (item, geom)) in flow.items.iter().zip(&packed.ribbons).enumerate() {
        let color = swatch(k, item.kind, &item.match_name, i);
        let top = (geom.center_y - row_h * 0.5).clamp(0.0, (chart_h - row_h).max(0.0));
        let row_el = category_row(
            s, k, item, color, i, nav_keys.clone(), has_refunds, tiny, roomy, row_h,
            name_font, avail_name_w, amount_font, amount_w, share_font, share_w, chev_w,
        );
        labels = labels.child(row_el.w(right_w - 8.0).absolute(8.0, top));
    }

    let diagram = row().key("expenses/flow/diagram").w_full().h(chart_h).items_start()
        .child(left).child(middle).child(labels);

    let mut body = col().key("expenses/flow").role("region").label(region_label).w_full()
        .gap(if tiny { 8.0 } else { 12.0 })
        .child(header(s, k))
        .child(diagram);
    if has_refunds {
        body = body.child(refund_section(s, k, &flow, nav_keys, flow.items.len(), tiny));
    }
    body
}

#[allow(clippy::too_many_arguments)]
fn category_row(
    s: &App, k: &Kit, item: &FlowItem, color: Color, nav_index: usize, nav_keys: Rc<Vec<String>>,
    has_refunds: bool, tiny: bool, roomy: bool, row_h: f32, name_font: rune::TextStyle, avail_name_w: f32,
    amount_font: rune::TextStyle, amount_w: f32, share_font: rune::TextStyle, share_w: f32, chev_w: f32,
) -> El {
    let sym = s.money_fmt();
    let kind = item.kind;
    let active = s.expenses.flow.hover.or(s.expenses.flow.focus);
    let hot = active == Some(kind);
    let focused = s.expenses.flow.focus == Some(kind);
    let selected = matches!(kind, FlowKind::Category(id) if s.expenses.category == Some(id));

    let mut content = row().key(row_key(kind)).h(row_h).px(if tiny { 4.0 } else { 8.0 }).gap(if tiny { 4.0 } else { 8.0 })
        .items_center().radius(8.0).role("button").focusable(true).no_focus_ring().press_on_return().cursor(Cursor::Pointer)
        .label(item_spoken(item, sym, has_refunds));

    if hot {
        content = content.fill(theme::selected(k));
    } else if selected {
        content = content.fill(theme::selected(k).alpha(0.65));
    }
    if focused {
        content = content.border(2.0, k.c.border_focus);
    } else if selected {
        content = content.border(1.0, k.c.border_focus.alpha(0.45));
    }

    if !tiny {
        let disc_side = if roomy { 32.0 } else { 24.0 };
        let icon_side = if roomy { 20.0 } else { 16.0 };
        let wash = color.alpha(if k.dark { 0.15 } else { 0.10 });
        content = content.child(
            row().size(disc_side, disc_side).center().radius(disc_side * 0.5).fill(wash).a11y_hidden()
                .child(icon(badges::category_icon(&item.match_name), icon_side).color(color).a11y_hidden()),
        );
    }

    let display_name = if kind == FlowKind::More && text_width(&item.label, name_font) > avail_name_w {
        item.label.trim_end_matches(" categories").to_owned()
    } else {
        item.label.clone()
    };
    let amount_el = MoneyText::new(item.amount, sym).compact_if_huge().style(amount_font).column(k, amount_w);
    let share_el = text(sym.mask_text(item.share_words())).font(share_font).color(k.c.text_muted).align(Align::End).w(share_w).single_line();

    content
        .child(text(display_name).font(name_font).color(k.c.text_base).single_line().truncate().help_when_truncated(item.label.clone()).grow(1.0).w(0.0).min_w(0.0))
        .child(amount_el)
        .child(share_el)
        .child(icon(&icons::CHEVRON_RIGHT, chev_w).color(k.c.icon_muted).a11y_hidden())
        .on_pointer_move_local(move |s: &mut App, _, tx: &mut Tx| {
            if s.expenses.flow.hover == Some(kind) && !s.expenses.flow.hover_on_canvas {
                tx.live_only();
            } else {
                s.expenses.flow.hover = Some(kind);
                s.expenses.flow.hover_on_canvas = false;
            }
        })
        .on_hover_change(move |s: &mut App, inside: bool, tx: &mut Tx| {
            if !inside && !s.expenses.flow.hover_on_canvas && s.expenses.flow.hover == Some(kind) {
                s.expenses.flow.hover = None;
            } else {
                tx.live_only();
            }
        })
        .on_focus_change(move |s: &mut App, is_focused: bool, tx: &mut Tx| {
            let next = if is_focused && tx.focus_visible() {
                Some(kind)
            } else if s.expenses.flow.focus == Some(kind) {
                None
            } else {
                s.expenses.flow.focus
            };
            let clear_hover = is_focused && tx.focus_visible() && s.expenses.flow.hover.is_some();
            if s.expenses.flow.focus == next && !clear_hover {
                tx.live_only();
            } else {
                s.expenses.flow.focus = next;
                if clear_hover {
                    s.expenses.flow.clear_hover();
                }
            }
        })
        .on_press(move |s: &mut App, tx: &mut Tx| s.activate_flow_item(kind, RowSource::Diagram, tx))
        .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| row_key_nav(s, ev, tx, kind, RowSource::Diagram, nav_index, &nav_keys))
}

pub(super) fn row_key_nav(s: &mut App, ev: &KeyEvent, tx: &mut Tx, kind: FlowKind, source: RowSource, index: usize, keys: &[String]) -> bool {
    if ev.mods != Mods::default() {
        return false;
    }
    let next = match &ev.key {
        Key::Text(t) if t == " " => {
            s.activate_flow_item(kind, source, tx);
            return true;
        }
        Key::Down | Key::Right if !keys.is_empty() => &keys[(index + 1) % keys.len()],
        Key::Up | Key::Left if !keys.is_empty() => &keys[(index + keys.len() - 1) % keys.len()],
        Key::Home if !keys.is_empty() => &keys[0],
        Key::End if !keys.is_empty() => &keys[keys.len() - 1],
        _ => return false,
    };
    s.expenses.flow.clear_hover();
    if source == RowSource::Diagram && next == &keys[index] {
        s.expenses.flow.focus = Some(kind);
    }
    tx.focus(next.clone(), true);
    tx.scroll_into_view_in("expenses/page", next.clone());
    true
}

impl App {
    /// Whether Flow's "More categories" overflow list is actually on screen (for `back_step`,
    /// matching `flow::section`).
    pub fn flow_overflow_shown(&self) -> bool {
        let ui = &self.expenses;
        if self.route != crate::app::Route::Expenses
            || ui.view != super::View::Spending
            || !ui.flow.on
            || !ui.flow.overflow
        {
            return false;
        }
        let tagged = ui.tags.is_active().then(|| self.data.tagged(&ui.tags));
        let d = tagged.as_ref().unwrap_or(&self.data);
        let (period, max_rows) = (d.window(ui.choice(self.today), self.today).full, ui.flow.max_rows.get());
        let mut flow = d.spending_flow(period, ui.scope, max_rows);
        if self.hide_amounts { detail::fold_refunds_for_privacy(d, period, ui.scope, &mut flow, max_rows); }
        !flow.overflow.is_empty()
    }

    /// Switches Spending's By category view between Bars and Flow.
    pub fn set_expenses_flow(&mut self, on: bool) {
        self.expenses.flow.on = on;
        self.expenses.flow.close_overflow();
        self.expenses.flow.category_from = None;
        if !on {
            self.expenses.flow.utilities_drill = None;
        }
    }

    /// Switches Bars/Flow from the heading control, keeping By category in view and focus on
    /// the switch when it was there.
    pub fn switch_expenses_flow(&mut self, on: bool, tx: &mut Tx) {
        let keep_focus = tx.focus_within("expenses/by-category-mode");
        let ring = tx.focus_visible() || tx.by_keys();
        self.set_expenses_flow(on);
        if on {
            tx.scroll_into_view_in("expenses/page", "expenses/flow");
            tx.scroll_into_view_in("expenses/page", "expenses/flow/header");
        } else {
            tx.scroll_into_view_in("expenses/page", "expenses/yoy");
            tx.scroll_into_view_in("expenses/page", "expenses/yoy-total");
        }
        if keep_focus {
            tx.focus_when_shown_in("expenses/by-category-mode", format!("segment{}", usize::from(on)), ring);
        }
    }

    /// Click, Return or Space on a Flow row or ribbon.
    pub fn activate_flow_item(&mut self, kind: FlowKind, source: RowSource, tx: &mut Tx) {
        match kind {
            FlowKind::Utilities => {
                let first_key = {
                    let tagged = self.expenses.tags.is_active().then(|| self.data.tagged(&self.expenses.tags));
                    let d = tagged.as_ref().unwrap_or(&self.data);
                    let period = d.window(self.expenses.choice(self.today), self.today).full;
                    let split = d.spending_flow(period, Scope::Utilities, self.expenses.flow.max_rows.get());
                    split.items.first().map(|i| row_key(i.kind))
                        .or_else(|| split.refunds.first().map(|r| if self.hide_amounts { row_key(r.kind) } else { refund_key(r.kind) }))
                };
                self.set_expense_scope(Scope::Utilities);
                self.expenses.flow.utilities_drill = Some(source);
                self.land_switch(tx);
                if let Some(key) = first_key {
                    tx.scroll_into_view_in("expenses/page", key.clone());
                    tx.focus_when_shown(key, tx.by_keys());
                }
                tx.scroll_into_view_in("expenses/page", "expenses/flow/header");
            }
            FlowKind::More => {
                self.expenses.flow.overflow = true;
                self.expenses.flow.clear_hover();
                self.expenses.flow.focus = None;
                self.land_switch(tx);
                tx.focus_when_shown("expenses/flow/back", tx.by_keys());
                tx.scroll_into_view_in("expenses/page", "expenses/flow/overflow-head");
                tx.scroll_into_view_in("expenses/page", "expenses/flow/back");
            }
            FlowKind::Category(id) => {
                self.expenses.category = Some(id);
                self.expenses.grid_tab = false;
                self.expenses.payees_tab = false;
                self.expenses.payee = None;
                self.expenses.search = rune::TextEdit::default();
                self.expenses.linked_only = false;
                self.expenses.bills.clear_selection();
                self.expenses.flow.category_from = Some((id, source));
                if !tx.by_keys() {
                    self.expenses.flow.focus = None;
                }
                self.land_switch(tx);
                super::bills::reveal_list(tx);
            }
        }
    }

    /// Clears the bill category filter on Escape, returning focus to the Flow row that opened it
    /// and bringing that row back into view.
    pub fn escape_bill_category(&mut self, tx: &mut Tx) {
        let back = self.expenses.flow.category_from.take()
            .filter(|(id, _)| self.expenses.flow.on && self.expenses.category == Some(*id));
        self.clear_bill_category();
        if let Some((id, source)) = back {
            let kind = FlowKind::Category(id);
            let key = match source {
                RowSource::Diagram => row_key(kind),
                RowSource::Refund => refund_key(kind),
                RowSource::Overflow => overflow_key(kind),
            };
            let by_keys = tx.by_keys();
            if by_keys {
                self.expenses.flow.clear_hover();
                if source == RowSource::Diagram && tx.focus_within(&key) {
                    self.expenses.flow.focus = Some(kind);
                }
            }
            tx.focus(key.clone(), by_keys);
            tx.scroll_into_view_in("expenses/page", key);
        }
    }

    /// Leaves the overflow category list and returns focus to the overflow row.
    pub fn close_flow_overflow(&mut self, tx: &mut Tx) {
        self.expenses.flow.close_overflow();
        self.land_switch(tx);
        tx.focus_when_shown("expenses/flow/more", tx.by_keys());
        tx.scroll_into_view_in("expenses/page", "expenses/flow/more");
    }

    /// Leaves the Utilities drill entered from Flow and returns focus to the row that opened it.
    pub fn leave_flow_utilities(&mut self, tx: &mut Tx) {
        let from = self.expenses.flow.utilities_drill.take();
        self.set_expense_scope(Scope::All);
        let focus_key = match from {
            Some(RowSource::Refund) => "expenses/flow/refund-utilities",
            Some(RowSource::Overflow) => {
                self.expenses.flow.overflow = true;
                "expenses/flow/overflow-utilities"
            }
            _ => "expenses/flow/utilities",
        };
        self.land_switch(tx);
        tx.focus_when_shown(focus_key, tx.by_keys());
        tx.scroll_into_view_in("expenses/page", focus_key);
    }
}
