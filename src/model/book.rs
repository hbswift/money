//! Books: one person's or household's finances, kept in one file named after the book.
//!
//! The pure parts live here: the colour and the icon a book carries in its own file, what a
//! book's file name may be, and the short summary the switcher, the import preview and the delete dialog show.
//! The files themselves are `crate::books`'s.

use serde::{Deserialize, Deserializer, Serialize};

use super::{Data, Date, Money};

/// A book's colour. Six that stay clear of the gain green and the loss red, so a book's colour
/// never reads as good or bad news.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BookColor {
    #[default]
    Blue,
    Amber,
    Violet,
    Teal,
    Rose,
    Slate,
}

impl BookColor {
    pub const ALL: [BookColor; 6] =
        [BookColor::Blue, BookColor::Amber, BookColor::Violet, BookColor::Teal, BookColor::Rose, BookColor::Slate];

    /// The colour's name, for screen readers ("Blue").
    pub fn name(self) -> &'static str {
        match self {
            BookColor::Blue => "Blue",
            BookColor::Amber => "Amber",
            BookColor::Violet => "Violet",
            BookColor::Teal => "Teal",
            BookColor::Rose => "Rose",
            BookColor::Slate => "Slate",
        }
    }

    /// A stable lower-case id (`"blue"`), for keys.
    pub fn id(self) -> &'static str {
        match self {
            BookColor::Blue => "blue",
            BookColor::Amber => "amber",
            BookColor::Violet => "violet",
            BookColor::Teal => "teal",
            BookColor::Rose => "rose",
            BookColor::Slate => "slate",
        }
    }

    /// The first colour none of `used` has, or the next one round from the last used: what a
    /// new book is offered.
    pub fn suggest(used: &[BookColor]) -> BookColor {
        BookColor::ALL
            .into_iter()
            .find(|c| !used.contains(c))
            .unwrap_or_else(|| BookColor::ALL[used.len() % BookColor::ALL.len()])
    }
}

/// Reads a colour, taking anything unknown (a later version's colour, a typo) as the default
/// rather than refusing the whole file.
pub fn lenient_color<'de, D: Deserializer<'de>>(d: D) -> Result<BookColor, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

/// A book's icon: what its tile shows. Six, as many as the colours, and any icon goes with any
/// colour. The drawings are `ui::icons`'s (`ui::book::glyph`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BookIcon {
    #[default]
    Book,
    House,
    Briefcase,
    PiggyBank,
    Sprout,
    Star,
}

impl BookIcon {
    pub const ALL: [BookIcon; 6] =
        [BookIcon::Book, BookIcon::House, BookIcon::Briefcase, BookIcon::PiggyBank, BookIcon::Sprout, BookIcon::Star];

    /// The icon's name, for screen readers ("Piggy bank").
    pub fn name(self) -> &'static str {
        match self {
            BookIcon::Book => "Book",
            BookIcon::House => "House",
            BookIcon::Briefcase => "Briefcase",
            BookIcon::PiggyBank => "Piggy bank",
            BookIcon::Sprout => "Sprout",
            BookIcon::Star => "Star",
        }
    }

    /// A stable lower-case id (`"piggy-bank"`), for keys. It is also the word saved in a
    /// book's file and written in an encrypted book's envelope.
    pub fn id(self) -> &'static str {
        match self {
            BookIcon::Book => "book",
            BookIcon::House => "house",
            BookIcon::Briefcase => "briefcase",
            BookIcon::PiggyBank => "piggy-bank",
            BookIcon::Sprout => "sprout",
            BookIcon::Star => "star",
        }
    }

    /// The icon `id` names; anything else (a later version's icon, a typo) is the default.
    pub fn from_id(id: &str) -> BookIcon {
        BookIcon::ALL.into_iter().find(|i| i.id() == id).unwrap_or_default()
    }
}

/// Reads an icon as [`lenient_color`] reads a colour: anything unknown is the default.
pub fn lenient_icon<'de, D: Deserializer<'de>>(d: D) -> Result<BookIcon, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

/// The longest a book's name may be, in characters.
pub const MAX_NAME: usize = 40;

/// Why a name can't be a book's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameError {
    Empty,
    TooLong,
    /// A character a file name can't have (or shouldn't: a leading dot hides the file).
    BadCharacter(String),
    Taken(String),
}

impl std::fmt::Display for NameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NameError::Empty => f.write_str("Give the book a name."),
            NameError::TooLong => write!(f, "Use at most {MAX_NAME} characters."),
            NameError::BadCharacter(c) => write!(f, "A book's name becomes its file's name, so it can't contain {c}."),
            NameError::Taken(name) => write!(f, "There's already a book called \u{201c}{name}\u{201d}."),
        }
    }
}

/// Checks `typed` as a book name against the books that exist (`taken`), ignoring `current`
/// (the book being renamed, which may change only the case of its name). Returns the name to
/// use (trimmed). Names are compared ignoring case, as a Mac's disk does.
pub fn check_name(typed: &str, taken: &[String], current: Option<&str>) -> Result<String, NameError> {
    let name = typed.trim();
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    if name.chars().count() > MAX_NAME {
        return Err(NameError::TooLong);
    }
    if let Some(c) = name.chars().find(|c| matches!(c, '/' | ':' | '\\') || c.is_control()) {
        let shown = match c {
            '/' => "a slash".to_owned(),
            ':' => "a colon".to_owned(),
            '\\' => "a backslash".to_owned(),
            _ => "a control character".to_owned(),
        };
        return Err(NameError::BadCharacter(shown));
    }
    if name.starts_with('.') {
        return Err(NameError::BadCharacter("a dot at the start".into()));
    }
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let renaming_itself = current.is_some_and(|c| same(c, name));
    if !renaming_itself && let Some(t) = taken.iter().find(|t| same(t, name)) {
        return Err(NameError::Taken(t.clone()));
    }
    Ok(name.to_owned())
}

