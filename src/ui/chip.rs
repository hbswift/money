//! A tag, drawn as a chip: a small rounded pill in a neutral tint, the same wherever a tag is
//! shown (the bill dialog's field, the bill list's column, the Tags dialog, the toolbar's
//! filter). Quiet on purpose: the page's own ink on a faint ground with a hairline edge, in
//! both themes, and never the gain green or the loss red (a tag says nothing good or bad).
//!
//! The kit has a `Badge`, but it is a square-cornered status label of a fixed width that
//! can't shorten a long name, and anything put in it is hidden from the accessibility tree
//! (so its remove button would be too). A chip is its own small element: its name shortens
//! with an ellipsis when there isn't the room (a tag can be 40 characters), and the one in a
//! field carries a remove button that is a real, named button.
//!
//! The root is unkeyed: callers key the chips they put in a list.

use rune::{El, Tx, icon, row, text};
use rune_kit::Kit;

use super::icons;

/// A chip's height, in points.
pub const CHIP_HEIGHT: f32 = 20.0;

/// What a chip's "x" does.
type Remove<S> = Box<dyn Fn(&mut S, &mut Tx)>;

/// A tag's chip.
pub struct Chip<S> {
    label: String,
    /// The "x": its key and what it does.
    remove: Option<(String, Remove<S>)>,
    max_width: Option<f32>,
    shrink_to: Option<f32>,
}

impl<S: 'static> Chip<S> {
    pub fn new(label: impl Into<String>) -> Chip<S> {
        Chip { label: label.into(), remove: None, max_width: None, shrink_to: None }
    }

    /// The widest the chip gets; a longer name is cut with an ellipsis. Without it the chip
    /// is as wide as its name.
    pub fn max_width(mut self, points: f32) -> Self {
        self.max_width = Some(points);
        self
    }

    /// Lets the chip give way when its row is too narrow for all its chips (a table's
    /// cell), down to `points` wide (or its own width, if that is less) and no further: a
    /// long name is shortened before a short one is touched, and none becomes a stub.
    pub fn shrink_to(mut self, points: f32) -> Self {
        self.shrink_to = Some(points);
        self
    }

    /// An "x" at the chip's end, keyed `key` and named "Remove {label}", that takes the tag
    /// away. It is a button to the mouse and to a screen reader but not a Tab stop: in a
    /// field the keyboard's way is Backspace, and Tab goes on to the next field.
    pub fn on_remove(mut self, key: impl Into<String>, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.remove = Some((key.into(), Box::new(f)));
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let font = rune::TextStyle { line_height: 16.0, ..k.ty.small_medium };
        let name = text(self.label.clone())
            .font(font)
            .color(k.c.text_base)
            .single_line()
            .truncate()
            .shrink()
            .min_w(0.0);
        let removable = self.remove.is_some();
        let mut chip = row()
            .h(CHIP_HEIGHT)
            .pl(8.0)
            .pr(if removable { 3.0 } else { 8.0 })
            .gap(3.0)
            .items_center()
            .radius(CHIP_HEIGHT / 2.0)
            .fill(k.c.hover)
            .border(1.0, k.c.border_weak)
            .child(name);
        if let Some(w) = self.max_width {
            chip = chip.max_w(w);
        }
        if let Some(least) = self.shrink_to {
            let own = rune::text::measure(&self.label, &[], font, None).0 + 16.0;
            chip = chip.shrink().min_w(if own.is_finite() { least.min(own) } else { least });
        }
        if let Some((key, f)) = self.remove {
            let x = row()
                .key(key)
                .size(14.0, 14.0)
                .radius(7.0)
                .items_center()
                .justify_center()
                .role("button")
                .label(format!("Remove {}", self.label))
                .on_press(move |s: &mut S, tx: &mut Tx| f(s, tx))
                .child(icon(&icons::CLOSE_SMALL, 10.0).color(k.c.text_muted));
            chip = chip.child(k.interactive(x));
        }
        chip
    }
}

/// A plain chip for `label`: what lists and summaries show.
pub fn chip(k: &Kit, label: &str) -> El {
    Chip::<()>::new(label).build(k)
}
