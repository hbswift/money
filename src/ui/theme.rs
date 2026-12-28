//! The app's look: a rune-kit `Kit` from Money's own palette, the gain/loss colours, and the
//! few text styles the kit doesn't have (page titles, big figures, tabular amounts).
//!
//! Every view gets the kit from the shell (`k: &Kit`); read colours from `k.c` and type from
//! `k.ty` or the styles here, never raw colours. Gains are `gain(k)`, losses `loss(k)`; they are
//! also the kit's `success`/`danger` roles, so kit components (Callout, Badge) agree.

use rune::{Color, El, Shadow, TextStyle, col, el};
use rune_kit::{ButtonMetrics, DialogMetrics, SegmentedMetrics};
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
    let paint = |a, b| hex(if dark { b } else { a });
    let seed = PaletteSeed {
        bg: paint("#fefefe", "#1d2635"),
        fg: paint("#161920", "#f5f8ff"),
        accent: paint("#0066df", "#7abfff"),
    };
    let mut k = Kit::from_palette(seed);
    k.popover_escape = true;
    let c = &mut k.c;
    c.bg_base = seed.bg;
    c.page = seed.bg;
    c.bg_deep = paint("#e6eef9", "#16202f");
    c.layer_01 = paint("#f6f8fb", "#263244");
    c.layer_02 = paint("#f1f4f8", "#2b394e");
    c.layer_03 = paint("#e9edf3", "#334257");
    c.text_base = seed.fg;
    c.text_strong = seed.fg;
    c.text_muted = paint("#636d7e", "#b9c6d9");
    c.text_faint = paint("#707b8d", "#a9b8ce");
    c.icon_muted = c.text_muted;
    c.icon_faint = c.text_faint;
    c.icon_base = paint("#303540", "#e1e9f6");
    c.text_accent = seed.accent;
    c.icon_accent = seed.accent;
    c.bg_accent = paint("#1279fb", "#176de9");
    // With a palette seed, the kit's switch inherits the text colour.
    // Use a white thumb in both appearances, with only its cast shadow.
    c.knob = c.white;
    c.knob_on = c.white;
    c.border_focus = paint("#1279fb", "#559fff");
    c.bg_button_neutral = paint("#ffffff", "#37475e");
    // The kit overlays a white sheen of up to 20% on solid buttons.
    c.bg_contrast = paint("#0669ee", "#054ed1");
    c.text_contrast = c.white;
    c.icon_contrast = c.white;
    c.contrast_hover = if dark { c.black.alpha(0.07) } else { c.white.alpha(0.10) };
    c.contrast_pressed = c.black.alpha(0.12);
    let rule = paint("#29364f", "#c9defd");
    c.border_weak = rule.alpha(if dark { 0.105 } else { 0.11 });
    c.border_muted = rule.alpha(0.10);
    c.border_base = rule.alpha(0.17);
    c.border_strong = rule.alpha(0.28);
    c.hover = rule.alpha(0.065);
    c.pressed = rule.alpha(0.115);
    c.scrim = paint("#0a1830", "#060e1c").alpha(if dark { 0.49 } else { 0.22 });
    let role = |ink: Color| StateColors { bg: ink.alpha(0.10), fg: ink, border: ink.alpha(0.35), icon: ink };
    c.success = role(paint("#07835c", "#55d9a2"));
    c.danger = role(paint("#cb3a37", "#ff9993"));
    c.warning = role(paint("#ad6205", "#ffb352"));
    c.info = role(c.text_accent);

    k.ty.ui = body(13.3, 455.0, 20.0);
    k.ty.ui_medium = body(13.3, 550.0, 20.0);
    k.ty.ui_compact = body(13.3, 460.0, 17.0);
    k.ty.small = body(12.0, 445.0, 16.0);
    k.ty.small_medium = body(12.0, 540.0, 16.0);
    k.radius.sm = 7.0;
    k.radius.md = 10.0;
    k.radius.lg = 16.0;
    k.radius.xl = 22.0;
    let mut buttons = ButtonMetrics::kit(&k);
    buttons.regular = ButtonMetrics { height: 32.0, padding_x: 14.0, radius: 16.0, icon: 16.0 };
    buttons.small = ButtonMetrics { height: 25.0, padding_x: 9.0, radius: 12.5, icon: 14.0 };
    buttons.large = ButtonMetrics { height: 36.0, padding_x: 17.0, radius: 18.0, icon: 17.0 };
    k.metrics.button = Some(buttons);
    k.metrics.switch_look = Some(rune_kit::SwitchLook::flat(&k));
    k.metrics.segmented = Some(SegmentedMetrics { height: 30.0, padding_x: 9.0, radius: 15.0, inset: 2.0, gap: 0.0 });
    let shade = paint("#172945", "#030c1b");
    k.elevation.button_neutral = vec![
        Shadow { spread: 0.75, color: rule.alpha(0.115), ..Default::default() },
        Shadow { y: 1.5, blur: 4.0, color: shade.alpha(0.10), ..Default::default() },
    ];
    k.elevation.button_contrast = vec![
        Shadow { y: 2.0, blur: 7.0, color: paint("#0849b0", "#020714").alpha(0.17), ..Default::default() },
    ];
    k.metrics.dialog = Some(DialogMetrics {
        radius: 22.0, padding: 20.0, title: Some(body(18.0, 640.0, 24.0)),
        fill: Some(paint("#ffffff", "#2d3b50")), border_width: 1.0,
        border_color: Some(k.c.border_weak), ..DialogMetrics::kit(&k)
    });
    k
}

