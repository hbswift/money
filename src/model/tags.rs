//! Tags on bills: free text ("vacation 2027", "reimbursable"), one or more per bill, and the
//! tag filter the Expenses screen applies to everything it shows.
//!
//! A tag exists while a bill carries it; there is no list to set up. Tags are compared
//! ignoring case and outer space, and a new bill takes the spelling already in use. Renaming a
//! tag onto another merges the two; deleting one takes it off its bills and leaves the bills.

use std::collections::BTreeMap;

use super::expenses::{Bill, Scope};
use super::{Data, Money};

/// The longest a tag may be.
pub const MAX_TAG_LEN: usize = 40;

/// What tags are compared by.
pub fn tag_key(tag: &str) -> String {
    let mut out = String::with_capacity(tag.len());
    for word in tag.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        if word.is_ascii() {
            for b in word.bytes() {
                out.push(b.to_ascii_lowercase() as char);
            }
        } else {
            out.push_str(&word.to_lowercase());
        }
    }
    out
}

/// One tag as typed: trimmed, inner space collapsed. `Ok(None)`: nothing was typed. `Err`
/// says why it can't be a tag (too long). A comma never gets this far: it ends a tag.
pub fn tidy_tag(typed: &str) -> Result<Option<String>, String> {
    let tag = typed.replace(',', " ").split_whitespace().collect::<Vec<_>>().join(" ");
    if tag.is_empty() {
        return Ok(None);
    }
    if tag.chars().count() > MAX_TAG_LEN {
        return Err(format!("A tag can be at most {MAX_TAG_LEN} characters."));
    }
    Ok(Some(tag))
}

