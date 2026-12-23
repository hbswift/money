use rune::{El, row, text};

use super::describe_row;

fn said(e: &El) -> &str {
    e.cold.a11y.more.as_deref().and_then(|m| m.description.as_deref()).unwrap_or_default()
}

#[test]
fn a_figure_inside_another_is_still_said() {
    let line = row().label("BND, $4,383.60").description("Total Bond").child(text("BND")).child(text("Total Bond"))
        .child(text("60")).child(text("$73.06")).child(text("\u{2014}")).child(text("$4,383.60"));
    assert_eq!(said(&describe_row(line)), "Total Bond. 60, $73.06");
}

#[test]
fn a_word_the_label_uses_for_another_figure_is_still_said() {
    let line = row().label("Net worth $461,876, Assets $883,425").child(text("Assets")).child(text("$883,425")).child(text("\u{2212}$5,585"));
    assert_eq!(said(&describe_row(line)), "Assets, \u{2212}$5,585");
}

#[test]
fn a_bar_says_its_value_and_a_rounded_amount_its_cents() {
    let bar = row().role("progressbar").label("Progress").a11y_value("87.4%").child(text("87.4%"));
    let line = row().label("Open goal Trip").help("Open Trip").child(bar).child(text("$941,866").help("$941,865.95")).child(text("\u{b7} every year"));
    assert_eq!(said(&describe_row(line)), "Open Trip. Progress, 87.4%, $941,866, $941,865.95, every year");
}
