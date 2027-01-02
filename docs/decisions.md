# The owner's decisions

What the owner decided, when, and what it replaced. Change none of it without asking.

- **Platform:** a Rune app shipped as a macOS `.dmg` (Apple silicon, macOS 13+).
  Developed and built on this Linux server. It was universal until the owner dropped Intel, before
  the first release (24 December 2026).
- **Data entry is by hand, plus CSV files the person chooses** (the owner's call, 29 December
  2026, revising "no CSV import"): CSV files are read on the Mac, with nothing posted until the
  person confirms; no bank connections. Each book's data lives in one
  local file, with a folder beside it for its receipts (1 January 2027, below); the Books folder
  is the list of books. **The one network access of a book is "Refresh
  prices"** (the owner's call, December 2026, reversing "no network access at all"): only
  when its button is pressed, and **only in a book whose Prices switch is on** (Settings ›
  This book; off until the owner turns it on, and turning it on is the agreement to both
  services: the owner's call after the first run on a Mac, replacing a consent dialog per
  service). It sends the ticker symbols of the book's holdings (and metals' futures
  symbols) to Yahoo Finance, and its coins' ids with the book's currency code to CoinGecko,
  and nothing else (`src/prices/`). Nothing runs in the background but the one update
  check per launch (below), and scenes, snaps and tests have no network source at all.
- **Expenses are logged bill by bill** (date, category, amount), not estimated from recurring amounts.
- **Projections are per account, with scenarios.** Each account has its own growth rate and monthly
  contribution or payment, and named scenarios are drawn side by side.
