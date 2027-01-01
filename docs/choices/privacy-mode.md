# Privacy mode (hide financial figures while sharing the screen)

Issue #40 adds a display-only **privacy mode** so the person can share their screen without
locking the book or revealing amounts.

## Safe-by-construction formatting (`MoneyFmt`)

Rather than sprinkling `if s.hide_amounts` checks across ~300 call sites, every display
formatter (`Money::format`, `format_whole`, `format_signed`, `format_compact`, `MoneyText`,
`ChangeText`, `StatCard`, `ui::owed_words`, charts, and currency-symbol prefixes) takes a
`model::MoneyFmt<'_>` carrying both the currency symbol and `hidden: bool`.

- Screens obtain it from `App::money_fmt()` (or `App::money_fmt_for(symbol)` for another book in
  the switcher or an import/restore preview).
- `model/` stays pure: there is no global or static privacy flag.
- Non-display callers that intentionally need raw digits (saving files, writing CSV exports,
  prefilling editable text) use explicit unmasked APIs (`Money::format_plain`,
  `Money::format_plain_signed`, `model::csv::amount`, or `MoneyFmt::visible`).
- When hidden, every amount formats as the same six dots (`model::MASK = "••••••"`) with no
  sign, currency symbol, gain/loss colour, arrow, credit suffix, or variable width.

## What is hidden vs. kept visible

- **Hidden:** every amount, balance, total, change, and delta; derived percentages (shares,
  savings rate, credit utilization, budget progress, effective tax share, YoY changes); share,
  coin, and metal quantities (`Quantity::format`); amounts inside sentences, tooltips,
  menus, notices, and VoiceOver/accessibility labels; currency prefixes beside masked inputs;
  every chart, ring, Sankey flow, bar, sparkline, and progress meter whose geometry encodes an
  amount (replaced by `ui::privacy::chart_hidden` at the same height/size, an even neutral bar
  `ui::privacy::neutral_bar` where a panel does not fit, or uniform vertical spacing in
  Expenses › Flow); and outcome/polarity copy, status colours, and badges that give away sign
  or magnitude (negative net worth and tier captions, Saved vs grew debt direction, credit /
  overdrawn / over-balance notices, Retirement's on-track/shortfall verdict and run-out age,
  Projections' target-reached dates and debt payoff status, Cash flow's months-short count,
  and Overview's over-budget line).
- **Visible:** names, dates, notes, counts, ages, and rates the person typed as settings
  (growth, inflation, interest, withdrawal tax rates, Pay tax/deduction/bonus/raise rates, and
  fixed asset-class split percentages).

## Preference, controls, and dialogs

- **Stored on this Mac:** `hide_amounts: Option<bool>` lives in `view_prefs.rs` outside every
  book (`model::LEVEL` is unchanged). It omits itself when unset, persists immediately on
  toggle, survives quitting, and is applied before the first frame is drawn.
- **Controls:** every book screen shows an eye button (`privacy/toggle`) in the toolbar when
  off; when on, it becomes `"Show amounts"` (same stable key, so keyboard focus stays put and
  mouse clicks never leave a focus ring) and a blue `"Privacy mode is on"` banner (`"Amounts and
  charts are hidden. Names, dates and notes show."`) sits directly under the toolbar.
  `View › Hide Amounts` / `Show Amounts` (`⇧⌘H`) works everywhere, including while a dialog is
  open. First launch shows a banner with an inline `"Show amounts"` button when privacy mode is
  on.
- **Instant:** `hide_amounts` is part of `instant::Shown`. Turning privacy mode on clears the
  plot cache (`ui::plot::clear_cache`) and transient chart hover state, calls `tx.settle()` so
  any already-fading dialog or popover drops immediately without lingering unmasked text, and
  lands immediately via `App::land_switch(tx)`.
- **Amount & quantity inputs:** `AmountField`, `LabeledInput::masked`, and custom numeric inputs
  (`ui::privacy::{masked_edit, sync_mask, draw_masked, apply_numeric_mask, numeric_drawn}`) keep
  `TextEdit` non-secure and apply Rune's `replace_ranges([(0..text.len(), MASK)])` whenever the
  field is non-empty, hiding any leading currency symbol so every non-empty field draws the
  exact same six dots (`••••••`) at the same measured width—at rest, focused, selected, and
  while typing—never revealing character count (unlike single-line `TextEdit::secure()`, which
  draws one dot per character and discards undo). Copy, Cut, all word/line delete & kill-buffer
  shortcuts (`⌃K`, `⌃W`, `⌃H`, `⌃D`, `⌥⌫`, `⌘⌫`, `⌥⌦`, `⌘⌦`), drag-out, spellcheck, and
  context-menu Copy/Cut are blocked so hidden digits never reach the clipboard or macOS kill
  buffer; typing or pasting (via keyboard or context-menu Paste through `on_input_paste`) into
  a clicked untouched prefilled field replaces the unseen value instead of appending to it;
  plain Backspace and forward Delete clear a prefilled/selected value back to the placeholder
  and delete one character at a time while typing with full undo/redo support; validation
  errors never repeat typed text; toggling privacy mode off immediately restores visible
  digits, currency prefixes, and drawn thousands grouping.
- **Dialogs & exports:** dialogs that display or edit amounts (including Net worth choices and
  Choose CSV files once files are staged) include an inline `"Amounts are hidden"` /
  `"Show amounts"` bar (`ui::privacy::dialog_notice` / `FormDialog::privacy`).
  Export CSV masks its preview, omits conditional credit-debt hints, and warns that the exported
  CSV contains full figures; Settings' File section notes the same for exported copies and CSV
  files. CSV Match columns masks any sample cell or preview payee that looks like an amount or
  comes from an amount column, even if temporarily assigned to Date, Payee, or Category.
- **Caches:** every `virtual_rows_version` hash includes `s.hide_amounts` so virtualized lists
  refresh immediately on toggle.

## Leak test and documented exceptions

`src/privacy_leak_tests.rs` runs a canary book (with distinctive digit strings across every
domain) and every registered scene with `hide_amounts = true`, walking every drawn element
(including exiting elements) and every accessibility node (`name`, `description`, `value`).
`src/privacy_diff_tests.rs` also compares structurally identical books with different amounts,
signs, and outcomes (positive vs. negative net worth, overdrawn/credit accounts, uneven vs.
even Flow spending, on-track vs. shortfall Retirement, Cash flow, and Projections) to verify
identical drawn text, colours, and Flow row geometry while hidden. Documented percent-allowlist
exceptions are tightly scoped to:

1. User-typed setting rates (growth, inflation, interest, tax, withholding, bonus, raise, fixed
   asset-class splits, Pay 5-year raise cells, Invest rate column headers, `"4% rule"`).
2. Static validation bounds (`"Enter a share above 0% and below 100%."`, `"Enter a rate between
   −50% and 50%."`) and statutory tax-table references.
3. Pay's masked tax-credit sentence (`"deducted, •••••• credit"` — a tax credit amount, not a
   credit-card balance sign).
