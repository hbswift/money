# Large windows, Esc and Go to

**Decided in council round 1 of the large windows, Esc and Go to** (21 December 2026; no
saved field, `LEVEL` stays 8; every change tested):

- **Choosing a row moves nothing.** In the wide layout the bill list's Edit and Delete stay
  under the list, off until a bill is chosen: in its half-width header they wrapped it, and a
  double-click's second press landed on the row above. Below the wide tier they still join
  the header. An action for a chosen row never goes where it can change the height above it.
- **Go to offers only what can be reached**: no Backups in a data folder this copy can only
  read, as in Settings (`App::places`; `open_backups` stays on Settings). Expenses and
  Spending go to the page's top, on the lower tab last chosen. **Opening it shuts every menu,
  list and note a page can have open** (`App::close_menus`: add a new page-level one there),
  and touches nothing typed or chosen.
- **Escape undoes only what the page shows**: nothing on Schedules once every schedule has
  ended (no filters there), except a month's drill from Next 12 months, which that page now
  has its `‹ Next 12 months` link for too; no payee search on Recurring bills with no bills.
- **Long names beside another column** are cut at their own (Holdings, Saved vs grew:
  `Layout::roomy()`); in Retirement's list one too long to sit beside the tax choice sends the
  choices below, as in a small window.
- **A Select's placeholder keeps its "…"** ("Choose…"), like progress words and menu rows. The
  growing-debt warning names Assumptions rather than "below", which it may be beside.

**Decided in council round 2** (21 December 2026; no saved field, `LEVEL` stays 8; every change
tested; smaller windows byte-identical): the lists a large window puts beside something else
are narrower than the page they came from, so there (`Layout::roomy()` since the large layout
starts later, below; smaller windows have none of it):

- **Figures take what they need, in the header, rows and total alike** (`ui::layout::tracks`,
  `widest_figure`): off the first column named, then off what the others can spare. Off the
  names in Holdings and the notes in Snapshots, off the bars in Payees, By month and Next 12
  months. A long name ends in an ellipsis; an amount, a date or a quantity never does. A new
  list in a side column does the same.
- **Words that don't fit beside a name go under it, in full** (`ui::layout::words_under`:
  Retirement's other income, Pay's bonuses), in every row once one needs it. An account's kind
  and "archived" stay whole beside a long name, "a guess" stays by a tax choice that has moved
  below, and the coming years keep their "Bonuses, after" column.
- **The bill list's controls** take the compact two lines (tabs and Export CSV, then the count
  and filters) when one line can't hold them (`bills::one_line_width`, the count at its
  widest, so a search or a chosen bill moves nothing). Month by category closes its months up
  to show a whole year there; figures too wide for that scroll, never overlap.
- **Go to's "Nothing matches"** wraps in the panel and is cut after three lines.
- `src/wide_columns_tests.rs` renders every view with a side column at the start of each tier
  and at the largest text, with long names, nine-digit franc amounts and long quantities, and
  fails on text over its neighbour, cut or clipped: add a new such view to its `SCENES`.
- **Council round 3**: Month by category's months also fit their headings, which off the
  calendar carry the year ("Nov ’25"), so those periods may scroll; Payees' Share fits the
  widest share shown (a refund can make it −39900.0%); and Schedules emptied during a drill
  from Next 12 months keeps the way back (Escape and the link), as when every one has ended.
- **Where the large layout starts** (24 December 2026, [decision 2](../decisions.md)): the
  window's own width, 1850 points, not the page's. Page width can't tell the two windows it has
  to tell apart: 1800 with the sidebar hidden has more page (1738) than 1920 with it shown
  (1651). Windows from about 1550 (1340 with the sidebar hidden) up to 1850 went back to the
  original layout, wider than it had ever been drawn, so it stops at the width lists always
  stopped at (1378) and toolbar, tabs, notices and page are centred on it. Long names and
  nine-digit amounts still fit their columns there, as they did in the large layout
  (`Layout::roomy`); below 1280 points of page other lists keep their original widths, while
  Snapshots and the off-calendar month grid size to their contents at every width. With the sidebar hidden
  there, a screen's title follows the book's name when that reaches past the margin, as in any
  smaller window.
- **Income's and Snapshots' lists grow with the window's height**, in both layouts, in whole
  rows, by measuring what is under them (`Layout::rows`). Nothing changes up to the default
  window's height. The other lists with a set number of rows (Payees, Bills, Schedules) kept it.
- **Known, the same at every size:** Projections' monthly cells clip a long amount behind a wide
  symbol (`CHF`), and an account page's holdings cut a long quantity or value.
