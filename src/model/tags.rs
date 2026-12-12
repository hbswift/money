//! Tags on bills: free text ("vacation 2027", "reimbursable"), one or more per bill, and the
//! tag filter the Expenses screen applies to everything it shows.
//!
//! A tag exists while a bill carries it; there is no list to set up. Tags are compared
//! ignoring case and outer space, and a new bill takes the spelling already in use. Renaming a
//! tag onto another merges the two; deleting one takes it off its bills and leaves the bills.

use super::expenses::{Bill, Scope};
use super::{Data, Money};

/// The longest a tag may be.
pub const MAX_TAG_LEN: usize = 40;

/// What tags are compared by.
pub fn tag_key(tag: &str) -> String {
    tag.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The tags typed in a comma-separated field: trimmed, inner space collapsed, empties and
/// repeats (ignoring case) dropped, order kept. `Err` names a tag that is too long.
pub fn parse_tags(text: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for part in text.split(',') {
        let tag = part.split_whitespace().collect::<Vec<_>>().join(" ");
        if tag.is_empty() || out.iter().any(|t| tag_key(t) == tag_key(&tag)) {
            continue;
        }
        if tag.chars().count() > MAX_TAG_LEN {
            return Err(format!("A tag can be at most {MAX_TAG_LEN} characters."));
        }
        out.push(tag);
    }
    Ok(out)
}

/// The text of a tags field for `tags`.
pub fn join_tags(tags: &[String]) -> String {
    tags.join(", ")
}

/// The part of a tags field still being typed: what follows the last comma, trimmed at the
/// front.
pub fn typing(text: &str) -> &str {
    text.rsplit(',').next().unwrap_or("").trim_start()
}

/// `text` with the part being typed replaced by `tag` and ready for the next one.
pub fn complete(text: &str, tag: &str) -> String {
    let head = match text.rfind(',') {
        Some(i) => format!("{} ", &text[..=i]),
        None => String::new(),
    };
    format!("{head}{tag}, ")
}

/// A tag with what it's on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagInfo {
    pub name: String,
    pub bills: usize,
    pub total: Money,
}

/// Which tags the Expenses screen shows: none chosen shows every bill.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagFilter {
    /// The chosen tags, as spelled on the bills.
    pub tags: Vec<String>,
    /// A bill must carry every chosen tag (default: any of them).
    pub all: bool,
}

impl TagFilter {
    pub fn is_active(&self) -> bool {
        !self.tags.is_empty()
    }

    pub fn has(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| tag_key(t) == tag_key(tag))
    }

    /// Ticks or unticks `tag`.
    pub fn toggle(&mut self, tag: &str) {
        if self.has(tag) {
            self.tags.retain(|t| tag_key(t) != tag_key(tag));
        } else {
            self.tags.push(tag.to_owned());
        }
    }

    /// Whether `bill` shows under this filter.
    pub fn matches(&self, bill: &Bill) -> bool {
        if self.tags.is_empty() {
            return true;
        }
        let carries = |t: &String| bill.tags.iter().any(|b| tag_key(b) == tag_key(t));
        if self.all { self.tags.iter().all(carries) } else { self.tags.iter().any(carries) }
    }

    /// The one chosen tag, when exactly one is.
    pub fn single(&self) -> Option<&str> {
        match self.tags.as_slice() {
            [one] => Some(one),
            _ => None,
        }
    }

    /// "reimbursable", "conference or reimbursable", "conference and reimbursable".
    pub fn words(&self) -> String {
        self.tags.join(if self.all { " and " } else { " or " })
    }
}

fn collect(bills: impl Iterator<Item = impl std::borrow::Borrow<Bill>>) -> Vec<TagInfo> {
    let mut out: Vec<TagInfo> = Vec::new();
    for b in bills {
        let b = b.borrow();
        for t in &b.tags {
            match out.iter_mut().find(|x| tag_key(&x.name) == tag_key(t)) {
                Some(x) => {
                    x.bills += 1;
                    x.total += b.amount;
                }
                None => out.push(TagInfo { name: t.clone(), bills: 1, total: b.amount }),
            }
        }
    }
    out.sort_by_key(|t| tag_key(&t.name));
    out
}

