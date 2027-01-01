//! Turning a receipt's bytes into pixels, on a thread of Money's own: never the UI's, never
//! larger than asked, and never to disk. An answer for a book that has since been closed,
//! locked or switched finds nobody waiting (`Previews` and its thread go with the book).

use std::collections::HashMap;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};

use rune::{ImageLimits, Pixels};

use crate::books::receipts::Lost;
use crate::model::attachments::{Attachment, FileKind};

/// How large a preview in a list is drawn, and the one open in the viewer: pixels along the
/// longer side.
const SMALL: u32 = 480;
const LARGE: u32 = 2_400;
/// The largest photo Money decodes (a 48-megapixel one is well inside).
const MAX_PIXELS: u64 = 120_000_000;
/// How many small previews, and open files, are kept.
const KEEP_SMALL: usize = 48;
const KEEP_LARGE: usize = 2;
/// How many small previews are read and drawn at once: a long list scrolled past asks again
/// for what is still on screen, and holds no more files than these in memory.
const AT_ONCE: usize = 8;

/// Straight-alpha RGBA8 pixels, rows top first.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Why a file that is there isn't drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Lost(Lost),
    /// It can't be made sense of (cut short, locked with a password of its own, unsupported).
    Unreadable,
    /// This system draws no files of its kind.
    Unsupported,
    TooLarge,
}

impl Why {
    /// The line in place of the picture.
    pub fn words(self) -> &'static str {
        match self {
            Why::Lost(Lost::Missing) => "Receipt not found",
            Why::Lost(Lost::Damaged) => "This file is damaged",
            Why::Lost(Lost::Denied) => "Money can\u{2019}t open this file",
            Why::Unreadable => "Money can\u{2019}t show this file",
            Why::Unsupported => "This Mac can\u{2019}t show this kind of file",
            Why::TooLarge => "This picture is too large to show",
        }
    }
}

/// What the system draws for Money: PDF pages and HEIC photos. Linux has neither, so tests and
/// scenes bring their own.
pub trait System: Send + Sync {
    /// Page `page` of a PDF, and how many it has.
    fn pdf(&self, bytes: Arc<[u8]>, page: usize, edge: u32) -> Result<(usize, Image), Why>;
    fn heic(&self, bytes: &[u8], edge: u32) -> Result<Image, Why>;
}

/// The Mac's own.
pub struct Mac;

impl System for Mac {
    fn pdf(&self, bytes: Arc<[u8]>, page: usize, edge: u32) -> Result<(usize, Image), Why> {
        let why = |e| match e {
            rune::PdfPreviewError::Unsupported => Why::Unsupported,
            rune::PdfPreviewError::TooLarge => Why::TooLarge,
            _ => Why::Unreadable,
        };
        let doc = rune::PdfPreview::open(bytes).map_err(why)?;
        let p = doc.rasterize(page, edge).map_err(why)?;
        Ok((doc.page_count(), Image { width: p.width, height: p.height, rgba: p.rgba }))
    }

    #[cfg(target_os = "macos")]
    fn heic(&self, bytes: &[u8], edge: u32) -> Result<Image, Why> {
        raster(&super::heic::png(bytes, edge).ok_or(Why::Unreadable)?, edge)
    }

    #[cfg(not(target_os = "macos"))]
    fn heic(&self, _: &[u8], _: u32) -> Result<Image, Why> {
        Err(Why::Unsupported)
    }
}

fn limits() -> ImageLimits {
    ImageLimits::new().with_max_source_side(30_000).with_max_source_pixels(MAX_PIXELS)
}

/// A PNG or JPEG, upright, at most `edge` along its longer side.
fn raster(bytes: &[u8], edge: u32) -> Result<Image, Why> {
    let (width, height, rgba) = rune::raster_rgba_contain(bytes, edge, edge, limits()).map_err(|_| Why::Unreadable)?;
    Ok(Image { width, height, rgba })
}

/// How many pixels the largest picture in a HEIC file says it has: its `ispe` boxes (a
/// version, then the width and the height), which are in the header before the pictures.
fn heic_pixels(bytes: &[u8]) -> u64 {
    let header = &bytes[..bytes.len().min(1 << 20)];
    let side = |b: &[u8]| b.iter().fold(0u64, |n, x| n << 8 | u64::from(*x));
    header.windows(16).filter(|w| w.starts_with(b"ispe\0\0\0\0")).map(|w| side(&w[8..12]).saturating_mul(side(&w[12..16]))).max().unwrap_or(0)
}

