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
use self::detail::{no_positive_view, overflow_view, refund_key, refund_section};
use crate::app::App;
use crate::instant::PickNow;
use crate::model::book::plural;
use crate::model::expenses::Scope;
use crate::model::flow::{FlowData, FlowItem, FlowKind, pack_ribbons};
use crate::model::periods::{is_whole_month, range_words};
use crate::model::spending::Window;
use crate::model::{Data, Date};
use crate::ui::layout::{text_width, widest_figure};
use crate::ui::{MoneyText, badges, chip, headline_label, icons, theme};

/// Transient UI state for Spending's Flow view (session-only, never saved).
#[derive(Default)]
pub struct State {
    /// Whether By category shows Flow instead of Bars.
    pub on: bool,
    /// Whether the overflow list ("N more categories") is open.
    pub overflow: bool,
    /// Utilities only was entered by clicking Utilities in Flow, so Escape returns to All.
    pub utilities_drill: bool,
    /// Hovered ribbon or row.
    pub hover: Option<FlowKind>,
    /// Keyboard-focused row.
    pub focus: Option<FlowKind>,
}

/// The Bars / Flow segmented control in By category's heading.
pub fn mode_switch(s: &App, k: &Kit) -> El {
    let labels = ["Bars", "Flow"];
    SegmentedControl::new(&labels, Some(usize::from(s.expenses.flow.on)))
        .label("Category view")
        .width(Some(theme::segments_width(k, &labels)))
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| s.set_expenses_flow(i == 1))
        .build(&theme::segments(k))
        .key("expenses/by-category-mode")
}

/// The By category heading bar shown above Flow.
pub fn header(s: &App, k: &Kit) -> El {
    row().key("expenses/flow/header").w_full().min_h(30.0).items_center().gap(8.0)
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

fn source_title(has_refunds: bool, scope: Scope) -> &'static str {
    if has_refunds { "Before net refunds" } else if scope == Scope::Utilities { "Total utilities" } else { "Total spent" }
}

pub(super) fn item_spoken(item: &FlowItem, sym: &str, has_refunds: bool) -> String {
    let action = match item.kind {
        FlowKind::Utilities => "Show utility categories",
        FlowKind::More => "Show categories",
        FlowKind::Category(_) => "Show bills",
    };
    let of = if has_refunds { "of positive categories" } else { "of spending" };
    format!("{}, {}, {} {of}, {}, {action}", item.label, item.amount.format(sym), item.share_words(), plural(item.bills, "bill"))
}

