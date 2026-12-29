# Shared widgets

Use the shared controls in `src/ui/` and extend them when another screen needs the same pattern.
The `widgets` scene shows the components together. See [Spacing and borders](#spacing-and-borders)
for the measurements and [Navigation and feedback](#navigation-and-feedback) for control choices.

| Need | Use |
| --- | --- |
| Any amount on screen | `MoneyText::new(m, sym)` — tabular figures, end-aligned in the width you give it, negatives in the loss colour. `.change()` for signed, gain/loss-coloured deltas (`.good_when_down()` for debt and spending; combines with `.whole()`: `+$62`), `.muted()`, `.compact()` (`$1.25M`, `$2.5T`), `.compact_if_huge()` (compact only from ten billion up: what headlines and table cells use so extreme amounts don't overlap), `.whole()` (`$461,876`), `.style(..)`, `.align_start()` |
| An amount owed | `MoneyText::new(m, sym).owed()` (with any of the above) for a debt's balance or the liabilities' total: unchanged from zero up, and below zero (the lender owes you) written `$120.00 credit` in the ordinary ink, never a minus or the loss colour. `ui::owed_words(m, sym)` for labels and sentences |
| A change with its percent | `ChangeText::new(change, ratio, sym)`: plain coloured text in whole units, `↓ $3,517 · 0.8%` (`.good_when_down()`, `.style(..)`) — what the Open Book screens use. `DeltaBadge` is the older tinted pill (gallery only) |
| A headline figure | `StatCard::new(label, amount, sym).delta(..).caption(..).on_press(..)`; whole units unless `.cents()`, compact past ten billion. Put several in a `row().gap(16.0)` with `.grow(1.0).w(0.0)` each |
| The top of a screen | `TopBar::new(title).subtitle(..).scope(..).action(..).fixed_row(ui::view_row(key, tabs, scope)).over(page(k, layout, key, sections))` (a `Screen`; `layout` is `Layout::new(s, cx)`; the shell puts the bar in the window's toolbar and any fixed view row directly beneath it) |
| A titled block | `section(k, key, title, trailing, body)`: a card with a heading; `card(k)` for a bare card to lay out yourself |
| A book's marks | `ui::book::book_tile(k, color, icon, side)` (the coloured square with the book's icon; `glyph(icon)` is the drawing), `book_dot(k, color)`, `color_choice(k, key, chosen, pick)` (six swatches, radio semantics), `icon_choice(k, key, chosen, color, pick)` (the six icons in that colour, the chosen one the tile itself, ringed; radio semantics, keys `{key}/{icon id}`); `theme::book_ink(k, color)` for the colour itself. Always pass the icon of the book the tile stands for (`app.book_icon()`, `BookSummary::icon`, `BookFile::icon()`, `switcher::Entry::icon`, `Locked::icon`) |
| A row that is one button | `ui::describe_row(row)`, last, once the row has its label and children: its figures are in its accessible description (Rune leaves the text inside a labelled button out of the tree) |
| Nothing to show yet | `EmptyState::new(title, message).icon(..).action(key, label, handler)` (`.press_on_return()` opts its primary button into Return activation outside dialogs) |
| A form | `FormDialog::new(key, title).open(..).field(..).submit(label, handler).on_cancel(handler).build(k, layer)` — Enter submits, Esc/scrim cancel, Tab follows field order, first field focused on open; buttons keyed `{key}/submit`, `{key}/cancel`; `.description(..)`, `.error(..)`, `.width(..)`, `.footer_leading(el)` for a button at the footer's leading edge, `.secondary("Add another", handler)` for a second action that keeps the form open (Command-Enter runs it from any field or button, and both buttons print their key: ↩, ⌘↩), `.saved(Some(line))` for the green line naming what it just saved, `.cancel_label("Done")` once such a form has saved something |
| Typing an amount | `AmountDraft` in your `Ui`; `AmountField::new(&draft, sym).label(..).help(..).key(..).build(k, lens)`; on submit `draft.validate(sym, allow_negative) -> Option<Money>`. The grey symbol goes while the text has one of its own, the digits staying where they were; an amount field of your own does the same with `ui::symbol_before` as its `.leading(..)`. **Draws its thousands grouped as it is typed** (`ui::grouping`: the text itself never holds a comma of Money's; one the person types turns the drawing off). `AmountDraft::new(Some(m))` is prefilled `1234.50` / `-50.00` (drawn `1,234.50`), `::grouped` signed as the screens write amounts (`−50.00`, no comma), `::with_text(..)` for any text, `.set_text(..)` to replace it (focus kept, caret at the end). A grouped number pasted into it loses its commas (it reads the same). `.select_all_on_focus()` (Tab or autofocus selects a prefilled value), `.autofocus()` (focused when its dialog opens), `.bare()` (just the input, for lists that lay out their own labels; show `draft.error` yourself), `.placeholder(..)` |
| An amount or quantity in a field of your own | build the input with `.replace_ranges(ui::grouping::commas(&edit.text))` from the same `TextEdit` it shows; keep a `ui::grouping::Prior` beside that `TextEdit` and make `grouping::draw(&mut edit, &mut prior)` the one call wherever its text is set and in its `on_change` (`grouping::edit(text)` builds both, `grouping::set_text` replaces the text): it draws the grouping and takes a pasted grouping's commas out; prefill it without commas (`Money::format_plain`, or `format(..)` with its commas taken out) and measure what it draws with `model::grouping::drawn` (the bill and income amounts, the what-if salary, Projections' monthly cells and the investment amount, Retirement's spending do this) |
| Typing text | `TextDraft` in your `Ui`; `LabeledInput::new(&draft, label).key(..).build(k, lens)`; on submit `draft.require(message)`. `.number()` for a quantity (a holding's shares): drawn grouped as typed like an amount |
| Picking a date | `DateDraft::new(app.today)` in your `Ui`; `DateInput::new(&draft).label(..).build(k, layer, lens)`; `draft.validate() -> Option<Date>` (kit `DateField`, YYYY-MM-DD with a calendar) |
| Choosing from a list | kit `Select` with a `SelectState` in your `Ui` (`add_account.rs` shows it); `SegmentedControl` for 2–4 options, picked with `.on_pick_now(..)` (`crate::instant::PickNow`; clippy refuses `on_pick`) |
| Destructive confirm | `ConfirmDialog::new(key, title, consequence).open(..).confirm(label, handler).on_cancel(handler).build(k, layer)`; `.body(el)` for content under it (Delete book's goes/stays), `.cancel_is_default()` so Return is safe, `.confirm_enabled(..)`, `.width(..)`. `FormDialog::submit_enabled(..)` turns its button off (nothing to import yet, a job under way) |
| Charts | `Plot`, `MonthBars`, `MoneyLineChart` / `MoneyBarChart` (below); `ui::graphics::{split_bar, sparkline, mini_bars}` for small pictures |
| Growing lists (bills, snapshots) | kit `Table` (see `crates/rune-kit/examples/table.rs`); render amount cells as `Cell::el(MoneyText…build(k).w_full())` |
| A tag | `ui::chip::chip(k, label)`: a small neutral pill, the same wherever a tag is named. `Chip::new(label).max_width(..)` (a long name ends in an ellipsis), `.shrink_to(min)` (gives way in a crowded table cell, never to a stub), `.on_remove(key, handler)` (an "x": a named button, not a Tab stop). Unkeyed root: key the ones you list |
| An explanation kept off the page | `ui::info::info_tip(k, layer, key, "About …", words, open, set)`: a small blue "i" button (named, its whole text as its accessible description) that opens a note beside it; Space/Return open it, Escape closes it. Settings keeps one open id in `settings::Ui::info` (`settings::info`) |
| Buttons | `ui::buttons::primary` (the screen's main action, last in the header), `secondary` (other header actions, before it), `section_add` ("New …" in a section, with a plus), `section_action` / `row_edit` (small neutral pill for a section heading's or a row's actions), `back(k, destination, go)` (blue return link with chevron), `row_danger` / `section_danger` / `form_danger` + `build_danger` (tinted red pill with red border for destructive row/section/form actions), `build_danger_solid` (solid red pill with white ink for acting destructive or overwriting buttons: `ConfirmDialog`, `FormDialog::danger_submit`). Icons with the kit's `.icon(&icons::X)`. **No button or link in the window ends in "…"** (the owner's call, 21 December 2026: `Edit`, `Delete`, `Update balances`), whether or not it opens a dialog; the Mac menu bar's items and rows of a menu or list ("Choose dates…", "New book…") do when they ask for more, and so do words for work under way ("Importing…"); `app_tests::every_scene_renders_in_both_themes` checks every scene's buttons |
| A long list that takes a tall window's height | `layout.rows(cx, [page, list, last thing under it], head, row height, least)` (Income, Snapshots) |
| How wide a section is | `ui::section_body_width(card_width)` inside a card, `ui::page_width(window_width, sidebar_width)` for a single-column page |
| Icons | `ui::icons::*` (16-point line icons; add new ones there) |
| Colours | `ui::gain(k)`, `ui::loss(k)`, `k.c.*`; `ui::theme::card_fill(k)` for custom cards, `theme::tint(k)` for total rows and footers; text styles `theme::HEADLINE`, `TILE_FIGURE`, `CARD_LABEL`, `TOOLBAR_TITLE` |

`lens` is a closure from `&mut App` to the draft, written inline:
`|s: &mut App| &mut s.expenses.form.amount`. Typing in a field clears its error; `validate`/`require`
set it. While a dialog's form is `Option<Form>` in your `Ui`, reach it with
`s.expenses.form.get_or_insert_with(Default::default)` in lenses (see `networth/add_account.rs`) so
a late event can't panic.

### Spacing and borders

Read measurements in Rune points after text zoom. Start with the page edge, then line up
the heading, the first label in each row and the start of the next group.

| Surface | Spacing | Edge |
| --- | --- | --- |
| Toolbar, tabs, fixed notices and page | `PAGE_PAD` gives 31 on either side. Below the tabs, 6 fixed and 14 scrolling make one 20-point section gap. | Use `Layout` for the common width limit and `ui::strip` around fixed notices. |
| Sections and summary tiles | `SECTION_PAD` gives 16 inside. Use `TILE_GAP` (16) between peers and `layout.gap()` (20 to 36) between sections on expanding pages. | `card(k)` supplies the fill, 16-point corners, one weak outline and the shadow. |
| Settings and Backups groups | `GROUP_PAD` gives 24 on each side and `GROUP_TOP` gives 18 above the heading. Compact Backups uses 16 and 12. | Inset the rules to the labels. A tinted footer can extend across the card. |
| Pay and Retirement inputs | `theme::inset_panel` gives 20 inside. Pair it with `theme::inset_controls`. | The recessed fill groups the controls without a second outline. |
| Bill and income dialogs | `form_group` gives 16 on each side. `form_row` gives each field at least 49 in height and places its error below it. | Use one flat outline for the group. Let the dialog cast the shadow. |
| Status, warning and error banners | `Banner::row` uses 16 across and 10 vertically, or 12 and 8 in dialogs and compact layouts. `Banner::error_alert(k, words)` builds the compact error banner with warning icon, `role="alert"` and label (callers key the root). | Keep the one-point outline and rounded corners for all severities. |

Use `theme::row_rule` between rows of a simple list. Leave the final edge clear unless a total
or footer follows. Use `theme::divider` when a separator occupies its own point of space.
A painted border leaves the full layout width available. Give headings, values and totals
the same column widths and padding, including space for an absent chevron. Keep empty cells
in place when a value is unavailable.

### Navigation and feedback

- Use `buttons::back` for return navigation. Name the destination and keep the full 32-point
  hit area. `TopBar::back` aligns the chevron with the page. Use `buttons::BACK_EDGE` for a
  return link that starts an inline row and `buttons::BACK_END` for one that ends it.
- Build every segmented control with `theme::segments(k)`. Tabs and form choices share the
  same label style and raised selection. Only view navigation uses `as_tabs`. Keep
  `on_pick_now` so the result of choosing a segment appears immediately.
- Use a plus for creating an entry. A review action opens an existing item or match.
  Give a selected row a persistent `theme::selected` fill and keep keyboard focus visible.
  Use `theme::selected_inks` for muted text and signed figures on a table selection.
- Use `Banner::Info` for status, `Banner::Warning` for a caution and `Banner::Error` when
  an action fails. Keep the action beside the message and both in view at 860 × 560. Reserve the alert role for messages that need
  immediate attention.

### Charts

- **`ui::plot::Plot`** is the line chart the screens use: `Plot::new(key, sym).label(..)
  .labels(one per point).line(name, values, color)….x_labels([(i, "2028")…]).hovered(..)
  .on_hover(..).build(k)`, with `.end_labels()` (each line named at its end with its compact
  figure, nudged apart: Projections), `.band(a, b)` (the spread between two lines shaded),
  `.end_dot()`, `.marks([i, j])` (rings on two points and the stretch between them shaded: the
  snapshots Net worth compares), `.height(..)`, `.include_zero()`, `.owed()` after a line of
  amounts owed (a value below zero reads `$120 credit` under the pointer, not a minus). Each point is a hover band and
  a list item named with its values. `plot::every_nth(n, max)` picks x labels.
- **`ui::month_bars::MonthBars`**: twelve months of stacked bars (utilities under everything
  else) with last year's month as a tick; `legend_item(k, color, words, tick)` for its legend.
- **Colours:** a single-series chart takes the book's colour (`theme::book_ink(k,
  app.book_color())`); several series follow `series_color(k, i)`: blue, amber, violet, teal,
  rose, slate (the book colours) — never the gain/loss green and red, so a line's colour doesn't
  read as good or bad.
- `MoneyLineChart::new(key, sym).label(a11y name).labels(x labels).series(name, Vec<Money>)…
  .hovered(ui.hover).on_hover(|s: &mut App, i| s.<feature>.hover = i).build(k)` (the kit chart;
  `.color(c)` for the first series) is still there for the gallery. A legend appears with two or
  more series and becomes the hover readout.
- The value axis is fitted to the data (`nice_range`) rather than the kit's always-from-zero, so a
  net worth between $400K and $450K isn't a flat line. Its headroom never crosses zero: values
  all ≥ 0 never get a negative axis (and all ≤ 0 never a positive one). `.include_zero()` when
  zero matters. (`.keep_sign()` from the Projections build is now a no-op, kept so callers build.)
- Ticks and readouts are compact money (`$450K`). `.height(..)` (default 160), `.max_x_labels(..)`.
- `MoneyBarChart::new(key, sym).bars((label, Money)…)` is zero-based, accent-coloured (`.color(..)`),
  `.horizontal()` for long labels.
- Hover state is app state (`Option<usize>` in your `Ui`), like everything else.
