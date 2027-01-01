//! Shared widgets, built once so every screen looks and behaves the same. They wrap rune-kit
//! components (never reimplement them) and follow the kit's conventions: a builder ending in
//! `.build(k)`, or `.build(k, layer)` for anything that opens an overlay.
//!
//! | Need | Use |
//! | --- | --- |
//! | Any amount on screen | [`MoneyText`] (tabular, right-aligned, negatives in the loss colour; `.change()` for +/− coloured deltas) |
//! | Typing an amount | [`AmountDraft`] in your `Ui` + [`AmountField`] |
//! | Typing a name or note | [`TextDraft`] in your `Ui` + [`LabeledInput`] |
//! | Picking a date | [`DateDraft`] in your `Ui` + [`DateInput`] |
//! | A headline figure | [`StatCard`] (label, big number, optional [`DeltaBadge`]) |
//! | A change with its percent | [`DeltaBadge`] |
//! | The top of a screen | [`TopBar`] (the window's toolbar) over [`page`] |
//! | A titled block of content | [`section`] |
//! | Nothing to show yet | [`EmptyState`] |
//! | Add / edit forms | [`FormDialog`] (Enter submits, Esc cancels) |
//! | Delete / destructive confirm | [`ConfirmDialog`] |
//! | Charts | [`MoneyLineChart`], [`MoneyBarChart`], colours from [`series_color`] |
//! | Buttons | [`buttons`] (`primary`, `secondary`, `section_add`, `section_action`) |
//! | Icons | [`icons`] |

// A library for the screens: some builder options are waiting for their first caller.
#![allow(dead_code)]

mod amount;
pub mod book;
pub mod buttons;
pub mod badges;
pub mod chip;
mod chart;
mod date;
mod describe;
#[cfg(test)]
mod describe_tests;
mod dialog;
pub mod edits;
mod empty;
pub mod grouping;
pub mod graphics;
pub mod gallery;
pub mod icons;
pub mod info;
mod money;
pub mod layout;
pub use layout::Layout;
pub mod month_bars;
mod page;
mod password;
pub mod plot;
pub mod privacy;
mod stat;
pub mod theme;
mod toolbar;

pub use amount::{AmountDraft, AmountField, LabeledInput, TextDraft, symbol_before, symbol_room};
pub use privacy::{apply_numeric_mask, draw_masked, masked_edit, numeric_drawn, sync_mask};
// Shared API: some items await the screens that use them.
#[allow(unused_imports)]
pub use chart::{MoneyBarChart, MoneyLineChart, nice_range, series_color};
pub use date::{DateDraft, DateInput};
pub use describe::describe_row;
pub use dialog::{ConfirmDialog, FormDialog};
pub use empty::EmptyState;
#[allow(unused_imports)]
pub use money::{headline, headline_label, MoneyText, owed_words, owed_words_whole, percent};
pub use password::{PasswordDraft, PasswordInput, username};
pub use page::{Banner, PAGE_TOP, SECTION_PAD, VIEW_ROW_BOTTOM, card, form_group, form_row, page, page_gapped, page_width, reveal_invalid_in_dialog, section, section_body_width, strip};
pub use toolbar::{Screen, TopBar, view_row};
pub use stat::{ChangeText, DeltaBadge, StatCard};
#[allow(unused_imports)]
pub use theme::{gain, loss};
