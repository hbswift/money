//! Fast-path parsing and top-level inspection of book files without building a
//! `serde_json::Value` (which cost more time and memory than the book itself).
//!
//! Valid version 2 plain books at or below this build's level are parsed straight into
//! [`Data`](crate::model::Data) in a single pass ([`deserialize_current`]) that observes top-level
//! keys alongside `serde_ignored` (raising an older level to this build's, as `folder::plain`
//! does). Anything unusual—an encrypted file, an older or newer version, a newer level, a missing
//! section, an unknown field, or a parse error—falls back to [`top`], one pass over the top level
//! that builds nothing (is it JSON, is it an object, does it claim to be an encrypted book, which
//! version and level does it give, and which of Money's sections does it have), and then
//! `folder::plain`, with the same errors.
//!
//! [`top`] is as strict as reading into a `Value` was ([`Checked`]): a file is JSON here
//! exactly when it was JSON there. That matters past this pass too, because `Data` skips the
//! fields it doesn't know without looking inside them.

use serde::Deserialize;
use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};

use super::crypt::MARKER;
use crate::model::{Data, LEVEL, VERSION};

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

/// Fast single-pass deserialize for valid, unencrypted version 2 books at or below [`LEVEL`].
///
/// Observes top-level keys during the single `serde_ignored` pass into [`Data`] so normal books
/// skip the second full JSON walk in [`top`]. An older level takes this path and is raised to
/// [`LEVEL`], as `plain` does. Returns `None` on anything unusual (non-object, encrypted envelope,
/// missing/older/newer version, newer level, missing section, unknown field, or parse error) so
/// the caller falls back to [`top`] + `plain` with identical error classification.
pub(super) fn deserialize_current(bytes: &[u8]) -> Option<Data> {
    let first = bytes.iter().find(|b| !matches!(b, b' ' | b'\t' | b'\n' | b'\r'));
    if first != Some(&b'{') {
        return None;
    }
    let mut reader = serde_json::Deserializer::from_slice(bytes);
    let mut stats = TopStats::default();
    let mut ignored = false;
    let mut data: Data = serde_ignored::deserialize(
        TopSniff { inner: &mut reader, stats: &mut stats },
        |_| ignored = true,
    )
    .ok()?;
    if reader.end().is_err()
        || ignored
        || stats.envelope
        || !stats.saw_version
        || data.version != VERSION
        || data.level > LEVEL
        || !stats.money
        || (stats.saw_level && stats.sections < MONEY_KEYS.len())
    {
        return None;
    }
    data.version = VERSION;
    data.level = data.level.max(LEVEL);
    data.normalize();
    Some(data)
}

#[derive(Default)]
struct TopStats {
    envelope: bool,
    saw_version: bool,
    saw_level: bool,
    money: bool,
    sections: usize,
}

impl TopStats {
    fn observe(&mut self, key: &str) {
        if key == "version" {
            self.saw_version = true;
        } else if key == "level" {
            self.saw_level = true;
        } else if key == MARKER {
            self.envelope = true;
        } else if MONEY_KEYS.contains(&key) {
            self.money = true;
            self.sections += 1;
        }
    }
}

struct TopSniff<'a, D> {
    inner: D,
    stats: &'a mut TopStats,
}

impl<'de, 'a, D: Deserializer<'de>> Deserializer<'de> for TopSniff<'a, D> {
    type Error = D::Error;

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner.deserialize_struct(name, fields, TopVisitor { inner: visitor, stats: self.stats })
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        self.inner.deserialize_map(TopVisitor { inner: visitor, stats: self.stats })
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        self.inner.deserialize_any(TopVisitor { inner: visitor, stats: self.stats })
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple
        tuple_struct enum identifier ignored_any
    }
}

struct TopVisitor<'a, V> {
    inner: V,
    stats: &'a mut TopStats,
}

impl<'de, 'a, V: Visitor<'de>> Visitor<'de> for TopVisitor<'a, V> {
    type Value = V::Value;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.inner.expecting(f)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        self.inner.visit_map(TopMapAccess { inner: map, stats: self.stats })
    }
}

struct TopMapAccess<'a, A> {
    inner: A,
    stats: &'a mut TopStats,
}

impl<'de, 'a, A: MapAccess<'de>> MapAccess<'de> for TopMapAccess<'a, A> {
    type Error = A::Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, Self::Error> {
        self.inner.next_key_seed(TopKeySeed { inner: seed, stats: self.stats })
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Self::Error> {
        self.inner.next_value_seed(seed)
    }
}

struct TopKeySeed<'a, K> {
    inner: K,
    stats: &'a mut TopStats,
}

impl<'de, 'a, K: DeserializeSeed<'de>> DeserializeSeed<'de> for TopKeySeed<'a, K> {
    type Value = K::Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        self.inner.deserialize(KeyObserver { inner: deserializer, stats: self.stats })
    }
}

struct KeyObserver<'a, D> {
    inner: D,
    stats: &'a mut TopStats,
}

impl<'de, 'a, D: Deserializer<'de>> Deserializer<'de> for KeyObserver<'a, D> {
    type Error = D::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        self.inner.deserialize_any(KeyVisitor { inner: visitor, stats: self.stats })
    }

    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        self.inner.deserialize_identifier(KeyVisitor { inner: visitor, stats: self.stats })
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        self.inner.deserialize_str(KeyVisitor { inner: visitor, stats: self.stats })
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        self.inner.deserialize_string(KeyVisitor { inner: visitor, stats: self.stats })
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char
        bytes byte_buf option unit unit_struct newtype_struct seq tuple
        tuple_struct map struct enum ignored_any
    }
}

struct KeyVisitor<'a, V> {
    inner: V,
    stats: &'a mut TopStats,
}

impl<'de, 'a, V: Visitor<'de>> Visitor<'de> for KeyVisitor<'a, V> {
    type Value = V::Value;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.inner.expecting(f)
    }

    fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
        self.stats.observe(v);
        self.inner.visit_str(v)
    }

    fn visit_borrowed_str<E: serde::de::Error>(self, v: &'de str) -> Result<Self::Value, E> {
        self.stats.observe(v);
        self.inner.visit_borrowed_str(v)
    }

    fn visit_string<E: serde::de::Error>(self, v: String) -> Result<Self::Value, E> {
        self.stats.observe(&v);
        self.inner.visit_string(v)
    }

    fn visit_bytes<E: serde::de::Error>(self, v: &[u8]) -> Result<Self::Value, E> {
        if let Ok(s) = std::str::from_utf8(v) {
            self.stats.observe(s);
        }
        self.inner.visit_bytes(v)
    }

    fn visit_borrowed_bytes<E: serde::de::Error>(self, v: &'de [u8]) -> Result<Self::Value, E> {
        if let Ok(s) = std::str::from_utf8(v) {
            self.stats.observe(s);
        }
        self.inner.visit_borrowed_bytes(v)
    }
}

#[cfg(test)]
#[path = "sniff_tests.rs"]
pub(super) mod tests;
