# Grouped numbers and instant switching

**Decided building the owner's three asks after the second Mac run** (2026-12-14; within
the owner's words, "any input of numbers anywhere should auto format on the fly", "no
animation or transition animation… instant", "the year… different position"):

- **How grouping works** (the design since review round 2 below): the commas are **drawn**
  over the field's text (`model::grouping::comma_after`, `ui::grouping::commas`, the kit
  `TextInput::replace_ranges`), never put in it. Commas are drawn only over a text shaped
  like a number: an optional prefix with no digit or point (a symbol, a sign, `(`), a whole
  part of four or more ASCII digits not starting with 0, then nothing, a point and anything,
  or a suffix with no digit. **A comma anywhere in the text is the person's**, typed or
  pasted: nothing is drawn, and the field shows and parses exactly what is there (`0,05`,
  `12,34`, `2,5000`, `1234,567` refused as they always were; `1,234` accepted as 1234);
  when the last comma goes the grouping is drawn again. Parsing reads the text, so drawing
  never changes a value. Each drawn comma is one unit with the digit before it (review round
  3 of the three asks): the caret steps a digit at a time and rests after a comma, never
  between a digit and the comma that follows it; Backspace there takes the digit before
  the comma and forward delete the digit after it; a click lands on a digit's edge; a drawn
  character selected through accessibility is that character (a comma alone is the caret
  after its digit); copy gives the digits without commas. Decimals
  are drawn as typed. **A correctly grouped number that arrives in one edit** (a paste, a
  drop, accessibility's SetValue: `1,234,567.50`, `$1,234.50`, `(1,234.50)`) into a text
  with no comma has its commas taken out (`model::grouping::without_commas`, one undo step
  with the paste), so it looks the same and keeps regrouping. A comma typed by hand (one
  character), misplaced commas (`12,34`, `1,5`), a text that already held a comma, an undo
  or a redo are left as they are. A grouped number pasted over its own digits is judged by
  what the paste brought in: `1,234` over `1234` brings in only a comma (one character, as
  typing could) and is left; `1,234,567` over `1234567` brings in `,234,` and has its
  commas taken out.
- **Prefilled values hold no comma** and are drawn grouped: `AmountDraft::new` (`1234.50`,
  `-50.00`), `AmountDraft::grouped` (Update balances, signed as the screens write amounts:
  `−50.00`), a holding's shares, budgets' whole targets, the Pay button in Add income,
  Projections' monthly cells and ↑/↓, the investment amount, Retirement's spending and a
  goal's target. Update balances' "Kept" rule is unchanged: drawing touches neither the
  text nor `is_pristine`.
- **Fields grouped:** every `AmountField` (Add account's balance, Update balances, Money in
  and out and an adjustment, a holding's value and cost basis, Pay's salary (a person's and
  a new one), an amount line and a bonus, Set budgets, a goal's target and the Goals
  question, Retirement's other income), the bill's and the income's amount, the what-if
  salary, Projections' monthly cells, the regular investment's amount, Retirement's monthly
  spending, and a holding's shares (a coin's amount and a metal's weight are the same
  field). **Not grouped:** percentages (rates, Pay's percent lines and withholding, raises,
  the inflation rate: none reaches 1,000), years and ages, horizons, dates, tickers, names,
  payees, notes, tags, searches and passwords.
- **Instant switching** covers: the screen, a page inside it (an account's, a holding's or
  a kind's, a goal's, Backups), Net worth's tab, Expenses', Cash flow's and Projections'
  views, Spending's lower tab and a payee's bills (a payee row, All payees, its chip),
  Pay's person (the segments, the menu for many or long names, a Household take-home row),
  Holdings by holding or by kind, an account's Holdings or Cost and gain, Projections'
  Milestones or Year by year and the scenario whose assumptions are shown, the open book,
  the lock screen and the newer-Money page, and every segmented control (forms' choices
  too, and Appearance). A dialog or menu opened or closed in the same commit as such a
  switch (File › Add Bill… from another screen, Update balances from a goal's page, a
  Select's menu closing on its choice) goes without its fade: `tx.instant()` lands the
  whole commit. Accepted.
  Left with their motion: dialogs, menus, popovers, tooltips and toasts opening and
  closing, the sidebar's collapse, hover and press feedback, scrolling, a place heading
  folding, and the page's content changing for a period or year chosen from a menu. They
  are the owner's to decide on.
- **Budgets' year** became a menu ("Budget year, 2026", the years with bills or budgets,
  newest first) behind the same ghost button and chevron as Spending's period; the kit
  `Select` it was drew its own padding, type and chevron gap. Cash flow's period was already
  that button. No other screen changes its toolbar control between views.

**Decided in review round 1 of the three asks** (2026-12-14; three outside reviews, every
change tested; no new saved field, `LEVEL` stays 4):

- (Grouping in this round kept track of which commas in the text were the person's, with a
  recording `on_edit` lens; round 2 replaced that with drawn commas, above.)
- **A numeric draft's text is set one way**: `AmountDraft::set_text`, `TextDraft::set_text`
  (focus kept, caret at the end), in Set budgets' whole amounts, Projections' ↑/↓, scenes
  and tests.
- **More switches are instant** (the list above), and the shortcuts, the menu commands and
  the sidebar make their own commits instant (`App::land_switch`): Rune commits a
  handler's change before routing the next queued key event (a key's release in the same
  frame), which comes ahead of the poll that would have.

