//! The app's look: a rune-kit `Kit` from Money's own palette, the gain/loss colours, and the
//! few text styles the kit doesn't have (page titles, big figures, tabular amounts).
//!
//! Every view gets the kit from the shell (`k: &Kit`); read colours from `k.c` and type from
//! `k.ty` or the styles here, never raw colours. Gains are `gain(k)`, losses `loss(k)`; they are
//! also the kit's `success`/`danger` roles, so kit components (Callout, Badge) agree.

use rune::{Color, El, Shadow, TextStyle, col, el};
use rune_kit::{ButtonMetrics, CheckboxMetrics, DialogMetrics, FieldMetrics, IconButtonMetrics, MenuMetrics, SegmentedLook, SegmentedMetrics};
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

/// A pair of sRGB values, always ordered light then dark.
pub fn pair(k: &Kit, light: &str, dark: &str) -> Color {
    hex(if k.dark { dark } else { light })
}

fn hex(value: &str) -> Color {
    rune::color::hex(value).expect("Money palette uses sRGB hex values")
}

pub fn kit(dark: bool) -> Kit {
    use std::cell::RefCell;
    thread_local! {
        static CACHE: RefCell<[Option<Kit>; 4]> = const { RefCell::new([None, None, None, None]) };
    }
    let slot = (usize::from(dark) << 1) | usize::from(rune::theme::blends_srgb());
    CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        cache[slot].get_or_insert_with(|| build_kit(dark)).clone()
    })
}

fn build_kit(dark: bool) -> Kit {
    let paint = |a, b| hex(if dark { b } else { a });
    let seed = PaletteSeed {
        bg: paint("#fefefe", "#1d2635"),
        fg: paint("#161920", "#f5f8ff"),
        accent: paint("#075bc8", "#7abfff"),
    };
    let mut k = Kit::from_palette(seed);
    k.popover_escape = true;
    let c = &mut k.c;
    c.bg_base = seed.bg;
    c.page = seed.bg;
    c.bg_deep = paint("#edf2f8", "#16202f");
    c.layer_01 = paint("#f6f8fb", "#263244");
    c.layer_02 = paint("#f1f4f8", "#2b394e");
    c.layer_03 = paint("#e9edf3", "#334257");
    c.text_base = seed.fg;
    c.text_strong = seed.fg;
    c.text_muted = paint("#566377", "#b9c6d9");
    c.text_faint = paint("#606e82", "#a9b8ce");
    c.icon_muted = c.text_muted;
    c.icon_faint = c.text_faint;
    c.icon_base = paint("#303540", "#e1e9f6");
    c.text_accent = seed.accent;
    c.icon_accent = seed.accent;
    c.bg_accent = paint("#0964d6", "#176de9");
    // With a palette seed, the kit's switch inherits the text colour.
    // Use a white thumb in both appearances, with only its cast shadow.
    c.knob = c.white;
    c.knob_on = c.white;
    c.border_focus = paint("#0964d6", "#559fff");
    c.bg_button_neutral = paint("#ffffff", "#37475e");
    // The kit overlays a white sheen of up to 20% on solid buttons.
    c.bg_contrast = paint("#054abf", "#064bbf");
    c.text_contrast = c.white;
    c.icon_contrast = c.white;
    c.contrast_hover = c.black.alpha(0.08);
    c.contrast_pressed = c.black.alpha(0.16);
    let rule = paint("#29364f", "#c9defd");
    c.border_weak = rule.alpha(0.12);
    c.border_muted = rule.alpha(0.10);
    c.border_base = rule.alpha(0.17);
    c.border_strong = rule.alpha(0.28);
    c.hover = rule.alpha(0.07);
    c.pressed = rule.alpha(0.12);
    c.scrim = paint("#0a1830", "#060e1c").alpha(if dark { 0.49 } else { 0.22 });
    let role = |ink: Color| StateColors { bg: ink.alpha(0.10), fg: ink, border: ink.alpha(0.35), icon: ink };
    c.success = role(paint("#047553", "#55d9a2"));
    c.danger = role(paint("#b12b2b", "#ff9993"));
    c.warning = role(paint("#975300", "#ffb352"));
    c.info = role(c.text_accent);

    k.ty.ui = BODY;
    k.ty.ui_medium = body(13.0, 550.0, 20.0);
    k.ty.ui_compact = BODY.lh(16.0);
    k.ty.small = body(12.0, 450.0, 16.0);
    k.ty.small_medium = body(12.0, 550.0, 16.0);
    k.ty.text_small = BODY;
    k.ty.text_small_medium = k.ty.ui_medium;
    k.ty.text_xsmall = k.ty.small;
    k.ty.text_xsmall_medium = k.ty.small_medium;
    k.ty.body = body(14.0, 450.0, 20.0);
    k.ty.body_medium = CARD_LABEL;
    k.ty.mono = TextStyle { size: 12.0, line_height: 16.0, ..k.ty.mono };
    k.radius.xs = 4.0;
    k.radius.sm = 4.0;
    k.radius.md = 8.0;
    k.radius.lg = 12.0;
    k.radius.xl = 16.0;
    let mut buttons = ButtonMetrics::kit(&k);
    buttons.small = ButtonMetrics { height: 24.0, padding_x: 8.0, radius: k.radius.sm, icon: 12.0 };
    buttons.regular = ButtonMetrics { height: 32.0, padding_x: BUTTON_PAD, radius: k.radius.md, icon: 16.0 };
    buttons.large = ButtonMetrics { height: 40.0, padding_x: 16.0, ..buttons.regular };
    buttons.extra_large = ButtonMetrics { height: 48.0, ..buttons.large };
    k.metrics.button = Some(buttons);
    let mut icons = IconButtonMetrics::kit(&k);
    icons.small.size = 24.0;
    icons.regular.size = 32.0;
    k.metrics.icon_button = Some(icons);
    k.metrics.field = Some(FieldMetrics { focus_width: 2.0, focus_offset: -2.0, ..FieldMetrics::kit(&k) });
    k.metrics.checkbox_metrics = Some(CheckboxMetrics {
        gap: 8.0, text_gap: 0.0, label_line_height: k.ty.ui.line_height, description_line_height: k.ty.small.line_height,
    });
    k.metrics.menu = Some(MenuMetrics {
        padding: 4.0, separator_above: 4.0, separator_below: 4.0,
        border_width: 1.0, border_color: Some(k.c.border_weak), selected_fill: Some(selected(&k)),
        ..MenuMetrics::kit(&k)
    });
    k.metrics.switch_look = Some(rune_kit::SwitchLook::flat(&k));
    k.metrics.segmented = Some(SegmentedMetrics { height: 32.0, padding_x: 8.0, radius: k.radius.md, inset: 4.0, gap: 0.0 });
    let shade = paint("#172945", "#030c1b");
    k.elevation.button_neutral = vec![Shadow { spread: 1.0, color: k.c.border_base, ..Default::default() }];
    k.elevation.button_contrast.clear();
    k.elevation = k.elevation.with_input(vec![Shadow { spread: 1.0, color: k.c.border_strong, ..Default::default() }]);
    k.elevation.floating = vec![Shadow { y: 4.0, blur: 16.0, color: shade.alpha(if dark { 0.36 } else { 0.12 }), ..Default::default() }];
    k.elevation.md = k.elevation.floating.clone();
    k.elevation.overlay = vec![Shadow { y: 8.0, blur: 32.0, color: shade.alpha(if dark { 0.44 } else { 0.18 }), ..Default::default() }];
    k.metrics.dialog = Some(DialogMetrics {
        radius: k.radius.xl, padding: 16.0, title: Some(DIALOG_TITLE),
        fill: Some(paint("#ffffff", "#2d3b50")), border_width: 1.0,
        border_color: Some(k.c.border_base), ..DialogMetrics::kit(&k)
    });
    k
}

