//! What a file is, what it may be called, and what the book keeps of it.

use super::*;
use crate::model::demo;
use crate::model::expenses::BillInput;
use crate::model::household::household;
use crate::model::periods::Choice;

fn heic(brands: &[&[u8; 4]]) -> Vec<u8> {
    let mut b = ((8 + 8 + brands.len() * 4) as u32).to_be_bytes().to_vec();
    b.extend_from_slice(b"ftyp");
    b.extend_from_slice(brands[0]);
    b.extend_from_slice(&[0; 4]);
    brands.iter().for_each(|x| b.extend_from_slice(*x));
    b.extend_from_slice(&[0; 32]);
    b
}

pub(crate) fn attached(digit: char, name: &str) -> Attachment {
    Attachment {
        id: AttachmentId(0),
        name: name.into(),
        kind: FileKind::Pdf,
        size: 10,
        added: demo::today(),
        sha256: "0".repeat(64),
        file: digit.to_string().repeat(FILE_DIGITS),
        key: None,
    }
}

/// The issue's example: four bills tagged HSA, three with receipts, one of those with two.
pub(crate) fn example() -> (Data, Vec<BillId>) {
    let mut d = Data::new_file();
    let health = d.categories.iter().find(|c| c.name == "Health").map(|c| c.id).unwrap();
    let mut bill = |m, day, cents, payee: &str, tags: &[&str]| {
        d.add_bill(BillInput {
            date: Date::new(2026, m, day).unwrap(),
            category: health,
            amount: Money::from_cents(cents),
            payee: payee.into(),
            note: String::new(),
            tags: tags.iter().map(|t| (*t).to_owned()).collect(),
            debt: None,
            splits: Vec::new(),
        })
    };
    let ids = vec![
        bill(3, 14, 21_604, "Riverside Clinic", &["HSA"]),
        bill(2, 24, 11_278, "Fernwick Pharmacy", &["HSA"]),
        bill(1, 27, 17_179, "Orchard Hill Clinic", &["HSA"]),
        bill(1, 8, 4_850, "East Pier Pharmacy", &["HSA"]),
        bill(4, 1, 9_900, "Gym", &["Fitness"]),
    ];
    d.set_bill_files(ids[0], vec![attached('a', "Receipt.pdf"), attached('b', "Statement.pdf")]);
    d.set_bill_files(ids[1], vec![attached('c', "Prescription.pdf")]);
    d.set_bill_files(ids[2], vec![attached('d', "Visit.pdf")]);
    (d, ids)
}

fn tagged(tag: &str) -> TagFilter {
    TagFilter { tags: vec![tag.into()], all: false }
}

#[test]
fn a_file_is_what_its_first_bytes_say() {
    assert_eq!(sniff(b"\x89PNG\r\n\x1a\nrest"), Some(FileKind::Png));
    assert_eq!(sniff(&[0xff, 0xd8, 0xff, 0xe0]), Some(FileKind::Jpeg));
    assert_eq!(sniff(b"%PDF-1.7\n"), Some(FileKind::Pdf));
    assert_eq!(sniff(b"junk before\n%PDF-1.4"), Some(FileKind::Pdf));
    assert_eq!(sniff(&heic(&[b"heic", b"mif1"])), Some(FileKind::Heic));
    assert_eq!(sniff(&heic(&[b"mif1", b"heic"])), Some(FileKind::Heic));
    assert_eq!(sniff(&heic(&[b"avif", b"mif1"])), None, "AVIF isn't taken");
    assert_eq!(sniff(&heic(&[b"isom", b"mp42"])), None, "nor is a film");
    for none in [&b"GIF89a"[..], b"PK\x03\x04", b"hello", b"", b"\x00\x00\x00\x08ftyp", b"\xff\xff\xff\xffftyp"] {
        assert_eq!(sniff(none), None, "{none:?}");
    }
    assert_eq!(check(b""), Err(Refused::Empty));
    assert_eq!(check(b"hello"), Err(Refused::WrongType));
    let mut big = b"%PDF-1.7\n".to_vec();
    big.resize(MAX_BYTES as usize, 0);
    assert_eq!(check(&big), Ok(FileKind::Pdf), "25 MB is allowed");
    big.push(0);
    assert_eq!(check(&big), Err(Refused::TooLarge));
}

#[test]
fn a_name_is_tidied_and_ends_as_the_file_does() {
    let name = |s: &str, k| tidy_name(s, k);
    assert_eq!(name("Receipt.JPG", FileKind::Jpeg).as_deref(), Some("Receipt.JPG"), "an ending of its kind is left");
    assert_eq!(name("scan.pdf", FileKind::Png).as_deref(), Some("scan.png"));
    assert_eq!(name("v1.2", FileKind::Pdf).as_deref(), Some("v1.2.pdf"));
    assert_eq!(name("  a/b:c\\d\n ", FileKind::Pdf).as_deref(), Some("a b c d.pdf"));
    assert_eq!(name("..hidden.pdf", FileKind::Pdf).as_deref(), Some("hidden.pdf"));
    assert_eq!(name(" .pdf", FileKind::Pdf).as_deref(), Some("pdf.pdf"));
    for none in ["", "   ", "///", "..."] {
        assert_eq!(name(none, FileKind::Pdf), None, "{none:?}");
    }
    let long = name(&"é".repeat(500), FileKind::Heic).unwrap();
    assert_eq!(long.chars().count(), MAX_NAME);
}