4. Non-financial update download progress (`"42% of 60 MB"`, `"Downloading update (42%)"`).
5. Widget gallery scenes (`widgets*`), which hold static component examples rather than book
   data.

## Known limits

- **Lists sorted by amount:** a list ordered by amount (such as By category, Payees, Holdings,
  or a bills table sorted by amount) keeps its sort order while privacy mode is on. The relative
  ranking remains visible by design; re-sorting or hiding rows would make the screen harder to
  navigate while sharing.
- **Notes may hold typed figures:** notes are kept visible (and the privacy banner says so), so
  any amount a person typed inside a note stays visible.
- **IME composition and mid-text editing in masked inputs:** pinned Rune only suppresses
  uncommitted `NSTextInputClient` preedit text on `.secure()` fields, which leak character
  count and discard undo. On non-secure masked inputs, an open IME composition may show
  uncommitted preedit text until committed, and moving the caret away from the end with arrow
  keys edits blindly with only the caret position as a cue.
- **Bills search:** privacy mode is display-only and does not alter search matching or CSV
  exports, so searching by an exact amount in Expenses › Bills still filters by the underlying
  bill amount.
- **Unlisted currency spellings in mis-mapped CSV text:** CSV Match columns and Review mask
  amount-like headers and values across all 30 supported Money currencies plus common shorthands
  (`US$`, `CA$`, `AU$`, `MX$`, `NZ$`, `HK$`, `C$`, `A$`, `S$`, `RMB`, `CR`, `DR`); an unlisted
  foreign currency or sign spelling in a headerless first row or a balance column manually mapped
  to Payee may remain visible.
- **Pay quick-fill with non-positive take-home:** while privacy mode is on, Pay quick-fill
  controls (`Schedule in Cash flow`, `Fill from Pay`) keep uniform labels, styling, and enabled
  state so they do not reveal take-home sign at rest. Activating one when Pay has no positive
  take-home clears the amount so it is entered manually rather than copying an invalid figure
  or keeping a previous hidden amount.
- **Structural empty and unchanged states:** structural UI cues that reflect whether a record
  exists or changed since the prior snapshot (such as `"Typed · unchanged"` in Update balances,
  `"–"` for months with no bills in Month by category, `"No streams to draw."` when every
  category nets to zero, a single `"Chart hidden"` panel when a book has no positive asset
  balances, Recurring's suggestion list omitting refund bills, and the CSV Post confirmation
  dialog / post-import banner summarizing counts of bills, refunds, and receipts about to be
  posted) remain as structural indicators rather than masked figures.