pub fn segments(k: &Kit) -> Kit {
    let mut control = k.clone();
    control.segments_fit_labels = true;
    control.ty.ui = k.ty.small_medium;
    control.metrics.segmented_look = Some(SegmentedLook {
        track_fill: pair(k, "#edf1f6", "#303f55"),
        indicator_fill: pair(k, "#ffffff", "#4a5f7b"),
        indicator_border_width: 1.0,
        indicator_border_color: k.c.border_weak,
        ..SegmentedLook::flat(k)
    });
    control
}

const fn body(size: f32, weight: f32, height: f32) -> TextStyle {
    TextStyle::new(size, weight).lh(height).tracking(-0.012 * size).features("'cv01' 1")
}

pub const fn display(size: f32) -> TextStyle {
    body(size, 650.0, (size * 1.2 / 4.0).round() * 4.0).tracking(-0.024 * size)
}

pub fn gain(k: &Kit) -> Color { k.c.success.fg }
pub fn loss(k: &Kit) -> Color { k.c.danger.fg }

/// Align amounts vertically and avoid digits shifting under the caret.
pub const fn tabular(style: TextStyle) -> TextStyle {
    style.features("'cv01' 1, 'tnum' 1")
}

const BODY: TextStyle = body(13.0, 450.0, 20.0);
pub const CARD_LABEL: TextStyle = body(14.0, 550.0, 20.0);
pub const SECTION_TITLE: TextStyle = body(16.0, 650.0, 20.0).tracking(-0.32);
pub const DIALOG_TITLE: TextStyle = display(18.0).lh(24.0);
pub const TOOLBAR_TITLE: TextStyle = display(20.0);
pub const TOOLBAR_SUBTITLE: TextStyle = BODY;
pub const PAGE_TITLE: TextStyle = display(24.0);
pub const HEADLINE: TextStyle = display(40.0);
pub const TILE_FIGURE: TextStyle = display(28.0);
pub const FIGURE: TextStyle = tabular(TILE_FIGURE);
pub const SWITCHER_NAME: TextStyle = SECTION_TITLE;
pub const WELCOME_TITLE: TextStyle = TILE_FIGURE;

