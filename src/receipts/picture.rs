//! A receipt's picture at any size, or what stands in for it: a wait, a cover while amounts
//! are hidden, or why there is none.

use rune::{El, SurfaceFit, col, el, icon, text};
use rune_kit::Kit;

use super::draw::{Key, Picture, Show, Source};
use crate::app::App;
use crate::ui::icons;

/// What there is to show for `key`. Nothing is read or drawn while amounts are hidden.
pub fn picture<'a>(s: &'a App, key: &Key, source: &Source) -> Option<Show<'a>> {
    if s.hide_amounts {
        return None;
    }
    let wake = s.waker();
    Some(s.receipts.previews.show(key.clone(), || source.clone(), || wake.iter().for_each(|w| w())))
}

/// The picture itself, `w` by `h` at most, on its paper's own edge.
pub fn paper(k: &Kit, p: &Picture, w: f32, h: f32) -> El {
    let scale = (w / p.width as f32).min(h / p.height as f32);
    let sheet = el().size((p.width as f32 * scale).round().max(1.0), (p.height as f32 * scale).round().max(1.0)).radius(4.0).pixels_fit(&p.pixels, SurfaceFit::Fit).border(1.0, k.c.border_weak);
    // White paper glares on the dark page.
    if k.dark { sheet.child(el().w_full().h_full().radius(4.0).fill(k.c.black.alpha(0.14)).a11y_hidden()) } else { sheet }
}

/// A box of `w` by `h` with the picture in it, or what stands in for it. Its words are short
/// where the box is small.
pub fn tile(s: &App, k: &Kit, key: &Key, source: &Source, w: f32, h: f32) -> El {
    let small = w < 100.0;
    let frame = |fill| el().size(w, h).radius(k.radius.sm).center().fill(fill);
    let note = |glyph, words: &str, ink| {
        let words = (!small).then(|| text(words.to_owned()).font(k.ty.small).color(k.c.text_muted).wrap().align(rune::Align::Center).max_w(w - 16.0));
        frame(crate::ui::theme::tint(k)).border(1.0, k.c.border_weak).child(col().gap(8.0).items_center().child(icon(glyph, if small { 16.0 } else { 24.0 }).color(ink)).children(words))
    };
    match picture(s, key, source) {
        None => note(&icons::EYE_OFF, "Hidden", k.c.icon_muted),
        // A page on a card needs no ground; a thumbnail sits on one, like its neighbours.
        Some(Show::Ready(p)) => frame(if small { k.c.hover } else { rune::Color::TRANSPARENT }).child(paper(k, p, w - if small { 8.0 } else { 0.0 }, h - if small { 8.0 } else { 0.0 })),
        Some(Show::Waiting) => frame(crate::ui::theme::tint(k)).label("Loading"),
        Some(Show::Failed(why)) => {
            let glyph = if matches!(why, super::draw::Why::Lost(_)) { &icons::WARNING } else { &icons::FILE };
            note(glyph, why.words(), k.c.icon_muted)
        }
    }
}
