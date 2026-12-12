//! The app's look: a rune-kit `Kit` from Money's own palette, the gain/loss colours, and the
//! few text styles the kit doesn't have (page titles, big figures, tabular amounts).
//!
//! Every view gets the kit from the shell (`k: &Kit`); read colours from `k.c` and type from
//! `k.ty` or the styles here, never raw colours. Gains are `gain(k)`, losses `loss(k)`; they are
//! also the kit's `success`/`danger` roles, so kit components (Callout, Badge) agree.

use rune::{Color, TextStyle, oklch};
use rune_kit::{Kit, PaletteSeed, StateColors};

/// Light or dark: this Mac's choice (Settings › This Mac), kept with the view choices, not in
/// a book. `Auto`, the default, follows the system.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    Auto,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Appearance; 3] = [Appearance::Auto, Appearance::Light, Appearance::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Appearance::Auto => "Auto",
            Appearance::Light => "Light",
            Appearance::Dark => "Dark",
        }
    }

    /// The name it is remembered under in this Mac's preferences.
    pub fn id(self) -> &'static str {
        match self {
            Appearance::Auto => "auto",
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        }
    }

    pub fn from_id(id: &str) -> Option<Appearance> {
        Appearance::ALL.into_iter().find(|x| x.id() == id)
    }

    /// Whether the app draws dark, given what the system is set to.
    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            Appearance::Auto => system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        }
    }

    /// What the window itself is told (its title bar buttons, native menus and sheets):
    /// Rune's per-window colour scheme, `System` to follow the Mac.
    pub fn scheme(self) -> rune::ColorScheme {
        match self {
            Appearance::Auto => rune::ColorScheme::System,
            Appearance::Light => rune::ColorScheme::Light,
            Appearance::Dark => rune::ColorScheme::Dark,
        }
    }
}

/// How large everything is drawn: five steps, the middle one the size the app was designed
/// at. This Mac's choice (Settings › This Mac), kept with the view choices. It is Rune's UI
/// zoom (`Cx::zoom`, a browser's page zoom): type, icons, spacing and controls grow together,
/// so no layout is asked to hold larger text in the same room. The smallest window grows
/// with it ([`TextSize::min_window`]), so the least room a screen ever gets, in its own
/// points, is the same at every step from the default up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextSize {
    Smallest,
    Small,
    #[default]
    Default,
    Large,
    Largest,
}

impl TextSize {
    pub const ALL: [TextSize; 5] = [TextSize::Smallest, TextSize::Small, TextSize::Default, TextSize::Large, TextSize::Largest];

    /// The zoom: 85% to 125%.
    pub fn zoom(self) -> f32 {
        match self {
            TextSize::Smallest => 0.85,
            TextSize::Small => 0.925,
            TextSize::Default => 1.0,
            TextSize::Large => 1.125,
            TextSize::Largest => 1.25,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TextSize::Smallest => "Smallest",
            TextSize::Small => "Small",
            TextSize::Default => "Default",
            TextSize::Large => "Large",
            TextSize::Largest => "Largest",
        }
    }

    /// The name it is remembered under in this Mac's preferences.
    pub fn id(self) -> &'static str {
        match self {
            TextSize::Smallest => "smallest",
            TextSize::Small => "small",
            TextSize::Default => "default",
            TextSize::Large => "large",
            TextSize::Largest => "largest",
        }
    }

    pub fn from_id(id: &str) -> Option<TextSize> {
        TextSize::ALL.into_iter().find(|x| x.id() == id)
    }

    /// Its place among the five, 0 to 4 (the slider's value).
    pub fn step(self) -> usize {
        TextSize::ALL.iter().position(|x| *x == self).unwrap_or(2)
    }

    /// The step nearest `value` on the slider.
    pub fn at_step(value: f32) -> TextSize {
        let i = if value.is_finite() { value.round().clamp(0.0, 4.0) as usize } else { 2 };
        TextSize::ALL[i.min(4)]
    }

    /// The smallest the window may be at this size, in the window's own points: `base` (the
    /// smallest at the default size) scaled up with the zoom, never down, so a screen never
    /// has fewer of its own points across than it was designed for.
    pub fn min_window(self, base: (f32, f32)) -> (f32, f32) {
        let k = self.zoom().max(1.0);
        ((base.0 * k).ceil(), (base.1 * k).ceil())
    }
}

