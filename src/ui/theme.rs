//! The app's look: a rune-kit `Kit` from Money's own palette, the gain/loss colours, and the
//! few text styles the kit doesn't have (page titles, big figures, tabular amounts).
//!
//! Every view gets the kit from the shell (`k: &Kit`); read colours from `k.c` and type from
//! `k.ty` or the styles here, never raw colours. Gains are `gain(k)`, losses `loss(k)`; they are
//! also the kit's `success`/`danger` roles, so kit components (Callout, Badge) agree.

use rune::{Color, TextStyle, oklch};
use rune_kit::{Kit, PaletteSeed, StateColors};

/// The kit for the system appearance. Cheap enough to build once per frame (the shell does).
pub fn kit(dark: bool) -> Kit {
    let seed = if dark {
        PaletteSeed { bg: oklch(0.205, 0.006, 265.0), fg: oklch(0.945, 0.004, 265.0), accent: oklch(0.72, 0.11, 250.0) }
    } else {
        PaletteSeed { bg: oklch(0.982, 0.002, 95.0), fg: oklch(0.23, 0.012, 265.0), accent: oklch(0.50, 0.13, 255.0) }
    };
    let mut k = Kit::from_palette(seed);
    // The window ground around the main pane (the sidebar's backdrop). The kit makes it the page's
    // own colour, so in dark mode the sidebar and the page were one slab split by a faint line;
    // a step darker in dark (lighter page on a deeper ground, as macOS draws a sidebar) and a
    // step greyer in light sets the two apart.
    k.c.bg_deep = if dark { oklch(0.165, 0.006, 265.0) } else { oklch(0.958, 0.003, 95.0) };
    let role = |ink: Color| StateColors { bg: ink.alpha(if dark { 0.16 } else { 0.10 }), fg: ink, border: ink.alpha(0.35), icon: ink };
    k.c.success = role(gain_ink(dark));
    k.c.danger = role(loss_ink(dark));
    k.c.warning = role(if dark { oklch(0.82, 0.13, 80.0) } else { oklch(0.62, 0.14, 70.0) });
    k
}

fn gain_ink(dark: bool) -> Color {
    if dark { oklch(0.78, 0.15, 152.0) } else { oklch(0.52, 0.13, 152.0) }
}

fn loss_ink(dark: bool) -> Color {
    if dark { oklch(0.73, 0.16, 25.0) } else { oklch(0.55, 0.19, 27.0) }
}

/// Text colour for a gain (net worth up, spending down).
pub fn gain(k: &Kit) -> Color {
    k.c.success.fg
}

/// Text colour for a loss (net worth down, spending up).
pub fn loss(k: &Kit) -> Color {
    k.c.danger.fg
}

/// Tabular figures, so digits line up in columns and don't jiggle as they change. Every amount
/// goes through this (or `MoneyText`, which uses it).
pub fn tabular(style: TextStyle) -> TextStyle {
    style.features("'tnum' 1")
}

/// A page's title (22 / 28 semibold).
pub const PAGE_TITLE: TextStyle = TextStyle::new(22.0, 600.0).lh(28.0);
/// A section heading inside a page (15 / 20 semibold).
pub const SECTION_TITLE: TextStyle = TextStyle::new(15.0, 600.0).lh(20.0);
/// The big figure on a stat card (26 / 32 semibold, tabular).
pub const FIGURE: TextStyle = TextStyle::new(26.0, 600.0).lh(32.0).features("'tnum' 1");

/// Points between a page's edge and its content, and between its sections.
pub const PAGE_PAD: f32 = 28.0;
pub const SECTION_GAP: f32 = 24.0;
/// The widest a page's content gets, so lines of figures stay readable on big windows.
pub const PAGE_MAX_W: f32 = 1040.0;

/// The fill of cards and sections: white on the light page, a step up from the dark one.
pub fn card_fill(k: &Kit) -> Color {
    if k.dark { k.c.layer_01 } else { k.c.white }
}