/// Draws page `page` of a file, with how many pages it has.
fn draw(system: &dyn System, kind: FileKind, bytes: Arc<[u8]>, page: usize, edge: u32) -> Result<(usize, Image), Why> {
    if kind == FileKind::Pdf {
        return system.pdf(bytes, page, edge);
    }
    // The size is in the file's first bytes: said before anything is decoded.
    if let Ok(info) = rune::probe_raster(&bytes, ImageLimits::new().with_max_source_side(u32::MAX).with_max_source_pixels(u64::MAX))
        && u64::from(info.encoded_size[0]) * u64::from(info.encoded_size[1]) > MAX_PIXELS
    {
        return Err(Why::TooLarge);
    }
    if kind == FileKind::Heic && heic_pixels(&bytes) > MAX_PIXELS {
        return Err(Why::TooLarge);
    }
    let image = if kind == FileKind::Heic { system.heic(&bytes, edge) } else { raster(&bytes, edge) };
    image.map(|i| (1, i))
}

/// One picture: of which file, which page, and whether it is the one open in the viewer.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    /// The stored file's name, or that of one still waiting in the bill form.
    pub file: String,
    pub page: usize,
    pub large: bool,
}

/// Where a picture's bytes are.
#[derive(Clone)]
pub enum Source {
    Book(Box<Attachment>),
    Form(FileKind, Arc<[u8]>),
}

/// A picture ready to show.
pub struct Picture {
    pub pixels: Pixels,
    pub width: u32,
    pub height: u32,
    pub pages: usize,
}

enum State {
    /// Its file is being read (by the store) or drawn.
    Waiting,
    Ready(Picture),
    Failed(Why),
}

/// What a view shows for a picture.
pub enum Show<'a> {
    Waiting,
    Ready(&'a Picture),
    Failed(Why),
}

struct Ask {
    key: Key,
    kind: FileKind,
    bytes: Arc<[u8]>,
}

type Inbox = Arc<Mutex<Vec<(Key, Result<(usize, Image), Why>)>>>;

/// The pictures of the open book. Views ask for one by showing it ([`Previews::show`]); the
/// next poll has it read and drawn.
#[derive(Default)]
pub struct Previews {
    /// Asked for by the last frames' views, and when each picture was last shown.
    wanted: std::cell::RefCell<Vec<(Key, Source)>>,
    shown: std::cell::RefCell<HashMap<Key, u64>>,
    frame: u64,
    states: HashMap<Key, State>,
    /// What to draw once the store has read a file.
    reading: HashMap<String, Vec<(Key, FileKind)>>,
    thread: Option<Sender<Ask>>,
    inbox: Inbox,
}