/// `base 7`, with `base` giving up its last letters when the number wouldn't fit inside the
/// length limit.
fn with_number(base: &str, i: u32) -> String {
    let suffix = format!(" {i}");
    let keep = MAX_NAME.saturating_sub(suffix.chars().count());
    let stem: String = base.chars().take(keep).collect();
    format!("{}{suffix}", stem.trim_end())
}

/// `base` if no book has it, else `base 2`, `base 3`…: a name that is free.
pub fn free_name(base: &str, taken: &[String]) -> String {
    let base = base.trim();
    let base = if base.is_empty() { "Book" } else { base };
    let free = |n: &str| check_name(n, taken, None).is_ok();
    if free(base) {
        return base.to_owned();
    }
    (2..10_000u32).map(|i| with_number(base, i)).find(|n| free(n)).unwrap_or_else(|| base.to_owned())
}

/// [`free_name`] for a name that may already end in a number: a taken `Home 2` counts on to
/// `Home 3`, not `Home 2 2`. What an imported book is called when its file's name is taken.
pub fn numbered_name(base: &str, taken: &[String]) -> String {
    let base = base.trim();
    let free = |n: &str| check_name(n, taken, None).is_ok();
    if base.is_empty() || free(base) {
        return free_name(base, taken);
    }
    if let Some((root, number)) = base.rsplit_once(' ')
        && let Ok(n) = number.parse::<u32>()
        // A small number is a count; a larger one is a year or a reference, and is kept.
        && (2..100).contains(&n)
        && !root.trim().is_empty()
        && let Some(next) = (n + 1..n + 10_000).map(|i| with_number(root.trim_end(), i)).find(|c| free(c))
    {
        return next;
    }
    free_name(base, taken)
}

/// The name a book imported from the file `<stem>.json` gets: the file's own name, as it is,
/// whenever that can be a book's name. A name that can't (too long, a slash, a colon, a
/// leading dot, nothing at all) becomes the nearest one that can: those characters turn into
/// spaces, leading dots go, it is cut at the length limit, and a name with nothing left is
/// "Imported book". Whether another book has the name is [`numbered_name`]'s business.
pub fn name_from_file(file_stem: &str) -> String {
    let name = file_stem.trim();
    if check_name(name, &[], None).is_ok() {
        return name.to_owned();
    }
    let cleaned: String = name.chars().filter(|c| !c.is_control()).map(|c| if matches!(c, '/' | ':' | '\\') { ' ' } else { c }).collect();
    let words: Vec<&str> = cleaned.trim_start_matches(['.', ' ']).split_whitespace().collect();
    let cut: String = words.join(" ").chars().take(MAX_NAME).collect();
    let cut = cut.trim().to_owned();
    if check_name(&cut, &[], None).is_ok() { cut } else { "Imported book".to_owned() }
}

/// What a book holds, in a line: for the switcher (net worth), the import preview and the
/// delete dialog (counts).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BookSummary {
    pub color: BookColor,
    pub icon: BookIcon,
    pub symbol: String,
    /// The book's currency code (`USD`); empty when its file doesn't say. Books are only
    /// added up when this is the same: `$` alone is nine currencies.
    pub code: String,
    pub accounts: usize,
    pub snapshots: usize,
    pub bills: usize,
    /// The receipts it lists, whether or not their files are there.
    pub receipts: usize,
    pub scenarios: usize,
    pub first_snapshot: Option<Date>,
    pub last_snapshot: Option<Date>,
    /// Net worth at the latest snapshot (zero with none).
    pub net_worth: Money,
}

impl BookSummary {
    pub fn of(d: &Data) -> BookSummary {
        BookSummary {
            color: d.settings.color,
            icon: d.settings.icon,
            symbol: d.symbol().to_owned(),
            code: d.currency_code(),
            accounts: d.accounts.len(),
            snapshots: d.snapshots.len(),
            bills: d.bills.len(),
            receipts: d.attachments().count(),
            scenarios: d.scenarios.len(),
            first_snapshot: d.snapshots.first().map(|s| s.date),
            last_snapshot: d.snapshots.last().map(|s| s.date),
            net_worth: d.current_totals().net_worth,
        }
    }

    /// "2 accounts, 9 snapshots, 31 bills, 3 scenarios".
    pub fn counts(&self) -> String {
        [
            plural(self.accounts, "account"),
            plural(self.snapshots, "snapshot"),
            plural(self.bills, "bill"),
            plural(self.scenarios, "scenario"),
        ]
        .join(", ")
    }

    /// Whether there's nothing of the user's in it (a new book's defaults don't count).
    pub fn is_empty(&self) -> bool {
        self.accounts == 0 && self.snapshots == 0 && self.bills == 0
    }
}

/// "1 bill", "31 bills".
pub fn plural(n: usize, word: &str) -> String {
    if n == 1 { format!("1 {word}") } else { format!("{n} {word}s") }
}

/// `One`, `Two`, up to `Twelve`, then the figure: a count that starts a sentence.
pub fn count_word(n: usize) -> String {
    ["No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten", "Eleven", "Twelve"]
        .get(n).map_or_else(|| n.to_string(), |w| (*w).to_owned())
}

#[cfg(test)]
#[path = "book_tests.rs"]
mod tests;
