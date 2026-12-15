//! One pass over a file's top level, building nothing: is it JSON, is it an object, does it
//! claim to be an encrypted book, which version does it give, and does it have any of Money's
//! sections. A book is then parsed straight into [`Data`](crate::model::Data): reading a file
//! into a `serde_json::Value` first cost more time and memory than the book itself.
//!
//! The pass is as strict as reading into a `Value` was ([`Checked`]): a file is JSON here
//! exactly when it was JSON there. That matters past this pass too, because `Data` skips the
//! fields it doesn't know without looking inside them.

use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, SeqAccess, Visitor};

use super::crypt::MARKER;

/// The sections a file needs one of to be damaged rather than not Money's, when it has no
/// version.
const CORE_KEYS: [&str; 3] = ["accounts", "bills", "snapshots"];
/// The top-level sections a Money file has (it is always saved with all of them).
pub(super) const MONEY_KEYS: [&str; 6] = ["accounts", "snapshots", "bills", "categories", "scenarios", "settings"];

/// What the top level of a JSON object says about the file.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Top {
    /// It claims to be an encrypted book (whatever else is wrong with it).
    pub envelope: bool,
    /// Its `version`, when that is a whole number from zero up.
    pub version: Option<u64>,
    /// Its format `level` (`model::LEVEL`), when that is a whole number from zero up.
    pub level: Option<u64>,
    /// It has accounts, bills or snapshots.
    pub core: bool,
    /// It has one of Money's sections.
    pub money: bool,
    /// Count the six always-written sections before Data's defaults are applied.
    pub sections: usize,
}

/// Any JSON value, checked as reading it into a `serde_json::Value` checks it and built into
/// nothing: its text is UTF-8 with no half of a surrogate pair on its own, its numbers are
/// ones a `Value` can hold, and it is nested no deeper than serde_json goes. (serde's own
/// `IgnoredAny` checks none of those: it only finds where a value ends.)
struct Checked;

impl<'de> Deserialize<'de> for Checked {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Checked, D::Error> {
        struct Any;
        impl<'de> Visitor<'de> for Any {
            type Value = Checked;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("any JSON value")
            }

            fn visit_bool<E>(self, _: bool) -> Result<Checked, E> {
                Ok(Checked)
            }

            fn visit_i64<E>(self, _: i64) -> Result<Checked, E> {
                Ok(Checked)
            }

            fn visit_u64<E>(self, _: u64) -> Result<Checked, E> {
                Ok(Checked)
            }

            fn visit_f64<E>(self, _: f64) -> Result<Checked, E> {
                Ok(Checked)
            }

            fn visit_str<E>(self, _: &str) -> Result<Checked, E> {
                Ok(Checked)
            }

            fn visit_unit<E>(self) -> Result<Checked, E> {
                Ok(Checked)
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Checked, A::Error> {
                while seq.next_element::<Checked>()?.is_some() {}
                Ok(Checked)
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Checked, A::Error> {
                while map.next_entry::<Checked, Checked>()?.is_some() {}
                Ok(Checked)
            }
        }
        d.deserialize_any(Any)
    }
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
                    if key == "level" {
                        top.level = map.next_value::<serde_json::Value>()?.as_u64();
                        continue;
                    }
                    top.envelope |= key == MARKER;
                    top.core |= CORE_KEYS.contains(&key.as_str());
                    if MONEY_KEYS.contains(&key.as_str()) {
                        top.money = true;
                        top.sections += 1;
                    }
                    map.next_value::<Checked>()?;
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
        serde_json::from_slice::<Checked>(bytes).map(|_| None)
    }
}

#[cfg(test)]
#[path = "sniff_tests.rs"]
pub(super) mod tests;
