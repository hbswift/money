//! Receipts' scenes: a made-up household with an HSA, its receipts drawn here as paper with
//! grey lines (scenes have no files and no decoder).

use std::collections::HashMap;

use super::draw::{Image, Key, Why};
use super::files::{DraftFile, FilesDraft, Held};
use super::viewer::{Doing, From, Typing, Viewer};
use crate::app::{App, Route, Scene};
use crate::books::receipts::Lost;
use crate::expenses::Lower;
use crate::model::attachments::{Attachment, FileKind, Refused};
use crate::model::expenses::BillInput;
use crate::model::periods::Choice;
use crate::model::{AttachmentId, BillId, Data, Date, Money, demo};
use crate::ui::TextDraft;

/// A sheet of paper, `height` pixels high: a heading, rows of words and figures, a total.
/// `tint` colours the heading, `long` makes it a till receipt.
fn sheet(height: u32, tint: [u8; 3], long: bool) -> Image {
    let width = if long { height / 2 } else { height * 3 / 4 };
    let mut rgba = [253, 252, 247, 255].repeat((width * height) as usize);
    let (w, h) = (width as f32, height as f32);
    let mut bar = |x: f32, y: f32, bw: f32, bh: f32, [r, g, b]: [u8; 3]| {
        for py in (y * h) as u32..((y + bh) * h) as u32 {
            for px in (x * w) as u32..((x + bw) * w) as u32 {
                let at = ((py.min(height - 1) * width + px.min(width - 1)) * 4) as usize;
                rgba[at..at + 3].copy_from_slice(&[r, g, b]);
            }
        }
    };
    let ink = [96, 100, 108];
    bar(0.18, 0.07, 0.64, 0.035, tint);
    bar(0.3, 0.125, 0.4, 0.014, ink);
    for i in 0..8 {
        let y = 0.22 + i as f32 * 0.055;
        bar(0.1, y, 0.24 + (i * 7 % 5) as f32 * 0.05, 0.014, ink);
        bar(0.74, y, 0.16, 0.014, ink);
    }
    bar(0.1, 0.685, 0.8, 0.004, ink);
    bar(0.1, 0.72, 0.26, 0.028, [40, 42, 48]);
    bar(0.66, 0.72, 0.24, 0.028, [40, 42, 48]);
    for i in 0..26 {
        bar(0.2 + i as f32 * 0.023, 0.84, if i % 3 == 0 { 0.012 } else { 0.006 }, 0.07, [40, 42, 48]);
    }
    Image { width, height, rgba }
}

const INKS: [[u8; 3]; 4] = [[40, 42, 48], [32, 74, 128], [30, 104, 84], [126, 62, 40]];

fn attached(n: u32, name: &str, kind: FileKind) -> Attachment {
    Attachment { id: AttachmentId(0), name: name.into(), kind, size: 184_000, added: demo::today(), sha256: format!("{n:064x}"), file: format!("{n:032x}"), key: None }
}

fn bill(d: &mut Data, date: (i32, u32, u32), payee: &str, cents: i64, note: &str, tag: &str, files: Vec<Attachment>) -> BillId {
    let health = d.categories.iter().find(|c| c.name == "Health").map(|c| c.id).unwrap_or_default();
    let id = d.add_bill(BillInput {
        date: Date::new(date.0, date.1, date.2).unwrap_or(demo::today()),
        category: health,
        amount: Money::from_cents(cents),
        payee: payee.into(),
        note: note.into(),
        tags: vec![tag.into()],
        debt: None,
        splits: Vec::new(),
    });
    d.set_bill_files(id, files);
    id
}

/// The issue's example in the designed household: four bills tagged HSA, three with receipts.
fn book() -> (Data, BillId) {
    use FileKind::*;
    let mut d = crate::model::household::household();
    let clinic = bill(&mut d, (2026, 3, 14), "Riverside Clinic", 21_604, "Office visit", "HSA", vec![attached(1, "Receipt.jpg", Jpeg), attached(2, "Statement.pdf", Pdf)]);
    bill(&mut d, (2026, 2, 24), "Fernwick Pharmacy", 11_278, "Prescription", "HSA", vec![attached(3, "Prescription.png", Png)]);
    bill(&mut d, (2026, 1, 27), "Orchard Hill Clinic", 17_179, "Checkup", "HSA", vec![attached(4, "Visit.pdf", Pdf)]);
    bill(&mut d, (2026, 1, 8), "East Pier Pharmacy", 4_850, "Prescription", "HSA", Vec::new());
    (d, clinic)
}