- **Income tax tables are bundled, and Pay uses them** (the owner's calls, December 2026):
  US federal brackets and standard deductions for tax years 2025, 2026 and 2027 (all four
  filing statuses) and the states' (fifty and DC; single and married-joint) for 2025 and
  2026, as data plus a pure model API (`src/model/tax_tables/`). **Pay works out federal and
  state income tax from them for a person who has a filing status (and a state)**, opt-in
  per person (`src/model/pay_tax.rs`); everyone else's taxes are typed lines as before.
  Retirement does not use them: it still takes typed rates and says Money has no tax tables
  there. The app fetches nothing for them:
  `scripts/tax-tables.py` (a developer tool, run on this host) downloads the sources and
  writes the two JSON files that are compiled in. **State tables for 2027 are not published
  yet** (the Tax Foundation's table comes out around February 2027): the bundle says "not
  published", never a carried-forward figure. To regenerate, see "Tax tables" in
  [data](data.md).
- Single user, no login. **A book may have a password** (the owner's call, December 2026,
  reversing "no encryption"): then its file is encrypted (Argon2id into AES-256-GCM, nothing
  public-key; `src/books/ENCRYPTION.md` is the specification). A book without one is a plain
  file, as before. **Each book has one currency, chosen from a fixed list of thirty** (the
  owner's call, December 2026, replacing a free-text symbol and a typed code): `USD $`,
  `EUR €`… by code, each with its everyday symbol, several sharing one (`$`, `¥`, `kr`);
  `model/currency.rs` is the list. A new book is `USD $`. There is no custom symbol and no
  migration (no books existed). Books are separate: no shared categories, no merged
  dashboard (one total line in the switcher, when the books share a currency **code**, is
  all).
- **A book has one of six icons, chosen like its colour** (the owner's call, December 2026):
  book (the default), house, briefcase, piggy bank, sprout, star; any icon with any colour.
  The six drawings are the ones the owner approved (`ui/icons.rs`, `BOOK` and `BOOK_*`). The
  icon is saved in the book (`settings.icon`) and, in a book with a password, **kept
  readable in the encrypted file beside the colour** (the owner's call too), so a locked
  book shows its own tile. There is no migration: a file or an envelope without an icon has
  the book.

- **After the first run on a Mac** (the owner's calls, December 2026; each is in the
  [spec](spec/) and the [behaviour notes](choices/behaviour.md)): the first-launch screen offers the optional password New
  book does; the **Touch ID offer is made once per book per Mac and never again**, Settings
  has the switch, and "Lock now" leaves Touch ID on; **importing asks nothing about the
  book** (its name from the file's name, numbered when taken, its colour and icon from
  inside the file) and is a flow of its own with one preview and one button, New book
  making empty books only; **Prices is a per-book switch**, the button showing only while
  it is on; Settings keeps its explanations behind an "i"; **Appearance** (Auto, Light,
  Dark) and **Text size** (five steps) are this Mac's settings; the app keeps a **log
  file** the owner can copy; **tags are chips**, searched or created as they are typed; an
  account may **start below zero**, and a debt in credit reads as a credit.
- **After the audit of 14 December 2026** (the owner's calls, 14 December 2026; each in the
  [spec](spec/)): **two people who both file married jointly are one return** in Pay (reversing
  "each person on their own pay" for that case: federal income tax on their combined taxable
  pay, the state's too when both name it, shared by taxable pay to the cent;
  `model::pay_joint`); **Retirement taxes money taxed on gains on its gain only** (reversing
  "the gains rate applies to the whole withdrawal": a cost basis from the holdings' costs and
  every contribution, `model::retire`); and **A regular investment takes a starting amount**
  (already invested at the start, growing for the whole term; format level 5).
- **Keep a book from being lost** (the owner's calls of December 2026, built
  from Astra's designs, windows 01–12): **one copy of the app per data folder**; every save
  **read back** before it replaces the book; the **format guard** (`VERSION` 2 and a format
  `LEVEL`; a book from a newer Money opens **read-only**, never written) with the books
  older builds set aside put back; and **backups**: a history on this Mac, always on, one
  copy a day for 30 days then one a month for a year, a deleted book's kept **60 days**
  after the delete, a renamed book's following it; an optional **extra folder, one for
  this Mac, that gets copies made after it was chosen of every book** (no earlier history
  is copied over); the app **talks to no service for backups**, it only writes files;
  **setting a password asks each time** about the readable copies left on this Mac
  (Remove or Keep; copies in the extra folder are named and left alone); **restoring is
  importing** (a new book, "Home 2", never a replacement). The log never holds passwords,
  keys, salts, amounts, account names, tickers, payees or notes.
- **Item 14, phase 2** (the owner's calls of December 2026, built from Astra's designs,
  windows 13–80): **Cash flow is a screen of its own**, fourth in the sidebar (⌘4; Projections
  ⌘5, Pay ⌘6, Retirement ⌘7); **Budgets and Recurring bills are Expenses views** behind a
  visible switch (no "…" menu); **Export CSV** sits beside the bill filters; **Add income can
  be filled from Pay** (the one exception to "Pay feeds nothing else": a button per person
  fills the draft's amount and source with Pay's take-home per payday; Pay is never counted
  as income by itself, and a saved receipt keeps no link to Pay); **a loan payment is an
  ordinary bill** with an optional "Pays debt" link, so nothing is typed twice (the savings
  rate counts the mortgage bill the owner logs). Income is only the receipts recorded.
  Budgets repeat until changed and never roll over. CSV is a readable extract; a Money file
  is still the complete copy (user-chosen CSV import was added on 29 December 2026, above).
- **Item 14, phase 3** (the same designs, windows 28–56 and 76): Net worth gains **Saved vs
  grew** (what went into each account between two snapshots, typed once or read from the
  bills that pay a debt, against what grew) and **Holdings** (every holding across the
  book, by holding or by kind) as tabs, and a holding an optional **cost basis**;
  Projections gains **Today's money** (a switch, this Mac's per book, with a rate that
  follows Retirement's unless the book sets its own) and a third view, **Goals** (when net
  worth first reaches an amount, and named fixed targets on asset accounts); CSV exports
  **snapshots** too; the Overview gets **one month section** (a reminder, a budget over, the
  month's cash flow or the loan it is missing, the nearest dated goal), only what applies.
  A logged payment is never typed again: a bill that pays a debt is what Saved vs grew
  counts for that debt. Pay still puts nothing on the Overview.
- **The Trash and Touch ID are called from the app's own process** (the first Mac run
  showed the `osascript` bridges failing: a delete that had happened was reported as
  failed, and a fingerprint was never asked for). `NSFileManager` through
  `objc2-foundation`'s safe binding, `LAContext` through `objc2-local-authentication`. The
  crate now **denies** `unsafe` (it used to forbid it) with **one exception, the macOS half
  of `src/books/touch_id.rs`**: LocalAuthentication's binding marks every call unsafe and
  no crate offers a safe way to ask whether Touch ID can be used. Keep it to that module.
  (A second was agreed on 1 January 2027 for HEIC photos: see Receipts on bills.)
- **After the second run on a Mac** (the owner's calls, 14 December 2026): **every field
  where an amount or a quantity is typed groups its thousands as it is typed**
  (`1234567.5` reads `1,234,567.5` without leaving the field; the commas are drawn over
  the text, never put in it, and a comma the person types turns them off:
  `model::grouping` has the rule, `ui::grouping` draws it); **switching is instant**: a
  screen, a page inside one, a view, a tab or any segmented control shows its new state
  completely in the next frame, with no fade, slide or easing (`src/instant.rs`; dialogs,
  menus and popovers keep their motion); and **Expenses' year stays put**: the year beside
  the title is the same control, in the same place, on Spending and on Budgets.
- **One view row for every screen with views** (the owner's call, December 2026, choosing
  arrangement B): the sidebar keeps its eight screens as they are, and every screen that has
  views (**Net worth**, **Expenses**, **Cash flow**, **Projections**) shows them as one tab
  group (`SegmentedControl::as_tabs`, `ui::view_row`) in the fixed row directly under the
  toolbar (`TopBar::fixed_row`), with any view-level scope control at the row's trailing edge
  (Projections' shared horizon stays in one place across Scenarios and Goals, its custom
  stepper wrapping below without moving the tabs). The row stays on detail pages (an account,
  a holding, a goal) with its source tab selected and an account's back link naming it
  (`‹ Accounts`, or `‹ Holdings` when opened from Holdings); screens without views (Overview,
  Pay, Retirement, Settings) get no row.
- **Back links and segmented controls** (28 December 2026). Use the larger blue Back link
  and chevron throughout, including Holdings and Goals. Use the smaller view-tab text and
  styling for all segmented choices, including Appearance and Compounding.
- **Recurring income schedules and Next 12 months** (the owner's calls, 21 December 2026,
  built from Astra's designs, windows 81–122): Cash flow gains **Schedules** and **Next 12
  months** in its fixed view row after By month and Income (replacing "Cash flow never looks
  past today" for those two views; **By month and Income still never look past today** and
  still count only the receipts recorded).
  1. **Scheduled payments record automatically** when an occurrence's date arrives (while the
     book is open and writable: on open, on calendar day roll, on regaining focus, or when
     saving a schedule starting today; never in the background, locked, or read-only newer
     books), producing an ordinary receipt with a lasting **"From schedule"** mark and a
     quiet inline review strip. Deleting such a receipt is permanent and the schedule never
     records that occurrence again. (Revises "income is only manually typed receipts": actual
     income in By month and Income is still only the receipts recorded, whether typed or
     recorded from a schedule.)
  2. **Daily** is one of the seven frequencies (every calendar day, including weekends),
     alongside Weekly, Every two weeks, Twice a month, Monthly, Quarterly and Yearly.
  3. **Next 12 months** covers the next 12 full calendar months; its default monthly spending
     average comes from the last 12 full calendar months that have bills (naming how many
     months that was). The rest of the current month is in neither.
  4. **The typed monthly spending figure** lasts until the book is closed, locked or
     switched, and is never saved.
  5. **Projections' arithmetic does not change.** Only one comparison line against the
     Expected scenario is shown under Next 12 months.
  6. **A new schedule starts today or later.** Nothing is back-filled.
  7. **Pay stays its own screen (⌘6)**, untouched except for the `Schedule in Cash flow`
     link under a person's payday frequency; Schedules links back via `Open Pay`. A schedule
     filled from Pay remembers which person and the Pay figure (take-home per payday and
     frequency) that was copied (`IncomeSchedule::pay_link`, format level 7): when Pay's
     current figure or frequency differs, Schedules shows a quiet notice on the row and in
     Edit schedule (which also has the `Fill from Pay` bar and an `Unlink` button), naming
     the new figure with one action to open Edit schedule ready to fill. Nothing ever changes
     a schedule's amount automatically, and receipts still keep no link to Pay.
  8. **The Overview does not change**, and there is no "how long would savings last" figure.
- **Net worth › Overview: liquid, investable and total net worth, and asset breakdown**
  (the owner's calls, December 2026, built from Astra's designs, windows 123–170; raises
  `LEVEL` from 7 to 8, `VERSION` stays 2):
  1. **Placement.** **Overview** is the first tab in Net worth's fixed view row (`Overview /
     Accounts / Snapshots / Saved vs grew / Holdings`) and is what Net worth opens on. The
     existing summary block and net-worth history chart stay above all five main tabs — except
     on **Saved vs grew › Breakdown** (issue #28), whose own waterfall layout omits them when
     at least two snapshots exist — and in a large window (`Layout::wide`) they stand beside
     the tab's contents instead (on Overview the chart sits over the rings, beside the figures).
  2. **Membership.** Each account starts from its category's default group (`Tier::Liquid`,
     `Investable`, `Total`) and any single account can be overridden.
  3. **Debts.** Credit cards come off all three figures; mortgages, loans and other
     liabilities come off total only. Any single debt can be changed, and the line under
     the figures states the current rule.
  4. **Breakdown.** Two rings (All assets, Liquid assets) and one shared table.
     `Commodities` is an asset class. A mixed asset account can carry a fixed percentage
     split (`share_bps` in `1..=9999`) into a second distinct class (`Account::breakdown`).
  5. **History.** Total keeps its history and two-snapshot comparison. Liquid and
     investable are for the latest snapshot only. Window 171 (three lines on the chart) was
     rejected and is not built.
  6. **Reach.** The sidebar's Overview screen, the book switcher, CSV export, Projections
     and Retirement stay as they are.

- **Blue slate, large windows, Esc, Go to** (the owner's calls, 21 December 2026):
  1. **Dark mode is a blue slate** ("version A"): page `#1d2635`, cards `#263244`, dialogs
     `#2d3b50`, ink `#f5f8ff`, muted `#b9c6d9`, link blue `#7abfff` (`ui::theme::kit`; the
     light palette is unchanged). No neutral greys in the dark theme.
  2. **Large windows use their room, small ones lay out exactly as before** (`ui::layout`):
     two independent columns in a window of 1850 points or more after text zoom
     (`Layout::wide`), a third where they have 1760 after sidebar and padding (`expansive`),
     and the work area stops at 2200, centred with the toolbar and tabs. **The owner's call,
     24 December 2026:** it began at 1280 points of page, which an 1800-point window
     has; it starts a bit above that window, whose sidebar doesn't change the layout. Below
     1850 nothing may differ from the original layouts, whose work area stops at 1378, centred
     in the same way (from 1280 points of page their columns also fit long names and amounts,
     `Layout::roomy`, as the large layout did there): every large-window change sits behind `Layout::wide()` or
     `Layout::size(..)`, which returns the normal size there.
  3. **Escape goes back**, one thing a press, on the screen it is pressed on (`src/back.rs`,
     which has the order): what narrows the list in front, narrowest first; then the drill
     that led there, as its own chip or back button ends it; then a page over a tab, as its
     back button does; otherwise nothing. Never the screen, tab, view, period, scope or
     horizon (a budget's bills and a month opened from Next 12 months do go back where they
     came from, as their own buttons do), and never anything typed. In a page's field, the search included, the first
     press leaves the field and the next clears the search.
  4. **⌘K, "Go to"**: a palette of the screens and their tabs only, no content, actions or
     commands (`src/goto.rs`). There is no "/" shortcut.
  5. **⇧⌘L is Lock Now.**
  6. **Buttons and links in the window don't end in "…"**; menus still do.

- **Credit card limits and utilization** (the owner's calls, 23 December 2026; raises `LEVEL`
  from 8 to 9; [spec](spec/net-worth.md)):
  1. **Placement:** a "Credit cards" band on Net worth's Overview for the total, and each card's
     own figures on its page ("draft A"). A per-card table and rings were the drafts not chosen.
  2. **The latest snapshot only.** A card whose newest balance is older has no utilization until
     it is recorded again.
  3. **A partial percentage is shown,** saying what it covers, rather than withheld until every
     card with a limit has a balance. The total limit still adds every limit.
  4. **Red above the limit, not at it,** for a card and for the total, decided from cents. There
     are no other thresholds or alerts.

- **The format level starts again at 1** (the owner's call, 23 December 2026: Money is still
  experimental, so books saved before this need not stay editable). `LEVEL` was 9 and `VERSION`
  stays 2. A book already saved at a higher level opens read-only, as a newer Money's would, and
  its file is left alone. Levels named in earlier entries, here and in [choices](choices/), are
  the old count.

- **Rune is pinned to `1e8b886a0770`** (the owner's call, 30 December 2026: the latest commit; it
  was `60692252b953`, and `8aed060e62bc` before the 23 December 2026 move when Rune replaced wgpu,
  winit, parley, taffy, AccessKit and rfd with crates of its own so nothing is patched any more).
  The `rune-runtime-paint` debug-assertion override is gone now that upstream fixed virtual-list
  slot ordering. What the moves needed is in [Rune](rune.md). The next bump is asked for again.

- **The version starts again at 0.1.0, and there are no build numbers** (the owner's call,
  23 December 2026). It was 0.2.0 with a count of commits beside it: "Version 0.2.0 (317)".
  The version alone names a build, in About, the log and the package names, so two builds of
  the same version read the same. `CFBundleVersion`, which macOS requires, repeats it
  ([build](build.md)).

- **Money updates itself** (the owner's calls, 23 December 2026; [spec](spec/updates.md)). This is
  the one exception to "the only network access is Refresh prices" and "nothing runs in the
  background":
  1. **Releases are on GitHub, at `hbswift/money`.** The project is private until the owner makes
     it public; until then a check gets a 404 and is a check that failed.
  2. **One check on every launch, none by itself after that.** The person's own checks are the
     sidebar button, Settings and Money › Check for Updates….
  3. **A check never downloads.** A download starts from a press, for the release that was shown.
  4. **An ordinary quit never installs.** Only "Restart and install" does.
  5. **The button beside Settings is always there** when the sidebar is, muted when there is
     nothing to do.
  6. **Signed with the owner's own key**, whatever Apple's signature says: an Ed25519 signature is
     required on every release and its sequence never goes down. The sequence comes from the
     version (`major × 1,000,000 + minor × 1,000 + patch`), not the commit count, so the git
     history can be rewritten.
  7. **Rune's own updater** (`rune-update`, at the pinned revision), not Sparkle. Its service
     downloads as soon as a check finds something, so Money calls its parts itself.
  8. **The notes are only the offered version's** (24 December 2026), not those of versions the
     person skipped.

- **Backward compatibility isn't promised before 1.0** (the owner's call, 24 December 2026), and
  the README says so. What the code does is unchanged: an older book opens and is brought up to
  date at its next save, and a newer Money's opens read-only or not at all ([data](data.md)).
- **Money is open source under the MIT License** (the owner's call, 24 December 2026).

- **The first release waits for Apple** (the owner's call, 24 December 2026): 0.1.0 is signed with a
  Developer ID and notarized before it is published, and so is every release after it ([build](build.md)). The owner
  joined Apple's program that day.

- **Balance review asks only for balances older than 30 days** (the owner's call, 1 January
  2027, issue #46, revising Balance dates' per-snapshot review trigger from issue #41): for
  active balances with a known date on the latest snapshot, only those whose `Balance as of`
  date is more than 30 days before today ask for review (details in
  [balance freshness](choices/balance-freshness.md)).

- **Review unusual purchases** (the owner's calls, 2 January 2027, issue #38; the rest is in
  [unusual purchases](choices/unusual-purchases.md)):
  1. **It runs only when asked**, from a button on Spending. No badge, count, alert or notification
     before that. The line after an import may offer it without having looked.
  2. **It checks Spending's period** and follows it, and edits made from it, while it is open.
  3. **It is a page over Spending** with a way back.
  4. **The book remembers only** the bills marked Looks right and the payees hidden, and both can be
     taken back. Results and reasons are never stored.
  5. **Possible duplicates are included.**
  6. **It never edits, blocks or deletes a bill**, and no words imply fraud or a mistake.

- **Receipts on bills** (the owner's calls, 1 January 2027, issue #59; the design is in
  [receipts](choices/receipts.md)):
  1. **A book can have a folder of its own for its receipts**, beside its file, revising "one file
     per book". The book keeps the list and the folder the files. A book with no receipts has no folder.
  2. **A missing folder or file never breaks the book**: it opens, saves and works, keeps its list,
     and shows the receipts again by itself if the files come back.
  3. **Money draws the files itself** and never opens another app. That is a **second exception to
     the `unsafe` rule**, for HEIC photos on a Mac: `src/receipts/heic.rs`, which calls ImageIO.
     Keep it to that module.
  4. **A password covers the files**: setting, changing and removing it, and no readable copy or
     preview of them is written to disk.
  5. **Everything that handles a book handles its files**: rename, delete, backups, restore, import
     and Export a copy. A removed receipt is kept while a backup on this Mac may list it.
  6. **25 MB a file**, PDF, PNG, JPEG and HEIC, kept exactly as added.
  7. **Previews are covered while amounts are hidden.**
  8. **Not built:** reading text from a receipt, matching receipts to bills automatically or in
     bulk, compressing photos.