pub const BUTTON_PAD: f32 = 12.0;
pub const PAGE_PAD: f32 = 32.0;
pub const SECTION_GAP: f32 = 24.0;
pub const TILE_GAP: f32 = 16.0;
pub const GROUP_PAD: f32 = 24.0;
pub const GROUP_TOP: f32 = 16.0;
pub const INSET_PAD: f32 = 16.0;

/// Related inputs sit on a recessed surface, with the controls one step lighter.
pub fn inset_panel(k: &Kit) -> El {
    col().w_full().padding(INSET_PAD).radius(k.radius.lg).fill(tint(k))
}

pub fn inset_controls(k: &Kit) -> Kit {
    let mut controls = k.clone();
    controls.c.bg_base = pair(k, "#ffffff", "#303f55");
    controls
}

/// A rule between blocks occupies space. Within a list it paints inside the row instead.
pub fn divider(k: &Kit) -> El {
    el().w_full().h(1.0).fill(k.c.border_weak).a11y_hidden()
}

pub fn row_rule(k: &Kit, row: El, last: bool) -> El {
    if last { return row; }
    row.border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
}

pub fn card_fill(k: &Kit) -> Color { pair(k, "#ffffff", "#263244") }
pub fn tint(k: &Kit) -> Color { pair(k, "#f6f8fb", "#273448") }
pub fn group(k: &Kit) -> Color { k.c.layer_02 }
pub fn selected(k: &Kit) -> Color { pair(k, "#e9f2ff", "#204469") }

/// The light table selection needs darker inks than the white page does.
pub fn selected_inks(k: &Kit) -> Kit {
    let mut selected = k.clone();
    if !k.dark {
        selected.c.danger.fg = hex("#a62b2b");
        selected.c.success.fg = hex("#006047");
        selected.c.text_muted = hex("#465066");
        selected.c.text_faint = selected.c.text_muted;
    }
    selected
}

pub fn table_style(k: &Kit) -> rune_kit::TableStyle {
    rune_kit::TableStyle {
        cell_pad: 8.0, header_height: 32.0, header_font: k.ty.small_medium,
        selected: selected(k),
        // Rune mixes stripe and selection for hover, even on unstriped tables.
        stripe: selected(k).alpha(0.0),
        ..rune_kit::TableStyle::from_kit(k)
    }
}

pub fn secondary(k: &Kit) -> Color { k.c.icon_base }
pub fn amber(k: &Kit) -> Color { pair(k, "#c26f09", "#ffb352") }
pub fn violet(k: &Kit) -> Color { pair(k, "#8253d7", "#c3a6ff") }
pub fn teal(k: &Kit) -> Color { pair(k, "#028c95", "#4bd2d4") }
pub fn blue(k: &Kit) -> Color { pair(k, "#1779ed", "#72baff") }

/// A book's colour, re-stepped for each surface. Never implies a gain or loss.
pub fn book_ink(k: &Kit, c: crate::model::BookColor) -> Color {
    use crate::model::BookColor as B;
    match c {
        B::Blue => blue(k),
        B::Amber => amber(k),
        B::Violet => violet(k),
        B::Teal => teal(k),
        B::Rose => pair(k, "#cf407a", "#ff94b9"),
        B::Slate => pair(k, "#566b89", "#b2c4e0"),
    }
}

/// Cover highlights and base dye are independent of the window appearance.
pub fn cover(c: crate::model::BookColor) -> (Color, Color) {
    use crate::model::BookColor as B;
    let (light, dark) = match c {
        B::Blue => ("#3292ff", "#045be4"),
        B::Amber => ("#ffb534", "#e58100"),
        B::Violet => ("#a47afb", "#7041dd"),
        B::Teal => ("#27c0bd", "#027b8a"),
        B::Rose => ("#ff77a0", "#d33476"),
        B::Slate => ("#8598b6", "#465e81"),
    };
    (hex(light), hex(dark))
}

/// The width a `SegmentedControl` built on `segments(k)` needs for each segment to be as wide
/// as its own label (the designs' switches): pass it to `.width(Some(..))`, which with
/// `segments_fit_labels` gives label-sized segments. The kit's default (232) cuts a longer
/// set of labels, and `.fit()` makes every segment as wide as the widest.
pub fn segments_width(k: &Kit, labels: &[&str]) -> f32 {
    let m = k.metrics.segmented.unwrap_or_else(|| SegmentedMetrics::kit(k));
    let font = TextStyle { line_height: k.text_size(13.0), ..k.ty.small_medium };
    let n = labels.len().max(1) as f32;
    let need: f32 = labels.iter().map(|l| rune::text::measure(l, &[], font, None).0 + 2.0 * m.padding_x).sum();
    (need + 2.0 * m.inset + m.gap * (n - 1.0) + 0.5).ceil()
}

#[cfg(test)]
#[path = "theme_tests.rs"]
mod tests;
