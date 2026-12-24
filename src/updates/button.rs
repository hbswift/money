//! The 32-point button beside Settings, and the release card over it.
//!
//! The button is there whenever the sidebar is (the owner's call): with nothing to do it is
//! the muted refresh glyph, and pressing it checks. The card opens on hover or keyboard focus
//! and only shows what the last check brought back; it asks for nothing itself.

use std::f32::consts::FRAC_PI_4;

use rune::{Align, El, Key, KeyEvent, LoopSpec, Side, Tx, col, el, icon, row, text};
use rune_kit::{HoverCard, IconButton, IconButtonVariant, Kit, Placement, ProgressCircle};

use super::{Card, From, dialogs, words};
use crate::app::App;
use crate::model::updates::{Action, Failure, Phase};
use crate::ui::{graphics, icons, theme};

const SIDE: f32 = 32.0;
const CARD_WIDTH: f32 = 370.0;

fn turning(glyph: El, phase: &Phase) -> El {
    if phase.busy() { glyph.looping(LoopSpec::rotation(1.2)) } else { glyph }
}

/// `el` centred over whatever else the button draws.
fn over(e: El) -> El {
    row().absolute(0.0, 0.0).size(SIDE, SIDE).center().child(e)
}

fn glyph(phase: &Phase, k: &Kit) -> El {
    let stack = el().size(SIDE, SIDE).a11y_hidden();
    let blue = k.c.bg_contrast;
    if let Phase::Downloading { offer, done } = phase {
        let share = *done as f32 / offer.size.max(1) as f32;
        // The kit draws its ring inside an eighth of the box.
        let ring = ProgressCircle::new(share).size(SIDE).thickness(1.7).color(k.c.text_accent).track_color(k.c.text_accent.alpha(0.22)).build(k);
        return stack.child(over(ring)).child(over(icon(&icons::IMPORT, 14.0).color(k.c.text_accent)));
    }
    match phase.action() {
        Some(Action::Download) => stack
            .child(over(icon(&icons::IMPORT, 18.0).color(k.c.white)))
            .child(el().absolute(19.0, 5.0).size(8.0, 8.0).radius(4.0).fill(k.c.white).border(1.0, blue)),
        Some(Action::Confirm) => stack.child(over(icon(&icons::RESTART, 19.0).color(k.c.white))).child(
            row().absolute(16.0, 16.0).size(13.0, 13.0).radius(6.5).center().fill(k.c.white).border(1.0, blue).child(icon(&icons::CHECK, 10.0).color(blue)),
        ),
        _ => {
            let ink = if matches!(phase, Phase::Verifying(_)) { k.c.text_accent } else { k.c.text_muted };
            stack.child(over(turning(icon(&icons::REFRESH, 18.0).color(ink), phase)))
        }
    }
}

/// The sidebar's button, its card pushed to `layer`. `window_h` is the room the card has.
pub fn footer(s: &App, k: &Kit, layer: &mut Vec<El>, window_h: f32) -> El {
    let phase = &s.updates.phase;
    let help = words::help(phase, s.updates.installed);
    let filled = matches!(phase.action(), Some(Action::Download | Action::Confirm));
    let drawn = phase.clone();
    let kit = k.clone();
    let heading = words::heading(phase).filter(|_| phase.offer().is_some_and(|o| !o.notes.releases.is_empty()));
    let open = heading.is_some() && !matches!(s.updates.card, Card::Closed | Card::Returning) && s.updates.dialog.is_none() && !crate::menu::editor_open(s);
    let button = IconButton::from_el_with(move |_| glyph(&drawn, &kit))
        .variant(IconButtonVariant::Ghost)
        .side(SIDE)
        .label(help.clone())
        .press_on_return(true)
        .on_press(|s: &mut App, tx: &mut Tx| s.press_update(From::Footer, tx));
    // The card says more than the help would.
    let button = if heading.is_some() { button } else { button.help(help) };
    let button = button.build(k).radius(SIDE / 2.0);
    let button = if filled {
        // The kit's contrast icon button is black or white; this is the blue of `buttons::primary`.
        k.elevate(button.gradient(k.c.bg_contrast.mix(k.c.white, 0.18), k.c.bg_contrast), &k.elevation.button_contrast)
    } else if matches!(phase, Phase::Downloading { .. } | Phase::Verifying(_)) {
        button.fill(theme::card_fill(k))
    } else {
        button
    };
    let button = button
        // Unavailable, but still there to focus and read.
        .aria_disabled(phase.busy())
        .key("updates/button")
        .on_hover_change(|s: &mut App, over, tx| s.hover_update_card(over, tx))
        .on_key_preview(move |_: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            // The card is mounted last in the window; Tab goes to it from here all the same.
            let enter = open && ev.key == Key::Tab && !ev.mods.shift;
            if enter {
                tx.focus("updates/notes", true);
            }
            enter
        });
    let button = if heading.is_some() { button.expanded(open) } else { button };
    let mut card = HoverCard::new("updates/hover")
        .trigger(button)
        .open(open)
        .placement(Placement::Top)
        .gutter(10.0)
        .width(CARD_WIDTH)
        .label("Update details")
        .role("region")
        .described_by(false)
        .on_hover_tx(|s: &mut App, over, tx| s.hover_update_card(over, tx))
        .on_trigger_focus(|s: &mut App, inside| s.focus_update_card(inside))
        .on_escape(|s: &mut App, tx: &mut Tx| {
            s.updates.card = Card::Returning;
            tx.focus("updates/button", false);
        });
    if let (true, Some(heading)) = (open, heading) {
        card = card.child(release_card(s, k, heading, window_h));
    }
    let fill = theme::pair(k, "#ffffff", "#2d3b50");
    let mut surface = k.clone();
    surface.elevation.md = k.elevation.overlay.clone();
    let trigger = el().size(SIDE, SIDE).child(card.surface_fill(fill).build(&surface, layer));
    if open {
        let edge = k.c.border_weak;
        layer.push(el().key("updates/arrow").size(12.0, 12.0).fill(fill).border_sides([0.0, 1.0, 1.0, 0.0], edge).rotate(FRAC_PI_4)
            .anchored("updates/button", Side::Top, Align::Center, 5.0).a11y_hidden());
    }
    trigger
}

fn release_card(s: &App, k: &Kit, heading: String, window_h: f32) -> El {
    let Some(offer) = s.updates.phase.offer() else { return el() };
    let mut about = vec![offer.version.to_string()];
    about.extend(offer.notes.age(s.vault_now()));
    about.push(offer.size_words());
    let head = row().gap(9.0).items_center().child(graphics::app_icon(38.0)).child(
        col()
            .grow(1.0)
            .w(0.0)
            .gap(2.0)
            .child(text(heading).font(theme::body(16.0, 640.0, 21.0)).color(k.c.text_base).role("heading").wrap())
            .child(text(about.join(" \u{b7} ")).font(theme::body(12.5, 445.0, 18.0)).color(k.c.text_muted)),
    );
    let explained = match &s.updates.phase {
        Phase::Failed(f @ (Failure::Interrupted(_) | Failure::NotWritable { .. } | Failure::NotInstalled { .. })) => Some(words::failure(f, s.updates.installed).1),
        _ => None,
    };
    col()
        .key("updates/card")
        .w_full()
        .px(11.0)
        .pt(11.0)
        .pb(7.0)
        .gap(12.0)
        .child(head)
        .children(explained.map(|words| text(words).font(k.ty.ui).color(k.c.text_base).wrap()))
        .children(dialogs::notes(k, &offer.notes, (window_h - 240.0).max(120.0)))
}