/// The kit's thumb uses the page token. Give it its own surface so the
/// current segment stays raised in dark mode too.
pub fn segments(k: &Kit) -> Kit {
    let mut control = k.clone();
    control.segments_fit_labels = true;
    control.c.bg_base = pair(k, "#ffffff", "#4a5f7b");
    control.c.layer_01 = pair(k, "#eff1f5", "#303f55");
    control.c.border_base = Color::TRANSPARENT;
    control.c.border_strong = k.c.border_weak;
    control.ty.ui = body(12.3, 515.0, 16.0);
    control
}

pub const fn body(size: f32, weight: f32, height: f32) -> TextStyle {
    TextStyle::new(size, weight).lh(height).tracking(-0.012 * size).features("'cv01' 1")
}

pub const fn display(size: f32) -> TextStyle {
    body(size, 645.0, size * 1.2).tracking(-0.024 * size)
}

pub fn gain(k: &Kit) -> Color { k.c.success.fg }
pub fn loss(k: &Kit) -> Color { k.c.danger.fg }

/// Align amounts vertically and avoid digits shifting under the caret.
pub const fn tabular(style: TextStyle) -> TextStyle {
    style.features("'cv01' 1, 'tnum' 1")
}

pub const PAGE_TITLE: TextStyle = display(22.0);
pub const SECTION_TITLE: TextStyle = body(17.0, 640.0, 22.0).tracking(-0.34);
pub const FIGURE: TextStyle = tabular(display(26.0));

pub const PAGE_PAD: f32 = 31.0;
pub const SECTION_GAP: f32 = 20.0;
pub const TILE_GAP: f32 = 16.0;
pub const GROUP_PAD: f32 = 24.0;
pub const GROUP_TOP: f32 = 18.0;
pub const INSET_PAD: f32 = 20.0;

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
pub fn group(k: &Kit) -> Color { pair(k, "#f1f4f8", "#2b394e") }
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

/// Rune tints the selected row with the link colour. On slate that obscures losses.
pub fn table_style(k: &Kit) -> rune_kit::TableStyle {
    let mut style = rune_kit::TableStyle::from_kit(k);
    if k.dark {
        style.selected = selected(k);
        // Rune mixes stripe and selected for hover, even on unstriped tables.
        style.stripe = style.selected.alpha(0.0);
    }
    style
}

pub fn secondary(k: &Kit) -> Color { pair(k, "#303540", "#e1e9f6") }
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

pub const TOOLBAR_TITLE: TextStyle = body(20.5, 675.0, 26.0).tracking(-0.45);
pub const TOOLBAR_SUBTITLE: TextStyle = body(13.0, 450.0, 18.0);
pub const HEADLINE: TextStyle = display(40.0);
pub const TILE_FIGURE: TextStyle = display(28.0);
pub const CARD_LABEL: TextStyle = body(14.0, 570.0, 19.0);
pub const SWITCHER_NAME: TextStyle = body(16.5, 645.0, 21.0).tracking(-0.33);
pub const WELCOME_TITLE: TextStyle = display(28.0);

/// The width a `SegmentedControl` built on `segments(k)` needs for each segment to be as wide
/// as its own label (the designs' switches): pass it to `.width(Some(..))`, which with
/// `segments_fit_labels` gives label-sized segments. The kit's default (232) cuts a longer
/// set of labels, and `.fit()` makes every segment as wide as the widest.
pub fn segments_width(k: &Kit, labels: &[&str]) -> f32 {
    let control = segments(k);
    let m = control.metrics.segmented.unwrap_or_else(|| SegmentedMetrics::kit(&control));
    let font = TextStyle { line_height: control.text_size(13.0), ..control.ty.ui };
    let n = labels.len().max(1) as f32;
    let need: f32 = labels.iter().map(|l| rune::text::measure(l, &[], font, None).0 + 2.0 * m.padding_x).sum();
    (need + 2.0 * m.inset + m.gap * (n - 1.0) + 0.5).ceil()
}
