use super::*;
use crate::model::expenses::{BillInput, Period};
use crate::model::{BillId, Data, Date};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(crate::model::demo::today)
}

fn bill(d: &mut Data, date: Date, cents: i64, tags: &[&str]) -> BillId {
    let category = d.categories.iter().find(|c| c.name == "Transport").map(|c| c.id).unwrap_or_default();
    d.add_bill(BillInput { date, category, amount: Money::from_cents(cents), payee: String::new(), note: String::new(), tags: tags.iter().map(|t| (*t).to_owned()).collect(), debt: None, splits: Vec::new() })
}

fn fixture() -> Data {
    let mut d = Data::new_file();
    bill(&mut d, on(2025, 6, 1), 10_000, &["conference"]);
    bill(&mut d, on(2026, 3, 1), 4_850, &["conference", "reimbursable"]);
    bill(&mut d, on(2026, 3, 2), 20_000, &["Reimbursable"]);
    bill(&mut d, on(2026, 4, 9), 7_500, &["vacation 2027"]);
    bill(&mut d, on(2026, 5, 9), 1_200, &[]);
    d
}

#[test]
fn a_typed_tag_is_tidied() {
    // One tag as typed.
    assert_eq!(tidy_tag("  kitchen   remodel "), Ok(Some("kitchen remodel".into())));
    assert_eq!(tidy_tag("  "), Ok(None));
    assert_eq!(tidy_tag(&"x".repeat(40)).map(|t| t.map(|t| t.len())), Ok(Some(40)));
    assert_eq!(tidy_tag(&"x".repeat(41)), Err("A tag can be at most 40 characters.".into()));
}

#[test]
fn caps_each_comma_separated_tag_part_by_characters() {
    assert_eq!(cap_tag_parts(&"a".repeat(41)), "a".repeat(40));
    assert_eq!(cap_tag_parts(&"é".repeat(45)), "é".repeat(40));
    assert_eq!(cap_tag_parts("work "), "work ");

    let pasted = format!("{}, {}, ok", "a".repeat(45), "é".repeat(45));
    let capped = cap_tag_parts(&pasted);
    let parts: Vec<_> = capped.split(',').map(|p| tidy_tag(p).unwrap().unwrap()).collect();
    assert_eq!(parts, vec!["a".repeat(40), "é".repeat(40), "ok".to_owned()]);
}

#[test]
fn typing_searches_the_books_tags_and_offers_to_create_what_isnt_one() {
    let d = fixture();
    let names = |s: &TagSearch| s.matches.iter().map(|t| t.name.clone()).collect::<Vec<_>>();
    // Nothing typed, nothing offered.
    assert!(d.search_tags("", &[]).is_empty() && d.search_tags("  , ", &[]).is_empty());
    // A start: the tag that begins with it, then one that only contains it, and the typed
    // text as a new tag last.
    let re = d.search_tags("re", &[]);
    assert_eq!((names(&re), re.create.as_deref()), (vec!["reimbursable".to_owned(), "conference".to_owned()], Some("re")));
    assert_eq!((re.len(), re.row(0), re.row(1), re.row(2), re.row(3)), (3, Some("reimbursable"), Some("conference"), Some("re"), None));
    let rei = d.search_tags("rei", &[]);
    assert_eq!((names(&rei), rei.create.as_deref()), (vec!["reimbursable".to_owned()], Some("rei")));
    // Ignoring case and space; tags that only contain it come after those that start with it.
    let e = d.search_tags("  E ", &[]);
    assert_eq!(names(&e), ["conference", "reimbursable"], "both contain an e (most used first, then by name)");
    let n = d.search_tags("N", &[]);
    assert_eq!(names(&n), ["conference", "vacation 2027"]);
    let c = d.search_tags("C", &[]);
    assert_eq!(names(&c), ["conference", "vacation 2027"], "starts with c, then contains c");
    // A tag typed in full is found, in the spelling in use, and there is nothing to create.
    let full = d.search_tags("VACATION   2027", &[]);
    assert_eq!((names(&full), full.create.as_deref()), (vec!["vacation 2027".to_owned()], None));
    // A tag the bill has already isn't offered again, nor offered as a new one.
    let had = d.search_tags("REI", &["Reimbursable".into()]);
    assert!(had.matches.is_empty() && had.create.as_deref() == Some("REI"));
    let same = d.search_tags("reimbursable", &["reimbursable".into()]);
    assert!(same.is_empty(), "already on the bill: nothing to add");
    let mine = d.search_tags("one off", &["One  Off".into()]);
    assert!(mine.is_empty(), "a new tag already on this bill isn't made twice");
    // Nothing matches: only the row that creates it, tidied.
    let new = d.search_tags(" client   dinner ", &[]);
    assert_eq!((new.matches.len(), new.create.as_deref()), (0, Some("client dinner")));
    // Too long to be a tag: it can't be created (the field says why when it is tried).
    assert_eq!(d.search_tags(&"x".repeat(41), &[]).create, None);
    // At most six matches are listed.
    let mut many = Data::new_file();
    for i in 0..9 {
        bill(&mut many, on(2026, 1, 1 + i), 100, &[&format!("trip {i}")]);
    }
    assert_eq!(many.search_tags("trip", &[]).matches.len(), MAX_MATCHES);
}