/// Full-width Flow section for Spending (diagram, refund line, or overflow list).
pub fn section(s: &App, d: &Data, k: &Kit, w: &Window, layout: crate::ui::Layout) -> El {
    let page_w = layout.width;
    let tiny = page_w < 682.0;
    let roomy = layout.roomy();
    let max_rows = if tiny { 8 } else if roomy { 12 } else { 9 };
    let flow = d.spending_flow(w.full, s.expenses.scope, max_rows);

    if s.expenses.flow.overflow && !flow.overflow.is_empty() {
        return overflow_view(s, k, &flow, tiny, roomy);
    }

    let sym = s.symbol();
    let caption = period_caption(d, w, s.expenses.scope, s.today);
    let has_refunds = !flow.refunds.is_empty();
    let region_label = region_summary(s, &flow, &caption, sym);

    if flow.items.is_empty() {
        return no_positive_view(s, k, &flow, &caption, &region_label, tiny);
    }

    let min_row = if tiny { 32.0 } else if roomy { 43.0 } else { 36.0 };
    let gap = if tiny { 9.0 } else if roomy { 15.0 } else { 12.0 };
    let name_size = if tiny { 13.3 } else if roomy { 16.0 } else { 14.5 };
    let share_size = if tiny { 12.0 } else if roomy { 15.0 } else { 13.5 };
    let total_size = if tiny { 24.0 } else if roomy { 43.0 } else { 32.0 };
    let label_size = if tiny { 13.2 } else if roomy { 16.0 } else { 14.0 };
    let caption_size = if tiny { 12.3 } else if roomy { 14.0 } else { 13.0 };

    let refund_h = if !has_refunds { 0.0 } else if tiny { 64.0 } else { 52.0 };
    let base_h = if tiny { 368.0 } else if roomy { layout.size(554.0, 620.0) } else { 378.0 };
    let cap_h = match flow.items.len() {
        1 => base_h.min(200.0),
        2 => base_h.min(280.0),
        _ => base_h,
    };
    let chart_h = (cap_h - refund_h).max(flow.items.len() as f32 * min_row + 4.0);

    let amount_font = theme::tabular(theme::body(name_size, 570.0, name_size + 5.0));
    let share_font = theme::tabular(theme::body(share_size, 460.0, share_size + 4.0));
    let amount_w = widest_figure(flow.items.iter().map(|i| MoneyText::new(i.amount, sym).compact_if_huge().shown()), amount_font)
        .max(if tiny { 64.0 } else { 76.0 });
    let share_w = text_width("100.0%", share_font) + 2.0;
    let icon_room = if tiny { 0.0 } else if roomy { 44.0 } else { 36.0 };
    let chev_w = if roomy { 14.0 } else { 12.0 };
    let min_name_w = if tiny { 90.0 } else if roomy { 150.0 } else { 108.0 };
    let row_px = if tiny { 4.0 } else { 8.0 };
    let row_gap = if tiny { 6.0 } else { 10.0 };
    let right_min = 6.0 + 2.0 * row_px + icon_room + min_name_w + 3.0 * row_gap + amount_w + share_w + chev_w;
    let right_base: f32 = if tiny { 252.0 } else if roomy { 444.0 } else { 342.0 };
    let right_w = right_base.max(right_min).min(page_w * 0.56).round();

    let left_base: f32 = if tiny { 152.0 } else if roomy { 302.0 } else { 206.0 };
    let left_w = left_base.min((page_w - right_w - 120.0).max(112.0)).round();
    let ribbon_w = (page_w - left_w - right_w).max(100.0);
    let avail_name_w = (right_w - 6.0 - 2.0 * row_px - icon_room - 3.0 * row_gap - amount_w - share_w - chev_w).max(40.0);

    let cents: Vec<i64> = flow.items.iter().map(|i| i.amount.cents()).collect();
    let packed = pack_ribbons(&cents, chart_h, min_row, gap, 0.88);
    let active = s.expenses.flow.hover.or(s.expenses.flow.focus);

    let mut nav_keys: Vec<String> = flow.items.iter().map(|i| row_key(i.kind)).collect();
    nav_keys.extend(flow.refunds.iter().map(|r| refund_key(r.kind)));
    let nav_keys = Rc::new(nav_keys);

    let left = source_column(s, k, &flow, &caption, left_w, chart_h, label_size, total_size, caption_size);
    let middle = ribbons(k, &flow.items, packed.clone(), ribbon_w, chart_h, active);

    let row_h = (min_row - 1.0).max(28.0);
    let mut labels = el().key("expenses/flow/rows").w(right_w).h(chart_h);
    for (i, (item, geom)) in flow.items.iter().zip(&packed.ribbons).enumerate() {
        let color = swatch(k, item.kind, &item.match_name, i);
        let top = (geom.center_y - row_h * 0.5).clamp(0.0, (chart_h - row_h).max(0.0));
        let row_el = category_row(
            s, k, item, color, i, nav_keys.clone(), has_refunds, tiny, roomy, row_h,
            name_size, avail_name_w, amount_font, amount_w, share_font, share_w, chev_w,
        );
        labels = labels.child(row_el.w(right_w - 6.0).absolute(6.0, top));
    }

    let diagram = row().key("expenses/flow/diagram").w_full().h(chart_h).items_start()
        .child(left).child(middle).child(labels);

    let mut body = col().key("expenses/flow").role("region").label(region_label).w_full()
        .gap(if tiny { 10.0 } else { 14.0 })
        .child(header(s, k))
        .child(diagram);
    if has_refunds {
        body = body.child(refund_section(s, k, &flow, nav_keys, flow.items.len(), tiny));
    }
    body
}

fn region_summary(s: &App, flow: &FlowData, caption: &str, sym: &str) -> String {
    let scope_words = if s.expenses.scope == Scope::Utilities { "utilities only, " } else { "" };
    let tags_words = if s.expenses.tags.is_active() { format!("tagged {}, ", s.expenses.tags.words()) } else { String::new() };
    if !flow.refunds.is_empty() && !flow.items.is_empty() {
        format!(
            "Spending flow, {caption}, {scope_words}{tags_words}before net refunds {}, total spent {}",
            flow.positive_total.format(sym), flow.net_total.format(sym)
        )
    } else {
        format!("Spending flow, {caption}, {scope_words}{tags_words}total spent {}", flow.net_total.format(sym))
    }
}