/// Puts a made-up picture in for every file that is there.
fn draw_all(s: &mut App) {
    let all: Vec<(u32, Attachment)> = (0..).zip(s.data.attachments().map(|(_, a)| a.clone())).collect();
    for (i, a) in all {
        let file = a.stored_name().unwrap_or_default();
        let lost = s.receipts.lost.get(&file).copied();
        for large in [false, true] {
            let pages = if a.kind == FileKind::Pdf { 3 } else { 1 };
            let image = sheet(if large { 1_200 } else { 420 }, INKS[i as usize % INKS.len()], a.kind != FileKind::Pdf);
            s.receipts.previews.put(Key { file: file.clone(), page: 0, large }, lost.map_or(Ok((pages, image)), |l| Err(Why::Lost(l))));
        }
    }
}

fn tab(s: &mut App, d: Data, tag: Option<&str>) {
    *s = App::scene(d, Route::Expenses);
    s.expenses.lower = Lower::Receipts;
    s.expenses.period = Some(Choice::All(s.data.all_years(s.today)));
    s.expenses.tags.tags = tag.into_iter().map(str::to_owned).collect();
    draw_all(s);
}

fn hsa(s: &mut App) {
    tab(s, book().0, Some("HSA"));
}

fn lose(s: &mut App, files: &[(u32, Lost)]) {
    s.receipts.lost = files.iter().map(|(n, l)| (attached(*n, "", FileKind::Pdf).file, *l)).flat_map(|(f, l)| ["pdf", "png", "jpg"].map(|e| (format!("{f}.{e}"), l))).collect::<HashMap<_, _>>();
    s.receipts.revision += 1;
    draw_all(s);
}

fn view(s: &mut App, at: usize, doing: Doing) {
    let files: Vec<u64> = s.receipt_list().all(&s.data).iter().flat_map(|r| s.data.bills[r.at].files.iter().map(|f| f.id.0)).collect();
    s.receipts.viewer = Some(Viewer { from: From::Tab, files, at, page: 0, zoomed: false, doing, back: String::new(), said: None, scratch: Default::default() });
}

fn edit(s: &mut App, files: impl FnOnce(&mut FilesDraft)) {
    let (d, clinic) = book();
    tab(s, d, Some("HSA"));
    s.expenses.lower = Lower::Bills;
    s.open_edit_bill(clinic);
    if let Some(f) = &mut s.expenses.form {
        files(&mut f.files);
    }
}

fn long_book() -> Data {
    let mut d = book().0;
    let payees = ["Riverside Clinic", "Fernwick Pharmacy", "Orchard Hill Clinic", "Lakeside Dental", "North Shore Physical Therapy and Rehabilitation"];
    for i in 0..120u32 {
        let files = match i % 4 {
            3 => Vec::new(),
            n => (0..=n * (i % 3)).map(|f| attached(100 + i * 10 + f, ["Receipt.jpg", "Statement.pdf", "Lab results from the spring visit.pdf"][(f % 3) as usize], [FileKind::Jpeg, FileKind::Pdf, FileKind::Pdf][(f % 3) as usize])).collect(),
        };
        bill(&mut d, (2022 + (i / 30) as i32, 1 + i % 12, 1 + i % 28), payees[i as usize % payees.len()], 2_000 + i64::from(i) * 731, "", "HSA", files);
    }
    d
}