impl Previews {
    /// The picture `key`, asked for from `source` if it isn't here. `wake` runs the next poll.
    pub fn show(&self, key: Key, source: impl FnOnce() -> Source, wake: impl FnOnce()) -> Show<'_> {
        self.shown.borrow_mut().insert(key.clone(), self.frame);
        match self.states.get(&key) {
            Some(State::Ready(p)) => Show::Ready(p),
            Some(State::Failed(why)) => Show::Failed(*why),
            Some(State::Waiting) => Show::Waiting,
            None => {
                let mut wanted = self.wanted.borrow_mut();
                if !wanted.iter().any(|(k, _)| *k == key) {
                    wanted.push((key, source()));
                    wake();
                }
                Show::Waiting
            }
        }
    }

    /// Starts on what was asked for. Returns the book's files the store has to read.
    pub fn start(&mut self, system: &Arc<dyn System>, wake: Option<rune::Waker>) -> Vec<Attachment> {
        self.frame += 1;
        let mut read = Vec::new();
        let mut under_way = self.states.values().filter(|s| matches!(s, State::Waiting)).count();
        for (key, source) in self.wanted.take() {
            if self.states.contains_key(&key) || !key.large && under_way >= AT_ONCE {
                continue;
            }
            under_way += 1;
            self.states.insert(key.clone(), State::Waiting);
            match source {
                Source::Form(kind, bytes) => self.send(Ask { key, kind, bytes }, system, wake.clone()),
                Source::Book(a) => {
                    let waiting = self.reading.entry(key.file.clone()).or_default();
                    waiting.push((key, a.kind));
                    if waiting.len() == 1 {
                        read.push(*a);
                    }
                }
            }
        }
        self.forget_old();
        read
    }

    /// The store has read `file`, or couldn't.
    pub fn read(&mut self, file: &str, result: &Result<Arc<[u8]>, Lost>, system: &Arc<dyn System>, wake: Option<rune::Waker>) {
        for (key, kind) in self.reading.remove(file).unwrap_or_default() {
            match result {
                Ok(bytes) => self.send(Ask { key, kind, bytes: bytes.clone() }, system, wake.clone()),
                Err(lost) => {
                    self.states.insert(key, State::Failed(Why::Lost(*lost)));
                }
            }
        }
    }

    /// Pictures drawn since the last call. Whether there were any.
    pub fn take(&mut self) -> bool {
        let done = std::mem::take(&mut *self.inbox.lock().unwrap_or_else(PoisonError::into_inner));
        let any = !done.is_empty();
        for (key, result) in done {
            self.put(key, result);
        }
        any
    }

    /// A finished picture (scenes put their own here).
    pub fn put(&mut self, key: Key, result: Result<(usize, Image), Why>) {
        let state = match result {
            Ok((pages, i)) => State::Ready(Picture { pixels: Pixels::from_rgba(i.width, i.height, i.rgba), width: i.width, height: i.height, pages }),
            Err(why) => State::Failed(why),
        };
        self.states.insert(key, state);
    }

    /// The bill form has closed: pictures of files that waited in it go, saved or not.
    pub fn forget_forms(&mut self) {
        self.states.retain(|k, _| !k.file.starts_with("form-"));
    }

    /// Forgets every picture of `file`: it is asked for again when it is next shown.
    pub fn forget(&mut self, file: &str) {
        self.states.retain(|k, s| k.file != file || matches!(s, State::Waiting));
    }

    fn send(&mut self, ask: Ask, system: &Arc<dyn System>, wake: Option<rune::Waker>) {
        let key = ask.key.clone();
        let inbox = Arc::downgrade(&self.inbox);
        let system = system.clone();
        let thread = self.thread.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel::<Ask>();
            std::thread::Builder::new()
                .name("money-receipts".into())
                .spawn(move || {
                    for Ask { key, kind, bytes } in rx {
                        // The book has gone from the screen: what is left is dropped undrawn.
                        if inbox.strong_count() == 0 {
                            return;
                        }
                        let edge = if key.large { LARGE } else { SMALL };
                        // A decoder that panics on a hostile file costs that file its preview.
                        let drawing = std::panic::AssertUnwindSafe(|| draw(system.as_ref(), kind, bytes, key.page, edge));
                        let result = std::panic::catch_unwind(drawing).unwrap_or(Err(Why::Unreadable));
                        let Some(inbox) = inbox.upgrade() else { return };
                        inbox.lock().unwrap_or_else(PoisonError::into_inner).push((key, result));
                        if let Some(wake) = &wake {
                            wake();
                        }
                    }
                })
                .ok();
            tx
        });
        if thread.send(ask).is_err() {
            self.states.insert(key, State::Failed(Why::Unreadable));
        }
    }

    /// Keeps the pictures shown last, and everything on screen now.
    fn forget_old(&mut self) {
        let shown = self.shown.get_mut();
        for (large, keep) in [(false, KEEP_SMALL), (true, KEEP_LARGE)] {
            let mut ready: Vec<(u64, Key)> = self.states.iter().filter(|(k, s)| k.large == large && matches!(s, State::Ready(_))).map(|(k, _)| (shown.get(k).copied().unwrap_or(0), k.clone())).collect();
            let extra = ready.len().saturating_sub(keep);
            ready.sort_unstable_by_key(|(at, _)| *at);
            for (at, key) in ready.into_iter().take(extra) {
                // Shown in one of the last frames (a long list's rows are built a few at a time).
                if at + 8 < self.frame {
                    self.states.remove(&key);
                    shown.remove(&key);
                }
            }
        }
    }

    #[cfg(test)]
    pub fn ready(&self) -> usize {
        self.states.values().filter(|s| matches!(s, State::Ready(_))).count()
    }
}

#[cfg(test)]
#[path = "draw_tests.rs"]
pub(crate) mod tests;