**Decided in review round 2 of the three asks** (2026-12-14; three outside reviews, 8, 6
and 7.5 out of 10; every change tested; no new saved field, `LEVEL` stays 4):

- **The grouping is drawn, never typed into the text** (the account under "How grouping
  works" above): undo, a drop, accessibility's SetValue, a comma typed over a comma, a
  point typed before a comma and a grouped number pasted over the person's own text all
  kept breaking the round 1 design, which had to infer whose each comma was; drawn commas
  have nothing to infer. `Typing`, `Numeric`, `edit_lens`, `after_edit`, `comma_keys`,
  `regroup` and the caret mapping are gone; a numeric field's lens is plain again.
  A grouped number pasted, dropped or set whole now loses its commas (see "How grouping
  works"); one typed by hand, or pasted into text that held a comma, stays the person's, so
  digits added to it are not regrouped (`1,234.56` with a `9` typed first reads
  `91,234.56`, accepted) until its commas are taken out.
- **Every switch lands its own commit** (`instant::switching`, `App::land_switch`), not only
  the shortcuts, the menu and the sidebar: an account's row and back button, a holding's
  and a kind's rows, chips and back buttons, By holding / By kind and Holdings / Cost and
  gain, a payee's row (Return or a double click), All payees and its chip, Pay's person
  menu, Household take-home rows, adding or deleting a person, Year by year, a scenario's
  row, the assumptions' scenario menu, a new, duplicated or deleted scenario, a goal's row,
  page and Delete, the milestone chip, the Backups page, the Overview's links and month
  rows, Update balances' Save and Cancel (back to a goal), the link question, the drill
  chips and Back to budgets, a Cash flow month's links, Show bill, Show entry, Manage
  books…, and the four File commands wherever they are buttons. `PickNow` records its
  switch as landed too. `main`'s poll counts a switch a handler left to it
  (`App::unlanded`): the instant tests click and press keys for real (with a modifier let
  go in the same frame) and keep it at 0. Without the account row's own landing, that test
  sees the toolbar still sliding a frame later.

**Decided in review round 3 of the three asks** (2026-12-14; three outside reviews, 8.5, 7
and 8 out of 10; every change tested; no new saved field, `LEVEL` stays 4):

- **A drawn comma is one unit with the digit before it** (`1,` over the `1`, was `,2` over
  the `2`): an assistive tool selecting a drawn digit got a caret after it, and one
  selecting the comma got the digit after it. Now every drawn character selected and typed
  over acts as in plain text (`a_drawn_character_selected_through_accessibility_is_that_character`,
  with `-`, `$` and `€` prefixes); the caret rests after a comma. **Left as a
  [known limit](known-limits.md)**: a double-click on a digit drawn with a comma after it selects only that digit,
  because Rune's word selection takes a replacement as atomic; patching it inside Money
  would take a press hook and a selection hook at every numeric field.
- **Switches a handler missed**: a period chosen from Spending's menu or Choose dates during
  a drill puts back the lower tab and payee (`App::choose_spending_period` lands it);
  `Shown` tracks the account and person *effectively* shown (an account's page only while
  the account exists; `pay::shown`'s person), so deleting the account on its own page or
  the first of two people with none chosen is a switch, landed by its confirm. `App::shown`
  starts empty and the first poll only records it: frame 0 counts nothing, and the lock
  screen's test takes the lock from the store's reply in the poll, with nothing reset.
- **Projections' monthly cell measures what it draws** (`model::grouping::drawn`), and the
  Monthly column is 104 pt (was 95) so a seven-digit amount fits grouped, as it did
  ungrouped (`projections-monthly-grouped`), behind a one-character symbol such as `$`; a
  wider one (`CHF`) still clips the last digit, as it did before grouping. The investment's
  Amount cell is set only through `ui::grouping::set_text`.
- QA's C-25 says what one ⌘Z gives after Delete then forward delete (both back: rune-edit
  joins a forward delete onto a Backspace run), and R-09 opens a payee with a double-click
  or Return.

**Decided in review round 4 of the three asks** (2026-12-14; three outside reviews, 9, 9 and
9.5 out of 10, each "merge as it stands"; nits only):

- `Shown` tracks the scenario *effectively* shown (`App::edited_scenario`), like the account
  and the person: renaming or choosing the Expected scenario while none was chosen switches
  nothing, so the commit that closes its dialog or menu is not made instant; "Add default
  scenarios" lands its own switch.
- QA's D-18 opens a payee with a double-click or Return, and D-30 puts the window's size
  back. The lock screen's instant test waits up to a minute for the store's answer (a busy
  host).
- **Known, older than this work:** `backups::choice_tests::
  the_first_folder_says_checking_until_it_is_recorded` races the folder thread (it assumes
  no answer within ten frames) and can fail on a loaded host; it passes alone.
