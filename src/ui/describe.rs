//! What a pressable row says to assistive technology beyond its label.

use rune::El;

/// Rune leaves the text inside a labelled button out of the accessibility tree, so a row that
/// is one button would say its label and none of its figures. This puts what `row` draws in its
/// description, after the description or tooltip it had, with a cell's own tooltip (the exact
/// amount under a rounded one). What the row already says is left out, but only as a whole
/// phrase: "60" shares is not said by "$4,383.60". Call it once the row has its label and
/// children.
///
/// Rune has no public way to read an element back: these fields are `doc(hidden)`, and a bump
/// that moves them stops the build here.
pub fn describe_row(row: El) -> El {
    fn drawn<'a>(e: &'a El, words: &mut Vec<&'a str>) {
        if e.cold.a11y.hidden || e.cold.focus.enabled {
            return;
        }
        let Some(own) = e.cold.label.as_deref().or(e.text.as_ref().map(|t| t.content_str())) else {
            e.children.iter().for_each(|c| drawn(c, words));
            return;
        };
        words.push(own);
        words.extend(e.cold.a11y.more.as_deref().and_then(|m| m.value.as_deref()));
        words.extend(e.cold.help.as_deref().filter(|help| *help != own));
    }
    let described = row.cold.a11y.more.as_deref().and_then(|m| m.description.as_deref());
    let tip = row.cold.help.as_deref().filter(|_| described.is_none()).unwrap_or_default().to_owned();
    let said = [row.cold.label.as_deref().unwrap_or_default(), described.unwrap_or(&tip)].join(", ");
    let says = |w: &str| {
        said.match_indices(w).any(|(at, _)| {
            let (before, after) = (&said[..at], &said[at + w.len()..]);
            (before.is_empty() || before.ends_with(' ')) && (matches!(after, "" | ".") || [", ", ". ", " \u{b7} "].iter().any(|end| after.starts_with(end)))
        })
    };
    let mut words = Vec::new();
    row.children.iter().for_each(|c| drawn(c, &mut words));
    let words: Vec<&str> = words.into_iter().map(|w| w.trim().trim_start_matches("\u{b7} ")).filter(|w| !matches!(*w, "" | "\u{2014}") && !says(w)).collect();
    let words = words.join(", ");
    row.append_control_description(tip).append_control_description(words)
}
