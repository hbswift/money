//! Sankey ribbon drawing, category colour swatches, and pointer hit-testing for Spending Flow.

use std::rc::Rc;

use rune::{Color, Cursor, El, LineCap, Shape, StrokeStyle, Tx, canvas};
use rune_kit::Kit;

use super::RowSource;
use crate::app::App;
use crate::model::flow::{FlowItem, FlowKind, FlowLayout, RibbonGeom, cubic_point, hit_test};
use crate::ui::theme;

pub const LEFT_CAP_W: f32 = 8.0;
pub const RIGHT_CAP_W: f32 = 7.0;
pub const BEND: f32 = 0.48;
const CURVE_STEPS: usize = 48;

/// Colour for a Flow category matched by name (ignoring case and surrounding spaces) against
/// the default categories and Utilities; other names cycle through Money's series colours.
pub fn swatch(k: &Kit, kind: FlowKind, match_name: &str, index: usize) -> Color {
    if kind == FlowKind::More {
        return theme::pair(k, "#627f9c", "#9ab5c5");
    }
    match match_name.trim().to_ascii_lowercase().as_str() {
        "groceries" | "shopping" | "electricity" => theme::blue(k),
        "utilities" | "water" => theme::teal(k),
        "insurance" | "internet" => theme::violet(k),
        "housing" | "rent" | "gas" => theme::amber(k),
        "transport" | "transportation" => theme::pair(k, "#505bd1", "#9aaaff"),
        "health" | "phone" => theme::pair(k, "#cf407a", "#ff94b9"),
        "other" | "trash" => theme::pair(k, "#566b89", "#b2c4e0"),
        "subscriptions" => theme::pair(k, "#137c65", "#72d4b2"),
        _ => crate::ui::series_color(k, index),
    }
}

fn rect_outline(x: f32, y: f32, w: f32, h: f32) -> Vec<[f32; 2]> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

struct RibbonStyle {
    color: Color,
    strong: Color,
    base_alpha: f32,
    hot: bool,
    dim: bool,
}

fn draw_ribbon(mut shape: Shape, x0: f32, x1: f32, r: &RibbonGeom, style: RibbonStyle) -> Shape {
    let (sy, ry, h) = (r.source_y, r.right_y, r.height);
    if h <= 0.0 || x1 <= x0 {
        return shape;
    }
    let stream_alpha = if style.hot { 0.84 } else if style.dim { style.base_alpha * 0.29 } else { style.base_alpha };
    let cap_alpha = if style.dim { 0.29 } else { 1.0 };

    let mut top = Vec::with_capacity(CURVE_STEPS + 1);
    let mut bot = Vec::with_capacity(CURVE_STEPS + 1);
    for step in 0..=CURVE_STEPS {
        let t = step as f32 / CURVE_STEPS as f32;
        let p = cubic_point(x0, x1, BEND, sy, ry, t);
        top.push(p);
        bot.push([p[0], p[1] + h]);
    }
    let mut tris = Vec::with_capacity(CURVE_STEPS * 6);
    for i in 0..CURVE_STEPS {
        let (t0, t1) = (top[i], top[i + 1]);
        let (b0, b1) = (bot[i], bot[i + 1]);
        tris.extend([t0, t1, b1, t0, b1, b0]);
    }
    shape = shape.triangles(tris, [style.color.alpha(stream_alpha)]);
    shape = shape.rect([0.0, sy, LEFT_CAP_W, h], style.color.alpha(cap_alpha));
    shape = shape.rounded_rect([x1, ry, RIGHT_CAP_W, h], (h * 0.3).min(1.6), style.color.alpha(cap_alpha));

    if style.hot {
        let mut outline = Vec::with_capacity((CURVE_STEPS + 1) * 2);
        outline.extend_from_slice(&top);
        outline.extend(bot.into_iter().rev());
        shape = shape.stroke_styled(
            outline,
            true,
            0.9,
            StrokeStyle::new().with_dash_array([4.0, 3.0]),
            style.strong,
        );
        shape = shape.stroke_with(rect_outline(0.0, sy, LEFT_CAP_W, h), true, 0.7, LineCap::Butt, style.strong);
        shape = shape.stroke_with(rect_outline(x1, ry, RIGHT_CAP_W, h), true, 0.7, LineCap::Butt, style.strong);
    }
    shape
}

/// Renders the decorative ribbon canvas (hidden from VoiceOver) with pointer hover and click
/// hit-testing against the exact cubic Bezier ribbons.
pub fn ribbons(
    k: &Kit,
    items: &[FlowItem],
    layout: FlowLayout,
    width: f32,
    height: f32,
    hovered: Option<FlowKind>,
    active: Option<FlowKind>,
) -> El {
    let x0 = LEFT_CAP_W;
    let x1 = (width - RIGHT_CAP_W).max(x0 + 1.0);
    let base_alpha = if k.dark { 0.64 } else { 0.46 };
    let strong = theme::pair(k, "#29364f", "#c9defd");

    let mut shape = Shape::new();
    let mut hot_idx = None;
    for (i, (item, r)) in items.iter().zip(&layout.ribbons).enumerate() {
        if active == Some(item.kind) {
            hot_idx = Some(i);
            continue;
        }
        let color = swatch(k, item.kind, &item.match_name, i);
        let style = RibbonStyle { color, strong, base_alpha, hot: false, dim: active.is_some() };
        shape = draw_ribbon(shape, x0, x1, r, style);
    }
    if let Some(i) = hot_idx
        && let (Some(item), Some(r)) = (items.get(i), layout.ribbons.get(i))
    {
        let color = swatch(k, item.kind, &item.match_name, i);
        let style = RibbonStyle { color, strong, base_alpha, hot: true, dim: false };
        shape = draw_ribbon(shape, x0, x1, r, style);
    }

    let kinds: Rc<Vec<FlowKind>> = Rc::new(items.iter().map(|i| i.kind).collect());
    let hit_layout = Rc::new(layout);
    let move_kinds = kinds.clone();
    let move_layout = hit_layout.clone();

    canvas(shape)
        .key("expenses/flow/canvas")
        .size(width, height)
        .a11y_hidden()
        .cursor(if hovered.is_some() { Cursor::Pointer } else { Cursor::Default })
        .on_pointer_move_local(move |s: &mut App, p, tx| {
            let hit = hit_test(&move_layout, LEFT_CAP_W, x1, RIGHT_CAP_W, BEND, p.x, p.y)
                .and_then(|i| move_kinds.get(i).copied());
            let on_canvas = hit.is_some();
            if s.expenses.flow.hover == hit && s.expenses.flow.hover_on_canvas == on_canvas {
                tx.live_only();
            } else {
                s.expenses.flow.hover = hit;
                s.expenses.flow.hover_on_canvas = on_canvas;
            }
        })
        .on_hover_change(|s: &mut App, inside: bool, tx: &mut Tx| {
            if !inside && s.expenses.flow.hover_on_canvas && s.expenses.flow.hover.is_some() {
                s.expenses.flow.clear_hover();
            } else {
                tx.live_only();
            }
        })
        .on_press(move |s: &mut App, tx: &mut Tx| {
            let hit = tx.press_point()
                .and_then(|p| hit_test(&hit_layout, LEFT_CAP_W, x1, RIGHT_CAP_W, BEND, p.x, p.y))
                .and_then(|i| kinds.get(i).copied());
            if let Some(kind) = hit {
                s.activate_flow_item(kind, RowSource::Diagram, tx);
            }
        })
}
