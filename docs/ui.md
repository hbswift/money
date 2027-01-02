# Shared widgets

Use the shared controls in `src/ui/` and extend them when another screen needs the same pattern.
The `widgets` scene shows components and pointer, focus and disabled states together.
See the [design audit](choices/design-system.md) for the reasoning, [spacing](#spacing-and-borders),
[type and icons](#type-and-icons) and [colour and elevation](#colour-and-elevation) for the tokens,
and [navigation and feedback](#navigation-and-feedback) for control choices.

| Need | Use |
| --- | --- |
| Any amount on screen | `MoneyText::new(m, sym)` with `sym = s.money_fmt()` (`MoneyFmt<'_>`) — tabular figures, end-aligned in the width you give it, negatives in the loss colour (automatically masked to `••••••` in neutral ink when privacy mode is on). `.change()` for signed, gain/loss-coloured deltas (`.good_when_down()` for debt and spending; combines with `.whole()`: `+$62`), `.muted()`, `.compact()` (`$1.25M`, `$2.5T`), `.compact_if_huge()` (compact only from ten billion up: what headlines and table cells use so extreme amounts don't overlap), `.whole()` (`$461,876`), `.style(..)`, `.align_start()` |
| Privacy mode visuals | `ui::privacy::{toolbar_toggle, banner, banner_with_toggle, chart_hidden, chart_hidden_sized, neutral_bar, dialog_notice, confirm_body}`; `FormDialog::privacy(..)` for dialogs with amounts; `LabeledInput::masked(bool)` and `ui::privacy::{masked_edit, sync_mask, draw_masked, apply_numeric_mask, numeric_drawn}` for custom numeric inputs (fixed six-dot `replace_ranges` mask, copy/cut/drag blocked, undo preserved) |
| An amount owed | `MoneyText::new(m, sym).owed()` (with any of the above) for a debt's balance or the liabilities' total: unchanged from zero up, and below zero (the lender owes you) written `$120.00 credit` in the ordinary ink, never a minus or the loss colour. `ui::owed_words(m, sym)` for labels and sentences |
| A change with its percent | `ChangeText::new(change, ratio, sym)`: plain coloured text in whole units, `↓ $3,517 · 0.8%` (`.good_when_down()`, `.style(..)`) — what the Open Book screens use. `DeltaBadge` is the older tinted pill (gallery only) |
| A headline figure | `StatCard::new(label, amount, sym).delta(..).caption(..).on_press(..)`; whole units unless `.cents()`, compact past ten billion. Put several in a `row().gap(16.0)` with `.grow(1.0).w(0.0)` each |
| The top of a screen | `TopBar::new(title).subtitle(..).scope(..).action(..).fixed_row(ui::view_row(key, tabs, scope)).over(page(k, layout, key, sections))` (a `Screen`; `layout` is `Layout::new(s, cx)`; the shell puts the bar in the window's toolbar and any fixed view row directly beneath it) |
| A titled block | `section(k, key, title, trailing, body)`: a card with a heading; `card(k)` for a bare card to lay out yourself |
| A book's marks | `ui::book::book_tile(k, color, icon, side)` (the coloured square with the book's icon; `glyph(icon)` is the drawing), `book_dot(k, color)`, `color_choice(k, key, chosen, pick)` (six swatches, radio semantics), `icon_choice(k, key, chosen, color, pick)` (the six icons in that colour, the chosen one the tile itself, ringed; radio semantics, keys `{key}/{icon id}`); `theme::book_ink(k, color)` for the colour itself. Always pass the icon of the book the tile stands for (`app.book_icon()`, `BookSummary::icon`, `BookFile::icon()`, `switcher::Entry::icon`, `Locked::icon`) |
| A row that is one button | `ui::describe_row(row)`, last, once the row has its label and children: its figures are in its accessible description (Rune leaves the text inside a labelled button out of the tree) |
| Nothing to show yet | `EmptyState::new(title, message).icon(..).action(key, label, handler)` (`.press_on_return()` opts its primary button into Return activation outside dialogs) |
| A form | `FormDialog::new(key, title).open(..).field(..).submit(label, handler).on_cancel(handler).build(k, layer)` — Enter submits, Esc/scrim cancel, Tab follows field order, first field focused on open; buttons keyed `{key}/submit`, `{key}/cancel`; `.description(..)`, `.error(..)`, `.width(..)`, `.footer_leading(el)` for a button at the footer's leading edge, `.secondary("Add another", handler)` for a second action that keeps the form open (Command-Enter runs it from any field or button, and both buttons print their key: ↩, ⌘↩), `.saved(Some(line))` for the green line naming what it just saved, `.cancel_label("Done")` once such a form has saved something |
| Typing an amount | `AmountDraft` in your `Ui`; `AmountField::new(&draft, sym).label(..).help(..).key(..).build(k, lens)`; on submit `draft.validate(sym, allow_negative) -> Option<Money>`. The grey symbol goes while the text has one of its own, the digits staying where they were; an amount field of your own does the same with `ui::symbol_before` as its `.leading(..)`. **Draws its thousands grouped as it is typed** (`ui::grouping`: the text itself never holds a comma of Money's; one the person types turns the drawing off). `AmountDraft::new(Some(m))` is prefilled `1234.50` / `-50.00` (drawn `1,234.50`), `::grouped` signed as the screens write amounts (`−50.00`, no comma), `::with_text(..)` for any text, `.set_text(..)` to replace it (focus kept, caret at the end). A grouped number pasted into it loses its commas (it reads the same). `.select_all_on_focus()` (Tab or autofocus selects a prefilled value), `.autofocus()` (focused when its dialog opens), `.centered()` (the prominent amount in a bill or income sheet), `.bare()` (just the input, for lists that lay out their own labels; show `draft.error` yourself), `.placeholder(..)` |
| An amount or quantity in a field of your own | build the input with `.replace_ranges(ui::grouping::commas(&edit.text))` from the same `TextEdit` it shows; keep a `ui::grouping::Prior` beside that `TextEdit` and make `grouping::draw(&mut edit, &mut prior)` the one call wherever its text is set and in its `on_change` (`grouping::edit(text)` builds both, `grouping::set_text` replaces the text): it draws the grouping and takes a pasted grouping's commas out; prefill it without commas (`Money::format_plain`, or `format(..)` with its commas taken out) and measure what it draws with `model::grouping::drawn` (the bill and income amounts, the what-if salary, Projections' monthly cells and the investment amount, Retirement's spending do this) |
| Typing text | `TextDraft` in your `Ui`; `LabeledInput::new(&draft, label).key(..).build(k, lens)`; on submit `draft.require(message)`. `.number()` for a quantity (a holding's shares): drawn grouped as typed like an amount |
| Picking a date | `DateDraft::new(app.today)` in your `Ui`; `DateInput::new(&draft).label(..).build(k, layer, lens)`; `draft.validate() -> Option<Date>` (kit `DateField`, YYYY-MM-DD with a calendar) |
| Choosing from a list | kit `Select` with a `SelectState` in your `Ui` (`add_account.rs` shows it); `SegmentedControl` for 2–4 options, picked with `.on_pick_now(..)` (`crate::instant::PickNow`; clippy refuses `on_pick`) |
| Destructive confirm | `ConfirmDialog::new(key, title, consequence).open(..).confirm(label, handler).on_cancel(handler).build(k, layer)`; `.body(el)` for content under it (Delete book's goes/stays), `.cancel_is_default()` so Return is safe, `.confirm_enabled(..)`, `.width(..)`. `FormDialog::submit_enabled(..)` turns its button off (nothing to import yet, a job under way) |
| Charts | `Plot`, `MonthBars`, `MoneyLineChart` / `MoneyBarChart` (below); `ui::graphics::{split_bar, sparkline, mini_bars}` for small pictures |
| Growing lists (bills, snapshots) | kit `Table` (see `crates/rune-kit/examples/table.rs`); render amount cells as `Cell::el(MoneyText…build(k).w_full())` |
| A tag | `ui::chip::chip(k, label)`: a small neutral pill, the same wherever a tag is named. `Chip::new(label).max_width(..)` (a long name ends in an ellipsis), `.shrink_to(min)` (gives way in a crowded table cell, never to a stub), `.on_remove(key, handler)` (an "x": a named button, not a Tab stop). Unkeyed root: key the ones you list |
| An explanation kept off the page | `ui::info::info_tip(k, layer, key, "About …", words, open, set)`: a small blue "i" button (named, its whole text as its accessible description) that opens a note beside it; Space/Return open it, Escape closes it. Settings keeps one open id in `settings::Ui::info` (`settings::info`) |
| Buttons | `ui::buttons::primary` (the screen's main action, last in the header), `secondary` (other header actions, before it), `section_add` ("New …" in a section, with a plus), `section_action` / `row_edit` (small neutral button for a section heading's or a row's actions), `back(k, destination, go)` (blue return link with chevron), `row_danger` / `section_danger` / `form_danger` + `build_danger` (tinted red button with red border for destructive row/section/form actions), `build_danger_solid` (solid red button with white ink for acting destructive or overwriting buttons: `ConfirmDialog`, `FormDialog::danger_submit`). Icons with the kit's `.icon(&icons::X)`. **No button or link in the window ends in "…"** (the owner's call, 21 December 2026: `Edit`, `Delete`, `Update balances`), whether or not it opens a dialog; the Mac menu bar's items and rows of a menu or list ("Choose dates…", "New book…") do when they ask for more, and so do words for work under way ("Importing…"); `app_tests::every_scene_renders_in_both_themes` checks every scene's buttons |
| A long list that takes a tall window's height | `layout.rows(cx, [page, list, last thing under it], head, row height, least)` (Income, Snapshots) |
| How wide a section is | `ui::section_body_width(card_width)` inside a card, `ui::page_width(window_width, sidebar_width)` for a single-column page |
| Icons | `ui::icons::*` (shared outlines and compact control glyphs) |
| Colours | `ui::gain(k)`, `ui::loss(k)`, `k.c.*`; `ui::theme::card_fill(k)` for custom cards, `theme::tint(k)` for total rows and footers; text styles `theme::HEADLINE`, `TILE_FIGURE`, `CARD_LABEL`, `TOOLBAR_TITLE` |

`lens` is a closure from `&mut App` to the draft, written inline:
`|s: &mut App| &mut s.expenses.form.amount`. Typing in a field clears its error; `validate`/`require`
set it. While a dialog's form is `Option<Form>` in your `Ui`, reach it with
`s.expenses.form.get_or_insert_with(Default::default)` in lenses (see `networth/add_account.rs`) so
a late event can't panic.

### Spacing and borders

Use **4, 8, 12, 16, 24, 32 and 48** Rune points for space. Zero means flush.
Measure in layout points after zoom. Keep toolbar, view row, notices and content on the
same leading and trailing edges. The sidebar can move those edges together.

| Points | Use |
| ---: | --- |
| 4 | Caption to value, label to chevron, menu inset, segmented indicator inset |
| 8 | Closely related controls, table cell inset, space under the fixed view row |
| 12 | Regular button sides, sidebar icon to label, section heading to body |
| 16 | Card and inset panel padding, space between peer cards, scrollable space above page content |
| 24 | Section gap, Settings group sides, welcome card padding |
| 32 | Page gutters, space between sections on expansive pages, compact empty state above and below |
| 48 | Full empty state above and below, figure to chart where space permits |

`PAGE_PAD` is 32. The fixed 8 below the tabs and scrolling 16 above the page make one
`SECTION_GAP` of 24. Use `Layout::gap()` for sections that expand, `TILE_GAP` for peers,
`SECTION_PAD` inside a section. Settings and Backups use `GROUP_TOP` of 16 and
`GROUP_PAD` of 24, with 12 and 16 for compact groups. Keep the same insets on totals.
Use `theme::inset_panel` with `theme::inset_controls` for related inputs.

Use `theme::row_rule` for a one-point line painted inside a row, skipping the final line
unless a total follows. Use `theme::divider` for a line occupying its own point.
Keep columns for missing values and disclosure arrows. Align labels to the leading edge
and amounts to the trailing edge. A `form_row` has at least 48 points and grows to put
its error below its field. In a book sheet, the title, fields and footer share 24-point
side insets. Leave 16 points on each side of the footer rule. A boxed date uses the
field's own outline. A `Banner` has 16 horizontal and 12 vertical padding, or 12 and
8 in compact layouts. `Banner::error_alert` adds the warning glyph and alert role.

`scripts/guardrails` checks literal gaps, margins and padding in app code. When choosing
space by width, pick a step. Reserve continuous sizing for content such as chart bounds.
Type metrics, strokes, hit areas, icon geometry and Rune's internal control measurements
have separate constraints. Keep the pinned kit's text-input measurements in width estimates.

### Type and icons

Use the kit's UI face. Each role specifies **size / line height** in points and weight.
Keep sentence case, including table headers. Set money columns and numeric inputs in
tabular figures with `theme::tabular`. Keep the sign, unit and value together.

| Role | Size / line | Weight | Source |
| --- | --- | --- | --- |
| Caption, chart label, help | 12 / 16 | 450 | `k.ty.small` |
| Table heading, compact action, segment label | 12 / 16 | 550 | `k.ty.small_medium` |
| UI text, lists, controls | 13 / 20 | 450 or 550 | `k.ty.ui`, `ui_medium` |
| Form text, navigation, summary label | 14 / 20 | 450 or 550 | `k.ty.body`, `CARD_LABEL` |
| Section heading, book name | 16 / 20 | 650 | `SECTION_TITLE` |
| Dialog title | 18 / 24 | 650 | `DIALOG_TITLE` |
| Toolbar title, compact figure | 20 / 24 | 650 | `TOOLBAR_TITLE` |
| Welcome heading | 24 / 28 | 650 | `PAGE_TITLE` |
| Summary figure | 28 / 32 | 650 | `TILE_FIGURE`, tabular `FIGURE` |
| Main figure | 40 / 48 | 650 | `HEADLINE` |
| Overview net worth | 48 / 56 | 650 | `display(48.0)` |

The compact single-line UI role uses 13 / 16. The kit controls its own segment line box.
Display styles use tighter tracking and round line height to a four-point step.
Fit very long figures to their column before showing optional graphics. Large windows
can grow the Overview total to 72 and summary figures to 40 using `Layout::size`.

Draw icons in `ui::icons` with `currentColor`, round joins and round caps. Use a 1.75-unit
stroke on the 24-unit outline grid. Small controls such as the plus have a dedicated
16-unit drawing for legibility. Render chevrons and small actions at 12, row and button
icons at 16, sidebar icons at 20 and empty-state symbols at 24. Preserve the full button
target around the glyph. Use a plus for creation, a chevron for navigation and a tick
for a committed selection. Give icon-only controls a name and hide decorative copies.

### Colour and elevation

Use roles in `theme::kit`. Keep the blue-slate dark palette throughout, including dialogs.
Book colour identifies a book and its charts. Reserve green, red and amber for meaning.
Pair status with words, signed amounts or an icon. A decrease in debt or spending is good.

| Role | Light | Dark |
| --- | --- | --- |
| Sidebar / page | `#edf2f8` / `#fefefe` | `#16202f` / `#1d2635` |
| Card / dialog | `#ffffff` / `#ffffff` | `#263244` / `#2d3b50` |
| Inset / selection | `#f6f8fb` / `#e9f2ff` | `#273448` / `#204469` |
| Text / supporting / faint | `#161920` / `#566377` / `#606e82` | `#f5f8ff` / `#b9c6d9` / `#a9b8ce` |
| Link / solid primary / focus | `#075bc8` / `#054abf` / `#0964d6` | `#7abfff` / `#064bbf` / `#559fff` |
| Gain / loss / warning | `#047553` / `#b12b2b` / `#975300` | `#55d9a2` / `#ff9993` / `#ffb352` |

- **Buttons** use 24, 32, 40 and 48 point heights. Standard fields use 28 or 32 points.
  Use a 4-point radius on small actions,
  8 on regular actions and segments, 12 on cards and 16 on dialogs. Reserve full rounding
  for tags, circular markers and switches. Tags are 20 high or 24 when removable.
- **Resting surfaces** have no cast shadow. Use one weak outline on cards, a base outline
  on neutral buttons and a strong outline on fields. Rule ink is `#29364f` or `#c9defd`
  at 12%, 17% and 28% respectively.
- **Floating surfaces** use a shadow with x, y and blur of 0, 4 and 16 at 12% light or
  36% dark. Dialogs use 0, 8 and 32 at 18% or 44%. Shadow ink is `#172945` or `#030c1b`.
- **Pointer and keyboard** use 7% hover and 12% press tints, with 8% and 16% darkening
  for blue primary buttons. Keep the two-point focus ring independent of selection.
  A selected segment has a solid indicator and a one-point outline. Keep disabled actions
  visible in place and suppress activation. Destructive entry actions use a red tint.
  The final destructive or overwriting action uses solid red with white type.

### Navigation and feedback

- Use `buttons::back` for return navigation. Name the destination and keep the full 32-point
  hit area. `TopBar::back` aligns the chevron with the page. Use `buttons::BACK_EDGE` for a
  return link that starts an inline row and `buttons::BACK_END` for one that ends it.
- Build every segmented control with `theme::segments(k)`. Tabs and form choices share the
  same label style and outlined selection. Only view navigation uses `as_tabs`. Keep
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
  snapshots Net worth compares), `.change()` after a line that is a difference (signs, shaded to
  zero), `.events(events, width)` (numbered lines and dots, coloured by `event_ink`: Life events and Net worth's
  milestones; one `past` a point, on the way to the next, has no dot) with `.on_event("Milestone", ..)` (pressing a number),
  `.dated(Dated { .. })` (points placed by their dates, the second line dashed through points of its
  own, faint joins over gaps, a dot at the date picked) with `.on_pick(..)` (pressing a point): Saved forecasts, `.height(..)`, `.include_zero()`, `.owed()` after a line of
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
