use super::*;

fn v(text: &str) -> Version {
    Version::parse(text).unwrap()
}

#[test]
fn a_version_is_three_small_numbers_and_its_sequence_keeps_their_order() {
    for bad in ["", "1", "1.2", "1.2.3.4", "1.2.x", "1.2.-3", "1.2.3-beta", "01.2.3", "1..3", "1000.0.0", " 1.2.3", "v1.2.3"] {
        assert_eq!(Version::parse(bad), None, "{bad:?}");
    }
    assert_eq!(v("0.1.0").sequence(), 1_000);
    assert_eq!(v("1.2.3").sequence(), 1_002_003);
    let ordered = ["0.1.0", "0.1.1", "0.1.999", "0.2.0", "0.10.0", "0.999.999", "1.0.0", "999.999.999"].map(v);
    assert!(ordered.windows(2).all(|w| w[0] < w[1] && w[0].sequence() < w[1].sequence()));
    assert_eq!(v("0.10.2").to_string(), "0.10.2");
}

const TEXT: &str = "published 2026-12-23T18:00:00Z\n- Compare two dates.\n\n- Filter bills.\n";

#[test]
fn the_notes_are_the_bullets_in_the_authors_order() {
    assert_eq!(Notes::parse(TEXT).bullets, ["Compare two dates.", "Filter bills."]);
    assert_eq!(Notes::parse(""), Notes::default());
}

#[test]
fn an_age_is_left_out_without_a_believable_time() {
    let notes = Notes::parse(TEXT);
    let then = notes.published.unwrap();
    for (later, words) in [(0, "just now"), (59, "just now"), (60, "1m ago"), (3 * 3_600 + 5, "3h ago"), (86_400, "1d ago"), (40 * 86_400, "40d ago")] {
        assert_eq!(notes.age(then + later).as_deref(), Some(words));
    }
    assert_eq!(notes.age(then - 1), None);
    for bad in ["", "published yesterday", "published 1901-01-01T00:00:00Z"] {
        assert_eq!(Notes::parse(bad).age(then), None, "{bad:?}");
    }
}

#[test]
fn hostile_notes_are_cut_down_to_plain_short_lines() {
    let long = "x".repeat(10_000);
    let many = "- one\n".repeat(500);
    let text = format!("- a\u{202e}b\u{200b}c\u{7}\n- {long}\n<script>\n[link](https://example.com)\n- \u{200b}\n{many}- not shown\n");
    let bullets = Notes::parse(&text).bullets;
    assert_eq!(bullets[0], "abc");
    assert_eq!(bullets[1].chars().count(), MAX_BULLET_CHARS);
    assert_eq!(bullets.len(), MAX_BULLETS);
    assert!(bullets[2..].iter().all(|b| b == "one"));
    // Nothing past the limit is read, which here falls in the middle of a character.
    let cut = Notes::parse(&format!("- a{}\n- too far\n", "é".repeat(MAX_NOTES_BYTES / 2))).bullets;
    assert_eq!(cut.iter().map(|b| b.chars().count()).collect::<Vec<_>>(), [MAX_BULLET_CHARS]);
}

#[test]
fn sizes_read_as_finder_has_them() {
    let sized = |size| Offer { version: v("0.2.0"), size, digest: String::new(), notes: Notes::default() }.size_words();
    assert_eq!([1, 999_999, 1_000_000, 60_400_000, 60_500_000].map(sized), ["1 KB", "1000 KB", "1 MB", "60 MB", "61 MB"]);
}