#[allow(clippy::too_many_arguments)]
fn source_column(
    s: &App, k: &Kit, flow: &FlowData, caption: &str,
    width: f32, height: f32, label_size: f32, total_size: f32, caption_size: f32,
) -> El {
    let sym = s.symbol();
    let title = source_title(!flow.refunds.is_empty(), s.expenses.scope);
    let exact = flow.positive_total.format(sym);
    let compact = flow.positive_total.format_compact(sym);
    let amount = headline_label(k, Some(flow.positive_total), &exact, &compact, (width - 14.0).max(80.0), total_size);
    let mut box_el = col().key("expenses/flow/total").w(width).h(height).pr(14.0).justify_center().gap(4.0)
        .child(text(title).font(theme::body(label_size, 510.0, label_size + 5.0)).color(k.c.text_muted).single_line())
        .child(amount)
        .child(text(caption.to_owned()).font(theme::body(caption_size, 455.0, caption_size + 5.0)).color(k.c.text_muted).wrap());
    if s.expenses.tags.is_active() {
        box_el = box_el.child(tag_line(s, k, caption_size, width - 14.0));
    }
    box_el
}

fn tag_line(s: &App, k: &Kit, font_size: f32, max_w: f32) -> El {
    let join = if s.expenses.tags.all { "and" } else { "or" };
    let mut line = row().key("expenses/flow/tags").w_full().mt(4.0).gap(4.0).items_center().flex_wrap()
        .child(text("Tagged").font(theme::body(font_size - 0.5, 480.0, font_size + 4.0)).color(k.c.text_muted));
    for (i, t) in s.expenses.tags.tags.iter().enumerate() {
        if i > 0 {
            line = line.child(text(join).font(theme::body(font_size - 0.5, 450.0, font_size + 4.0)).color(k.c.text_muted));
        }
        line = line.child(
            chip::Chip::<App>::new(t.clone()).max_width((max_w - 20.0).max(72.0)).build(k)
                .key(format!("expenses/flow/tag-{}", crate::model::tags::tag_key(t))),
        );
    }
    line
}

#[allow(clippy::too_many_arguments)]
fn category_row(
    s: &App, k: &Kit, item: &FlowItem, color: Color, nav_index: usize, nav_keys: Rc<Vec<String>>,
    has_refunds: bool, tiny: bool, roomy: bool, row_h: f32, name_size: f32, avail_name_w: f32,
    amount_font: rune::TextStyle, amount_w: f32, share_font: rune::TextStyle, share_w: f32, chev_w: f32,
) -> El {
    let sym = s.symbol();
    let kind = item.kind;
    let hot = s.expenses.flow.hover == Some(kind) || s.expenses.flow.focus == Some(kind);
    let focused = s.expenses.flow.focus == Some(kind);
    let selected = matches!(kind, FlowKind::Category(id) if s.expenses.category == Some(id));

    let mut content = row().key(row_key(kind)).h(row_h).px(if tiny { 4.0 } else { 8.0 }).gap(if tiny { 6.0 } else { 10.0 })
        .items_center().radius(7.0).role("button").focusable(true).press_on_return().cursor(Cursor::Pointer)
        .label(item_spoken(item, sym, has_refunds));

    if hot {
        content = content.fill(theme::selected(k));
    } else if selected {
        content = content.fill(theme::selected(k).alpha(0.65));
    }
    if focused {
        content = content.border(1.7, k.c.border_focus);
    } else if selected {
        content = content.border(1.0, k.c.border_focus.alpha(0.45));
    }

    if !tiny {
        let disc_side = if roomy { 32.0 } else { 26.0 };
        let icon_side = if roomy { 18.0 } else { 15.0 };
        let wash = color.alpha(if k.dark { 0.15 } else { 0.10 });
        content = content.child(
            row().size(disc_side, disc_side).center().radius(disc_side * 0.5).fill(wash).a11y_hidden()
                .child(icon(badges::category_icon(&item.match_name), icon_side).color(color).a11y_hidden()),
        );
    }

    let name_font = theme::body(name_size, if hot || selected { 650.0 } else { 510.0 }, name_size + 5.0);
    let display_name = if kind == FlowKind::More && text_width(&item.label, name_font) > avail_name_w {
        item.label.trim_end_matches(" categories").to_owned()
    } else {
        item.label.clone()
    };
    let amount_el = MoneyText::new(item.amount, sym).compact_if_huge().style(amount_font).column(k, amount_w);
    let share_el = text(item.share_words()).font(share_font).color(k.c.text_muted).align(Align::End).w(share_w).single_line();

    content
        .child(text(display_name).font(name_font).color(k.c.text_base).single_line().truncate().help_when_truncated(item.label.clone()).grow(1.0).w(0.0).min_w(0.0))
        .child(amount_el)
        .child(share_el)
        .child(icon(&icons::CHEVRON_RIGHT, chev_w).color(k.c.icon_muted).a11y_hidden())
        .on_hover_change(move |s: &mut App, inside: bool, tx: &mut Tx| {
            let next = if inside { Some(kind) } else if s.expenses.flow.hover == Some(kind) { None } else { s.expenses.flow.hover };
            if s.expenses.flow.hover == next { tx.live_only(); } else { s.expenses.flow.hover = next; }
        })
        .on_focus_change(move |s: &mut App, is_focused: bool, _| {
            if is_focused { s.expenses.flow.focus = Some(kind); } else if s.expenses.flow.focus == Some(kind) { s.expenses.flow.focus = None; }
        })
        .on_press(move |s: &mut App, tx: &mut Tx| s.activate_flow_item(kind, tx))
        .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| row_key_nav(s, ev, tx, kind, nav_index, &nav_keys))
}

