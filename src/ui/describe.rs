//! What a pressable row says to assistive technology beyond its label.

use rune::El;

/// Rune leaves the text inside a labelled button out of the accessibility tree, so a row that
/// is one button would say its label and none of its figures. This puts what `row` draws, and
/// its label doesn't already say, in its description, after its tooltip when that is all the
/// description it had. Call it once the row has its label and children.
///
/// Rune has no public way to read an element back: these fields are `doc(hidden)`, and a bump
/// that moves them stops the build here.
pub fn describe_row(row: El) -> El {
    fn drawn<'a>(e: &'a El, words: &mut Vec<&'a str>) {
        if e.cold.a11y.hidden || e.cold.focus.enabled {
            return;
        }
        match e.cold.label.as_deref().or(e.text.as_ref().map(|t| t.content_str())) {
            Some(own) => words.push(own.trim()),
            None => e.children.iter().for_each(|c| drawn(c, words)),
        }
    }
    let label = row.cold.label.as_deref().unwrap_or_default();
    let mut words = Vec::new();
    row.children.iter().for_each(|c| drawn(c, &mut words));
    words.retain(|w| !matches!(*w, "" | "\u{2014}") && !label.contains(w));
    let said = words.join(", ");
    let described = row.cold.a11y.more.as_deref().is_some_and(|m| m.description.is_some());
    let tip = row.cold.help.clone().filter(|_| !described).unwrap_or_default();
    row.append_control_description(tip).append_control_description(said)
}
