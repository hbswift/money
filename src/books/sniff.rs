//! One pass over a file's top level, building nothing: is it JSON, is it an object, does it
//! claim to be an encrypted book, which version does it give, and does it have any of Money's
//! sections. A book is then parsed straight into [`Data`](crate::model::Data): reading a file
//! into a `serde_json::Value` first cost more time and memory than the book itself.

use serde::Deserialize;
use serde::de::{Deserializer, IgnoredAny, MapAccess, Visitor};

use super::crypt::MARKER;

/// The sections a file needs one of to be damaged rather than not Money's, when it has no
/// version.
const CORE_KEYS: [&str; 3] = ["accounts", "bills", "snapshots"];
/// The top-level sections a Money file has (it is always saved with all of them).
const MONEY_KEYS: [&str; 6] = ["accounts", "snapshots", "bills", "categories", "scenarios", "settings"];

/// What the top level of a JSON object says about the file.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Top {
    /// It claims to be an encrypted book (whatever else is wrong with it).
    pub envelope: bool,
    /// Its `version`, when that is a whole number from zero up.
    pub version: Option<u64>,
    /// It has accounts, bills or snapshots.
    pub core: bool,
    /// It has one of Money's sections.
    pub money: bool,
}

impl<'de> Deserialize<'de> for Top {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Top, D::Error> {
        struct Keys;
        impl<'de> Visitor<'de> for Keys {
            type Value = Top;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Top, A::Error> {
                let mut top = Top::default();
                while let Some(key) = map.next_key::<String>()? {
                    if key == "version" {
                        // One small value, read whole so "a whole number from zero up" is
                        // serde_json's own rule. A repeated key: the last one, as a map has it.
                        top.version = map.next_value::<serde_json::Value>()?.as_u64();
                        continue;
                    }
                    top.envelope |= key == MARKER;
                    top.core |= CORE_KEYS.contains(&key.as_str());
                    top.money |= MONEY_KEYS.contains(&key.as_str());
                    map.next_value::<IgnoredAny>()?;
                }
                Ok(top)
            }
        }
        d.deserialize_map(Keys)
    }
}

/// Reads the top level of `bytes`. `Ok(None)`: JSON, but not an object. `Err`: not JSON.
pub fn top(bytes: &[u8]) -> Result<Option<Top>, serde_json::Error> {
    // JSON's own white space, which is all serde_json skips before a value.
    let first = bytes.iter().find(|b| !matches!(b, b' ' | b'\t' | b'\n' | b'\r'));
    if first == Some(&b'{') {
        serde_json::from_slice::<Top>(bytes).map(Some)
    } else {
        serde_json::from_slice::<IgnoredAny>(bytes).map(|_| None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Option<Top> {
        top(text.as_bytes()).unwrap_or_else(|e| panic!("{text}: {e}"))
    }

    #[test]
    fn the_top_level_is_read_without_the_rest() {
        let book = read(r#" {"version": 1, "accounts": [{"id": 1, "deep": {"version": 9, "money_encrypted": 1}}], "settings": {}}"#);
        assert_eq!(book, Some(Top { envelope: false, version: Some(1), core: true, money: true }));
        assert_eq!(read(r#"{"money_encrypted": 1, "salt": "x"}"#), Some(Top { envelope: true, ..Top::default() }));
        assert_eq!(read(r#"{"version": 3, "settings": {}}"#), Some(Top { version: Some(3), money: true, ..Top::default() }));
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
}