/// The kit for the appearance in use. Cheap enough to build once per frame (the shell does).
pub fn kit(dark: bool) -> Kit {
    let seed = if dark {
        PaletteSeed { bg: oklch(0.205, 0.006, 265.0), fg: oklch(0.945, 0.004, 265.0), accent: oklch(0.72, 0.11, 250.0) }
    } else {
        PaletteSeed { bg: oklch(0.982, 0.002, 95.0), fg: oklch(0.23, 0.012, 265.0), accent: oklch(0.50, 0.13, 255.0) }
    };
    let mut k = Kit::from_palette(seed);
    // A note opened from an "i" (`ui::info`) closes on Escape, as a dialog does.
    k.popover_escape = true;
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
pub const PAGE_PAD: f32 = 24.0;
pub const SECTION_GAP: f32 = 14.0;
/// The widest a page's content gets, so lines of figures stay readable on big windows.
pub const PAGE_MAX_W: f32 = 1440.0;

/// The fill of cards and sections: white on the light page, a step up from the dark one.
pub fn card_fill(k: &Kit) -> Color {
    if k.dark { k.c.layer_01 } else { k.c.white }
}

/// A book's colour on this theme: re-stepped for the dark surface rather than inverted. Never
/// used for good or bad news.
pub fn book_ink(k: &Kit, c: crate::model::BookColor) -> Color {
    use crate::model::BookColor as B;
    let hex = match (c, k.dark) {
        (B::Blue, false) => "#2A62A8",
        (B::Amber, false) => "#B06A00",
        (B::Violet, false) => "#7450BE",
        (B::Teal, false) => "#0E7F86",
        (B::Rose, false) => "#B8437A",
        (B::Slate, false) => "#56627A",
        (B::Blue, true) => "#5B98E8",
        (B::Amber, true) => "#C98A22",
        (B::Violet, true) => "#9D80EA",
        (B::Teal, true) => "#35ABB2",
        (B::Rose, true) => "#E0709F",
        (B::Slate, true) => "#8F9BB3",
    };
    rune::color::hex(hex).unwrap_or(k.c.text_accent)
}

/// What sits on a book-coloured tile (the book's icon): white on light, near-black on dark.
pub fn on_book(k: &Kit) -> Color {
    if k.dark { rune::color::hex("#12141A").unwrap_or(k.c.black) } else { k.c.white }
}

/// The toolbar's title (15 / 18 semibold).
pub const TOOLBAR_TITLE: TextStyle = TextStyle::new(15.0, 650.0).lh(18.0);
/// The toolbar's subtitle (11.5 / 14).
pub const TOOLBAR_SUBTITLE: TextStyle = TextStyle::new(11.5, 400.0).lh(14.0);
/// A headline figure on a screen (40 / 46 bold, tabular).
pub const HEADLINE: TextStyle = TextStyle::new(40.0, 700.0).lh(46.0).features("'tnum' 1");
/// A tile's figure (26 / 30 bold, tabular).
pub const TILE_FIGURE: TextStyle = TextStyle::new(26.0, 700.0).lh(30.0).features("'tnum' 1");
/// A card's small heading (13 / 16 semibold).
pub const CARD_LABEL: TextStyle = TextStyle::new(13.0, 600.0).lh(16.0);
pub const SWITCHER_NAME: TextStyle = TextStyle::new(14.0, 650.0).lh(18.0);
pub const WELCOME_TITLE: TextStyle = TextStyle::new(26.0, 700.0).lh(32.0);

/// A faint tint for total rows and footers, a step off the card.
pub fn tint(k: &Kit) -> Color {
    rune::color::hex(if k.dark { "#23252C" } else { "#F6F5F2" }).unwrap_or(k.c.layer_02)
}
