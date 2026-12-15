use super::*;

fn read(text: &str) -> Option<Top> {
    top(text.as_bytes()).unwrap_or_else(|e| panic!("{text}: {e}"))
}

#[test]
fn the_top_level_is_read_without_the_rest() {
    let book = read(r#" {"version": 1, "accounts": [{"id": 1, "deep": {"version": 9, "money_encrypted": 1}}], "settings": {}}"#);
    assert_eq!(book, Some(Top { envelope: false, version: Some(1), level: None, core: true, money: true, sections: 2 }));
    assert_eq!(read(r#"{"money_encrypted": 1, "salt": "x"}"#), Some(Top { envelope: true, ..Top::default() }));
    assert_eq!(read(r#"{"version": 3, "settings": {}}"#), Some(Top { version: Some(3), money: true, sections: 1, ..Top::default() }));
    assert_eq!(read("{}"), Some(Top::default()));
}

#[test]
fn a_version_is_a_whole_number_from_zero_up() {
    for odd in [r#""1""#, "1.0", "-1", "null", "[1]", r#"{"n": 1}"#, "true"] {
        assert_eq!(read(&format!(r#"{{"version": {odd}, "bills": []}}"#)).and_then(|t| t.version), None, "{odd}");
    }
    assert_eq!(read(r#"{"version": 0}"#).and_then(|t| t.version), Some(0));
    assert_eq!(read(r#"{"version": 1, "version": 99}"#).and_then(|t| t.version), Some(99), "the last one");
}

#[test]
fn json_that_is_no_object_and_text_that_is_no_json() {
    for other in ["[1, 2]", "\n\t 7", r#""text""#, "null", "true"] {
        assert_eq!(read(other), None, "{other}");
    }
    for broken in ["", "   ", "{", r#"{"version": 1,}"#, r#"{"version": 1} x"#, "[1, 2", "\u{feff}{}", r#"{"bills": [}"#] {
        assert!(top(broken.as_bytes()).is_err(), "{broken}");
    }
}

/// Files that are JSON in shape and not in substance (or the reverse), and some at the edges.
pub fn odd_files() -> Vec<Vec<u8>> {
    let deep = |levels: usize| format!(r#"{{"version": 1, "accounts": [], "later": {}{}}}"#, "[".repeat(levels), "]".repeat(levels));
    let mut files: Vec<Vec<u8>> = [
        // Text that isn't text: half a surrogate pair, in a field Money doesn't know, in one
        // it does, in a key, and a whole pair (which is fine).
        r#"{"version": 1, "accounts": [], "later": "\ud800"}"#,
        r#"{"version": 1, "accounts": [{"id": 1, "name": "a", "category": "cash", "later": "\udc00"}]}"#,
        r#"{"version": 1, "accounts": [{"id": 1, "name": "\ud800", "category": "cash"}]}"#,
        r#"{"version": 1, "accounts": [], "\ud800": 1}"#,
        r#"{"version": 1, "accounts": [], "later": {"deep": [{"\udc00": 1}]}}"#,
        r#"{"version": 1, "accounts": [], "later": "\ud83d\ude00", "\u0062ills": []}"#,
        // Numbers nothing can hold, and ones only a float can.
        r#"{"version": 1, "accounts": [], "later": 1e400}"#,
        r#"{"version": 1, "accounts": [], "later": [-1e400, {"x": 1E+999}]}"#,
        r#"{"version": 1, "accounts": [], "later": [-0, 1e308, 18446744073709551616, 0.1e-999]}"#,
        r#"{"accounts": 1e400, "version": 99}"#,
        r#"{"version": 99, "accounts": "\ud800"}"#,
        r#"{"version": 4294967296, "accounts": []}"#,
        r#"{"version": 18446744073709551616, "accounts": []}"#,
        r#"{"version": 1e400, "accounts": []}"#,
        // Not objects.
        "[1e400]",
        "1e999",
        r#""\udfff""#,
        r#"[{"a": ["\ud800"]}]"#,
        // A key Money doesn't know, twice; an encrypted file's marker beside other things.
        r#"{"version": 1, "accounts": [], "later": 1, "later": 2}"#,
        r#"{"money_encrypted": 1, "version": 99}"#,
        r#"{"money_encrypted": 1, "later": "\ud800"}"#,
        r#"{"version": 1, "accounts": [], "money_encrypted": 1e400}"#,
    ]
    .iter()
    .map(|text| text.as_bytes().to_vec())
    .collect();
    // Bytes that aren't UTF-8, in each of those places.
    for text in [
        r#"{"version": 1, "accounts": [], "later": "ab?"}"#,
        r#"{"version": 1, "accounts": [{"id": 1, "name": "?", "category": "cash"}]}"#,
        r#"{"version": 1, "accounts": [], "la?er": 1}"#,
        r#"{"version": 1, "accounts": [], "later": [{"k?y": 1}]}"#,
        r#"{"version": 99, "accounts": "?"}"#,
        r#"{"money_encrypted": 1, "data": "?"}"#,
        r#"["caf?"]"#,
        r#""?""#,
    ] {
        files.push(text.bytes().map(|b| if b == b'?' { 0xFF } else { b }).collect());
    }
    // Nesting, either side of as deep as serde_json goes.
    for levels in [120, 125, 126, 127, 128, 200, 5000] {
        files.push(deep(levels).into_bytes());
        files.push(format!("{}{}", "[".repeat(levels), "]".repeat(levels)).into_bytes());
        // And in objects, which a value inside a field Money doesn't know may be.
        files.push(format!(r#"{{"version": 1, "accounts": [], "later": {}1{}}}"#, r#"{"a": "#.repeat(levels), "}".repeat(levels)).into_bytes());
    }
    files
}

#[test]
fn a_file_is_json_here_exactly_when_it_is_json_read_into_a_value() {
    for file in odd_files() {
        let shown = String::from_utf8_lossy(&file[..file.len().min(90)]).into_owned();
        let here = top(&file);
        let there = serde_json::from_slice::<serde_json::Value>(&file);
        match (&here, &there) {
            (Ok(top), Ok(value)) => {
                assert_eq!(top.is_some(), value.is_object(), "{shown}");
                if let Some(top) = top {
                    assert_eq!(top.envelope, value.get(MARKER).is_some(), "{shown}");
                    assert_eq!(top.version, value.get("version").and_then(serde_json::Value::as_u64), "{shown}");
                }
            }
            // The same fault, found at the same place.
            (Err(a), Err(b)) => assert_eq!((a.classify(), a.line(), a.column()), (b.classify(), b.line(), b.column()), "{shown}"),
            _ => panic!("{shown}: here {:?}, into a value {:?}", here.as_ref().map(|_| ()), there.as_ref().map(|_| ())),
        }
    }
}