#[test]
fn a_tag_keeps_its_first_spelling_and_is_counted_across_years() {
    let d = fixture();
    assert_eq!(d.bills[2].tags, ["reimbursable"], "saved in the spelling already in use");
    let all = d.tags();
    let rows: Vec<(&str, usize, i64)> = all.iter().map(|t| (t.name.as_str(), t.bills, t.total.cents())).collect();
    assert_eq!(rows, [("conference", 2, 14_850), ("reimbursable", 2, 24_850), ("vacation 2027", 1, 7_500)]);
    let in_2026: Vec<(String, usize)> = d.tags_in(2026, Scope::All).into_iter().map(|t| (t.name, t.bills)).collect();
    assert_eq!(in_2026, [("conference".to_owned(), 1), ("reimbursable".to_owned(), 2), ("vacation 2027".to_owned(), 1)]);
    assert_eq!(d.tag_total("Conference", Scope::All).total.cents(), 14_850);
    assert_eq!(d.tag_total("conference", Scope::Utilities).bills, 0, "the utilities filter applies to it too");
}

#[test]
fn tag_totals_group_existing_spellings_and_keep_name_order_on_a_tie() {
    let mut d = Data::new_file();
    bill(&mut d, on(2026, 1, 1), 500, &["Trip B", "Trip A"]);
    bill(&mut d, on(2026, 1, 2), -50, &[]);
    // Spellings already in a file can vary even though the form reuses the first.
    d.bills[1].tags = vec!["trip  a".into(), " TRIP B ".into()];
    let matches = d.search_tags("trip", &[]).matches;
    assert_eq!(matches, ["Trip A", "Trip B"].map(|name| TagInfo { name: name.into(), bills: 2, total: Money::from_cents(450) }));
}

#[test]
fn the_filter_is_any_by_default_and_all_on_request() {
    let d = fixture();
    let mut f = TagFilter::default();
    assert!(!f.is_active() && d.bills.iter().all(|b| f.matches(b)));
    f.toggle("conference");
    f.toggle("REIMBURSABLE");
    assert_eq!(d.bills.iter().filter(|b| f.matches(b)).count(), 3, "any");
    assert_eq!(f.words(), "conference or REIMBURSABLE");
    f.all = true;
    assert_eq!(d.bills.iter().filter(|b| f.matches(b)).count(), 1, "all");
    f.toggle("conference");
    assert_eq!(f.single(), Some("REIMBURSABLE"));

    // The filtered document is what every Expenses figure is computed from.
    let shown = d.tagged(&f);
    assert_eq!(shown.bills.len(), 2);
    assert_eq!(shown.total(Period::year(2026), Scope::All).cents(), 24_850);
    assert_eq!(shown.categories, d.categories);
}

#[test]
fn renaming_onto_an_existing_tag_merges_and_deleting_leaves_the_bills() {
    let mut d = fixture();
    assert_eq!(d.rename_tag("conference", "Reimbursable"), 2);
    assert_eq!(d.bills[0].tags, ["reimbursable"], "the tag merged into keeps its spelling");
    assert_eq!(d.bills[1].tags, ["reimbursable"], "a bill that had both keeps one");
    assert_eq!(d.tags().len(), 2);
    // A plain rename, and a change of case only.
    assert_eq!(d.rename_tag("vacation 2027", "Italy 2027"), 1);
    assert_eq!(d.rename_tag("reimbursable", "Reimbursable"), 3);
    assert_eq!(d.tags().iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Italy 2027", "Reimbursable"]);
    assert_eq!(d.rename_tag("Reimbursable", "  "), 0, "an empty name changes nothing");
    let bills = d.bills.len();
    assert_eq!(d.delete_tag("italy 2027"), 1);
    assert_eq!(d.bills.len(), bills, "the bills stay");
    assert!(d.bills[3].tags.is_empty());
}

#[test]
fn a_bill_without_tags_is_saved_as_before() {
    let d = fixture();
    let plain = serde_json::to_string(&d.bills[4]).unwrap_or_default();
    assert!(!plain.contains("tags"), "{plain}");
    let back: Bill = serde_json::from_str(&serde_json::to_string(&d.bills[1]).unwrap_or_default()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back, d.bills[1]);
    let old: Bill = serde_json::from_str(r#"{"id":3,"date":"2026-01-02","category":4,"amount":500}"#).unwrap_or_else(|e| panic!("{e}"));
    assert!(old.tags.is_empty());
}

#[test]
fn greek_final_sigma_matches_across_case() {
    let mut d = Data::new_file();
    bill(&mut d, on(2026, 3, 1), 1_000, &["ΤΑΞΙΔΙΑ ΦΟΡΟΣ"]);
    bill(&mut d, on(2026, 3, 2), 2_500, &["ταξιδια φορος"]);
    let tags = d.tags();
    assert_eq!(tags, [TagInfo { name: "ΤΑΞΙΔΙΑ ΦΟΡΟΣ".into(), bills: 2, total: Money::from_cents(3_500) }]);
    let found = d.search_tags("ταξιδια φορος", &[]);
    assert_eq!(found.matches, tags);
    assert_eq!(found.create, None);
}