pub(super) fn row_key_nav(s: &mut App, ev: &KeyEvent, tx: &mut Tx, kind: FlowKind, index: usize, keys: &[String]) -> bool {
    if ev.mods != Mods::default() {
        return false;
    }
    match &ev.key {
        Key::Text(t) if t == " " => {
            s.activate_flow_item(kind, tx);
            true
        }
        Key::Down | Key::Right if !keys.is_empty() => {
            tx.focus(keys[(index + 1) % keys.len()].clone(), true);
            true
        }
        Key::Up | Key::Left if !keys.is_empty() => {
            tx.focus(keys[(index + keys.len() - 1) % keys.len()].clone(), true);
            true
        }
        Key::Home if !keys.is_empty() => {
            tx.focus(keys[0].clone(), true);
            true
        }
        Key::End if !keys.is_empty() => {
            tx.focus(keys[keys.len() - 1].clone(), true);
            true
        }
        _ => false,
    }
}

impl App {
    /// Switches Spending's By category view between Bars and Flow.
    pub fn set_expenses_flow(&mut self, on: bool) {
        self.expenses.flow.on = on;
        self.expenses.flow.overflow = false;
        self.expenses.flow.hover = None;
        self.expenses.flow.focus = None;
        if !on {
            self.expenses.flow.utilities_drill = false;
        }
    }

    /// Click, Return or Space on a Flow row or ribbon.
    pub fn activate_flow_item(&mut self, kind: FlowKind, tx: &mut Tx) {
        match kind {
            FlowKind::Utilities => {
                self.expenses.flow.utilities_drill = true;
                self.expenses.flow.overflow = false;
                self.expenses.flow.hover = None;
                self.expenses.flow.focus = None;
                self.set_expense_scope(Scope::Utilities);
                self.land_switch(tx);
            }
            FlowKind::More => {
                self.expenses.flow.overflow = true;
                self.expenses.flow.hover = None;
                self.expenses.flow.focus = None;
                self.land_switch(tx);
                tx.focus_when_shown("expenses/flow/back", true);
            }
            FlowKind::Category(id) => {
                self.expenses.category = Some(id);
                self.expenses.grid_tab = false;
                self.expenses.payees_tab = false;
                self.expenses.payee = None;
                self.expenses.bills.clear_selection();
                self.land_switch(tx);
                tx.scroll_into_view("expenses/lower");
            }
        }
    }

    /// Leaves the overflow category list and returns focus to the overflow row.
    pub fn close_flow_overflow(&mut self, tx: &mut Tx) {
        self.expenses.flow.overflow = false;
        self.expenses.flow.hover = None;
        self.expenses.flow.focus = None;
        self.land_switch(tx);
        tx.focus_when_shown("expenses/flow/more", true);
    }

    /// Leaves the Utilities drill entered from Flow and returns focus to the Utilities row.
    pub fn leave_flow_utilities(&mut self, tx: &mut Tx) {
        self.expenses.flow.utilities_drill = false;
        self.set_expense_scope(Scope::All);
        self.land_switch(tx);
        tx.focus_when_shown("expenses/flow/utilities", true);
    }
}
