//! Decoding made-up files: each kind, upright, bounded, and nothing a bad one can do.

use std::time::{Duration, Instant};

use super::*;

/// What tests and scenes have draw PDFs and HEIC photos: a page of its own colour each. A PDF
/// says how many it has (`%PDF-1.4 pages=3`); one holding `slow` takes its time.
pub struct Fake;

impl System for Fake {
    fn pdf(&self, bytes: Arc<[u8]>, page: usize, edge: u32) -> Result<(usize, Image), Why> {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        if text.contains("slow") {
            std::thread::sleep(Duration::from_millis(300));
        }
        if text.contains("broken") {
            return Err(Why::Unreadable);
        }
        assert!(!text.contains("panics"), "a decoder that panics");
        let pages = text.split_once("pages=").and_then(|(_, n)| n.get(..1)?.parse().ok()).unwrap_or(1);
        Ok((pages, page_of(edge.min(200), [200, 220, 255 - page as u8 * 40])))
    }

    fn heic(&self, _: &[u8], edge: u32) -> Result<Image, Why> {
        Ok(page_of(edge.min(200), [255, 230, 200]))
    }
}

fn page_of(height: u32, [r, g, b]: [u8; 3]) -> Image {
    let width = height * 3 / 4;
    Image { width, height, rgba: [r, g, b, 255].repeat((width * height) as usize) }
}

/// A PNG of one colour but for a dark first row.
pub fn png(w: u32, h: u32) -> Vec<u8> {
    let mut rgba = [250u8, 248, 240, 255].repeat((w * h) as usize);
    rgba[..(w * 4) as usize].fill(20);
    rune::encode_png_rgba8(w, h, &rgba).unwrap()
}

fn drawn(kind: FileKind, bytes: &[u8], edge: u32) -> Result<(u32, u32), Why> {
    draw(&Fake, kind, bytes.into(), 0, edge).map(|(_, i)| (i.width, i.height))
}

#[test]
fn a_picture_is_drawn_no_larger_than_asked_and_never_stretched() {
    let bytes = png(600, 1_200);
    assert_eq!(drawn(FileKind::Png, &bytes, SMALL), Ok((240, 480)));
    assert_eq!(drawn(FileKind::Png, &bytes, LARGE), Ok((600, 1_200)));
    assert_eq!(drawn(FileKind::Png, &png(1, 1), SMALL), Ok((1, 1)));
}

#[test]
fn a_bad_file_says_so_and_a_huge_one_is_refused_before_it_is_decoded() {
    let good = png(64, 64);
    assert_eq!(drawn(FileKind::Png, &good[..good.len() / 2], SMALL), Err(Why::Unreadable), "cut short");
    assert_eq!(drawn(FileKind::Jpeg, &good, SMALL), Ok((64, 64)), "what it is decides, not what it is called");
    for bytes in [&b""[..], b"\x89PNG\r\n\x1a\n", b"not a picture", &[0xff, 0xd8, 0xff]] {
        assert_eq!(drawn(FileKind::Png, bytes, SMALL), Err(Why::Unreadable));
    }
    // A few bytes claiming 60,000 by 60,000 pixels.
    let mut bomb = good.clone();
    bomb[16..20].copy_from_slice(&60_000u32.to_be_bytes());
    bomb[20..24].copy_from_slice(&60_000u32.to_be_bytes());
    let asked = Instant::now();
    assert!(matches!(drawn(FileKind::Png, &bomb, SMALL), Err(Why::TooLarge | Why::Unreadable)));
    assert!(asked.elapsed() < Duration::from_secs(1));
}

#[test]
fn a_photo_taken_sideways_is_shown_upright() {
    // A JPEG of 2 by 1 blocks with EXIF orientation 6 (turned a quarter clockwise).
    let bytes = include_bytes!("fixtures/sideways.jpg");
    let (w, h) = drawn(FileKind::Jpeg, bytes, SMALL).unwrap();
    assert!(h > w, "{w} by {h}");
}

#[test]
fn real_pdf_and_heic_drawing_is_the_macs_and_is_said_to_be_missing_elsewhere() {
    if cfg!(target_os = "macos") {
        return;
    }
    assert_eq!(Mac.pdf(b"%PDF-1.4".as_slice().into(), 0, 100).map(|_| ()), Err(Why::Unsupported));
    assert_eq!(Mac.heic(b"", 100).map(|_| ()), Err(Why::Unsupported));
}

#[test]
fn a_heic_that_says_it_is_huge_isnt_decoded() {
    let heic = |w: u32, h: u32| {
        let ispe = [b"\0\0\0\x14ispe\0\0\0\0".as_slice(), &w.to_be_bytes(), &h.to_be_bytes()].concat();
        [b"\0\0\0\x18ftypheic\0\0\0\0mif1heic".as_slice(), &ispe].concat()
    };
    assert_eq!(heic_pixels(&heic(4_032, 3_024)), 4_032 * 3_024);
    assert!(draw(&Fake, FileKind::Heic, heic(8_064, 6_048).into(), 0, 100).is_ok(), "48 megapixels");
    for (w, h) in [(30_000, 30_000), (u32::MAX, u32::MAX)] {
        assert_eq!(draw(&Fake, FileKind::Heic, heic(w, h).into(), 0, 100).map(|_| ()), Err(Why::TooLarge));
    }
    assert!(draw(&Fake, FileKind::Heic, b"ispe".to_vec().into(), 0, 100).is_ok(), "the system says what it makes of it");
}

fn wait(p: &mut Previews) {
    let until = Instant::now() + Duration::from_secs(5);
    while !p.take() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn form(name: &str, large: bool) -> Key {
    Key { file: name.into(), page: 0, large }
}

#[test]
fn previews_are_drawn_when_shown_kept_for_a_while_and_survive_a_decoder_that_panics() {
    let system: Arc<dyn System> = Arc::new(Fake);
    let mut p = Previews::default();
    let source = |text: &'static str| move || Source::Form(FileKind::Pdf, text.as_bytes().into());
    assert!(matches!(p.show(form("bad", false), source("%PDF- panics"), || ()), Show::Waiting));
    p.start(&system, None);
    wait(&mut p);
    assert!(matches!(p.show(form("bad", false), source(""), || ()), Show::Failed(Why::Unreadable)));
    for i in 0..KEEP_SMALL + 20 {
        let key = form(&format!("f{i}"), false);
        p.show(key, source("%PDF- pages=2"), || ());
        p.start(&system, None);
        wait(&mut p);
    }
    for _ in 0..12 {
        p.start(&system, None);
    }
    assert_eq!(p.ready(), KEEP_SMALL, "only the last ones stay in memory");
    let last = form(&format!("f{}", KEEP_SMALL + 19), false);
    assert!(matches!(p.show(last, source(""), || ()), Show::Ready(x) if x.pages == 2));
    assert!(matches!(p.show(form("f0", false), source("%PDF-"), || ()), Show::Waiting), "an old one is drawn again");
}

#[test]
fn what_is_drawn_after_the_book_has_gone_is_dropped() {
    let system: Arc<dyn System> = Arc::new(Fake);
    let mut p = Previews::default();
    for name in ["a", "b", "c"] {
        p.show(form(name, true), || Source::Form(FileKind::Pdf, b"%PDF- slow".as_slice().into()), || ());
    }
    p.start(&system, None);
    let inbox = Arc::downgrade(&p.inbox);
    std::thread::sleep(Duration::from_millis(50));
    drop(p);
    std::thread::sleep(Duration::from_millis(400));
    assert!(inbox.upgrade().is_none(), "nothing holds on to a picture");
}