/// Caps each comma-separated part of `typed` to [`MAX_TAG_LEN`] characters (never bytes, and never
/// cutting a pasted list of several tags as a whole) so every part fits [`tidy_tag`].
pub fn cap_tag_parts(typed: &str) -> String {
    typed
        .split(',')
        .map(|part| {
            let trimmed = part.trim_start();
            let lead = part.len() - trimmed.len();
            match trimmed.char_indices().nth(MAX_TAG_LEN) {
                Some((end, _)) => &part[..lead + end],
                None => part,
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// What a bill's tag field offers for what is being typed: the book's tags that match, and
/// whether the typed text itself would be a new tag.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagSearch {
    /// The matching tags not on the bill yet, best first: those that start with what was
    /// typed, then those that contain it, each group most used first. Six at most.
    pub matches: Vec<TagInfo>,
    /// The typed text, tidied, when no tag in the book is it (ignoring case and space) and
    /// it isn't on the bill already: the list's last row, `Create "…"`.
    pub create: Option<String>,
}

impl TagSearch {
    /// How many rows the list has.
    pub fn len(&self) -> usize {
        self.matches.len() + usize::from(self.create.is_some())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The tag row `i` stands for (the matches, then the one to create).
    pub fn row(&self, i: usize) -> Option<&str> {
        match self.matches.get(i) {
            Some(t) => Some(&t.name),
            None if i == self.matches.len() => self.create.as_deref(),
            None => None,
        }
    }
}

/// The most rows of matching tags a search lists.
pub const MAX_MATCHES: usize = 6;

/// A tag with what it's on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagInfo {
    pub name: String,
    pub bills: usize,
    pub total: Money,
}

/// Which tags the Expenses screen shows: none chosen shows every bill.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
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

fn collect_with<'a>(bills: impl Iterator<Item = &'a Bill>, amount_of: impl Fn(&Bill) -> Money) -> Vec<TagInfo> {
    // Normalize once per occurrence. The first spelling wins and ties in suggestions
    // follow the same normalized name order as the Tags menu.
    let mut by_name = BTreeMap::new();
    for b in bills {
        let amt = amount_of(b);
        for t in &b.tags {
            let info = by_name.entry(tag_key(t)).or_insert_with(|| TagInfo { name: t.clone(), bills: 0, total: Money::ZERO });
            info.bills += 1;
            info.total += amt;
        }
    }
    by_name.into_values().collect()
}

impl Data {
    /// Every tag in use, by name, with its bills and total across all years.
    pub fn tags(&self) -> Vec<TagInfo> {
        collect_with(self.bills.iter(), |b| b.amount)
    }

    /// The tags on bills dated in `year` and counting in `scope`, with their bills and total
    /// for that year.
    pub fn tags_in(&self, year: i32, scope: Scope) -> Vec<TagInfo> {
        self.tags_during(super::expenses::Period::year(year), scope)
    }

    /// The tags on bills dated in `p` (in `scope`).
    pub fn tags_during(&self, p: super::expenses::Period, scope: Scope) -> Vec<TagInfo> {
        let utilities = (scope == Scope::Utilities).then(|| self.utility_id_set());
        collect_with(self.bills_in(p, scope), |b| utilities.as_ref().map_or(b.amount, |u| b.utility_amount(u)))
    }

    /// One tag's bills and total across all years (in `scope`).
    pub fn tag_total(&self, tag: &str, scope: Scope) -> TagInfo {
        let key = tag_key(tag);
        let utilities = (scope == Scope::Utilities).then(|| self.utility_id_set());
        let mut info = TagInfo { name: tag.to_owned(), bills: 0, total: Money::ZERO };
        for b in self.bills.iter().filter(|b| utilities.as_ref().is_none_or(|u| b.has_utility(u)) && b.tags.iter().any(|t| tag_key(t) == key)) {
            info.bills += 1;
            info.total += utilities.as_ref().map_or(b.amount, |u| b.utility_amount(u));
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

    /// Searches the book's tags for what is being typed in a bill's tag field, leaving out
    /// the tags the bill has `already`. Compared as tags always are: ignoring case and inner
    /// and outer space. Nothing for an empty search.
    pub fn search_tags(&self, typed: &str, already: &[String]) -> TagSearch {
        search_tags_in(&self.tags(), typed, already)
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
        if let Some(draft) = &mut self.import.draft {
            for r in &mut draft.rows {
                if !r.decision.tags.iter().any(|t| tag_key(t) == from_key) {
                    continue;
                }
                let mut tags: Vec<String> = Vec::new();
                for t in r.decision.tags.drain(..) {
                    let t = if tag_key(&t) == from_key || tag_key(&t) == to_key { spelling.clone() } else { t };
                    if !tags.contains(&t) {
                        tags.push(t);
                    }
                }
                r.decision.tags = tags;
            }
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
        if let Some(draft) = &mut self.import.draft {
            for r in &mut draft.rows {
                r.decision.tags.retain(|t| tag_key(t) != key);
            }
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

/// Searches pre-collected `known` tags for `typed`, leaving out `already`.
pub fn search_tags_in(known: &[TagInfo], typed: &str, already: &[String]) -> TagSearch {
    let key = tag_key(&typed.replace(',', " "));
    if key.is_empty() {
        return TagSearch::default();
    }
    let already_keys: Vec<String> = already.iter().map(|a| tag_key(a)).collect();
    if already_keys.iter().any(|a| a == &key) {
        return TagSearch::default();
    }
    let mut exists = false;
    let mut starts: Vec<(String, &TagInfo)> = Vec::new();
    let mut contains: Vec<&TagInfo> = Vec::new();
    for t in known {
        let k = tag_key(&t.name);
        if k == key {
            exists = true;
        }
        if already_keys.iter().any(|a| a == &k) {
            continue;
        }
        if k.starts_with(&key) {
            starts.push((k, t));
        } else if k.contains(&key) {
            contains.push(t);
        }
    }
    // Most used first; stable sort keeps ties in name order.
    starts.sort_by_key(|(_, t)| std::cmp::Reverse(t.bills));
    contains.sort_by_key(|t| std::cmp::Reverse(t.bills));
    // A tag typed in full comes first whatever its use.
    starts.sort_by_key(|(k, _)| k != &key);
    let mut matches: Vec<TagInfo> = starts
        .into_iter()
        .map(|(_, t)| t.clone())
        .chain(contains.into_iter().cloned())
        .take(MAX_MATCHES)
        .collect();
    matches.truncate(MAX_MATCHES);
    let create = match tidy_tag(typed) {
        Ok(Some(tag)) if !exists && !already_keys.iter().any(|a| a == &tag_key(&tag)) => Some(tag),
        _ => None,
    };
    TagSearch { matches, create }
}

#[cfg(test)]
#[path = "tags_tests.rs"]
mod tests;