impl Data {
    /// Every tag in use, by name, with its bills and total across all years.
    pub fn tags(&self) -> Vec<TagInfo> {
        collect(self.bills.iter())
    }

    /// The tags on bills dated in `year` and counting in `scope`, with their bills and total
    /// for that year.
    pub fn tags_in(&self, year: i32, scope: Scope) -> Vec<TagInfo> {
        collect(self.bills_in(super::expenses::Period::year(year), scope))
    }

    /// One tag's bills and total across all years (in `scope`).
    pub fn tag_total(&self, tag: &str, scope: Scope) -> TagInfo {
        let key = tag_key(tag);
        let mut info = TagInfo { name: tag.to_owned(), bills: 0, total: Money::ZERO };
        for b in self.bills.iter().filter(|b| self.in_scope(b, scope) && b.tags.iter().any(|t| tag_key(t) == key)) {
            info.bills += 1;
            info.total += b.amount;
        }
        info
    }

    /// `tags` in the spelling already in use for each (first use wins), for saving on a bill.
    pub fn tag_spellings(&self, tags: Vec<String>) -> Vec<String> {
        if tags.is_empty() {
            return tags;
        }
        let known = self.tags();
        tags.into_iter().map(|t| known.iter().find(|k| tag_key(&k.name) == tag_key(&t)).map_or(t, |k| k.name.clone())).collect()
    }

    /// The tag to offer for what is being typed: the most used one that starts with it
    /// (ignoring case), leaving out those in `already`. Nothing for an empty start.
    pub fn suggest_tag(&self, start: &str, already: &[String]) -> Option<String> {
        let start = tag_key(start);
        if start.is_empty() {
            return None;
        }
        let mut tags = self.tags();
        tags.retain(|t| tag_key(&t.name).starts_with(&start) && tag_key(&t.name) != start && !already.iter().any(|a| tag_key(a) == tag_key(&t.name)));
        tags.sort_by_key(|t| std::cmp::Reverse(t.bills));
        tags.into_iter().next().map(|t| t.name)
    }

    /// Renames a tag on every bill. Renaming onto a tag that exists merges the two (a bill
    /// carrying both keeps one). Returns how many bills changed.
    pub fn rename_tag(&mut self, from: &str, to: &str) -> usize {
        let (from_key, to_key) = (tag_key(from), tag_key(to));
        let to = to.split_whitespace().collect::<Vec<_>>().join(" ");
        if to.is_empty() {
            return 0;
        }
        // The existing tag's spelling wins when merging into another tag.
        let spelling = if from_key == to_key { to } else { self.tags().into_iter().find(|t| tag_key(&t.name) == to_key).map_or(to, |t| t.name) };
        let mut changed = 0;
        for b in &mut self.bills {
            if !b.tags.iter().any(|t| tag_key(t) == from_key) {
                continue;
            }
            let mut tags: Vec<String> = Vec::new();
            for t in b.tags.drain(..) {
                let t = if tag_key(&t) == from_key || tag_key(&t) == to_key { spelling.clone() } else { t };
                if !tags.contains(&t) {
                    tags.push(t);
                }
            }
            b.tags = tags;
            changed += 1;
        }
        changed
    }

    /// Takes a tag off every bill; the bills stay. Returns how many bills carried it.
    pub fn delete_tag(&mut self, tag: &str) -> usize {
        let key = tag_key(tag);
        let mut changed = 0;
        for b in &mut self.bills {
            let before = b.tags.len();
            b.tags.retain(|t| tag_key(t) != key);
            changed += usize::from(b.tags.len() != before);
        }
        changed
    }

    /// The document as the Expenses screen reads it under `filter`: the same categories, and
    /// only the bills the filter lets through. (Accounts and the rest are left out: only
    /// expense figures are computed from it.)
    pub fn tagged(&self, filter: &TagFilter) -> Data {
        Data {
            settings: self.settings.clone(),
            categories: self.categories.clone(),
            bills: self.bills.iter().filter(|b| filter.matches(b)).cloned().collect(),
            ..Data::default()
        }
    }
}

#[cfg(test)]
#[path = "tags_tests.rs"]
mod tests;
