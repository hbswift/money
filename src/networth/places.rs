//! Places in Net worth: the heading row of a group of accounts held at one place, and the
//! "Held at" field of the account dialogs with the places already in use offered under it.
//!
//! Keys: `networth/place-{assets|liabilities}-{place key}` (the heading; pressing it folds the
//! group), `{dialog}/place` (the field), `{dialog}/place-pick-{place key}` (a suggestion).

use rune::{Cursor, El, Tx, col, icon, row, text};
use rune_kit::Kit;

use super::table::{Cols, PAD, Vals, cells};
use crate::app::App;
use crate::model::Money;
use crate::model::places::{MAX_PLACE_LEN, PlaceGroup, place_key};
use crate::ui::{LabeledInput, TextDraft, icons};

/// How far a grouped account's row sits in from its place's heading.
pub const INDENT: f32 = 24.0;

/// A place's heading: a fold arrow, its name, how many accounts, and its subtotal in both
/// snapshots with the change.
#[allow(clippy::too_many_arguments)]
pub fn heading(s: &App, k: &Kit, c: &Cols, g: &PlaceGroup, liability: bool, both: bool, open: bool, (from, to): (Option<Money>, Option<Money>)) -> El {
    let count = crate::model::book::plural(g.accounts.len(), "account");
    let other = if liability { "also under Assets" } else { "also under Liabilities" };
    let title = g.title().to_owned();
    let ink = if g.place.is_some() { k.c.text_base } else { k.c.text_muted };
    // Keep each note together as the group shrinks. The cross-reference
    // moves below the bank name before the name itself gets shortened.
    let note = |words| text(words).font(k.ty.small).color(k.c.text_muted).wrap().shrink().min_w(0.0);
    let detail = row().flex_wrap().gaps(4.0, 8.0).items_center().grow(1.0).w(0.0).min_w(0.0)
        .child(text(title.clone()).font(k.ty.ui_medium).color(ink).single_line().truncate()
            .shrink().min_w(0.0).help_when_truncated(title.clone()))
        .child(note(count.clone()))
        .children(both.then(|| note(format!("({other})"))));
    let name = row()
        .grow(1.0)
        .w(0.0)
        .min_w(0.0)
        .gap(12.0)
        .items_center()
        .child(icon(if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT }, 12.0).color(k.c.text_muted))
        .child(detail);
    let sym = s.money_fmt();
    let mut said = format!("{title}, {count}");
    if both { said.push_str(&format!(", {other}")); }
    if let Some(m) = to.or(from) {
        let amount = if liability { crate::ui::owed_words(m, sym) } else { m.format(sym) };
        said.push_str(&format!(", {amount}"));
    }
    let key = g.key();
    let half = if liability { "liabilities" } else { "assets" };
    let line = row()
        .key(format!("networth/place-{half}-{key}"))
        .w_full()
        .px(PAD)
        .min_h(32.0 + c.fit.row_extra).py(4.0)
        .gap(12.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .hover_fill(k.c.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true).press_on_return()
        .expanded(open)
        .label(said)
        .help(if open { "Hide its accounts" } else { "Show its accounts" })
        .on_press(move |s: &mut App, _: &mut Tx| {
            let at = (liability, key.clone());
            if !s.networth.collapsed.remove(&at) {
                s.networth.collapsed.insert(at);
            }
        })
        .child(name)
        .children(cells(s, k, c, None, Vals { from, to, liability, strong: true, carried: false }));
    k.focus_ring(crate::ui::describe_row(line), 2.0, 1.0)
}

/// The "Held at" field with the places in use offered under it. `pick` puts a suggestion in the
/// field. `prefix` is the dialog's key (`networth/add`).
pub fn held_at(
    s: &App,
    k: &Kit,
    prefix: &'static str,
    (draft, crypto): (&TextDraft, bool),
    lens: impl for<'a> Fn(&'a mut App) -> &'a mut TextDraft + Clone + 'static,
) -> El {
    let field = LabeledInput::new(draft, "Held at")
        // A crypto account's place is the exchange or the hardware wallet.
        .placeholder(if crypto { "The exchange or the hardware wallet" } else { "Optional: a bank, a broker, a wallet" })
        .select_all_on_focus()
        .key(format!("{prefix}/place"))
        .build(k, lens.clone());
    let typed = place_key(draft.value());
    // Offer the places in use that start with what's typed (all of them for an empty field),
    // but not the one already typed in full.
    let offers: Vec<(String, usize)> =
        s.data.places().into_iter().filter(|(p, _)| place_key(p).starts_with(&typed) && place_key(p) != typed).take(6).collect();
    let mut c = col().w_full().gap(4.0).child(field);
    if !offers.is_empty() {
        let mut chips = row().w_full().gap(4.0).flex_wrap().items_center();
        for (place, n) in offers {
            let lens = lens.clone();
            let value = place.clone();
            chips = chips.child(
                rune_kit::Button::new(place.clone())
                    .variant(rune_kit::ButtonVariant::Neutral)
                    .control_size(rune_kit::ControlSize::Small)
                    .help(format!("{n} account{} held at {place}", if n == 1 { "" } else { "s" }))
                    .on_press(move |s: &mut App, tx: &mut Tx| {
                        let d = lens(s);
                        d.set_text(value.clone());
                        d.error = None;
                        tx.focus(format!("{prefix}/place"), false);
                    })
                    .build(k)
                    .key(format!("{prefix}/place-pick-{}", place_key(&place))),
            );
        }
        c = c.child(chips);
    }
    c
}

/// The typed place, or `None` with an error under the field when it's too long.
pub fn validate(draft: &mut TextDraft) -> Option<String> {
    let v = draft.value().to_owned();
    if v.chars().count() > MAX_PLACE_LEN {
        draft.error = Some(format!("Use at most {MAX_PLACE_LEN} characters."));
        return None;
    }
    draft.error = None;
    Some(v)
}
