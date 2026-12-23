//! Artwork for the first book. One embedded cover, with the book's actual
//! mark rendered separately so every colour and icon combination previews
//! what will appear in the switcher. No file access or image loading service.

use std::sync::OnceLock;

use rune::{El, Pixels, el, icon};
use rune_kit::Kit;

use crate::model::{BookColor, BookIcon};
use crate::ui::{book, theme};

/// Retain a single texture per requested binding. The artwork is only
/// needed on first launch (or after deleting the last book).
fn cover(color: BookColor) -> &'static Pixels {
    static COVERS: [OnceLock<Pixels>; BookColor::ALL.len()] = [const { OnceLock::new() }; BookColor::ALL.len()];
    let index = BookColor::ALL.iter().position(|&c| c == color).expect("known book colour");
    COVERS[index].get_or_init(|| {
        if color == BookColor::Blue {
            let (w, h, data) = rune::image::png_rgba_bytes(include_bytes!("../../assets/Journal.png")).expect("embedded journal");
            let (width, height) = rune::image::scaled_dimensions(w, h, 840);
            let bytes = rune::image::downsample_rgba(w, h, &data, width, height).expect("journal dimensions");
            return Pixels::from_rgba(width, height, bytes);
        }
        // Dye the blue component of the cloth. Retaining the neutral
        // component preserves highlights, the paper edges and their shadows.
        let source = cover(BookColor::Blue);
        let (w, h) = source.size();
        let mut bytes = source.rgba();
        let dye: [u16; 3] = match color {
            BookColor::Amber => [255, 157, 12],
            BookColor::Violet => [147, 81, 254],
            BookColor::Teal => [2, 185, 183],
            BookColor::Rose => [247, 68, 145],
            BookColor::Slate => [109, 134, 172],
            BookColor::Blue => unreachable!(),
        };
        for pixel in bytes.as_chunks_mut::<4>().0 {
            let base = u16::from(pixel[0]);
            let chroma = u16::from(pixel[2]).saturating_sub(base);
            if chroma > 8 {
                for (channel, ink) in pixel.iter_mut().zip(dye) {
                    *channel = (base + ink * chroma / 255) as u8;
                }
            }
        }
        Pixels::from_rgba(w, h, bytes)
    })
}

pub fn illustration(k: &Kit, color: BookColor, mark: BookIcon, side: f32) -> El {
    let shade = theme::pair(k, "#214879", "#050d1c");
    let shadow = el().absolute(side * 0.04, side * 0.92).size(side, side * 0.16)
        .radial_gradient([0.5, 0.5], [side * 0.45, side * 0.075], [
            (0.0, shade.alpha(if k.dark { 0.8 } else { 0.31 })),
            (0.5, shade.alpha(if k.dark { 0.42 } else { 0.14 })),
            (1.0, shade.alpha(0.0)),
        ]);
    el().test_id(format!("book-tile/{}/{}", color.id(), mark.id())).a11y_hidden()
        .size(side, side * 1.09)
        .child(shadow)
        .child(el().size(side, side * 0.98).pixels(cover(color)))
        .child(icon(book::glyph(mark), side * 0.24).color(k.c.white).absolute(side * 0.383, side * 0.292)
            .skew_xy(-0.12, -0.10))
}
