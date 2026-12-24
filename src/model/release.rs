//! A release of Money as the update feed describes it: its version, size and notes.
//!
//! The version, the size and the digest are covered by the release's signature. **The notes are
//! not** (`rune_update::trust` signs the download, not the words about it), so they are untrusted
//! plain text: [`Notes::parse`] keeps bullets and versions only, drops characters that could
//! disguise a line, and stops at fixed limits.
//!
//! What `scripts/release` writes in the manifest's `notes`:
//!
//! ```text
//! published 2026-12-23T18:00:00Z
//! ## 0.2.0
//! - Compare two balance dates side by side.
//! ## 0.1.1
//! - Keep your place when switching books.
//! ```

use std::fmt;

/// The most of the notes that is read and shown.
const MAX_NOTES_BYTES: usize = 64 * 1024;
const MAX_RELEASES: usize = 20;
const MAX_BULLETS: usize = 40;
const MAX_BULLET_CHARS: usize = 400;

/// `major.minor.patch`, digits only, each below 1000 so that [`Version::sequence`] keeps the
/// order of versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u16, u16, u16);

impl Version {
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.split('.').map(|p| {
            let plain = !p.is_empty() && p.len() <= 3 && p.bytes().all(|b| b.is_ascii_digit()) && (p == "0" || !p.starts_with('0'));
            plain.then(|| p.parse::<u16>().ok()).flatten()
        });
        let version = Version(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }

    /// The number a release is signed with, which may never go down. From the version and not
    /// the commit count: the history may be rewritten, and a count that fell would stop updates.
    pub fn sequence(self) -> u64 {
        u64::from(self.0) * 1_000_000 + u64::from(self.1) * 1_000 + u64::from(self.2)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// What one release changed, in the author's order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changes {
    pub version: Version,
    pub bullets: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    /// When the offered release was published, in seconds since 1970.
    pub published: Option<u64>,
    /// Newest first.
    pub releases: Vec<Changes>,
}

impl Notes {
    /// The notes for someone going from `installed` to `offered`: every version after the one
    /// they have. Lines that aren't a version or a bullet are left out.
    pub fn parse(text: &str, installed: Version, offered: Version) -> Notes {
        let mut end = text.len().min(MAX_NOTES_BYTES);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let mut notes = Notes::default();
        let mut current: Option<Changes> = None;
        let mut finished = Vec::new();
        for line in text[..end].lines().map(str::trim) {
            if let Some(at) = line.strip_prefix("published ") {
                notes.published = chrono::DateTime::parse_from_rfc3339(at.trim()).ok().and_then(|t| u64::try_from(t.timestamp()).ok());
            } else if let Some(heading) = line.strip_prefix("## ") {
                finished.extend(current.take());
                current = Version::parse(heading.trim()).map(|version| Changes { version, bullets: Vec::new() });
            } else if let Some(bullet) = line.strip_prefix("- ")
                && let Some(changes) = &mut current
                && changes.bullets.len() < MAX_BULLETS
            {
                let words = plain(bullet);
                if !words.is_empty() {
                    changes.bullets.push(words);
                }
            }
        }
        finished.extend(current);
        finished.retain(|c| c.version > installed && c.version <= offered && !c.bullets.is_empty());
        finished.sort_by_key(|c| std::cmp::Reverse(c.version));
        finished.dedup_by_key(|c| c.version);
        finished.truncate(MAX_RELEASES);
        notes.releases = finished;
        notes
    }

    /// "3h ago", or nothing when the time is missing or still to come.
    pub fn age(&self, now: u64) -> Option<String> {
        let seconds = now.checked_sub(self.published?)?;
        Some(match seconds {
            0..60 => "just now".to_owned(),
            60..3_600 => format!("{}m ago", seconds / 60),
            3_600..86_400 => format!("{}h ago", seconds / 3_600),
            _ => format!("{}d ago", seconds / 86_400),
        })
    }
}

/// One line of someone else's text: no control characters, and none that reorder or hide what
/// is around them.
fn plain(text: &str) -> String {
    let disguises = |c: char| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    let kept: String = text.chars().filter(|c| !disguises(*c)).take(MAX_BULLET_CHARS).collect();
    kept.trim().to_owned()
}

/// A release the person can be offered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub version: Version,
    /// The download's size in bytes, and the SHA-256 it must have: with the version, what
    /// makes this release this one.
    pub size: u64,
    pub digest: String,
    pub notes: Notes,
}

impl Offer {
    /// Whether `other` is the same download, whatever is said about it.
    pub fn same_release(&self, other: &Offer) -> bool {
        self.version == other.version && self.size == other.size && self.digest == other.digest
    }

    /// "60 MB", as Finder counts.
    pub fn size_words(&self) -> String {
        match self.size {
            0..1_000_000 => format!("{} KB", self.size.div_ceil(1_000)),
            _ => format!("{} MB", (self.size + 500_000) / 1_000_000),
        }
    }
}

#[cfg(test)]
#[path = "release_tests.rs"]
mod tests;
