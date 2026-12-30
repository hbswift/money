use rune::Color;

use super::{card_fill, group, kit, segments, selected, tint};
use crate::ui::buttons::{danger_solid_kit, danger_tinted_kit};

fn readable(ink: Color, surface: Color) {
    let (a, b) = (ink.luminance(), surface.luminance());
    let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
    assert!(ratio >= 4.5, "{} on {} gives {ratio:.2}:1", ink.hex(), surface.hex());
}

#[test]
fn text_and_financial_states_stay_legible_on_each_surface() {
    for dark in [false, true] {
        let k = kit(dark);
        let c = &k.c;
        let dialog = k.metrics.dialog.unwrap().fill.unwrap();
        for surface in [c.page, card_fill(&k), tint(&k), group(&k), selected(&k), dialog] {
            for ink in [c.text_base, c.text_muted, c.text_faint, c.text_accent, c.success.fg, c.danger.fg, c.warning.fg] {
                readable(ink, surface);
            }
        }
        let tabs = segments(&k).metrics.segmented_look.unwrap();
        readable(tabs.inactive_ink, tabs.track_fill);
        readable(tabs.active_ink, tabs.indicator_fill);
    }
}

#[test]
fn button_labels_survive_the_highlight_and_pointer_states() {
    for dark in [false, true] {
        let k = kit(dark);
        for look in [&k, &danger_tinted_kit(&k)] {
            let c = &look.c;
            let base = c.bg_button_neutral;
            for surface in [base, rune_kit::over(c.hover, base), rune_kit::over(c.pressed, base)] {
                readable(c.text_base, surface);
            }
        }
        for look in [&k, &danger_solid_kit(&k)] {
            let c = &look.c;
            // Rune paints a white highlight at the top of a contrast button.
            let brightest = rune_kit::over(look.light_on(0.2, c.bg_contrast), c.bg_contrast);
            for surface in [brightest, rune_kit::over(c.contrast_hover, brightest), rune_kit::over(c.contrast_pressed, brightest)] {
                readable(c.text_contrast, surface);
            }
        }
    }
}