pub const SCENES: &[Scene] = &[
    ("expenses-receipts", hsa),
    ("expenses-receipts-missing", |s| {
        hsa(s);
        lose(s, &[(2, Lost::Missing), (3, Lost::Missing), (4, Lost::Damaged)]);
    }),
    ("expenses-receipts-no-folder", |s| {
        hsa(s);
        lose(s, &[(1, Lost::Missing), (2, Lost::Missing), (3, Lost::Missing), (4, Lost::Missing)]);
    }),
    ("expenses-receipts-none", |s| tab(s, demo::data(), None)),
    ("expenses-receipts-empty", |s| {
        hsa(s);
        s.expenses.period = Some(Choice::Year(2025));
    }),
    ("expenses-receipts-long", |s| tab(s, long_book(), None)),
    ("expenses-receipts-hidden", |s| {
        hsa(s);
        s.hide_amounts = true;
    }),
    ("expenses-receipts-newer", |s| {
        let mut d = book().0;
        d.level = crate::model::LEVEL + 1;
        tab(s, d, Some("HSA"));
    }),
    ("expenses-receipts-said", |s| {
        hsa(s);
        s.receipts.said = Some("Attached 1 file to Fernwick Pharmacy.".into());
        s.receipts.problem = Some(Refused::TooLarge.words("Scan of everything.pdf"));
    }),
    ("expenses-receipts-export", |s| {
        hsa(s);
        s.open_receipt_export();
    }),
    ("expenses-receipts-export-hidden", |s| {
        hsa(s);
        s.hide_amounts = true;
        lose(s, &[(3, Lost::Missing)]);
        s.open_receipt_export();
    }),
    ("expenses-all-years", |s| {
        tab(s, book().0, None);
        s.expenses.lower = Lower::Bills;
    }),
    ("expenses-bills-receipts", |s| {
        hsa(s);
        s.expenses.lower = Lower::Bills;
        let id = s.receipt_list().with[0].bill;
        s.expenses.bills.select(format!("bill-{id}"));
    }),
    ("expenses-bill-receipts-none", |s| edit(s, |f| f.files.clear())),
    ("expenses-bill-receipts", |s| edit(s, |_| {})),
    ("expenses-bill-receipts-many", |s| {
        edit(s, |f| {
            let first = f.files[0].clone();
            for n in 10..17u64 {
                let name = if n % 2 == 0 { format!("Screenshot {n}.png") } else { "Explanation of benefits, spring visit.pdf".into() };
                f.files.push(DraftFile { n, name, held: Held::Stored { entry: Box::new(Attachment { name: String::new(), ..match &first.held { Held::Stored { entry, .. } => (**entry).clone(), Held::Waiting(_) => attached(1, "", FileKind::Jpeg) } }), listed: true }, ..first.clone() });
            }
            f.problems = vec![Refused::WrongType.words("Notes.docx"), Refused::TooLarge.words("Film.mov")];
        });
    }),
    ("expenses-bill-receipts-hidden", |s| {
        edit(s, |_| {});
        s.hide_amounts = true;
    }),
    ("expenses-bill-receipts-delete", |s| {
        let (d, clinic) = book();
        tab(s, d, Some("HSA"));
        s.expenses.lower = Lower::Bills;
        s.expenses.delete = Some(clinic);
    }),
    ("receipts-viewer", |s| {
        hsa(s);
        view(s, 0, Doing::Looking);
    }),
    ("receipts-viewer-pdf", |s| {
        hsa(s);
        view(s, 1, Doing::Looking);
    }),
    ("receipts-viewer-zoomed", |s| {
        hsa(s);
        view(s, 1, Doing::Looking);
        s.zoom_receipt();
    }),
    ("receipts-viewer-missing", |s| {
        hsa(s);
        lose(s, &[(3, Lost::Missing)]);
        view(s, 2, Doing::Looking);
    }),
    ("receipts-viewer-rename", |s| {
        hsa(s);
        view(s, 1, Doing::Renaming(Box::new(Typing(TextDraft::new("Statement.pdf")))));
    }),
    ("receipts-viewer-remove", |s| {
        hsa(s);
        view(s, 0, Doing::Removing);
    }),
    ("receipts-viewer-hidden", |s| {
        hsa(s);
        s.hide_amounts = true;
        view(s, 0, Doing::Looking);
    }),
];