#[test]
fn only_a_name_money_made_leads_to_a_file() {
    let mut a = attached('a', "x.pdf");
    assert_eq!(a.stored_name(), Some(format!("{}.pdf", "a".repeat(32))));
    a.key = Some(FileKey("secret".into()));
    assert_eq!(a.stored_name(), Some(format!("{}.enc", "a".repeat(32))));
    assert_eq!(a.stored_size(), 10 + SEALED_EXTRA);
    assert!(!format!("{a:?}").contains("secret"), "a key is never printed");
    for bad in ["../../Home", "", "a", &"A".repeat(32), &"a".repeat(33), &format!("{}/", "a".repeat(31))] {
        a.file = bad.to_owned();
        assert_eq!(a.stored_name(), None, "{bad:?}");
    }
    assert!(is_readable_name(&format!("{}.jpg", "0".repeat(32))) && !is_readable_name(&format!("{}.enc", "0".repeat(32))));
    assert!(!is_stored_name(&format!("{}.jpg.removed-2026-01-01 000000", "0".repeat(32))));
}

#[test]
fn a_book_without_receipts_is_written_as_before_and_one_with_them_keeps_every_entry() {
    let d = household();
    let text = serde_json::to_string(&d).unwrap();
    assert!(!text.contains("\"files\"") && !text.contains("sha256"));
    let (d, ids) = example();
    let back: Data = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
    assert_eq!(back, d);
    assert_eq!(d.bill(ids[0]).unwrap().files.len(), 2);
    assert!(!serde_json::to_string(&d).unwrap().contains("\"key\""), "a readable file has no key");
    assert_eq!(d.stored_files().len(), 4);
}

#[test]
fn editing_a_bill_keeps_its_receipts_and_ids_are_never_shared() {
    let (mut d, ids) = example();
    let b = d.bill(ids[0]).unwrap().clone();
    d.update_bill(ids[0], BillInput { date: b.date, category: b.category, amount: Money::from_cents(1), payee: "Other".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    assert_eq!(d.bill(ids[0]).unwrap().files, b.files);
    let mut all: Vec<u64> = d.attachments().map(|(_, f)| f.id.0).chain(d.bills.iter().map(|b| b.id.0)).collect();
    let n = all.len();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), n);
    assert!(d.next_id > *all.last().unwrap());
    // A hand-edited book that repeats one.
    let twin = d.bills[0].files[0].id;
    d.bills[1].files[0].id = twin;
    d.normalize();
    assert_eq!(d.bills[0].files[0].id, twin);
    assert_ne!(d.bills[1].files[0].id, twin);
    let other = d.bills[1].files[0].id;
    d.rename_attachment(other, "New.pdf");
    assert_eq!(d.attachment(other).unwrap().1.name, "New.pdf");
    d.remove_attachment(twin);
    assert!(d.attachment(twin).is_none() && d.attachment(other).is_some());
}

#[test]
fn the_issues_example_adds_up() {
    let (d, ids) = example();
    let p = Period::year(2026);
    let l = d.receipt_list(p, Scope::All, None, &tagged("HSA"), |_| true);
    assert_eq!((l.files, l.with.len(), l.lost.len(), l.without.len(), l.bills()), (4, 3, 0, 1, 4));
    assert_eq!(total(&l.all(&d)).cents(), 54_911);
    assert_eq!((total(&l.with).cents(), total(&l.without).cents()), (50_061, 4_850));
    assert_eq!(l.without[0].bill, ids[3]);
    assert_eq!(l.all(&d).iter().map(|r| r.bill).collect::<Vec<_>>(), ids[..4], "newest first");
    let none = d.receipt_list(p, Scope::All, None, &tagged("Fitness"), |_| true);
    assert_eq!((none.files, none.with.len(), none.without.len()), (0, 0, 1));
    assert_eq!(d.receipt_list(p, Scope::Utilities, None, &tagged("HSA"), |_| true).bills(), 0);
}

#[test]
fn a_missing_file_is_told_from_a_bill_that_never_had_one() {
    let (d, ids) = example();
    let p = Period::year(2026);
    // One of the clinic's two, and the pharmacy's only one.
    let gone = ["a".repeat(32), "c".repeat(32)];
    let l = d.receipt_list(p, Scope::All, None, &tagged("HSA"), |f| !gone.contains(&f.file));
    assert_eq!((l.files, l.files_lost), (2, 2));
    assert_eq!(l.lost.iter().map(|r| r.bill).collect::<Vec<_>>(), [ids[1]]);
    assert_eq!(l.without.iter().map(|r| r.bill).collect::<Vec<_>>(), [ids[3]], "\u{201c}no receipt\u{201d} stays true");
    assert_eq!(l.with.len(), 2, "the clinic still has one");
    assert_eq!(total(&l.with) + total(&l.lost) + total(&l.without), total(&l.all(&d)));
}

#[test]
fn all_years_runs_from_the_first_bill_to_the_last_with_nothing_to_compare() {
    let d = household();
    let span = d.all_years(demo::today());
    assert_eq!(span.from, d.first_bill_date().unwrap());
    let w = d.window(Choice::All(span), demo::today());
    assert_eq!((w.full, w.last, w.to_date), (span, None, false));
    assert_eq!(d.bills_in(span, Scope::All).count(), d.bills.len());
    assert_eq!(Choice::All(span).label(), "All years");
    let empty = Data::new_file().all_years(demo::today());
    assert_eq!((empty.from, empty.to), (demo::today(), demo::today()));
}
