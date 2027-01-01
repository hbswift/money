# Behaviour decided while building

**Behaviour decided while building** (by the engineers, within the spec; change only on
purpose):

- Update balances and Add account: a blank amount leaves that account out of the snapshot (it
  isn't recorded as zero); negative balances are allowed in both (an overdrawn account, a
  card in credit: Add account used to refuse one; holdings' values stay non-negative).
  **A debt in credit** (a liability's balance below zero) is shown through
  `MoneyText::owed()` and `ui::owed_words`: `$120.00 credit` (in whole units a credit under
  half a unit is `$0`, not "$0 credit"), in the ink any amount has, on
  Net worth's table and its totals, the summary, the account's page ("Owed on …: $120
  credit"), the place subtotals, Overview and Projections; its *change* is still a signed
  figure coloured as a fall in what is owed (good). The arithmetic needed nothing: net
  worth is assets − liabilities with the credit counted as it is, the liabilities' bar
  gives a credit no share (`Data::composition`), a projection holds a debt that starts at
  or below zero where it is (`AccountStart::step`), and Retirement never counts a debt. Editing a
  snapshot and changing its date moves it to that date (replacing any snapshot there, with a
  warning before saving).
- Expenses: when the previous year is only partly tracked, year-over-year comparisons and
  averages start from the month tracking began, in both years, and say so.
- Add bill and Add account (the owner's call): the primary button or Enter saves and closes
  the dialog. "Add another" and Command-Enter are one action: save and keep the dialog open,
  with the date and category kept (the category, and the place, in Add account) and the rest
  cleared, a green line naming what was saved and counting the run, Cancel reading Done.
  Focus goes back to the field the dialog opens on (the category in Add bill, the name in Add
  account). The kept date and category are replaced by typing (the date field's parts and the
  list's type-ahead do that), a kept text field is selected when focus reaches it.
- Projections: a new scenario starts from the Expected defaults (`Scenario::preset =
  Expected`); a duplicate keeps its original's; names are at most 40 characters. An archived
  account that still has a balance in the latest snapshot is held flat (0%, nothing monthly)
  so a projection's "Now" equals Net worth's figure; recording it at zero drops it.
- The app: closing the window quits (after saving); menu commands wait while a dialog is
  open; view choices (window, screen, sidebar, open book, projection horizon and scenario) are
  remembered outside the data files.
- Retirement: ages are kept as a birth year, so they follow the calendar. With two people the
  household is retired once both have reached their age, and "earlier" moves the typed ages
  by the same number of years, each person stopping at their age now (a partner at or past
  theirs retires now while the other's is still ahead: see "Decided in review round 2 of the
  audit fixes" in [audit fixes](audit-fixes.md)); the money must last until the
  younger reaches the end age (that year not included). A retired year's spending comes out
  at the start of the year and the rest then grows. The gains rate is taken on the gain only
  (`model::retire`, Cost basis; said on the page with how much has a known cost). Income beyond
  a year's spending isn't saved. The inputs preview changes live. The owner hasn't
  confirmed the year-by-year test against the 4% rule; both are shown. A plan
  with no retired year (retiring at or past the end age) tests nothing and doesn't "work":
  the page says "Nothing to test" and shows no "left at" figure. An archived account that
  still has a balance is in the tick-list (marked archived), because the plan starts from it
  as Projections does. An overdrawn account counts as nothing, in the plan and in the
  tick-list's total (`Data::retirement_counted`). One person already past the age typed
  retires now: the card says "retiring now (at 70)", that the age typed has passed, and
  counts any later age from now (the view's wording; the engine and the couple's lines are
  unchanged). Removing the partner removes their income lines too.
- Pay: a fixed line is an amount per payday (as a payslip prints it), times the paydays in a
  year; a percentage is of gross pay for before-tax and after-tax lines and of taxable pay
  (gross less before-tax lines) for taxes; rounding is to the cent, half away from zero. The
  coming years start from today's salary for the whole of this year (no proration of a
  mid-year change), and a raise applies at the start of each following year. A year's
  take-home includes bonuses after withholding; a payday's share doesn't. Lines, bonuses and
  past salaries are removed without a confirmation (they are quick to re-enter); a person is
  deleted only after one, with Cancel the default. Changing the usual raise carries to years
  that had none of their own. Deductions are written with a minus in the muted ink, not the
  loss colour. Taxable pay is never below zero (before-tax lines larger than a what-if
  salary leave nothing to tax).
- Pay's income tax from the tables (the owner's calls, December 2026: opt-in per person by
  filing status and state; each person on their own pay, except two people both filing
  jointly, who are one return since 14 December 2026; the standard deduction only; the
  three non-joint statuses on a state's single schedule; typed lines never altered; bonuses
  keep their own withholding; the tax year is `app.today`'s for the page and what-if and each
  coming year's own, falling back to the latest bundled federal year or the latest published
  state year, or the earliest for a year before the bundle, and saying so; brackets are
  never invented). The engineer's choices beyond those: the fields are `Person::filing`
  (saved as `single`, `married_joint`, `married_separate`, `head_of_household`) and
  `Person::state` (a postal code), both left out of the file when unset and both read
  leniently (anything unknown is "not set"; a code no state has is kept in the file and only
  replaced when a state is chosen). A state set without a filing status is allowed and
  works nothing out: the form says so as soon as it is chosen and the page says so under
  the payslip. The form's lists are "Not set" plus the four statuses and "No state" plus
  the states by name. The worked-out rows come first among the taxes, after a "Taxable
  pay" row that now also shows when there are no before-tax lines. The payslip's columns
  are Pay item, Each payday and Annual: a worked-out row's muted note beside its name is
  the table's year ("2026 table", or "2026 table · joint, 59.6%"), and what the table took
  off is the row's tooltip (`Federal income tax · $5,820 deducted, $512 credit`,
  `Worked::allowances`: the table's amounts, even when they exceed the pay or the tax; on a
  joint return "… on the joint return, a 59.6% share of …"). A state's credit is its standard deduction
  and personal exemption added up where each is a credit. Notes under the payslip are
  short lines, shown only when they apply: what was worked out, and that a line typed by
  hand for the same tax still counts and should be removed, joint filing on one pay (only
  where the couple isn't one return; a couple's note says it is one return and the share), a head
  of household or separate filer on a state's single schedule, no tax on wages, a table from another year, the state's own caveats verbatim
  (not the year-wide one: the closing statement says "as of 1 January" with the table's
  date), and that the tables are in US dollars when the book's currency is another. A typed
  line that looks like a federal or state tax isn't detected or flagged (a name is a
  guess; "State disability" is a real typed tax). What if shows each worked-out tax beside
  today's. The demo couple (`demo_more::paid()`) files jointly in Oregon with no typed
  federal or state line, so they are one return (Alex 59.6% of it: `model::pay_joint`'s
  worked example; Alex's take-home per payday is $2,686.67, Sam's $3,974.94); `paid_typed()` is the couple as before, used by `pay-typed` and
  the tests of the page without tables. `Person::breakdown` takes the tax year.
- A regular investment: a year counts 52 weekly or 26 two-weekly deposits; rates are limited
  like the scenarios' (−50% to 50%), years to 1–60; with neither a starting amount nor an
  amount the view shows an example rather than zeros, and a starting amount alone is a real
  answer ("paid in · to start"); the first deposit is today (beginning) or one period on (end); fields preview live,
  like assumptions and retirement inputs. Enter, blur, navigation, switching, locking
  and quitting commit complete valid edits. Escape or invalid text restores the value
  held before editing. Which of the two views shows isn't remembered between
  launches; the calculator works in a book with no accounts.
- Tags: compared ignoring case and inner/outer space, saved in the spelling first used, at
  most 40 characters, never containing a comma. The Tags control and the bill list's Tags
  column appear with the book's first tag. **The chip field** (`expenses/tag_input.rs`,
  `Data::search_tags`): matches are the book's tags that start with what is typed, then
  those that contain it, each group most used first, six at most, never one the bill has;
  `Create "…"` is offered only when no tag in the book is what was typed. Tab or a comma
  with text that is already a chip on the bill just clears it. A comma in pasted text ends
  a tag too (everything before the last comma becomes chips, as typed). Text not yet a
  chip is saved as it stands, never as its best match. A tag too long is refused under the
  field, on Tab as on saving. The list shows only while the field has the focus; the
  chips' "x" buttons are skipped by Tab. Backspace removes the last tag. Tab from
  empty Tags reaches Note, then Attach file, any receipts and the buttons with Keyboard
  navigation enabled. In the bill list a
  chip gives way to its neighbours down to a readable width and what doesn't fit the column
  is cut at its edge; in a narrow window the Tags column gives way so Amount stays in view. Under a tag filter the screen's figures are
  computed from `Data::tagged(&filter)` (the bills the filter lets through), so "since
  tracking began" and the monthly average count from the first bill carrying the tags.
  "Add another" clears the tags with everything else but the date and category (the owner's
  rule in item 8; the mockup kept them). The filter isn't remembered between launches.
- The Prices switch (the owner's call, replacing the consent dialog): `Data::prices_on()` is
  read from the two fields books have always had (`settings.price_consent` and the services
  it names in `price_services`), with no new field and no migration. On writes both
  services; off clears both. **A file from before the switch is on only if it had agreed to
  every service**: one that agreed to Yahoo Finance alone (it held no coins then), or
  carries only the older bare flag, reads as off, so nothing is ever sent to a service the
  book hadn't agreed to, and its owner turns the switch on once. The demo data is off; a
  scene or test that wants the button calls `allow_prices_in("USD")`. The only dialog left
  is the currency question (`prices/currency`), for a file that names none.
- Refresh prices: an account's balance moves by the change in its repriced holdings
  (`balance + Σ(new − old)`), which for an account that isn't over-allocated is "repriced
  holdings plus the unallocated part". In Update balances a line left at the amount the form
  offered is recorded as `Kept`, not `Typed`, so a refresh later that day may still reprice
  that account; a line whose field was touched counts as typed by hand, even at the amount
  offered (`1,000` typed over `1000.00`, or the same digits typed again: the field's own
  `is_pristine`). A snapshot edited onto another date keeps how its untouched balances were
  recorded. Undo is offered while the
  banner is up (it isn't kept in the file). Requests go one symbol at a time; after a refusal
  (HTTP 429) or two requests without an answer the rest aren't tried. The quote's time is
  shown as the newest among what was priced, and per account on its page. A quote's currency
  must be exactly the book's code (Yahoo's `GBp` is pence, not `GBP`). A balance recorded by
  hand over one a refresh wrote counts as typed. Holdings of archived accounts and of debts
  aren't repriced (`Account::holds_priced`), and a refresh that priced only accounts with no
  balance yet records no snapshot, in any book. Changing
  the currency in Settings changes code and symbol together (a refresh under way still
  applies in the currency it was started with); a refresh asks for the currency only when
  the book names none of the thirty (`Data::has_currency_code`), and stores the one chosen
  (code and symbol) when "Refresh prices" is pressed in that dialog.
- Currencies: the list's rows are `CODE symbol` with no names. The symbol goes in front of
  every amount as before (`kr1,234.56`, `CHF1,234.56`); formatting and parsing are
  unchanged. Books are added up in the switcher only when every book has the same stored
  code (a file that names none is in no currency). The list opens on the book's currency
  (`on_toggle_tx` scrolls it there, from when the kit left a long list at its top). Every symbol
  is in Rune's bundled Inter and IBM Plex Mono, which are the fonts the app draws with on macOS
  too. CoinGecko prices in 29 of the 30: not COP (its coins come back "unreadable" in a COP
  book).
- Crypto and metals: coins come only from the bundled list (30 of them; there is no free
  entry of an id); all coins are asked for in one request, in the book's currency, so they
  succeed or fail together; a metal's quantity is its weight as typed (grams are converted at
  31.1034768 to the troy ounce when priced); no growth is assumed for a Crypto account in
  Projections' presets (0%); a Crypto account is "taxed on gains" for Retirement until said
  otherwise. In the category list "cr" now reaches Crypto before Credit card.
- Yahoo's two hosts: `query1` is asked first; when it answers 429 the same request goes to
  `query2` (the same service) and the rest of that refresh stays there; if that refuses too
  the refresh reports "refused for now". An unknown ticker is Yahoo's HTTP 404, read from the
  error's body. Settings' "i" beside the Prices switch names both hosts.
- Holdings: an account row opens its page rather than "Edit account" (which is a button on
  the page; rows in the list shown before the first snapshot still open the dialog). Debts
  have a page without holdings. A ticker holding may carry an optional name; with no value
  typed it is worth nothing until one is. Shares are fixed-point with eight decimals
  (`Quantity`, saved as a string; at most ten billion can be typed, and a larger number in
  a file is an error, never a wrapped value; a comma is only a thousands separator in its
  place, so `0,05` and `0,005` are refused with "use a point for decimals", not read as 5;
  a first group starting with 0 is never grouping, for amounts too). The Price column shows
  the fetched price while the value is still what it gave and the quote is in the book's
  currency (a small holding's cent-rounded value divided back would misstate it), and a
  price under a unit is written to four figures, up to eight decimals (`$0.0149`,
  `$0.00001234`), not rounded to the cent (`Holding::price_words`, also in the holding dialog). There is no per-holding "since" column: holdings aren't in
  snapshots (the mockup drew one). Holdings in an account with no balance
  recorded yet say that, rather than "more than the balance of $0.00". Removing a holding asks first. Deleting
  an account that has no history deletes its holdings; archiving keeps them.
- Encrypted books (more choices are in [ENCRYPTION.md](../../src/books/ENCRYPTION.md)):
  the key is derived once per unlock and kept in memory (`vault::Keys`) on the store's
  thread, which is the only code that reads or writes book files; the app never holds a key
  or, after sending it, a password. Changing or removing a password asks for the current
  one. The store refuses to write a readable file over an encrypted one it has no key for.
  When the set time runs out, and after "Lock now", the Touch ID item stays (a fingerprint
  opens the book). A password change that fails (a wrong current password, a file that
  can't be rewritten) leaves the unlock window and Touch ID as they were. Deleting a book
  forgets its Keychain items, locked or not; when the last book goes, the first-launch
  screen is a new install's: nothing of the book's lock, lock screen, dialogs, drafts,
  screens' state or note is left (`App::leave_book`, `App::show_first_launch`). Whether
  Touch ID was offered for a book is remembered in this Mac's preferences by the book's
  salt, written when the offer is *shown* (so a crash can't bring it back), and carried to
  the new salt when the password is changed.
- Touch ID after the first Mac run: "Lock now" forgets the unlock window only (`Job::Lock`
  has no "keep Touch ID" flag any more); Touch ID is turned off only by its switch, by
  removing the password, or with the book. Turning it on asks for a fingerprint before the
  key is kept (`Vault::enable_touch_id`: it proves the sensor works here), reads the item
  back, and answers with words for the screen when it can't (`Reply::TouchIdSet`, shown in
  the notice); the switch waits meanwhile (`Busy::TouchId`). On a Mac without Touch ID
  there is no offer, and Settings says "Touch ID isn't available on this Mac." The wait for
  a fingerprint is on the store's thread with every save queued behind it, so quitting takes
  the sheet down (`touch_id::stop_waiting`, from `App::flush`) and the saves are written.
  **The fingerprint asked for at launch** is the lock screen's own button pressed for the
  owner (`Locked::at_launch`, set in `App::start_with`, used once when the store says a
  fingerprint opens the book: `handle_reply`): no fingerprint given leaves the lock screen
  with its note and the password field, and nothing asks again by itself. Only the screen
  the app started on: not "Lock now", not the time running out, not switching to a locked
  book.
  **A Keychain that won't delete is said, not just logged:** Touch ID that couldn't be
  turned off stays shown as on with a notice, and "Lock now" whose unlock-window key the
  Keychain kept locks the book here and says what failed (`Reply::KeyKept`). The Mac's
  preferences block that window on relaunch, as they do if quitting with a recovery
  copy while Lock now is still queued. Only a new password or fingerprint unlock can
  re-enable the window. When this Mac's id can't be read
  (`ioreg`), a Keychain item is not used and not deleted. The book is then shown locked, and
  **every lock screen shown blocks the window the same way** (`Vault::block_window`), so the
  item that was kept can't open the book at the next launch. The switch shows while Touch ID is
  on even when no fingerprint can be asked for (turning it off needs none), and using the
  switch, or having Touch ID on at all, settles the offer for that book. Between password
  removal and setup, the name tracks just the offer. It follows renames made in Money
  and clears on deletion or reuse. A plain file renamed in Finder may get another offer.
- The first-launch screen: the optional password is New book's own field
  (`new_book::optional_password`), without its help line so the screen fits the smallest
  window; with a password being typed it is taller than that window and scrolls.
- Importing: the name shown in the preview is worked out again when the file has been read
  and when Import is pressed; the store numbers on if a book took it in between. A file's
  name is kept as it is (`Parents-backup.json` is the book "Parents-backup"; nothing is
  stripped or tidied) unless it can't be a book's name. "Choose another" in the preview
  asks for a file again. With no folder to save in (a scene), the preview says so.
- Backups (the engineer's choices within the owner's calls and the design): the history lives beside
  Books in `Backups/`, a folder per book named for it (renamed with it) and a folder per
  copy named for its local time, the file keeping the book's name so a restore numbers on
  from it. Copies are copied, not hard-linked (a file edited in place in Finder would take
  its backups with it). "No change" is judged on the plain JSON (an encrypted book's old
  file decrypted with the key held); a change of password always keeps. The extra folder
  and its record live in the history's catalog, on the store's thread (this Mac's, like
  the view choices, but written only by the thread that writes files). Whether a folder
  is there is looked at whenever the history is read, not only when a copy is tried. Its
  name on screen is a removable disk's (`/Volumes/Archive/…` is "Archive"), else the
  folder's own. The readable-copies question is asked after every password set or change
  that leaves readable copies, over the book it concerns (not over another opened
  meanwhile); a removal that partly fails keeps the dialog with "{n} readable backups
  couldn’t be removed." and Try again; "Removed {n} readable backups." is said on This
  book's Backups line. The extra folders named there are every one ever chosen on this
  Mac; with none, the note is left out. The history's table is drawn row by row (it holds
  42 copies at most: 30 daily and 12 monthly) and scrolls under its header past eight rows
  in the default window (six under a warning; four and two in the smallest), more in a
  taller one. Restore from the first-launch list hides the list while its preview is up
  and brings it back on Cancel. A restore that had to number on further than its preview
  said is announced in the notice ("Imported as Home 3."). A copy that changed between
  its preview and Import (its size or time) is read again and must be imported again; one
  that went says so and Import is off.
- The format guard (the engineer's choices): a newer book's toolbar actions are left out
  and the menu's Add Bill, Add Account and Update Balances only switch screen; buttons on
  the pages stay, and what they would change goes nowhere (`App::edit` changes a copy).
  The read-only line sits under the toolbar like the notice, which can sit above it. A
  book an older Money set aside whose name is taken is said at every start until it is
  dealt with.
- Appearance and text size: both are applied by the shell on every frame (`theme::kit(
  appearance.dark(system))`, `cx.zoom(text_size.zoom())`), so scenes, the lock screen and
  first launch follow without anything of their own. The text size is a UI zoom, not
  larger type in the same layout: nothing overflows that didn't before, and the smallest
  window grows with it (1075×700 at the largest) so a screen never has fewer points than
  860×560. Below the default the smallest window stays 860×560. While the slider's knob is
  dragged only the knob moves; the size is applied on release (at once from the keyboard).
- Settings' explanations: the Password, Prices, Books-folder and time-to-lock paragraphs
  are each behind an "i"; the currency line keeps its one-line example; the file's path,
  size and date stay.
- Book icons: the glyphs use `icons.rs`'s `line_icon!` stroke (1.4 in a 16-point box, the
  piggy bank's eye 1.75), so the book glyph is unchanged and the six match (the drawings
  were approved at 1.2 and 1.5: the same proportions). In the chooser the chosen icon is the
  tile itself with a ring; the others are the icon in the book's colour on a 14% tint of
  it. A new book always starts with the book (nothing like the colour's "first unused" is
  suggested). An imported book keeps the colour and the icon of the file it came from (the
  owner's call after the first Mac run, reversing "the ones chosen in the dialog"); an
  encrypted file's are read from its envelope before its password is given, and shown on
  the preview's tile. A book whose file can't be read is listed with the book icon (and slate).
  In an envelope the icon is named in the authenticated header before the KDF
  (`…:1|icon=<id>|argon2id|…`), so a file with an icon and one without can never share a
  header; an icon containing `|` is damage. The delete dialog draws the open book's tile
  from memory, the others' from the folder's listing.
- Places: groups come in the order each place first appears among the accounts (the order
  accounts were added), not by size, so the table, Update balances and Projections agree and
  nothing jumps when a balance changes; names are compared ignoring case and outer space and
  keep their first spelling; at most 40 characters. Fold state is not remembered between
  launches. Overview's by-place lines show only the change (no balance column), assets and
  debts at one place on separate lines, the debt one marked "owed".
- Open Book (December 2026): the page header became the window toolbar; Net worth's Accounts
  and Compare are one table (the two snapshots picked in its heading, the chart marking them)
  with Snapshots, Saved vs grew and Holdings the other tabs (phase 3), and the headline follows the later picked snapshot (two
  snapshots picked the other way round are still read earlier to later: `table::picked`); an
  archived account recorded in either compared snapshot stays in the table (marked archived)
  so totals add up, and "Show archived accounts" adds the rest. Expenses' bill list and the
  month-by-category grid are tabs under the charts. Projections' milestones always show assets
  and liabilities (compact amounts) and sit beside the assumptions only while their year
  columns fit (`milestones::fits`; from about 20 years they take the full width below); the
  scenario actions are in a "…" menu. Overview's biggest changes leave out an account that
  was left blank in the latest snapshot (not recorded isn't zero). A month's spending bar is as
  tall as its total, refunds included.
- Spending Flow and the Month period submenu: **Bars / Flow** and the chosen period are
  session-only (`expenses::Ui`), never written to the book or `view_prefs`. Icons and colours
  match category names ignoring case and outer spaces against the defaults plus Utilities
  (reusing `ui::badges::category_icon`), falling back to the general Expenses icon and a series
  colour so colour alone never tells categories apart. **Month** in Spending's period menu is a
  scrollable submenu of months with bills plus the current month, newest first, represented as
  `Choice::Dates` of a whole calendar month (`model::periods::whole_month`) so labels, titles
  and the rest of Spending follow automatically; the menu tick sits on **Month** only when the
  chosen month is in the Month list, and otherwise on **Choose dates…** (picking a Month keeps
  normal period motion like every other period, unless it also closes a drill or Flow's
  overflow list). Ribbons share one points-per-cent scale on both ends (never inflating tiny
  streams), with at most 8 rows under 682 pt, 9 at default width and 12 in roomy windows; the
  overflow label shortens from "N more categories" to "N more" when the full phrase would
  truncate. "More categories" is offered to Escape only while it is actually on screen
  (`App::flow_overflow_shown`), while instant switching tracks the person's own choice
  (`flow.on && flow.overflow`) so editing a bill, category or tag is never treated as a
  switch; it stays open across bill/category edits while overflow rows remain.
