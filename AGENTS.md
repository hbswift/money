# Money

A personal-finance desktop app for one person on their Mac: track net worth, log bills to see annual
utility and overall expenses, compare net-worth snapshots, and project net worth forward. Each set
of finances is a **book** ("Home", "Nora", "Theo"): one file, one name, one colour, one icon, kept completely
apart from the others (the "Open Book" design, built in December 2026). Built with
[Rune](https://github.com/anomalyco/rune), a native GPU-rendered Rust UI framework, pinned to `dev`
revision `8aed060e62bc`.

## Decisions already made (by the owner)

- **Platform:** a Rune app shipped as a macOS `.dmg` (universal, macOS 13+). Developed and built on
  this Linux server.
- **Data entry is manual.** No bank connections, no CSV import. Each book's data lives in one
  local file; the Books folder is the list of books. **The one network access is "Refresh
  prices"** (the owner's call, December 2026, reversing "no network access at all"): only
  when its button is pressed, and **only in a book whose Prices switch is on** (Settings ›
  This book; off until the owner turns it on, and turning it on is the agreement to both
  services: the owner's call after the first run on a Mac, replacing a consent dialog per
  service). It sends the ticker symbols of the book's holdings (and metals' futures
  symbols) to Yahoo Finance, and its coins' ids with the book's currency code to CoinGecko,
  and nothing else (`src/prices/`). Nothing runs in the background, and scenes, snaps and
  tests have no network source at all.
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
  published", never a carried-forward figure. To regenerate, see "Tax tables" under Data
  rules.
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

- **After the first run on a Mac** (the owner's calls, December 2026; each is in the spec
  and the behaviour notes below): the first-launch screen offers the optional password New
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
  spec below): **two people who both file married jointly are one return** in Pay (reversing
  "each person on their own pay" for that case: federal income tax on their combined taxable
  pay, the state's too when both name it, shared by taxable pay to the cent;
  `model::pay_joint`); **Retirement taxes money taxed on gains on its gain only** (reversing
  "the gains rate applies to the whole withdrawal": a cost basis from the holdings' costs and
  every contribution, `model::retire`); and **A regular investment takes a starting amount**
  (already invested at the start, growing for the whole term; format level 5).
- **Keep a book from being lost** (TODO item 13, the owner's calls of December 2026, built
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
  is still the complete copy, and there is no CSV import.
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
     existing summary block and net-worth history chart stay above all five main tabs; in a
     large window (`Layout::wide`) they stand beside the tab's contents instead (on Overview
     the chart sits over the rings, beside the figures).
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
     by the page's width after text zoom, sidebar and padding, two independent columns from
     1280 points (`Layout::wide`), a third from 1760 (`expansive`), and the work area stops
     at 2200, centred with the toolbar and tabs. Below 1280 nothing may differ from the
     original layouts: every large-window change sits behind `Layout::wide()` or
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

## Build environment

This host has **no Rust toolchain and no display**. Run everything through `./dev`, which executes a
command in a Docker container (Rust 1.99.1 with clippy, the `rune` CLI, software Vulkan):

```sh
./dev cargo test                    # unit and headless UI tests
./dev cargo clippy --all-targets    # lints (must be clean)
./dev rune check --pins-only        # Rune pin consistency (run after touching Cargo.toml)
./dev cargo run -- --list-scenes    # every scene name
./dev cargo run -- --snap /abs/path/out.png --scene <scene> --settle --scale 2 [--theme dark] [--size 1180x760]
./dev cargo run -- --tree /abs/path/tree.json --scene <scene> --settle
scripts/snaps.sh [prefix]           # every scene (or those starting with prefix), light + dark, into target/snaps/
./dev cargo test --profile perf -- --ignored --nocapture --test-threads 1 perf_   # timings (src/perf_tests.rs)
python3 -I packaging/icon/make_icon.py /abs/out   # the app icon: PNGs at every size + Money.icns
python3 -I scripts/tax-tables.py [--offline|--check]   # regenerate src/model/tax_tables/*.json (network; not in ./dev)
MONEY_TEXT_SIZE=largest scripts/snaps.sh [prefix]       # any scene at another text size (smallest, small, large, largest)
./dev bash -c 'MACOSX_DEPLOYMENT_TARGET=13.0 cargo zigbuild --target aarch64-apple-darwin'   # compile and link the mac-only code
```

- The first build in a fresh target directory compiles Rune: about 2 minutes alone, about 6 when
  four run at once. After that, seconds.
- **You cannot open a window here.** Check your UI by rendering a PNG with `--snap` and looking at
  it with your image-reading tool, by dumping the element tree with `--tree`, and by headless tests
  that drive clicks and keys (see "Headless UI tests" below). Do not claim a screen works without
  having looked at a render of it, in both themes (`--theme light|dark`) and at the minimum window
  size (`--size 860x560`) as well as the default, and in a large one (`--size 2316x1417`) where
  the layout changes there (`ui::layout`).
- `scripts/snaps.sh` passes `--chrome`, which draws the macOS traffic lights (outlined in cyan) so
  you can see that nothing sits under them. `SIZE=860x560 scripts/snaps.sh networth` checks the
  minimum size; `SNAPS=/abs/dir` writes elsewhere.
- Write snapshots outside the repo or under `target/` so they are never committed.
- `packaging/build-mac.sh` cross-builds the macOS dmg. It is slow; leave it to the orchestrator
  unless your task says otherwise. `package-mac.sh` makes the icon with `packaging/icon/
  make_icon.py` (standard library only) from the owner's artwork, `packaging/icon/Money.png`
  ("Fold", December 2026: a white folded-ribbon "M" on the app's blue gradient `#3292FF` to
  `#045BE4`, 1254×1254 RGBA with a 1200×1200 opaque rounded square inside; `assets/Money-128.png`
  is its generated `icon_128.png` for the first-launch screen): the script puts its rounded
  square on Apple's icon grid and resamples it to every size, into `Contents/Resources/Money.icns`,
  and the package sets `CFBundleIconFile`. To change the icon, replace `Money.png` (and update
  `assets/Money-128.png` from `icon_128.png`). **The script
  cuts the icon's outline itself**: Apple's continuous-corner shape (824 of 1024, radius
  185.4), every pixel inside opaque, the artwork 6% larger than the shape so any edge rim or
  corner difference falls outside the cut. macOS 26 shrinks an `.icns` icon that isn't an
  opaque shape on that grid onto a light plate in the Dock (which is what the first Mac run
  showed with the earlier artwork). Whether the plate is gone has to be seen on a Mac; the
  script stops if the artwork doesn't cover the shape.
  **The 16 and 32 pixel icons are `ic04` and `ic05` in ARGB, never PNG**: macOS draws a PNG
  in the small 1x entries (`icp4`, `icp5`) as coloured noise when the file is an app's icon,
  which is what the first Mac build's badge on the Touch ID sheet was. Unseen on a Mac since.
- **The build number** is compiled in: `build.rs` sets `MONEY_BUILD` (the `MONEY_BUILD`
  variable when it is a number, else `git rev-list --count HEAD`, else `0`, quietly; git
  works inside `./dev`), and About Money passes it with the version to Rune's `AboutPanel`
  (`menu::about_version`), so the panel reads "Version 0.2.0 (99)" with or without a
  bundle. `package-mac.sh` chooses the number by the same rule (one to nine digits, else
  the commit count, else `0`), exports it before compiling and writes it to
  `Info.plist`'s `CFBundleVersion`; `./dev` passes `MONEY_BUILD` through. A commit reruns
  the build script (it watches `.git/logs/HEAD`). The panel itself has not been seen on a Mac.
- **Performance numbers** come from `--profile perf` (release codegen, no incremental), as
  Rune's own docs say. `src/perf_tests.rs` builds ten years of a heavy user's data (20
  accounts, 120 snapshots, 4,800 bills) and times one headless frame after each common input.
  Measured after the Open Book redesign: every interaction 1.7–4.7 ms median (a keystroke in
  Add bill 2.3 ms; 3.6 ms with 19,200 bills; changing the Expenses year 4 ms; switching screens
  4.7 ms median, 15 ms worst). Measured again after item 14's phase 3 (2026-12-13, the
  same data): 2.2–6.6 ms median (a keystroke in Add bill 3.4 ms; 4.6 ms with 19,200 bills;
  changing the Expenses year 5.2 ms; a keystroke in a 40-year rate 6.6 ms; switching screens
  5.4 ms median, 19 ms worst). After review round 1 (2026-12-13): the same, within noise
  (switching screens 5.4 ms median, 18 ms worst; a keystroke in a 40-year rate 6.9 ms), and Cash
  flow's Income with 600 receipts 12.9 ms a frame, a keystroke in Add income over it 2.0 ms.
  After review round 2 (2026-12-13): within noise (switching screens 5.3 ms median, 18 ms
  worst; a keystroke in a 40-year rate 6.6 ms; Cash flow's Income 13.1 ms, a keystroke in Add
  income over it 2.9 ms). After review round 3 (2026-12-13): within noise (switching screens
  5.1 ms median, 17 ms worst; a keystroke in a 40-year rate 6.8 ms; Cash flow's Income 13.0
  ms, a keystroke in Add income over it 2.7 ms). After grouping as typed and instant
  switching (2026-12-14): a keystroke in Add bill 3.8 ms (4.5 ms with 19,200 bills), in
  Update balances 3.7 ms, in a 40-year rate 7.6 ms; switching screens 5.7 ms median, 19 ms
  worst; Cash flow's Income 15.1 ms, a keystroke in Add income over it 3.1 ms (a little above
  round 3's, one run on a busy host). After drawn grouping and every switch
  landing itself (2026-12-14): a keystroke in Add bill 3.5 ms (4.8 ms with 19,200 bills), in
  Update balances 3.4 ms, in a 40-year rate 6.6 ms; switching screens 5.4 ms median, 18 ms
  worst; Cash flow's Income 12.5 ms, a keystroke in Add income over it 2.6 ms. After recurring
  income schedules and Next 12 months (2026-12-21, ten years of data plus daily, biweekly and
  monthly schedules): Cash flow's Income 12.7 ms median (keystroke in Add income 2.0 ms),
  switching Schedules / Next 12 months 3.0 ms median (7.3 ms worst), keystroke in Monthly
  spending over 4,800 bills 2.1 ms median (3.3 ms worst). After Net worth › Overview
  (2026-12-21, ten years of data): switching screens 5.4 ms median (18.5 ms worst), Net
  worth: switch Overview / Accounts / Snapshots 3.1 ms median (9.9 ms worst), drill
  Liquid / Review / Overview 2.3 ms median (4.5 ms worst), Update balances keystroke 2.9 ms
  median (3.5 ms worst), hover history chart 2.2 ms median (2.5 ms worst).
  After the large-window layouts, Escape and Go to (2026-12-21): within noise (switching
  screens 5.4 ms median, 17 ms worst; a keystroke in Add bill 3.5 ms, in Update balances 2.9
  ms, in a 40-year rate 6.9 ms; Cash flow's Income 12.7 ms).
  Headless numbers leave out GPU upload and presentation. Nothing is
  cached; if a screen gets slow, cache derived data with `rune::Selector` (Rune README,
  "Derived data and reactive regions") rather than per frame.
- Never read or write the real data folder in tests or snaps. Headless runs (`--snap`, `--tree`,
  tests) never load or save it: `main` checks `rune::is_headless()`, and scene/test `App`s have no
  store. Tests that need real files use `testutil::TempDir` with `testutil::store(dir)` (deleted
  books go to `dir/Trash`, never the real Trash) or `testutil::start(dir, last)` (as `main`
  starts), `testutil::saved(dir, name)` to read a book back, and `testutil::settle(rt)` to wait
  for the store's thread.

## Working in parallel

The screens were first built by several engineers at once in this one checkout, each compiling
only their own screen behind a temporary Cargo feature. Those features are gone: the crate now
builds as one piece and `./dev cargo test` is the only test command. If parallel work in a single
checkout is needed again, give each engineer their own target directory
(`CARGO_TARGET_DIR=target/<name> ./dev cargo …`; `dev` passes it through) so builds don't contend,
and keep each to their own module directory. Each target directory costs a first build and
about 5 GB of disk.

## Rune reference

The Rune source at the pinned revision is checked out read-only at `~/.cache/rune-cross/rune-src`.
There is no published documentation site to rely on; the source is the reference. Read before coding:

- `crates/rune/README.md`: the core model (views, state, handlers, layout rules, text input, key
  routing, windows, "Launching fast", "Agent tooling").
- `crates/rune-kit/README.md`: the component kit. Use it for everything it covers: `shell`
  (`Sidebar`, `Page`, `Toolbar`), `Button`, `TextInput` + `Field`, `Select`, `SegmentedControl`,
  `Dialog`, `Menu`, `Table`, `LineChart`, `BarChart`, `Card`, `Callout`, `Toast`.
- `REACT.md` if you think in React terms.
- Examples: `examples/hello`, `examples/todo`, `examples/settings`, `examples/kit-gallery`, and
  `crates/rune-kit/examples/{shell,table,number_field}.rs`.

Rules from Rune that apply to this app:

- State is one `App` struct. Views are plain functions `fn(&App, &mut Cx<App>) -> El`; handlers
  mutate `&mut App`. There are no component instances and no hidden local state.
- Give every interactive or animated element an explicit, feature-prefixed `.key("networth/…")`.
- No file I/O on the UI thread during frames or input. Saving happens off-thread (`store.rs`'s
  saver thread; loading happens once in `main`, before the event loop).
- `poll` returns true only when visible state changed; an idle window draws nothing.
- Lists that can grow (bills, snapshots) use `virtual_rows` or the kit `Table`.
- Theme with `rune_kit::Kit` built from our own palette (`Kit::neutral` / `Kit::from_palette`),
  following the system light/dark setting. Do not depend on `rune-theme-opencode`.
- Keep `rune` and `rune-kit` on the same git URL and `rev`, with the `[patch.crates-io]` block
  unchanged. Do not bump the Rune revision.

### Rune pitfalls met while setting up (and what to do)

- **Duplicate sibling keys** are renamed silently in the app but panic in our tests (strict keys).
  A widget that keys its own root breaks when used twice in a row (`DeltaBadge` did); shared
  widgets leave their root unkeyed and callers key them.
- **`Dialog` bodies are flush** to the panel's edges unless `.body_padded(true)`; `FormDialog` sets
  it (and `body_scrollable`). Use `FormDialog` rather than a bare `Dialog`.
- **Return goes to the window's `default_button()`** unless the focused field has `on_submit`.
  `FormDialog` makes its primary button the default, so don't give dialog fields `on_submit`.
- **`TextInput` is 280 pt wide by default**; inside a `Field` pass `.width(None)` (our widgets do).
- **Field help and errors** are exposed as the input's accessibility `description`, not `name`.
- **The kit `LineChart` axis always includes zero** unless given `.range(..)`, and its default
  series colours run through success/danger: use `MoneyLineChart`, or `ui::plot::Plot` for what
  the kit chart can't draw (end labels, a shaded spread, marked points).
- **Text alignment** is `.align(Align::End)` on a `text(..)` that has a width; there's no
  `text-align` on the parent. Per-side borders are `.border_sides([top, right, bottom, left], c)`.
- **Wrapping rows** are `.flex_wrap()`; `.wrap()` is text wrapping.
- **Big figures in narrow cards** overflow at the minimum window size; `StatCard` shows whole
  units. Check `--size 860x560`.
- **`AppSpec::on_key` hears a key before an open modal does when nothing is focused** (README,
  "Key routing", steps 8 and 9), and after everything else when something is: a window-wide
  Escape has to check `menu::dialog_open` itself (`back::on_escape`).
- **Attach button handlers on the kit builder** (`Button::new(..).on_press(..).build(k)`) so the
  kit can drop them when the button is disabled.
- **Lens closures** (`on_edit(|s: &mut App| &mut s.x.edit)`) are higher-ranked
  (`for<'a> Fn(&'a mut S) -> &'a mut T`): write them inline at the call. A generic helper that
  composes lenses needs `'static` bounds on its type parameters (see `edit_of` in `ui/amount.rs`).
- **`AppSpec::scenes` wants a `&'static` slice**: `main.rs` builds a `Vec` and leaks it once.
- **Headless runs skip `App::on_ready`**, and `rune::is_headless()` answers before `run`: that's
  how `main` avoids reading the real data file in `--snap`/`--tree`.
- **`std::env::set_var` is `unsafe` in edition 2024** and the crate denies unsafe (one module
  excepted: `books/touch_id.rs`): functions that read the environment take a lookup closure
  (`store::data_dir_with`, `log::dir_with`, `app::scene_text_size`) so tests can inject values.
- **`--theme light|dark`** is Rune's flag for the system appearance in headless runs;
  `Env::new(dark, scale)` in tests.
- Concurrent `./dev cargo` runs share the registry cache in `~/.cache/rune-cross`; a second run may
  print "Blocking waiting for file lock" briefly. That's expected; separate `CARGO_TARGET_DIR`s
  keep the builds themselves apart.

Met while building the screens (each checked against Rune's source or a headless test):

- **Button icons:** `Button::icon(&icons::X)` (or `ui::buttons::section_add`), never
  `.leading(rune::icon(..).color(fixed))`: a fixed colour vanishes on a primary (contrast)
  button in one theme. For a custom leading element use `.leading_with(|ink| …color(ink))`.
- **`Button::size(ControlSize)` is deprecated**; use `.control_size(ControlSize::Small)`.
- **`rune::Key` has no `Space`:** Space is `Key::Text(" ".into())`.
- **Shortcut keys in tests** are `KeyEvent { key: Key::Command('n'), mods: Mods::CMD }`.
- **Headless `rt.click` misses elements below the fold** (the test window is 1180×760). Scroll
  first, `rt.update(|_, tx| tx.scroll_center_in_instant("<feature>/page", key))`, use a taller
  runtime, or focus the control and press Space (`tx.focus(key, true)`).
- **`TextInput`** has `.select_all_on_focus(..)` and `.autofocus()` (exposed on `AmountField`).
- **Kit `Table` in a scrolling page** needs a parent with a set height (`.h(..)`), and every
  `TableState` its own `.key(..)` (`TableState::new().key("expenses/bills/table")`).
- **A field still focused re-calls its `on_edit` lens** after Enter, blur or Esc, so a draft
  created lazily in the lens (Projections' assumption cells) comes straight back: make the
  re-created draft harmless (it shows the current value), don't rely on it staying gone.
- **Escape reaches a focused text field's ancestors only through `on_key_preview`**: Rune's key
  routing skips the `on_key` bubble walk while a text field has focus (README, "Key routing",
  steps 4–5). Projections' Esc-to-revert uses the preview and is tested headlessly. (An earlier
  note said headless tests never deliver Escape; that's not so.) Enter in a field with
  `on_submit` keeps its focus.
- **The modal hides the page from the accessibility tree:** with a dialog open,
  `accessibility_json` lists only the dialog, so check the page after closing it.
- **Kit `LineChart` x labels:** it labels every ⌈points / max_x_labels⌉-th point; pick
  `max_x_labels` so the stride lands on round times (`projections::chart::chart_plan`).
- **`Select` type-ahead** joins keys typed within about a second into one prefix; tests let 90
  frames pass between choices.
- **clippy rejects methods named `from_*` taking `&self`** (`wrong_self_convention`).
- **A background thread's answer** (prices) lands in an `Arc<Mutex<Option<..>>>` and the
  thread calls the app's waker; `App::poll` takes it (`poll_prices`). Tests give the app a
  `prices::source::Canned` and run frames until `!prices.running()`.
- **Rune has a Keychain (`rune::credentials`) but no Touch ID on macOS at this revision**
  (`rune::user_presence` answers "unavailable" on desktop). Touch ID is LocalAuthentication
  called from the app's own process (`books/touch_id.rs`, on the store's thread: it blocks
  until the sheet is answered), not `osascript` (whose JavaScript reply block never fired);
  still unseen on a Mac. `Credentials::system()` is in-memory in headless runs, but a plain
  unit test can't be told from the app: tests use `Credentials::memory()` (through
  `Vault::scripted`, whose fingerprints are scripted too: `vault.script_fingerprints(&[true])`
  before anything that asks for one, turning Touch ID on included).
- **The Keychain and an ad-hoc signature:** Rune's items are plain generic passwords in the
  login keychain, whose access list names the app by its code signature. An ad-hoc signed
  build has no identity but its own hash, so every new build is a stranger to the items an
  older build made: macOS asks for the login password before handing one over ("Always
  Allow" lasts until the next build), and "Deny" reads as "nothing kept" (the book asks for
  its password; Touch ID shows off). `Vault::read` logs which. A Developer ID signature
  would end that (and is what 1Password's Universal Autofill requires before it fills an
  app: an ad-hoc signed Money is refused whatever its fields expose).
- **A password field** is the kit `TextInput` with `.secure()` and `.autofill(..)` over a
  `TextEdit::default().secure()` (`ui::PasswordInput`). Select-all and paste work in it; copy
  and cut don't.
- **`.autofocus()` only works inside a modal.** For a field on a page (the lock screen) set
  `edit.focused = true` on its `TextEdit` when the state is created.
- **`testutil::TempDir(path)` deletes `path` when dropped**: never build one just to call
  `.files()` on a folder you still need.
- **Key derivation in debug builds:** `argon2`, `blake2`, `aes`, `aes-gcm`, `ghash` and
  `polyval` are built with `opt-level = 3` in the dev profile (Cargo.toml), or every password
  would take seconds in tests. `crypt::Cost::TEST` is for unit tests of the envelope only;
  the flows use the real cost.
- **Cross-checking mac-only code** (`#[cfg(target_os = "macos")]`) needs the cross tools'
  environment: `./dev bash -c 'MACOSX_DEPLOYMENT_TARGET=13.0 cargo zigbuild --target
  aarch64-apple-darwin'` (a plain `cargo check --target` fails in a C build script).
- `scripts/snap1.sh <scene> <light|dark> <WxH> [scale]` renders one scene at any size into
  `target/snaps-todo/` (a tall size shows a whole page). `scripts/sheet.sh <scene>…` makes one
  contact sheet per scene in `target/snaps-todo/sheets/`: light and dark at the default size
  above, both at 860x560 below, so all four can be looked at in one image.
- **A kit `Select` with many rows** shows about seven and opens at its top, even when the
  chosen row is further down: reveal it from `.on_toggle_tx` with
  `tx.scroll_center_in_instant("{key}-content", "{key}-option-{id}")`. With `Select::options`
  rows are keyed `{key}-option-{id}`; a closed list with nothing chosen has no accessibility
  `value` (the placeholder isn't in the tree). In tests a row out of view can't be clicked
  (type its first letters and press Enter), and a pointer left where the list opens takes
  the highlight when rows scroll under it: `rt.pointer_move(..)` away first.
- **A kit `Menu` stays open after `on_select`** unless the handler closes it (its open flag is
  app state): that is how the Tags menu lets several tags be ticked. While a menu is open or
  closing, the accessibility tree holds only the menu; tests wait ~30 frames after closing
  one before reading the page.
- **Replacing a `TextEdit`'s text from a handler** (completing a tag): build a new
  `TextEdit::new(text)`, `set_caret(text.len())`, and carry `focused` over from the old one,
  or the field loses the caret.
- **Tab can be taken from a text field** with `on_key_preview` on a wrapper (return true only
  when there is something to complete, so Tab still moves on otherwise).
- **Command-Enter in a dialog** is caught with `on_key_preview` on the form's body *and* its
  footer (`FormDialog::secondary`): the preview walk reaches a focused text field's ancestors,
  and the kit `Dialog` gives no element around both. The key arrives as `Key::Enter` with
  `mods.cmd`; in tests `KeyEvent { key: Key::Enter, mods: Mods::CMD }`. In a form without a
  second action Command-Enter falls through to the default button like Enter.

Met after the first run on a Mac (appearance, text size, the log, chips, the import preview):

- **Light or dark by choice:** the kit's dark flag is ours to decide (`Appearance::dark(cx
  .system_dark())` in the shell), and the window's own chrome follows through Rune's colour
  scheme: `rune::App::color_scheme(..)` at launch, `Tx::set_color_scheme(..)` when it is
  changed (ignored headlessly). `cx.system_dark()` stays the system's.
- **Text size is `cx.zoom(k)`**, set on every run of the view (a run that doesn't is
  unzoomed). The view lays out in `window / k` points, so `cx.window_size()` shrinks as the
  zoom grows: the smallest window is raised with it (`TextSize::min_window`,
  `AppSpec::min_size` at launch and `Tx::set_window_size_limits` on a change), or a screen
  would get fewer points than it was laid out for. `rt.zoom()` reads it in tests. Rune
  places the traffic lights only when the window is made (`Chrome::traffic_lights`,
  `shell::chrome(size)`): a size chosen while running moves the toolbar band at once and
  the lights at the next launch.
- **A kit `Popover` closes on Escape only if `k.popover_escape` is set** (`theme::kit` sets
  it). Its trigger is wrapped and keyed `{key}-trigger`; key your own button inside it.
- **A kit `Switch` draws its label small and before the track**: `settings/security.rs`'s
  `switch` hides it (it stays the accessible name) and writes the words after, in the
  page's type. A `SegmentedControl` stretched by a growing parent leaves its thumb behind:
  put it in a `row()` of its own.
- **The kit `Slider`** has `.range(..).step(1.0).keyboard_step(1.0)`, `role` slider, a
  `value_text`, and `on_change_tx(|s, value, done, tx|)`: apply a costly change (the zoom)
  only when `done`, and keep the knob's place in a draft meanwhile.
- **A list hung under a field inside a dialog** (the tag matches): build it with
  `rune_kit::popover::raised` and `popover::anchored(k, surface, anchor_key, placement,
  gap)` and push it to the layer *after* the dialog. **Give the list
  `.preserve_focus_on_press(true)`** when it shows only while the field has the focus: a
  press anywhere else takes the focus at button-down, the list is gone a frame later, and
  the click (button-up) lands on nothing. `rt.click` presses and releases in one frame and
  can't show this: test with `rt.pointer_down`, some frames, `rt.pointer_up` at
  `rt.find(key)`. It is outside the dialog's
  accessibility subtree, so say what it offers in a `role("status")` line inside the dialog.
- **A field that appears in a modal already open** (the import preview's password, once the
  file has been read) doesn't get the focus `.autofocus()` gives at opening: set
  `edit.focused = true` on its `TextEdit` when the state that brings it is set.
- **Keys a focused text field would eat** (Tab, a comma, the arrows, Backspace, Escape) are
  taken in `on_key_preview` on the field's wrapper; return true only when used, so Escape
  still reaches the dialog when there is nothing of the field's to close.
- **`rt.accessibility_action(key, ..)` takes the first node with that key**, and the kit
  keys every editor `input`: act on a field when it is the only editor on screen, or check
  the node through `rt.accessibility_tree()` (`rune::accesskit`). The `--tree` dump leaves a
  secure field's name out; `rt.accessibility_json()` and the tree itself have it.
- **`rt.take_copy_request()`** is what a handler's `tx.copy(..)` put on the clipboard;
  `rt.clear_color()` is the window's ground (light or dark); `rt.find(key)` says whether an
  element outside the accessibility tree (an anchored list) is mounted.
- **`El::append_control_description(..)`** is how a built control gets an accessible
  description (the "i" buttons); `El::a11y_selected(..)` marks a list row.

Met making switching instant and grouping amounts as typed (December 2026):

- **Every element fades by default.** An element mounted after the first frame fades in
  (0.3 s) and one removed fades out (0.24 s), layout springs and colours ease, in any
  commit input caused (`on_press`, `on_key`, a segmented pick); a commit no input caused
  (a poll's, a store reply's) is already instant. `tx.instant()` lands a commit at once,
  colours included. The poll after a handler usually merges into the same commit, **but not
  when another input event is queued in the frame** (a key or modifier let go): Rune commits
  the handler's change before routing that event (`runtime/frame/drain.rs`), ahead of the
  poll, so a handler that switches must land its own commit (`instant::switching`,
  `App::land_switch`). There is no kit or app switch that turns motion off everywhere, and
  none for a subtree that spares hover: `Kit::motion` only feeds the kit's own controls,
  Reduce Motion swaps slides for fades, `El::time_scale` speeds up everything under it.
  In tests `rt.physical_input(rune::PhysicalInput::Modifiers(Mods::NONE))` before the
  frame queues such an event.
- **clippy's `disallowed-methods`** resolves a re-exported path
  (`rune_kit::SegmentedControl::on_pick` in `clippy.toml`); the one allowed caller is
  `instant::PickNow` (`#[allow(clippy::disallowed_methods)]`).
- **Drawing text a field doesn't hold:** the kit `TextInput::replace_ranges([(range,
  "…")])` (the element's `El::replace_ranges`) draws a replacement over byte ranges of the
  `TextEdit`'s text without changing it, its undo history or `is_pristine`. It lives on the
  view's element, worked out from the text each time the view runs, and the runtime applies
  it to the field while it edits it (`SavedEditOverrides` in `runtime/selection/click.rs`),
  so each replacement is one unit for the caret, a click, a selection, Backspace and
  Delete; the accessibility value is the drawn text (and `Select(a, b)` maps through it);
  copy, cut, find and undo work on the text itself. That is how grouping is drawn
  (`ui::grouping::commas`). The view's `replace_ranges` is the source of what is drawn. The
  draft's own `TextEdit` carries a copy too, set by the one `ui::grouping::draw` call
  (wherever its text is set and in `on_change`), because Rune copies the draft into a field
  that gains the focus without running the view (`sync_input_focus`): without them that copy
  would draw the caret and selection against the wrong characters until the next keystroke.
  Never set them on the draft any other way. **Rune maps an offset inside a replacement to
  its end**, and word selection (a double-click) takes a replacement as one atomic unit
  (`unit_at` in `runtime/selection/click.rs`): a replacement joins a comma to the digit
  *before* it (`1,` over the `1`) so every drawn digit's edges are real offsets and a comma
  selected alone is the caret after its digit; a double-click on such a digit still selects
  only that digit (TODO.md, known limit).
- **A key a field would handle can be adjusted first:** `on_key_preview` on the field (it
  reaches a focused text field itself) may change the `TextEdit`'s selection and return
  false; the editor then applies the key to that selection. `rt.paste(text)` pastes in
  tests, `rt.drop_text(text, at)` drops, and accessibility's SetValue is
  `rt.accessibility_action_by_role("text-input", name, Action::SetValue, ..)`.
- **Tracking which commas a person typed was tried and dropped** (review rounds 1 and 2 of
  the three asks): with grouping's commas in the text, undo, a drop's selection,
  accessibility's SetValue (it selects all inside the edit) and a comma typed over a comma
  each lost track, and a decimal comma could be read as grouping. Drawn commas need no
  tracking.
- **Reshaping what was just pasted:** `TextEdit::amend_text(..)` in the field's
  `on_change` rewrites the text as part of the edit that caused it (one undo step with it,
  the caret mapped, `is_pristine` kept). `TextEdit::history_len()` gives the undo and redo
  counts (a paste, a drop and SetValue push one step; undo moves one to redo; at the cap the
  count stays). A `TextEdit` has no public content revision: to check that a remembered
  text is one edit behind, undo a clone and compare (`ui::grouping::draw`).
- **Telling motion apart in tests:** `rt.elements()` gives each element's drawn `rect`, its
  layout `target`, `opacity`, colours and `exiting`; compare a frame with the same window
  after `rt.settle_all()` (`instant_tests.rs`). A kit `Table`'s virtual rows below the window
  are mounted over the next frames (not motion): compare only what is inside the window.

Met while building books and the Open Book screens:

- **Native file dialogs are Rune's `native-file-dialog` feature** (pulls in `rfd`; AppKit's
  `NSOpenPanel` on macOS). It is **enabled** in `Cargo.toml` (the owner's call, December 2026)
  and cross-compiles for the Mac, but has **not been seen working on a real Mac yet**. Without
  the feature `Tx::open_file` / `Tx::save_file` answer `Err` in a real window, and
  `books::chooser` falls back to `osascript`'s `choose file` / `choose file name` on macOS (a
  thread of its own, answer picked up in `poll`); that fallback is still there for when the
  native call errors, and can go once the native dialogs are confirmed on a Mac. Headless runs
  script the dialogs: `rt.file_dialog()` shows the request, `rt.resolve_file_dialog(Some(path))`
  answers it.
- **`Color::alpha(a)` sets alpha, it doesn't multiply**: `ink.alpha(0.38).alpha(1.0)` is opaque.
  Multiply yourself (`Color { a: c.a * f, ..c }`).
- **`k.c.hover` is opaque-ish, not a tint**: a row fill of `k.c.hover.alpha(0.5)` came out dark
  grey. Total rows and footers use `ui::theme::tint(k)`.
- **The window toolbar:** `SplitView::toolbar(Toolbar)` with `.toolbar_in_panel()` and
  `.flat_main(true)` puts the band inside the main pane, which runs full height on the page
  colour; `.hide_sidebar_toggle()` lets the toggle sit first in the toolbar's leading slot. The
  toolbar's leading slot truncates first: near the smallest window the shell moves a screen's
  scope controls to a row atop the page.
- **A `SidebarRow`'s icon colour is fixed by the kit**; to tint the selected screen's icon in the
  book's colour pass `.avatar(icon(..).color(..))` instead of `.icon(..)`.
- **`Menu`'s trigger is keyed `{menu key}-trigger`** (click that in tests); items are mounted only
  while open, so open the menu (state) before clicking `MenuItem::key(..)`s.
- **`SegmentedControl` fills its parent with `.width(None)`**; `.w_full()` on the built element
  stretches the row but not the thumb.
- **`TextStyle` has public fields, no `size()` setter**: `TextStyle { size: 12.0, ..style }`.
- **`rune::color::hex("#2A62A8")`** turns sRGB hex into a `Color` (`Option`).
- **Claim a free name atomically.** Moves of live or recovered books use exclusive rename.
  Only changing the capitalisation of a single directory entry on a case-insensitive volume
  uses ordinary rename. A new file may also be published by hard-linking its private temp
  on a volume without exclusive rename. Only extra-folder and recovery copies can
  fall back to exclusive creation with sync and read-back if neither is available.
- **A focused-control shortcut and the menu:** on macOS a menu item's key equivalent is taken
  by the menu before the window sees the key, so the window's `on_key` only handles shortcuts
  in headless runs and on other platforms. `menu.rs` keeps both paths on one table.
- **Window size in a view:** `cx.window_size()`; `ui::section_body_width` turns it into the
  width a section's body gets (for "this table will scroll sideways" decisions).

## Architecture

One crate. Modules are split by feature so several engineers can work at once without touching the
same files. **Stay inside the files your task owns.** If you must change a shared file, make the
smallest additive change and say so in your final report.

```
src/main.rs            mods, spec() (AppSpec), rune_app() / rune_app_for(text size, appearance)
                       (chrome, menus, quit hook), start_log(), main
src/app.rs             App, Route, Scene; edit/poll/flush save plumbing          (shared)
src/shell.rs           window: switcher + nav sidebar, toolbar, notice, route → screen, keys
                       (or the first-launch screen when there's no book)        (shared)
src/menu.rs            menu bar items + shortcuts from one COMMANDS table       (shared)
src/instant.rs         switching is instant: what is shown (`Shown`), `switching` / `App::land_switch`
                       for every handler that may switch, `App::unlanded` (main's poll counts
                       a switch a handler left to it; tests keep it 0), and
                       `PickNow::on_pick_now` for every SegmentedControl
src/back.rs            Escape goes back: the one place that decides what a press undoes
                       (`App::back_step`, a `Step`) and does it with the chip's or back button's
                       own method; called by shell::on_key
src/goto.rs            Go to (⌘K): the palette, its one table of places (`PLACES`), ranking
src/view_prefs.rs      window/screen/sidebar/book/projection choices kept between launches, and
                       this Mac's settings (time-to-lock, appearance, text size)
src/log.rs             the log file: Log (off / memory / file, written by a thread of its own,
                       capped at 1 MB with one older file), where it goes, what never goes in it
src/store.rs           data folder; the one background thread: saves + every book job (shared)
src/store_secure.rs    that thread's part for encrypted books: open, write, set a password
src/store_messages.rs  what the UI asks that thread (`Job`) and what it answers (`Reply`)
src/store_jobs.rs      that thread's book jobs: what each `Job` does and answers
src/store_words.rs     what each `Job` and `Reply` is called in the log (never a secret)
src/store_backups.rs   that thread's part for backups: the copy kept before a save replaces a
                       book, the extra folder, the backup jobs
src/books/             books: one file each in <data folder>/Books
  folder.rs            list/read/parse/create/rename, corrupt-file rule, a newer book (sync)
  write.rs             writing: a temp file of this process's own, read back and compared before
                       it replaces anything, never a newer Money's book; export; sweeping temps
  single.rs            one copy of the app per data folder (a lock beside Books)
  recover.rs           putting back the books an older Money set aside as "from a newer Money"
  guard.rs             a newer Money's book: the read-only line, the unreadable page, Export a
                       copy of the file's own bytes
  sniff.rs             one pass over a file's top level (JSON? an object? an encrypted book? which
                       version? any of Money's sections?), before a book is parsed
  import.rs            reading a file offered for import, the name its book gets, copying it in
                       (numbering on if the name was taken meanwhile; re-exported by folder)
  migrate.rs           money.json → Books/Home.json, and startup (which book opens)
  trash.rs             moving a deleted book to the Trash (macOS: NSFileManager in-process;
                       freedesktop; a test folder), judged by what is on disk afterwards
  ENCRYPTION.md        how a book with a password is encrypted, and what is kept in the Keychain
  crypt.rs             the encrypted envelope: Lock (key + salt + cost), seal, Envelope::open;
                       the colour and the icon readable (and authenticated) beside the ciphertext
  keys.rs              Keys: this session's keys by file, each with its last activity and window,
                       which book is on screen; which files are known as encrypted
  vault.rs             Vault (the Keychain, Touch ID and the store’s log), Presence (a fingerprint)
  window.rs            LockAfter, Security and WindowGuard (per-book deadlines and revocation)
  touch_id.rs          LocalAuthentication's LAContext: can a fingerprint be asked for, and
                       asking (the crate's one module with `unsafe`, macOS only)
  lock.rs              the lock screen, set/change/remove password, the one-time Touch ID offer
                       and its switch
  inactivity.rs        per-book timers, Lock now and the system lock and sleep hooks
  actions.rs           App methods: switch, new, import, rename, delete, export
  replies.rs           `App::handle_reply`: what happens when the store answers
  switcher.rs          the switcher (sidebar / toolbar) and its menu
  new_book.rs, manage.rs, forms.rs   New book (empty books only), Rename, Delete dialogs and
                       their drafts; the optional password typed twice
  import_dialog.rs     Import a Money file: the file chooser, then one preview and one button
  first_launch.rs, note.rs           first launch (a name, colour, icon, optional password);
                       the one-time note after migrating
  chooser.rs           Open / Save dialogs (Rune's, or osascript where Rune has none)
  scenes.rs            Home/Nora/Theo scenes (demo Nora and Theo data)
src/testutil.rs        test helpers: TempDir, headless runtime, a11y-tree queries, focused_key
src/first_run_tests.rs a new user's first month end to end, quit and reopened
src/robustness_tests.rs extreme documents, future files, unwritable folders
src/keyboard_tests.rs  Tab order, dialog focus, accessible names
src/wide_columns_tests.rs  large windows: no text over its neighbour, cut or clipped
src/perf_tests.rs      timings with ten years of data (ignored; --profile perf)
src/model/             pure domain code, no Rune imports, fully unit-tested
  mod.rs               Data (the saved document), Settings, VERSION, normalize, new_id
  ids.rs               AccountId, SnapshotId, CategoryId, BillId, ScenarioId, HoldingId,
                       PersonId, PayLineId, BonusId
  money.rs             Money (i64 cents): parse, format, format_signed/whole/compact/plain
  date.rs              Date (calendar date): today, month arithmetic, iso/short formats
  accounts.rs          accounts, snapshots, totals, compare, history             (net worth)
  tiers.rs             Net worth Overview arithmetic: Tier, AssetClass, ClassSplit, Breakdown
                       canonicalization and wire validation, share parsing (`tiers_report.rs`:
                       liquid/investable/total totals, exact i128 split rounding, asset-class
                       rollups; `tiers_copy.rs`: debt-rule and membership copy;
                       `tiers_tests.rs`)                                           (net worth)
  balances.rs          the "Update balances" form's data: what it lists, saving it (net worth)
  expenses.rs          categories, bills, periods, year/month/category rollups      (expenses)
  projection.rs        scenarios, assumptions, rates as typed, the projection engine (projections)
  overview.rs          the Overview's figures, composition, biggest changes          (overview)
  book.rs              book colour (BookColor) and icon (BookIcon), each one of six and read
                       leniently; name rules, a name from a file's name, numbering a taken
                       name on; BookSummary                                          (books)
  trend.rs             an account's balances over the last 12 months             (net worth)
  holdings.rs          what an account holds: Quantity (8 decimals), Holding (a ticker, a coin,
                       metal by weight, or a name and amount), Allocation                (net worth)
  coins.rs             the bundled coin list: symbol, name, CoinGecko id
  currency.rs          the thirty currencies a book can be in (code and symbol), `Data::currency`,
                       `Data::set_currency`                                               (settings)
  invest.rs            what a regular investment grows to (the arithmetic is in its header)  (projections)
  pay.rs               salaries, the user's own tax and deduction lines, bonuses, raises;
                       take-home arithmetic (written out in its header)                      (pay)
  pay_tax.rs           Pay's income tax from the tax tables: a person's filing status and
                       state, the federal and state lines worked out (IncomeTax, Worked,
                       StateLine), a couple's share of one joint return (`income_tax_joint`,
                       JointShare), which year's table stood in (stand_ins); the rule and a
                       worked example in its header                                          (pay)
  pay_joint.rs         a household's pay: who files one joint return with whom, `Data::
                       pay_breakdown`, `pay_outlook`, `payday_take_home`, `household` (what
                       every screen uses); the rule and a worked example in its header       (pay)
  payday.rs            the payslip's Each payday column: shares that add up to the take-home
                       (largest remainder; the rule and an example in its header)            (pay)
  retire.rs            the Retirement test: year by year, grossed-up withdrawals, the gains
                       pool's cost basis, the earliest age, the 4% rule (the arithmetic and
                       worked examples in its header)                                  (retirement)
  retire_book.rs       Retirement's view of the book: what counts, how it's taxed, the known
                       cost of money taxed on gains (`known_cost`), the pots      (retirement)
  retention.rs         how long backups are kept: daily for 30 days, monthly for a year, a
                       deleted book's 60 days (the arithmetic in its header)          (backups)
  tags.rs              tags on bills: tidying a typed tag, searching the book's tags for what
                       is typed (TagSearch), the filter, rename/merge/delete            (expenses)
  periods.rs           Expenses' periods (B10): the choices, the matched comparison, month
                       buckets, the average's months (the rules in its header)          (expenses)
  spending.rs          Expenses' figures over any period: the window, figures, months,
                       categories, grid and list                                         (expenses)
  payees.rs            spending by payee (B9): the key, the ranking                     (expenses)
  budgets.rs           budget targets per category and year (carried forward), a month's and
                       the year's lines                                                   (expenses)
  reminders.rs         recurring bills (B3): occurrences, pending, matches, resolutions (expenses)
  loans.rs             which debts a bill may pay, loan gaps, unlinked loans          (cash flow)
  income.rs            receipts (with optional `scheduled_origin`), Flow (income, spent,
                       linked), the savings rate, duplicate checks and source suggestions (cash flow)
  schedules_cadence.rs recurring income frequencies (Daily..Yearly, TwiceAMonth, Last day),
                       O(1) calendar slot arithmetic and Pay frequency mapping        (cash flow)
  schedules.rs         `IncomeSchedule`, single-payment exceptions, pending matches,
                       upcoming occurrences and status queries                        (cash flow)
  schedules_edit.rs    schedule edits (phase preservation, orphan detection), CRUD and
                       single-payment exception / skip / undo / moved-out queries     (cash flow)
  schedules_due.rs     deterministic idempotent due-payment recorder, collision holding
                       and pending-match resolution (with `schedules_due_tests.rs`)   (cash flow)
  schedules_pay.rs     remembered Pay origin (`PayLink`) and comparison against Pay
                       (`PayLinkStatus`, with `schedules_pay_tests.rs`)               (cash flow)
  forecast.rs          Next 12 months forecast, trailing 12-full-month spending average
                       and Expected scenario comparison (with `forecast_tests.rs`)    (cash flow)
  csv.rs               the CSV file contract: cells, quoting, the formula guard, amounts   (csv)
  household.rs         the designed household (Home on Nov 20, 2026: 505 bills with 72 loan
                       bills linked, 7 reminders, 34 receipts, 2026 budgets) and its variants
  tax_tables/          bundled income tax tables, used by Pay (pay_tax.rs): mod.rs (the API and the
                       bracket arithmetic, written out in its header), data.rs (reads the two
                       files), federal.json and states.json (written by scripts/tax-tables.py),
                       tests.rs, spot_tests.rs (figures read in the IRS's and the states' documents)
  prices.rs            what fetched prices do: the day's snapshot, typed balances standing,
                       carried forward, undo; Balance provenance (By), Quote; the Prices
                       switch (`Data::prices_on`)                                       (net worth)
  places.rs            where accounts are held: groups, subtotals, the places that moved  (net worth)
  saved.rs             saved versus grew (B4): amounts between snapshots (`PaidIn`), the bills
                       that pay a debt, the split of a change into paid in and grew  (net worth)
  portfolio.rs         holdings across accounts (B8): by holding or by kind, weights, the
                       balances to review                                             (net worth)
  inflation.rs         today's money (B5): the rate, a projection converted, the calculator's
                       real figures (the arithmetic in its header)                  (projections)
  goals.rs             goals (B6): fixed targets on asset accounts, B(t), first reaches, the
                       target month, the list's order, Overview's nearest       (projections)
  month.rs             Overview's month section (B3, B2, B6): the four signals and their order (overview)
  grouping.rs          thousands grouping drawn as a number is typed: which digits a comma
                       follows (`comma_after`), the drawn text (`drawn`); none once the text
                       holds a comma; a pasted grouping's commas taken out
                       (`without_commas`) (the rules in its header)                      (ui)
  demo.rs              demo::data() (realistic, today() = 2026-11-20) and demo::extreme()
  demo_more.rs         the demo with later features' data: placed() (accounts held at places),
                       overpaid() (placed, with the credit card $120 in credit), tagged() (bills
                       with tags), held() (placed, with holdings in two accounts),
                       hoard() (held, with crypto accounts and physical gold and silver),
                       paid() (a couple's pay, income tax worked out from the tables),
                       paid_typed() (the same couple with every tax typed), retiring() (the
                       Retirement page filled in)
src/ui/                shared widgets (see "Shared widgets"), theme, icons, buttons, the gallery;
                       grouping.rs: the replacements that draw a numeric field grouped
                       (`commas`, for `TextInput::replace_ranges`), and `draw` with its
                       `Prior` (the one call wherever a numeric field's text is set)
                       layout.rs: the page's available measure and the large-window tiers
                       (`Layout`: wide 1280, expansive 1760, at most 2200), and columns
                       measured to their figures (`tracks`, `widest_figure`, `words_under`)
src/overview/          the landing dashboard (net_worth, tiles, month = this month's section,
                       lists, welcome = a new empty book)
src/networth/          summary block + chart (summary.rs), Overview tab (overview.rs,
                       overview_breakdown.rs: figures, two rings + shared table, compact mode),
                       Overview subpages (overview_pages.rs: tier calculation;
                       overview_class.rs: class detail & split reconciliation;
                       overview_review.rs: Review accounts),
                       Net worth choices editor (choices.rs, choices_view.rs: direct and Add/Edit child modal),
                       accounts/compare table (table.rs),
                       place headings + the "Held at" field (places.rs), snapshots (history.rs),
                       an account's own page (account.rs) and what it holds (holdings.rs,
                       holding_form.rs, holding_cost.rs: the cost basis and Cost and gain),
                       Saved vs grew (saved.rs: the tab; saved_form.rs: Money in and out, a
                       debt's payments, Choose an interval), Holdings (portfolio.rs: the tab, a
                       holding's page, Review balances, Where is the holding?), dialogs,
                       actions.rs, scenes_overview.rs, scenes_saved.rs, scenes_holdings.rs,
                       tests.rs, overview_tests.rs, overview_more_tests.rs, update_tests.rs,
                       places_tests.rs, holdings_tests.rs, saved_tests.rs
src/expenses/          three views under a fixed row (mod.rs: View, the switch, the scope):
                       Spending: the period (period.rs: the picker, Choose dates, the date line
                       and "Which dates are compared?"), stat strip + monthly bars (summary.rs),
                       by category + grid (tables.rs), bills tab (bills.rs, with Export CSV, the
                       payee and budget drills), Payees (payees.rs); Budgets (budgets.rs,
                       budget_grid.rs, budget_editor.rs); Recurring bills (recurring.rs: the
                       well, the reminders, suggestions; reminder_form.rs: the reminder form,
                       the match review, delete); the bill dialog (with "Pays debt"), categories
                       dialog, tags (tag_input.rs, tags.rs), actions.rs, tests.rs, tags_tests.rs,
                       budget_tests.rs, recurring_tests.rs
src/cashflow/          Cash flow (B2 + recurring income schedules & Next 12 months): mod.rs
                       (4-tab fixed view row, Ui, period picker), months.rs (By month: figures,
                       months table, month detail, Choose dates), income.rs (Income list with
                       `From schedule` marks and `Just recorded` review batch), receipt_form.rs
                       (Add / Edit income, Pay buttons, scheduled duplicate/delete confirms),
                       source_input.rs (Source suggestions), loans.rs (loan gaps, Link a bill,
                       months review), due.rs (due-payment triggers and quiet inline review
                       strip), schedules_view.rs + upcoming_list.rs + upcoming_rows.rs
                       (Schedules upper table, virtualized Upcoming payments, Undo bar, month
                       drill), schedule_form.rs + schedule_form_view.rs +
                       schedule_form_extras.rs + schedule_confirms.rs (New/Edit schedule,
                       live preview, typed-first / orphan / delete / pending confirms),
                       payment_dialog.rs (Change one payment, Choose month), ahead.rs +
                       ahead_table.rs (Next 12 months spending trial, stats, 12-month table &
                       bars, Projections comparison), scenes.rs, scenes_schedules.rs, tests.rs,
                       schedules_tests.rs, ahead_tests.rs
src/csv.rs             CSV export (B7, bills and snapshots): state, the filters carried in, the
                       write on the store's thread (never into Books or the history);
                       csv_dialog.rs (the dialog and its preview), csv_scenes.rs
src/projections/       chart + horizon (chart.rs), assumptions, milestones, dialogs, tests.rs;
                       invest.rs: the second view, "A regular investment" (invest_table.rs: its
                       years table; invest_tests.rs);
                       inflation.rs: Today's money and its rate popover; the third view, Goals
                       (goals.rs: the question and the list; goal_form.rs: Add/Edit goal, the
                       month picker, Delete; goal_page.rs: a goal's own page; goals_tests.rs);
                       scenes_inflation.rs, scenes_goals.rs
src/prices/            Refresh prices: mod.rs (the button, shown while the book's Prices switch
                       is on; the currency question, banner, undo, the fetching thread),
                       source.rs (the Source seam: Online = Yahoo for tickers and metals,
                       CoinGecko for coins, over ureq/rustls; Canned for tests), fixtures/ (real
                       answers from both services, trimmed, read by the tests)
src/pay/               Pay: mod.rs (Ui, scenes, the page, household strip), person.rs (summary,
                       the payslip table, what if), future.rs (bonuses, coming years, past
                       salaries), forms.rs (person, salary, raises), line_forms.rs (line, bonus),
                       tax.rs (income tax from the tables: the form's filing status and state,
                       the notes under the payslip, the page's closing statement), tests.rs,
                       tax_tests.rs
src/retirement/        Retirement: mod.rs (Ui, scenes, the page, the answer card), inputs.rs (the
                       dials), lists.rs (what counts and how it's taxed, other income and its
                       dialog, the year table, the assumptions)
src/settings/          this book (name, colour, icon, currency, password and Touch ID, the Prices
                       switch, file, export: security.rs has the password and prices lines), all
                       books, and this Mac (mac.rs: appearance, text size, how long books stay
                       unlocked, the log file)
src/backups/           Backups: mod.rs (Ui), state.rs (what the store says: every book's copies, the
                       extra folder), history.rs (the history on this Mac and its catalog, on the
                       store's thread), extra.rs (the extra folder), page.rs (the page),
                       settings_lines.rs (the two lines in Settings), dialogs.rs (choosing and stopping the folder, readable
                       copies after a password, the first-launch recovery list), restore.rs (the
                       import preview in a backup's words), actions.rs, scenes.rs, tests.rs
packaging/             Dockerfile, build-mac.sh, package-mac.sh, icon/make_icon.py + Money.png (the artwork)
scripts/snaps.sh       render scenes in light and dark
scripts/tax-tables.py  download, check and write the bundled tax tables (standard library only)
```

### `App`

```rust
pub struct App {
    pub data: Data,            // the open book's document; read freely, change only via App::edit
    pub book: Option<String>,  // the open book's name; None: no book (the first-launch screen)
    pub today: Date,           // use this, never Date::today(); the real app keeps it with the calendar
                               // (App::roll_date, from poll); fixed in scenes and tests (demo::today())
    pub route: Route,          // Overview | NetWorth | Expenses | CashFlow | Projections | Pay | Retirement | Settings | Widgets
    pub notice: Option<String>,// shown above every screen (load problem, save failure)
    pub sidebar: PaneState,
    pub placement: Option<WindowPlacement>, // the window's last place (on_placement), saved on quit
    pub remember_view: bool,   // only the real app saves view_prefs; scenes and tests never do
    pub appearance: Appearance,// Auto | Light | Dark: this Mac's (ui::theme), set in Settings
    pub text_size: TextSize,   // five steps of UI zoom: this Mac's
    pub log: Log,              // crate::log: off in scenes, in memory in tests, the file in the app
    pub books: books::Ui,           // the folder's list, switcher, book dialogs, busy, note,
                                    // locked (the lock screen), security (the open book's lock)…
    pub overview: overview::Ui,     // one per feature, defined in the feature's module,
    pub networth: networth::Ui,     // the feature's to extend (open dialogs, drafts,
    pub expenses: expenses::Ui,     // selections, chart hover, chosen year/horizon…)
    pub cashflow: cashflow::Ui,     // Cash flow's period, view, receipt form, dialogs
    pub csv: csv::Ui,               // the CSV export dialog and its result
    pub projections: projections::Ui,
    pub pay: pay::Ui,
    pub retirement: retirement::Ui,
    pub settings: settings::Ui,
    pub gallery: ui::gallery::Ui,
    /* pub(crate) store; private: waker, dirty flag, last save error */
}
App::new(data, Option<Store>, today)   // the book "Home" (SCENE_BOOK); with a store, <root>/Books/Home.json
App::scene(data, route)                // no store; books.list is the one scene book
App::start(startup, root, trash, today)// what main runs: books::migrate::startup's result
app.edit(|d| …)  app.symbol()  app.navigate(route)  app.is_dirty()  app.saves()
app.book_name()  app.book_color()  app.book_path()  app.books_busy()
app.switch_book(name)  app.open_new_book()  app.open_import(tx)  app.open_rename_book(name)
app.open_delete_book(name)  app.export_copy(tx)  app.refresh_books()
app.set_appearance(a, tx)  app.set_text_size(size, tx)  app.copy_log(tx)  app.set_prices_on(bool)
app.set_touch_id(bool)  app.leave_book()  app.show_first_launch()  app.remember_view_now()
app.page_switched()        // main's poll: the screen, page or view changed (that frame lands at once)
```

- **Mutations.** Every change to saved data is `self.edit(|d| …)`. It marks the document dirty;
  `poll` (start of each frame and right after handlers) hands a clone, **with the open book's
  path**, to the `Store`'s thread, which coalesces bursts (writes 400 ms after the last edit, at
  most 2 s after the first) and writes atomically. Both normal quit and window close call
  `App::may_exit` before teardown (`exit.rs`). The store must confirm success within five
  seconds, including any work generated by replies. On failure the book stays open with
  Retry, Save a copy and Cancel quit. A separate thread creates and verifies the new file
  under the open book’s key. Recovery never replaces an existing file. The warning strip
  offers the same save-and-quit choice so that a single copy suffices. Managed locations
  are resolved at startup, leaving only the destination drive to check. Views never write.
- **Book operations go to the same thread, in order** (`store::Job`: List, Open, Unlock,
  UnlockWithTouchId, Lock, Expire, TouchId, SetPassword, Create, Inspect, Import, Rename,
  Trash, Export). Every job and what it came to is written in the log (`store_words.rs`). A pending save is always written before a job runs,
  so "save Home, then open Nora" can't happen the other way round. `poll` takes the
  `store::Reply`s and `App::handle_reply` (`books/replies.rs`) acts on them. While a job that
  changes the open book is under way (`books.busy`), its dialog stays open with its button off
  and menu commands wait, so nothing can be typed into a book being renamed or deleted. A save
  sent for a book renamed meanwhile follows it to its new name; one for a book in the Trash is
  refused and reported, never written. Opening a book clears any such redirect at its name (a
  file put there in Finder is its own book). **While the open book's last save has failed, no
  other book is opened, created or imported in its place** (`Worker::refusal`): its newest
  edits exist only in memory, so the app stays in it, says why, and hands the data over again
  on the next try (`App::resave_after_failure`, also on quit). The same holds for moving
  that book to the Trash (the file would be behind the screen) and for locking it (the edits
  would go with the document: `Reply::LockRefused`, and the lock timer asks again a minute
  on or once another save has been written, until the book is given a new window), and a
  rename takes the record of the failure to the new name. A save that reaches the store
  after its book was locked (a book this session knows as encrypted and holds no key for) is
  refused and reported but not recorded as holding the app (the app no longer has that
  book); a plain book whose file was replaced by an encrypted one is still on screen, so its
  refused save is recorded like any other. `App::checked_save` polls once more after waiting, so a switch or
  rename still under way at quit is acted on before the view is remembered. Names a new or
  renamed book can't take come from `App::taken_names`: the listed books and the open one,
  even if its file has been moved in Finder. During a switch, a lock or a password
  rewrite, the app stops edits and holds price replies until the worker answers.
- **Feature methods** live in the feature's own `actions.rs` as `impl App { … }` blocks (Rust allows
  impl blocks anywhere in the crate), so nobody edits `app.rs` to add one. Pure data operations go
  on `Data` in the feature's model file, with unit tests, and the `App` method wraps them in `edit`.
- Feature `Ui` structs must be `Default` (`App::new` builds them with `Default::default()`).
  `App::open_book` resets them all when another book opens (keeping the screen, the sidebar
  and the projection horizon).
- **Menu bar and shortcuts** (`menu.rs`). macOS gives the app menu (About, Services, Hide,
  Quit ⌘Q → `on_quit_request` → `App::may_exit`); `rune_app` adds `App::standard_menus` (Edit: Undo, Redo,
  Cut, Copy, Paste, Select All for text fields; Window: Minimize ⌘M, Close ⌘W) and the items in
  `menu::COMMANDS`: About Money; Settings… ⌘,; File › Add Bill… ⌘N, Add Income… ⌘I, Add
  Account… ⇧⌘N, Update Balances… ⌘U (each switches to its screen and opens its dialog, from
  anywhere), New Book…, Import a Money File…, Export CSV…, Manage Books… (no shortcuts,
  `menu::NO_KEY`; the switcher's commands), Lock Now ⇧⌘L (nothing in a book without a
  password); View › Overview ⌘1, Net Worth ⌘2, Expenses ⌘3,
  Cash Flow ⌘4, Projections ⌘5, Pay ⌘6, Retirement ⌘7, Go To… ⌘K (`crate::goto`; ⌘K
  again closes it, the one command its own dialog doesn't hold back), Toggle Sidebar ⌃⌘S
  (⇧⌘B also works). Commands do nothing while a dialog is open, a book job is under way, or there is
  no book. To add one, add a row to `COMMANDS`; the menu item and the key handler both come from
  it, and `menu_tests` checks shortcuts are unique and parse. Buttons elsewhere that do the same
  thing call the same function (`menu::update_balances`, `menu::add_account`, `menu::add_bill`).
- **Closing the window quits** (one window, `on_close_request` checks the save first). Decided in the polish pass:
  simpler than a windowless app that keeps running, and nothing is lost either way.
- **View choices between launches** (`view_prefs.rs`): window place and size, the screen, the
  sidebar, **the open book**, **the migration note until it's dismissed**, Projections' horizon
  and edited scenario, and **this Mac's settings**: how long books stay unlocked, which books
  the Touch ID offer has been made for, the appearance and the text size (these four are
  also written the moment they change, off the UI thread: `App::remember_view_now`; such
  writes land in the order they were asked for, the newest winning, and asking for one never
  waits on a file: `view_prefs::Turns`). They live in Rune's preferences store (`rune::prefs`,
  `~/Library/Application Support/local.money.app/prefs.json`), not in a book file: they aren't
  the user's data. Read once in `main`, written once in `on_quit` (and once in `main` right after
  a migration, so the note survives a crash); ignored when missing or nonsensical.

### A screen

```rust
// src/<feature>/mod.rs
#[derive(Default)]
pub struct Ui { /* transient state */ }
pub const SCENES: &[Scene] = &[("<feature>", |s| *s = App::scene(demo::data(), Route::X)), …];
pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen
```

- `k` is this frame's kit (light or dark, built by `ui::theme::kit`). Read colours from `k.c`, type
  from `k.ty` and `ui::theme`, never raw colours.
- `layer` collects overlays: pass it to `FormDialog::build`, `ConfirmDialog::build`, `Select::build`,
  `DateInput::build`, menus, popovers. The shell mounts it above the window (`rune_kit::root`).
- Return `TopBar::new("Title").subtitle(..).scope(control).action(button).over(page(k,
  "<feature>", sections))`. The `TopBar` goes in the window's toolbar (the shell adds the
  sidebar toggle, the switcher when the sidebar is hidden, and "● Book ·" before the subtitle);
  scope controls (a year, a filter, a horizon) follow the title, actions sit at the end, the
  main one last. `page` scrolls, pads, caps the width and keeps scroll position per screen.
- Keys are feature-prefixed: `networth/add-account`, `networth/account-{id}`, `expenses/bill-{id}`.
  Use record ids, never list indices. Shared widgets don't key their root, so **key what you put
  in a list** (`StatCard…build(k).key("overview/net-worth")`); duplicate sibling keys panic in tests.

### Scenes

Every screen has at least `<feature>` (demo data) and `<feature>-empty` (`Data::new_file()`),
listed in its own `SCENES` and collected by `main.rs::scenes()`. Current scenes:

| Scene | Shows |
| --- | --- |
| `overview-month`, `overview-no-extras`, `overview-loan-missing`, `overview-month-single`, `overview-month-small`, `overview-month-stale` | windows 28, 29, 76: the household's November with all four rows (a reminder, Gas over, $1,890.39 short, Emergency fund); none (no section); the student loan missing (its Log bill in the cash row); one reminder; all four at 860 (one list); February 2027 |
| `overview`, `overview-empty`, `overview-no-snapshot`, `overview-one-snapshot`, `overview-no-bills`, `overview-bills-only`, `overview-stale`, `overview-new-year`, `overview-one-scenario`, `overview-hover` | the Overview (see `src/overview/scenes.rs`); `overview-empty` is a new empty book |
| `networth`, `networth-empty` | Net worth (opens on Overview) with demo data / no accounts |
| `networth-overview`, `networth-overview-*` (48 scenes in `scenes_overview.rs`) | windows 123–170 (excluding rejected 171): Home Overview, Liquid/Investable/Total drills, class details (Commodities, Retirement), Review accounts, Net worth choices (Brokerage split, CD, Loan, Gold reserve, Add/Edit child, invalid/reset/info-popover states), missing/archived/overdrawn/credit/no-liquid/debt-only/zero/places/euro/earlier-comparison/empty/no-snapshot/one-snapshot states, read-only newer book, chart hover/breakdown, and info popovers |
| `networth-extreme` | `demo::extreme()`: amounts at the limit, 100 accounts, a 60-character name, year 1 to 9999 |
| `networth-no-snapshot`, `networth-one-snapshot` | accounts but no balances / a single snapshot |
| `networth-archived` | archived accounts listed |
| `networth-places`, `networth-places-collapsed`, `networth-add-place`, `networth-update-places` | `demo_more::placed()`: accounts grouped by place with subtotals; two groups folded; Add account with "Held at" and its suggestions; Update balances under the same headings |
| `networth-account`, `networth-account-over`, `networth-account-empty`, `networth-account-liability` | `demo_more::held()`: an account's page with four holdings and a little unallocated; holdings that exceed the balance (amber, with the one-button fix); no holdings yet; a debt's page (balance and history only) |
| `networth-account-made-debt` | Brokerage, with its holdings, made a loan: a debt's page, nothing of the holdings (kept in the file) |
| `networth-holding-add`, `networth-holding-add-over`, `networth-holding-next`, `networth-holding-edit`, `networth-holding-grouped` | the holding dialog: a ticker, shares and a value; one that would exceed the balance; after "Add another"; editing a holding without a ticker; shares `12345.678` and a value `1500` drawn grouped |
| `networth-prices-on`, `networth-refreshing`, `networth-refreshed`, `networth-refresh-partial`, `networth-refresh-offline`, `networth-account-priced` | Refresh prices (canned answers): the button in the toolbar, there because the book's Prices switch is on (every other scene of that book has it off and shows no button); under way; done, with accounts carried forward; some symbols not priced; no answer at all; an account's page with "prices from" and a holding priced in another currency |
| `networth-crypto`, `networth-metal`, `networth-holding-coin`, `networth-holding-metal`, `networth-crypto-refreshed` | `demo_more::hoard()`: a crypto account's page (coins with their CoinGecko ids); physical gold and silver with the futures-price note; the holding dialog on Crypto and on Metal; a refresh in which CoinGecko refused |
| `overview-places`, `projections-places` | "Biggest changes" read by place; assumptions under place headings with their subtotal at the horizon |
| `networth-refresh-currency` | the one question Refresh prices still asks: the currency, from the list, in a book whose file doesn't say it |
| `networth-refresh-no-snapshot`, `networth-account-no-balance` | a refresh that repriced holdings in an account with no balance yet (no snapshot, Undo); that account's page (holdings, no balance recorded) |
| `networth-add`, `networth-add-next`, `networth-add-invalid`, `networth-edit`, `networth-add-credit` | Add account (empty / after "Add another" / inline errors), Edit account; Add account with a balance below zero typed (a card that starts in credit) |
| `networth-edit-unlinks` | Edit account on the household's Mortgage with Cash chosen: what goes with its links, said under Category before Save |
| `networth-liability-credit`, `networth-account-credit`, `overview-liability-credit`, `projections-liability-credit` | `demo_more::overpaid()`: the credit card $120 in credit, written "$120.00 credit" in the ordinary ink: Net worth's table (its change a fall in what is owed), the card's own page, Overview's biggest changes, Projections (held where it starts) |
| `networth-update`, `networth-update-replace`, `networth-update-invalid`, `networth-update-long` | Update balances: new, replacing a same-date snapshot, errors, 18 accounts (scrolls) |
| `networth-compare-year`, `networth-breakdown` | the table comparing a year apart across a closed account; the chart with assets and liabilities, hovered |
| `networth-snapshots`, `networth-delete-snapshot` | the Snapshots tab with one selected; delete confirm |
| `networth-saved`, `-empty`, `-partial`, `-entry`, `-linked-bills` (each `networth-saved…`), `networth-holding-cost`, `-cost-edit` | windows 30–35 and 75: Saved vs grew for Oct 1 – Nov 1; no amounts yet; some accounts unknown; Money in and out; the Visa's payments from its linked bills; Cost and gain; a holding with its cost basis |
| `networth-saved-no-snapshots`, `-one`, `-same`, `-reversed`, `-disjoint`, `-missing`, `-range`, `-archive-credit`, `-invalid`, `-zero`, `-snapshot-replace`, `-boundary`, `-adjusted`, `-link-existing`, `-link-replaces-net`, `-last-link` (each `networth-saved-…`), `networth-holding-cost-empty`, `-zero`, `-quantity`, `-invalid` | B4's other states |
| `networth-holdings`, `-kind`, `-vti`, `-balances`, `-empty`, `-account` (each `networth-holdings…`) | windows 51–56: Holdings by holding; by kind; VTI's own page; Review balances; no holdings; Where is the holding? |
| `networth-holdings-debts-only` | every holding belongs to an account made a debt: the empty state alone, no grouping control or second Add holding |
| `networth-holdings-balances-dates`, `-vti-unpriced`, `networth-holdings-no-assets`, `-one`, `-zero`, `-mixed`, `-metals`, `-kind-ticker`, `-price-differs`, `-foreign`, `-archived`, `-balanced`, `-unrecorded`, `-long` (each `networth-holdings-…`) | B8's other states |
| `expenses`, `expenses-empty`, `expenses-extreme` | Expenses with demo data / no bills / extreme amounts and dates |
| `expenses-utilities`, `expenses-2025`, `expenses-2024`, `expenses-new-year` | utilities only; a past year; the partial first year; January before any bill |
| `expenses-add`, `expenses-add-next`, `expenses-add-invalid`, `expenses-edit`, `expenses-delete` | the bill dialog: new, after "Add another" (stays open), errors, editing; delete confirm |
| `expenses-categories`, `expenses-category-edit` | the categories dialog; its add form |
| `expenses-tags`, `expenses-tags-menu`, `expenses-tags-none` | `demo_more::tagged()`: one tag chosen (its all-years total third in the strip); the Tags menu open with two ticked; a year in which the chosen tag has no bills |
| `expenses-add-tags`, `expenses-add-tags-create`, `expenses-add-tags-many` | the bill dialog's Tags field: a chip, a tag being typed and the list of matches under it (with the row that creates last); typed text that is no tag yet (only `Create`); eight chips, one 40 characters long, wrapping inside the field |
| `expenses-tags-long`, `expenses-tags-dialog`, `expenses-tag-rename` | the bill list's Tags column as chips (one bill with a 40-character tag and more than fit), the toolbar filter naming its one tag as a chip; the Tags dialog; renaming onto an existing tag (a merge) |
| `expenses-spending`, `expenses-period-menu`, `-rolling`, `-comparison`, `-dates`, `-invalid`, `-empty` (each `expenses-period-…`) | `model::household` (Home, Nov 20, 2026): window 13, Spending in 2026; 61–66: the period menu, the last 12 months, "Which dates are compared?" open, Choose dates, a reversed end, Jan – Mar 2024 with nothing in it |
| `expenses-period-full-months`, `-fixed`, `-one-day`, `-leap`, `-no-prior`, `-first-month`, `-tags`, `-utilities`, `-refund`, `-long`, `-date-incomplete`, `-filter-empty`, `-rollover`, `-outside` (each `expenses-period-…`) | B10's other states: 12 full months; fixed dates the next day; one day; from Feb 29, 2028; no earlier period; tracking began inside the period; a tag; utilities only; a net refund; 36 months (the chart scrolls); an incomplete Through; no tag match; the day after (a moving period moves); a bill added outside one day with no bill (the notice and Show bill above the empty state) |
| `expenses-payees`, `-list`, `-costco`, `-search-empty` (each `expenses-payees…`), and `-no-bills`, `-unnamed`, `-spelling`, `-net-refund`, `-ascending`, `-filtered`, `-no-prior`, `-tags`, `-empty-drill`, `-overflow` | 57–60: the Payees tab (58 is the same page scrolled: render a tall window), Costco's 14 bills under its chip, a search with no match; and B9's other states |
| `expenses-grid-rolling` | Month by category over the last 12 months: 13 months, each heading with its year |
| `expenses-budget-edit-next-year` | Set budgets for 2027 on Nov 20, 2026: "In 2026" counts bills through today over the months elapsed (a $900 Gas bill dated Dec 15 left out) |
| `expenses-budget-month`, `-year`, `-grid`, `-empty`, `-edit` (each `expenses-budget-…`), and `-invalid`, `-all-under`, `-over`, `-exact`, `-refund`, `-no-bills`, `-yearly-only`, `-partial`, `-bills`, `-bills-no-bills`, `-bills-ahead`, `-remove-last`, `-long` | 14–18: Budgets this month, this year, the grid, none yet, Set budgets; and B1's other states (`-bills`: Gas's November bill on Spending under its chip; `-bills-no-bills`: the same drill in a book with no bills at all; `-bills-ahead`: Gas's January 2027, a month that hasn't begun, on its first day) |
| `expenses-recurring`, `-first`, `-repeat`, `-log`, `-match`, `-loan-setup`, `-loan-due` (each `expenses-recurring…`), `expenses-linked-bills`, `expenses-mortgage-bill` | 23–27, 73, 74, 79, 80: reminders with Water due; no reminders yet with bills to repeat; Repeat a bill; Log bill prefilled; a Nov 3 bill that may match; a loan reminder from the EdLoan bill; the student loan due; the bill list with "Pays …" lines (render tall); Edit bill on the mortgage payment |
| `expenses-recurring-empty-book`, `-new`, `-invalid`, `-duplicate`, `-upcoming`, `-past-due`, `-blank-amount`, `-choose-bill`, `-choose-loan-bill` (Use existing on a loan's reminder: the question says the bill gains the link), `-choose-many` (every candidate listed, the loan's payment chosen: three rows at 860×560), `-no-match`, `-linked`, `-saved`, `-paused`, `-end-of-month`, `-delete`, `expenses-bill-no-debts`, `-loan-match`, `-loan-refund`, `-loan-archived` | B3's other states (the Overview rows, 28, 29, 76 and their variants, are phase 3) |
| `cashflow`, `cashflow-empty`, `cashflow-months`, `-income`, `-income-pay`, `-income-empty`, `-incomplete`, `-missing-loans`, `-log-bill`, `-unlinked-loan`, `-link-bill`, `-income-reuse`, `-month-detail` | Cash flow, 19–22, 67–72, 78: by month; the receipts; Add income filled from Alex's pay; no income; the student loan missing; three loans missing (the review); Log bill for it; a loan with no link; Link a bill; Add income with nobody in Pay; November's detail |
| `cashflow-review-loans`, `cashflow-income-source-suggest`, `cashflow-income-oldest`, `cashflow-income-drill` | two loans linked to nothing, under Loans without linked bills; "a" typed in Source with Alex suggested; the Income list oldest first; November's entries under a removable date chip (Sam's filter set aside) |
| `cashflow-income-new`, `-pay-single`, `-pay-check`, `-pay-unavailable`, `-invalid`, `-another`, `-duplicate`, `-edit`, `-delete`, `-filter-empty`, `cashflow-partial`, `-no-bills`, `-blank`, `-refund`, `-card`, `-bill-already-logged`, `-months-missing`, `-debt-credit`, `-link-empty`, `-period-future`, `cashflow-income-future`, `cashflow-quiet-months`, `cashflow-month-detail-newer` | B2's other states (`quiet-months`: income and a bill in September and November only, the other months four dashes; `month-detail-newer`: November's detail in a newer Money's book, Done without ↩) |
| `cashflow-schedules-empty`, `cashflow-schedule-new`, `-frequency`, `-from-pay`, `-twice`, `-invalid`, `-typed-first`, `-last-day`, `-end`, `-date-change`, `-delete` | windows 82, 84–88, 96–97, 106–108: Schedules empty with Start from Pay; New schedule blank, Frequency menu open, Alex filled from Pay, Twice a month, inline validation errors, typed-first duplicate confirm, Sam Last day, Edit with end date, orphan-skip confirm, Delete schedule confirm |
| `cashflow-schedules-recorded-one`, `cashflow-income-recorded-batch`, `-review`, `-marked`, `-edit-scheduled`, `-delete-scheduled`, `-dup-scheduled`, `-dup-different`, `cashflow-no-receipts` | windows 89–95, 120–121: quiet single and 3-payment review strips, `Just recorded` review batch, `From schedule` marks, Edit/Delete scheduled receipt, exact and different-amount duplicate checks, Income empty with future schedule |
| `cashflow-schedules`, `-december`, `-changed`, `-skipped`, `-no-pay`, `-ended`, `-newer`, `-empty-filter`, `cashflow-payment-change`, `-reset`, `-invalid` | windows 98, 101–105, 114–117, 119: Alex & Sam schedules + upcoming list, December month drill, Changed and Skipped rows with Undo, Change one payment (draft, `Use schedule` reset, past-date error), no Pay people, all ended, newer read-only book with overdue guard banner, empty filtered month |
| `cashflow-schedule-edit`, `cashflow-schedules-pay-changed`, `cashflow-schedule-edit-pay-changed`, `cashflow-schedules-pay-changed-newer` | Pay-linked schedules: Edit schedule with Fill from Pay bar and Unlink; Schedules row notice + `Update` when Pay changed; Edit schedule showing the changed Pay notice ready to fill; read-only newer book showing the notice with `Update` disabled |
| `cashflow-ahead`, `-trial`, `-revised`, `-late`, `-short-history`, `-no-bills`, `-empty`, `-invalid`, `-shortfall` | windows 99–100, 109–113, 118, 122: Next 12 months with average spending, $5,000 trial, revised year, About monthly spending popover + compact page 2, 3-month history without Expected, no spending history, no schedules, invalid negative trial, all-12-months shortfall |
| `settings-csv-snapshots`, `settings-csv-empty`, `settings-csv-foreign-credit`, `settings-csv-no-snapshots`, `settings-csv-save-cancel`, `settings-csv-unknown-outcome` | windows 48–49 and B7's other states: 204 balances from 18 snapshots; Bills in 2023 (none); a EUR book with a card $120 in credit (−120.00); no balances to export; the dialog after the save panel's Cancel; a write whose outcome can't be told |
| `settings-csv`, `expenses-csv-bills`, `expenses-bills-compact`, `settings-csv-readable`, `expenses-csv-filtered`, `-tags-notes`, `settings-csv-spreadsheet-text`, `-dates`, `-writing`, `-written`, `-failed`, `-permission`, `-full`, `-managed`, `-picker-error` | 46, 47, 77 and B7's bills states: Settings' Export CSV; the dialog from Spending in a book with a password; the compact list; and the export's other states |
| `projections`, `projections-empty`, `projections-extreme`, `projections-no-snapshot` | Projections with demo data / no accounts / extreme / no balances yet |
| `projections-single`, `projections-editing`, `projections-invalid` | one scenario; assumptions being typed; inline errors |
| `projections-cents` | one account overdrawn by 25 cents, Year by year: every compact figure reads "$0" in the ordinary ink |
| `projections-monthly-grouped` | a seven-digit monthly amount in two cells (one committed, one being typed), drawn `9,876,543` and right-aligned with its neighbours |
| `projections-invest`, `projections-invest-biweekly`, `projections-invest-empty`, `projections-invest-invalid` | "A regular investment": the owner's example ($1,500 monthly, 10%, 20 years); $700 every two weeks compounded monthly, hovered; nothing typed yet (an example); inline errors |
| `projections-invest-start`, `projections-invest-start-only` | a starting amount: $10,000 being typed (drawn grouped) with $500 a month at 7% for 10 years (the model's worked example, $105,681); $25,000 to start and no regular amount (a real answer, not the example) |
| `projections-goals-beyond`, `projections-goals-beyond-page` | a goal for Jan 2066 whose latest snapshot was deleted, so its month is 482 months on: the list says "Target past 40 years"; its page heads the columns "In Nov 2065" and "Gap at the end" and says the month is beyond the 40 years projected |
| `projections-inflation`, `-off`, `-rate`, `-empty` (each `projections-inflation…`), `projections-invest-inflation` | windows 36–40: Today's money at 3% ($1,154,509); off; the Inflation popover with 2.5% typed; no snapshot; the calculator in today's money ($601,281) |
| `projections-inflation-custom`, `-retirement`, `-invalid`, `-zero`, `-negative-worth`, `-archived`, `-stale`, `-stepper`, `-no-crossing` (each `projections-inflation-…`), `projections-invest-inflation-end`, `-empty`, `-no-snapshot` | B5's other states |
| `projections-goals`, `-empty`, `-add`, `-behind`, `-today` (each `projections-goals…`) | windows 41–45: the $1.5 million question and the three goals; no goals; Add goal; Emergency fund's page; the question in today's money |
| `projections-goals-no-snapshot`, `-no-assets`, `-question-invalid`, `-reached-now`, `-unreached`, `-invalid`, `-overlap`, `-archived`, `-on-time`, `-undated`, `-past`, `-edit`, `-delete` (each `projections-goals-…`) | B6's other states |
| `projections-rename`, `projections-delete`, `projections-breakdown`, `projections-archived` | rename / delete dialogs; 40 years, hovered; an archived account held flat |
| `pay`, `pay-second`, `pay-one`, `pay-empty`, `pay-what-if` | `demo_more::paid()`: a couple's Pay page on the first person / the second, both filing jointly in Oregon with federal and Oregon income tax worked out from the tables; one person with no lines yet; nobody yet; a what-if salary typed |
| `pay-typed` | `demo_more::paid_typed()`: the couple with every tax typed and no filing status (the page with nothing worked out) |
| `pay-joint-states`, `pay-joint-no-state` | both file jointly, Sam in California / with no state set: federal tax on one return, Oregon on Alex's pay alone, and the notes and the line under the payslip say which |
| `pay-tax-caveats`, `pay-tax-no-state-tax`, `pay-tax-needs-filing`, `pay-tax-next-year`, `pay-person-state` | worked-out income tax: a head of household in California (the single schedule, the state's caveat); a single filer in Texas (no state line, a note); a state set with no filing status (nothing worked out, a note); January 2027 (the 2027 federal tables, the 2026 state table standing in); Edit person with the State list open |
| `pay-add-person`, `pay-edit-person`, `pay-salary`, `pay-replace-salary`, `pay-line`, `pay-line-invalid`, `pay-bonus`, `pay-raises`, `pay-delete-person` | Pay's dialogs: add / edit person, change salary, a line (and its inline errors), a bonus, raises, delete confirm |
| `retirement`, `retirement-short`, `retirement-couple`, `retirement-setup`, `retirement-empty` | `demo_more::retiring()`: the plan works, with an earlier age offered; the money runs out; two people; a book whose page hasn't been filled in; a book with no accounts |
| `retirement-income`, `retirement-invalid` | the income dialog; inline errors under two dials |
| `retirement-partner-past` | a couple: you 56 retiring at 65, your partner 67 with "retire at 65" typed (retired now; it says so, and the earliest and Try name the same ages) |
| `retirement-partner-past-later` | the same couple spending $9,000 a month: the earliest is later ("13 years later, at 78, with your partner retiring now (at 67)", Try 78 & 67) |
| `retirement-partner-at-age` | a couple: you 65 with 65 typed, your partner 60 with 65 typed: your partner could retire now, and the earliest is 65 & 60 (Try 65 & 60) |
| `retirement-archived`, `retirement-untested`, `retirement-age-passed` | an archived account that still has a balance, in the tick-list; retiring at the end age ("Nothing to test"); 70 years old with "retire at 65" (retires now) |
| `settings`, `settings-currency` | Settings for Home with Nora and Theo listed (the Prices switch off, the explanations behind their "i"s, This Mac with Appearance, Text size, the time-to-lock and the log file) / the currency list open (a scene opens it at its top; pressed in the app it opens on the book's currency) |
| `settings-appearance-dark`, `settings-text-smallest`, `settings-text-largest`, `settings-log-copied` | This Mac's settings at work: Appearance set to Dark (drawn dark whatever `--theme` says); the smallest and the largest text size; "Copy log" pressed |
| `networth-headline-zero`, `pay-household-zero`, `cashflow-refund-zero` | a headline that reads "$0", in the ordinary ink: net worth −$0.25; a household taking home −$0.24 a year; a net refund of $0.25 under Spent |
| `notice` | the notice banner (a book kept aside) |
| `books-switcher`, `books-nora`, `books-nora-networth` | the switcher open over Home (the family's books each have an icon: Home the house, Nora the piggy bank, Theo the sprout); Nora (violet, no debts) on Overview / Net worth |
| `books-new`, `books-new-invalid` | New book (always an empty one): a name, colour, icon and optional password; a taken name |
| `books-import`, `books-import-numbered`, `books-import-renamed`, `books-import-reading`, `books-import-bad`, `books-import-locked` | Import a Money file: the preview (the file's own colour and icon on the tile, the name the book gets, what it holds, one button); a name that is taken, numbered ("Home 2"); a file name that can't be a book's, brought as near as can be; just chosen, being read; a file that isn't a Money file; an encrypted file (tile and name shown, its password asked for first) |
| `books-rename`, `books-delete`, `books-delete-open` | Rename "Nora"; Delete "Theo"; Delete the open book |
| `books-locked`, `books-locked-touch-id`, `books-locked-wrong`, `books-switcher-locked` | a locked book's screen; with Touch ID and a note that no fingerprint was given; a wrong password; the switcher with a locked book ("Locked", not counted) |
| `books-new-password`, `first-launch-password`, `books-password-set`, `books-password-change`, `books-password-remove`, `books-touch-id-offer`, `settings-encrypted`, `settings-touch-id-off` | New book with a password; the first-launch screen with one being typed (the second field, a mismatch, the warning); the set / change / remove dialogs; the Touch ID offer; Settings for an encrypted book (the Touch ID switch on); the same with the switch off |
| `settings-locked-book`, `settings-prices-on`, `settings-prices-info` | Settings with a locked book in All books ("Locked", Open); the Prices switch on; the "i" beside it open (what is sent and to whom) |
| `first-launch`, `books-migrated`, `books-empty`, `books-hidden-sidebar` | no book yet (a name, the colours, the icons, an optional password); the note after migrating; a new empty book (rose, the star); the switcher in the toolbar |
| `settings-backups`, `settings-backups-history`, `settings-backups-first`, `settings-backups-folder`, `settings-backups-offline`, `settings-backups-stop`, `settings-backups-password`, `settings-backups-delete`, `settings-backups-deleted` | Backups (windows 01–09): Settings' This Mac line (render a tall window: scenes don't scroll); the page with Home's eight copies, copying to Archive; a new Home with no history and no folder; Archive under review before Start copying; Archive unplugged, last copied 4 days ago; Stop copying; Remove 4 readable backups after a password; Delete Home with its copies staying until Jan 19, 2027; Cabin deleted, kept until Jan 3, 2027 |
| `books-first-launch-recovery`, `books-recovery-list`, `books-restore-locked`, `books-restore-preview` | windows 10–12: the first-launch screen with Restore a backup and Cabin's date; its list of deleted books' backups; restoring Home's Nov 20 copy (its password asked for), then its preview as Home 2 |
| `settings-backups-off`, `-pending`, `-choose-denied`, `-choose-managed`, `-copy-failed`, `-local-error`, `-loading`, `-list-error`, `-no-deleted`, `-remove-failed`, `-unreadable`, `-no-readable`, `-before-deadline`, `-rename`, `-first-checking` (each `settings-backups-…`) | the chapter's other states: no folder; a folder chosen, nothing copied yet; a folder that can't be written; Books chosen; a copy that failed; the save notice when a copy can't be kept; reading; the history unreadable; no deleted books; readable copies that couldn't be removed; a failed check after setting a password; nothing readable left; Cabin on Jan 2, 2027; Home renamed Household; the first extra folder being checked ("Checking folder…") |
| `books-restore-readable`, `-wrong-password`, `-missing`, `-damaged`, `-changed`, `-newer`, `-write-failed`, `-race` (each `books-restore-…`) | restoring: a readable copy; a wrong password; a copy gone; damaged; changed since its preview; from a newer Money; a new book that couldn't be written; numbered on to Home 3 |
| `books-newer-read-only`, `books-newer-unreadable`, `books-recovered-newer` | a newer Money's book, read-only (the line and Export a copy); one this build can't read (its page); a book an older Money set aside, put back |
| `goto`, `goto-typed`, `goto-page`, `goto-none` | Go to (⌘K): everything listed; "pay" typed (Pay, then Payees); "net w", with a row further down highlighted; nothing found |
| `networth-overview-one-cash` | one cash account and one snapshot: the two rings are the same whole circle, kept small in a large window (render `--size 2316x1417`) |
| `widgets`, `widgets-confirm` | every shared widget (the tag chips among them); the confirm dialog open |

To add one, append `("networth-compare", |s| { *s = App::scene(demo::data(), Route::NetWorth); s.networth.… = …; })`
to your `SCENES`. Name it `<feature>-<state>`. Scenes start from `App::scene`, so they use
`demo::today()` and have no store: they can never touch the real data file. Light and dark are
not separate scenes: pass `--theme light|dark` (the snaps script does both). Nor is the text
size: `MONEY_TEXT_SIZE=largest` (or `smallest`, `small`, `large`) in the environment renders
any scene at that size (`app::scene_text_size`; `./dev` passes it through). At the largest
size the app's smallest window is 1075×700, which lays out exactly as 860×560 does at the
default: render `--size 1075x700` for "the smallest window at the largest text" (860×560
at the largest size is a window the app doesn't allow, and its 688×448 points are fewer
than the screens were laid out for).
`app_tests::every_scene_renders_in_both_themes` builds every scene in both themes with strict keys,
so a broken scene fails `cargo test`.

### Headless UI tests

`networth/tests.rs` is the example to copy. The pattern:

```rust
use crate::testutil::{TempDir, focused_key, frames, node, press, runtime, shows_text, type_text};
let mut rt = runtime(App::scene(demo::data(), Route::NetWorth)); // real view/poll/keys/quit hook, strict keys
rt.frame(0.0);
rt.click("networth/add-account"); frames(&mut rt, 2);            // click by key, let it settle
type_text(&mut rt, "Joint Checking");                             // goes to the focused field
press(&mut rt, Key::Tab); press(&mut rt, Key::Enter);             // Tab moves; Enter submits a FormDialog
assert!(rt.state.networth.add.is_none());                         // inspect state directly…
let tree = rt.accessibility_json();                               // …or what's on screen:
assert!(shows_text(&tree, "$2,500.75"));                          // name, description or value contains
assert!(node(&tree, &format!("networth/account-{id}")).is_some()); // node by key
```

- Field help and errors are in a node's `description`, not its `name`; `shows_text` checks both
  (and `value`). An input's `invalid` state is on its inner `input` node:
  `node(&tree, "networth/add/balance").and_then(|n| node(n, "input"))`.
- To test saving, give the `App` a real store on a temp dir (`App::new(data,
  Some(testutil::store(&dir.0)), demo::today())`: the book "Home"), then `rt.state.flush()` and
  `testutil::saved(&dir.0, "Home")`. Book flows (`books/flow_tests.rs`) start as `main` does
  with `testutil::start(&dir.0, last)` and call `settle(&mut rt)` after anything that goes to
  the store's thread; answer file dialogs with `rt.resolve_file_dialog(Some(path))`.
- `rt.update(|s, tx| tx.focus("key", false))` focuses a field directly.
- `focused_key(&rt)` is the key of the focused element; `runtime_with(app, dark)` for dark.
- `testutil::tiles(&rt)` lists the book tiles on screen as `{colour id}/{icon id}`
  (`violet/piggy-bank`): a tile is hidden from the accessibility tree, so it carries a Rune
  `test_id` instead (duplicates are allowed, unlike keys). The chosen choice of an
  `icon_choice` is a tile too. `books/icon_tests.rs` is the example.
- A Trash that misbehaves: `Trash::Misreports(dir)` moves the file and says it failed (what
  the first Mac build did), `Trash::Pretends` says it moved it and didn't
  (`books/trash_tests.rs`). `store.vault().log()` (and `app.log`) is an in-memory log in
  tests: `log.has("…")`, `log.recent_text()`.
- Touch ID in tests: `Vault::scripted(true)` has a sensor; `vault.script_fingerprints(&[true,
  false])` are the next answers (none scripted: not given). `books/touch_id_tests.rs` has
  `unlock` and `relaunch` (which carries this Mac's "offer made" list over, as prefs do).
  `vault.refuse_deletes()` makes the Keychain keep what it is asked to delete.
- Copy `first_run_tests.rs` for a flow across screens (menu shortcuts, quit and reopen from a
  temp data folder), `keyboard_tests.rs` for focus checks.
- Pure logic (model, parsing, arithmetic) is tested without a runtime, in `*_tests.rs` beside the
  file (`#[cfg(test)] #[path = "foo_tests.rs"] mod tests;`) or `tests.rs` in a module directory.

## Shared widgets (`src/ui/`)

Built once on the kit so every screen matches. Use them instead of styling your own; if one is
missing something, add an option (additively) rather than forking it. `--scene widgets` shows them
all.

| Need | Use |
| --- | --- |
| Any amount on screen | `MoneyText::new(m, sym)` — tabular figures, end-aligned in the width you give it, negatives in the loss colour. `.change()` for signed, gain/loss-coloured deltas (`.good_when_down()` for debt and spending; combines with `.whole()`: `+$62`), `.muted()`, `.compact()` (`$1.25M`, `$2.5T`), `.compact_if_huge()` (compact only from ten billion up: what headlines and table cells use so extreme amounts don't overlap), `.whole()` (`$461,876`), `.style(..)`, `.align_start()` |
| An amount owed | `MoneyText::new(m, sym).owed()` (with any of the above) for a debt's balance or the liabilities' total: unchanged from zero up, and below zero (the lender owes you) written `$120.00 credit` in the ordinary ink, never a minus or the loss colour. `ui::owed_words(m, sym)` for labels and sentences |
| A change with its percent | `ChangeText::new(change, ratio, sym)`: plain coloured text in whole units, `↓ $3,517 · 0.8%` (`.good_when_down()`, `.style(..)`) — what the Open Book screens use. `DeltaBadge` is the older tinted pill (gallery only) |
| A headline figure | `StatCard::new(label, amount, sym).delta(..).caption(..).on_press(..)`; whole units unless `.cents()`, compact past ten billion. Put several in a `row().gap(16.0)` with `.grow(1.0).w(0.0)` each |
| The top of a screen | `TopBar::new(title).subtitle(..).scope(..).action(..).fixed_row(ui::view_row(key, tabs, scope)).over(page(k, key, sections))` (a `Screen`; the shell puts the bar in the window's toolbar and any fixed view row directly beneath it) |
| A titled block | `section(k, key, title, trailing, body)`: a card with a heading; `card(k)` for a bare card to lay out yourself |
| A book's marks | `ui::book::book_tile(k, color, icon, side)` (the coloured square with the book's icon; `glyph(icon)` is the drawing), `book_dot(k, color)`, `color_choice(k, key, chosen, pick)` (six swatches, radio semantics), `icon_choice(k, key, chosen, color, pick)` (the six icons in that colour, the chosen one the tile itself, ringed; radio semantics, keys `{key}/{icon id}`); `theme::book_ink(k, color)` for the colour itself. Always pass the icon of the book the tile stands for (`app.book_icon()`, `BookSummary::icon`, `BookFile::icon()`, `switcher::Entry::icon`, `Locked::icon`) |
| Nothing to show yet | `EmptyState::new(title, message).icon(..).action(key, label, handler)` (`.press_on_return()` opts its primary button into Return activation outside dialogs) |
| A form | `FormDialog::new(key, title).open(..).field(..).submit(label, handler).on_cancel(handler).build(k, layer)` — Enter submits, Esc/scrim cancel, Tab follows field order, first field focused on open; buttons keyed `{key}/submit`, `{key}/cancel`; `.description(..)`, `.error(..)`, `.width(..)`, `.footer_leading(el)` for a button at the footer's leading edge, `.secondary("Add another", handler)` for a second action that keeps the form open (Command-Enter runs it from any field or button, and both buttons print their key: ↩, ⌘↩), `.saved(Some(line))` for the green line naming what it just saved, `.cancel_label("Done")` once such a form has saved something |
| Typing an amount | `AmountDraft` in your `Ui`; `AmountField::new(&draft, sym).label(..).help(..).key(..).build(k, lens)`; on submit `draft.validate(sym, allow_negative) -> Option<Money>`. **Draws its thousands grouped as it is typed** (`ui::grouping`: the text itself never holds a comma of Money's; one the person types turns the drawing off). `AmountDraft::new(Some(m))` is prefilled `1234.50` / `-50.00` (drawn `1,234.50`), `::grouped` signed as the screens write amounts (`−50.00`, no comma), `::with_text(..)` for any text, `.set_text(..)` to replace it (focus kept, caret at the end). A grouped number pasted into it loses its commas (it reads the same). `.select_all_on_focus()` (Tab or autofocus selects a prefilled value), `.autofocus()` (focused when its dialog opens), `.bare()` (just the input, for lists that lay out their own labels; show `draft.error` yourself), `.placeholder(..)` |
| An amount or quantity in a field of your own | build the input with `.replace_ranges(ui::grouping::commas(&edit.text))` from the same `TextEdit` it shows; keep a `ui::grouping::Prior` beside that `TextEdit` and make `grouping::draw(&mut edit, &mut prior)` the one call wherever its text is set and in its `on_change` (`grouping::edit(text)` builds both, `grouping::set_text` replaces the text): it draws the grouping and takes a pasted grouping's commas out; prefill it without commas (`Money::format_plain`, or `format(..)` with its commas taken out) and measure what it draws with `model::grouping::drawn` (the bill and income amounts, the what-if salary, Projections' monthly cells and the investment amount, Retirement's spending do this) |
| Typing text | `TextDraft` in your `Ui`; `LabeledInput::new(&draft, label).key(..).build(k, lens)`; on submit `draft.require(message)`. `.number()` for a quantity (a holding's shares): drawn grouped as typed like an amount |
| Picking a date | `DateDraft::new(app.today)` in your `Ui`; `DateInput::new(&draft).label(..).build(k, layer, lens)`; `draft.validate() -> Option<Date>` (kit `DateField`, YYYY-MM-DD with a calendar) |
| Choosing from a list | kit `Select` with a `SelectState` in your `Ui` (`add_account.rs` shows it); `SegmentedControl` for 2–4 options, picked with `.on_pick_now(..)` (`crate::instant::PickNow`; clippy refuses `on_pick`) |
| Destructive confirm | `ConfirmDialog::new(key, title, consequence).open(..).confirm(label, handler).on_cancel(handler).build(k, layer)`; `.body(el)` for content under it (Delete book's goes/stays), `.cancel_is_default()` so Return is safe, `.confirm_enabled(..)`, `.width(..)`. `FormDialog::submit_enabled(..)` turns its button off (nothing to import yet, a job under way) |
| Charts | `Plot`, `MonthBars`, `MoneyLineChart` / `MoneyBarChart` (below); `ui::graphics::{split_bar, sparkline, mini_bars}` for small pictures |
| Growing lists (bills, snapshots) | kit `Table` (see `crates/rune-kit/examples/table.rs`); render amount cells as `Cell::el(MoneyText…build(k).w_full())` |
| A tag | `ui::chip::chip(k, label)`: a small neutral pill, the same wherever a tag is named. `Chip::new(label).max_width(..)` (a long name ends in an ellipsis), `.shrink_to(min)` (gives way in a crowded table cell, never to a stub), `.on_remove(key, handler)` (an "x": a named button, not a Tab stop). Unkeyed root: key the ones you list |
| An explanation kept off the page | `ui::info::info_tip(k, layer, key, "About …", words, open, set)`: a small "i" button (named, its whole text as its accessible description) that opens a note beside it; Space/Return open it, Escape closes it. Settings keeps one open id in `settings::Ui::info` (`settings::info`) |
| Buttons | `ui::buttons::primary` (the screen's main action, last in the header), `secondary` (other header actions, before it), `section_add` ("New …" in a section, with a plus), `section_action` / `row_edit` (small neutral pill for a section heading's or a row's actions), `back` (ghost toolbar back link with chevron), `row_danger` / `section_danger` / `form_danger` + `build_danger` (tinted red pill with red border for destructive row/section/form actions), `build_danger_solid` (solid red pill with white ink for acting destructive or overwriting buttons: `ConfirmDialog`, `FormDialog::danger_submit`). Icons with the kit's `.icon(&icons::X)`. **No button or link in the window ends in "…"** (the owner's call, 21 December 2026: `Edit`, `Delete`, `Update balances`), whether or not it opens a dialog; the Mac menu bar's items and rows of a menu or list ("Choose dates…", "New book…") do when they ask for more, and so do words for work under way ("Importing…"); `app_tests::every_scene_renders_in_both_themes` checks every scene's buttons |
| How wide a section is | `ui::section_body_width(cx.window_size().0, sidebar_width)`, `ui::page_width(..)` (approximate) |
| Icons | `ui::icons::*` (16-point line icons; add new ones there) |
| Colours | `ui::gain(k)`, `ui::loss(k)`, `k.c.*`; `ui::theme::card_fill(k)` for custom cards, `theme::tint(k)` for total rows and footers; text styles `theme::HEADLINE`, `TILE_FIGURE`, `CARD_LABEL`, `TOOLBAR_TITLE` |

`lens` is a closure from `&mut App` to the draft, written inline:
`|s: &mut App| &mut s.expenses.form.amount`. Typing in a field clears its error; `validate`/`require`
set it. While a dialog's form is `Option<Form>` in your `Ui`, reach it with
`s.expenses.form.get_or_insert_with(Default::default)` in lenses (see `networth/add_account.rs`) so
a late event can't panic.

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

## Conventions

- **Theme.** `ui::theme::kit(dark)` builds the kit from Money's palette (`Kit::from_palette` with
  a warm off-white / blue slate ground and a calm blue accent), with `success`/`danger` replaced by
  the gain green and loss red and `warning` by an amber, each tuned per theme. Cards are white on
  the light page and a step lighter on the dark one; the window ground behind the sidebar
  (`k.c.bg_deep`) is a step darker in dark and greyer in light than the page, so the two read
  apart. Buttons through `ui::buttons` (Contrast primary, Neutral secondary and small Neutral
  section/row actions, tinted red for destructive entry actions on rows/sections/forms, solid red
  for acting destructive or overwriting buttons); dialogs' own buttons come from
  `FormDialog`/`ConfirmDialog` (Neutral Cancel, solid red destructive confirm / `danger_submit`,
  tinted red in `ConfirmDialog::apart`).
- **Wording.** Screen and section titles, buttons, headings and dialog titles in sentence case
  ("Update balances", "Add bill"); native menu items in Mac title case ("Update Balances…").
  Table column headings in sentence case, never all caps. Empty states name the next step and
  their button does it directly (Projections' "Update balances" opens the form on Net worth).
- **Amounts.** Display with `MoneyText` or `Money::format*`; never format cents yourself. Liabilities
  are positive amounts owed, shown without a minus. A drop in a liability or in spending is good:
  use `good_when_down`. The display minus is U+2212 (`−`); parsing accepts it and `-`.
- **Dates.** `app.today` for "today"; `Date::short()` (`Nov 1, 2026`) in text, `month_year()` /
  `month_short()` for chart labels, `iso()` only for storage.
- **Arithmetic** belongs in `model/` as pure functions with tests; views only format and lay out.
- **Numbers typed group as they are typed** (the owner's call): any new field where an amount
  or a quantity is typed uses `AmountField`, `LabeledInput::number()` or `ui::grouping` (the
  Shared widgets row). The grouping is drawn; never put a comma into a field's text.
  Years, ages, percentages, dates, tickers and searches are not grouped.
- **Switches are instant** (the owner's call): a new page, view, tab, person or grouping is
  part of `instant::Shown`, and **every handler that can change it lands its own commit**
  (`instant::switching(..)` around a press handler, `s.land_switch(tx)` at the end of any
  other; segmented controls pick with `on_pick_now`). `App::unlanded` counts one a handler
  missed; extend `instant_tests.rs` (real clicks with a key let go in the same frame) for a
  new switch. Don't give a page or view its own transition.
- **A toolbar's context control** (the button after the title and its divider) is the same
  control in every view of a screen (`expenses::period::trigger` for Spending's period and
  Budgets' year), so nothing beside the title moves when the view changes.
- **Ids, not indices**, in keys, closures and UI state.
- **No `unwrap`/`expect`** on anything derived from input or the file; tests may panic freely.
- **Files** under ~500 lines; tests in a sibling `*_tests.rs` or `tests.rs`.
- **New schema fields** go in with `#[serde(default)]` **and raise `model::LEVEL`** (no version
  bump); don't rename or remove fields. A build that knows a lower level opens the book
  read-only and writes nothing (`books::guard`), so nothing it doesn't know is dropped.

## Data rules

- Amounts are `i64` **cents**. Never store or sum money as floating point. Projections compute in
  `f64` and round to cents at the edge.
- Liabilities are stored as positive balances owed; net worth = assets − liabilities.
- Dates are calendar dates (`YYYY-MM-DD`) in local time, no time-of-day.
- The saved file is JSON with a top-level `"version"` (2) and `"level"`. Unknown fields must not
  make loading fail destructively: if a file cannot be parsed, keep it (rename to a
  `.corrupt-<timestamp>` copy), tell the user, and start empty. Never silently overwrite data
  that failed to load. A file from a newer Money is never set aside: it opens read-only, or
  when it can't be read at all is shown as such, and is never written.
- Saves are atomic (write a temp file, then rename), read back before the rename, and keep the
  version they replace in the history on this Mac (the day's first change).
- One copy of the app writes a data folder at a time.
- Deleting an account that has snapshot history archives it instead, so history stays intact.
- **One file per book**, `<data folder>/Books/<Name>.json`; the folder is the list (no index).
  Nothing ever replaces a file that holds another book. A deleted book's file is *moved* to the
  Trash, never deleted.

How the code implements these:

- `Money` is `i64` cents (`serde`: a plain number). `Money::from_units_f64` is the one way back from
  `f64` (rounds half away from zero). `Money::parse(text, symbol)` accepts `1234.5`, `1,234.50`,
  `$1,234.50`, `-50`, `−$50`, `($50)`, the symbol before or after; it rejects anything else with a
  `ParseMoneyError` whose `Display` is the inline message.
- `Date` wraps `chrono::NaiveDate` (saved as `"YYYY-MM-DD"`); `Date::today()` is the local date and
  only `main` (for `App`'s constructor) and the real app's `poll` call it: `App::roll_date`
  moves `app.today` on when the calendar date has changed, so a refresh or a balance recorded
  after midnight goes under the new day (one snapshot per day). Scenes and tests never roll.
- Ids come from `Data::new_id()`, one counter across all record kinds; never reused while a
  record holds it. A file may hold any id up to the top of a `u64`: none is damage.
  `normalize` moves `next_id` past every id in use, saturating at `u64::MAX`; `new_id` counts
  on from `next_id` and, with no room left (`next_id` at the top), hands out the largest id
  no record holds, worked out afresh each call (every caller puts its record in the book
  before asking again). Nothing panics, wraps or hands out an id a record holds.
- Snapshots stay sorted by date, one per date: use `Data::upsert_snapshot` (replaces that date's)
  or `Data::record_balance` (one account; carries the others forward). A snapshot holds one
  balance per account: `normalize` keeps the last of two a hand-edited file gives. `Data::delete_account`
  archives an account with history. `Data::normalize` restores the invariants after loading.
- The data folder is `$MONEY_DATA_DIR` or the platform data folder (`~/Library/Application
  Support/Money/` on macOS); books are `Books/<Name>.json` in it (`books::folder`), Settings
  shows them all. A book's name is its file's name: `model::book::check_name` refuses empty,
  over 40 characters, `/`, `:`, `\`, control characters, a leading dot, and a name another
  book has ignoring case (a Mac's disk ignores case). Its colour (`settings.color`, one of six
  `BookColor`s, read leniently: unknown means blue), its icon (`settings.icon`, one of six
  `BookIcon`s, read the same way: missing or unknown means the book) and currency (`settings.currency_code`
  and `settings.currency_symbol`, one of `model::currency::CURRENCIES`, always set together
  by `Data::set_currency`) are inside it. A file with no code still loads (`Data::currency`
  is then `None`): Settings shows no currency chosen and Refresh prices asks for it.
- **An encrypted book** is one JSON envelope (`money_encrypted`, the KDF settings and salt,
  the colour, the icon, a nonce, the ciphertext, a checksum): see `books/ENCRYPTION.md`. The
  colour and the icon are all that is readable of a locked book (both authenticated, both
  written from the book at every save: `folder::file_bytes` is the one place that seals); an
  envelope with no icon reads as the book. The checksum
  tells damage (the corrupt-file rule) from a wrong password (nothing renamed, said under the
  field). A locked book is never set aside, summarised or written. The Keychain holds the
  book's key, never its password, through `rune::credentials` (`vault.rs`); tests and scenes
  get an in-memory vault (`Vault::memory` / `Vault::scripted`) and can't reach the real one:
  only `main` passes `Vault::system` to `App::start_with`. The store's thread holds this
  session's keys (`keys.rs`) with each book’s last activity and window and knows which book is
  on screen: that one is locked by the app's timer (after saving), every other one by the
  store when its time is up (a shared Rune wake, listing, opening or when the time-to-lock
  is changed: `Job::Expire` carries the setting as it was made, so a shorter time made longer
  again a moment later has still locked them; its Keychain window goes with
  its key, so a longer setting afterwards doesn't open it again). A file this session has known as
  encrypted is never written readable by a save or an export, whatever is at its path; a
  failed write leaves no temp file. An imported encrypted file gets a salt and key of its
  own from the same password (the Keychain's items are named by salt). An imported book,
  encrypted or not, starts with its Prices switch off, whatever the source's was.
- **The format guard** (TODO item 13): `VERSION` is 2, so builds from before the guard (which
  know only 1) set a book this build saved aside as "from a newer Money" rather than open it
  and drop what they don't know. `LEVEL` (the file's `level`, 0 in a file from before) goes
  up whenever a build adds something to the file (it is 8: 1 the guard itself, 2 budgets,
  reminders, receipts and "Pays debt", 3 amounts between snapshots, holding costs, goals and
  an inflation rate, 4 a reminder's answers kept from an earlier schedule,
  `Reminder::earlier`, 5 a regular investment's starting amount, `InvestPlan::start`, left out
  of the file while it is zero, 6 recurring income schedules `Data::income_schedules` and
  `Receipt::scheduled_origin`, both omitted from JSON when unused, 7 a schedule's remembered
  Pay origin `IncomeSchedule::pay_link`, omitted from JSON when unset, 8 per-account net worth
  group/class/split overrides `Account::breakdown`, omitted from JSON when empty/default). A book whose level is above this build's
  opens read-only (`Data::is_newer`): a line under the toolbar says so with "Export a copy"
  of the file's own bytes (`Job::ExportRaw`), `App::edit` changes a throwaway copy, toolbar
  actions and the menu's add commands are gone, prices can't be refreshed, and nothing is
  written (`write::to_bytes` refuses it, whoever asks). A file of a higher version, or a
  newer level this build can't parse, is `Opened::Newer`: left as it is, never set aside,
  shown as a page of its own ("Open this book in a newer Money to see all its data.") with
  the same copy. Every file written is stamped with this build's version and level; an
  older book becomes this build's at its next save.
- **Books set aside by older builds** (`books::recover`, at every start): a
  `<Name>.json.corrupt-<stamp>` this build can read (a plain book that parses, or an
  encrypted one whose envelope is whole) is put back as `<Name>.json` when nothing has that
  name ("Put Home.json back in Books."); with the name taken it stays where it is, and that
  is said ("Home.json is already in Books. The other file was left where it was."). The
  newest of several is the one considered. A damaged file stays aside.
- **The corrupt-file rule, per book** (`books::folder::open`): a file that can't be parsed or
  has no version is renamed to `<Name>.json.corrupt-<YYYYMMDD-HHMMSS>`
  (never overwritten; no longer a `.json`, so no longer a book) and the app says so and opens
  another book. One that can't be read or renamed is left alone and not opened. Listing never
  changes a file: an unreadable book shows "Unavailable" and contributes nothing to the total.
  **A book is parsed straight from its bytes into `Data`** (`folder::parse`), never through a
  `serde_json::Value` (that took three times as long: about 4.6 ms against 15 for ten
  years of a heavy user's data, and several times the book's size in memory).
  `books::sniff` reads the top level first, building nothing, so the rules that come before
  the contents still do: a newer version is "newer" whatever is in it, a file with no
  version is damaged or not Money's by its sections, an encrypted file is told from a plain
  one. **That pass checks every value as a `Value` would** (`sniff::Checked`: text that is
  UTF-8 with no lone surrogate, numbers that fit, nesting no deeper than serde_json goes):
  `serde_ignored` reports unfamiliar fields even within records before defaults can
  silently replace data. Version 2 rejects those fields and levelled books require the
  six core sections. Version 1 accepts its old extensions. Newer levels stay read-only
  and a higher version stays untouched. Never expose field contents in errors or logs.
- Writes use a private file beside the book (`.<file>.<pid>-<n>.tmp`, created exclusively),
  fsync and read-back (and once a name is published by a rename, an exchange, a hard link or
  a new file, its folder is synced too: `write::sync_dir_of`, for books, exports, moves, the
  history's copies and its catalog; a folder sync that fails after the file is in place is
  logged by the store's thread, never reported as a failed save), including decryption and comparison with the intended document.
  `books::revision` tracks the device, inode and SHA-256 digest read on open or last written.
  Listing the folder never refreshes that baseline. History gets the checked bytes.
  Open a regular file in Books. A symbolic link to a book is refused so that a save
  can't replace the link or follow it to an unexpected file.
  An atomic exchange keeps the displaced file until its identity and bytes have also
  been checked. A mismatch rolls back. A volume without exchange support fails safely.
  New books use a hard link or exclusive rename. Recovery copies must be outside Books
  and the local history. On volumes lacking both operations, an external copy uses
  exclusive creation and a second read-back. An interrupted direct write may leave an
  incomplete external copy. Startup sweeps ordinary temp files and flags interrupted
  `.exchange` files for inspection because they may hold the only copy of outside edits.
  Tests can force writes to fail with a directory at `<file>.tmp`.
- **One writer** (`books::single`): `main` takes `std::fs::File::try_lock` on
  `<data folder>/.money.lock` before reading anything and holds it until the process ends;
  a second copy shows the native alert "Money is already open" / "Use the other Money
  window to open your books." (OK) and quits. An I/O error taking the lock opens the folder
  read-only. The store refuses writes, including history maintenance. Startup skips
  migration, cleanup and moving damaged books. The usual Mac log records the lock
  error. A log redirected inside the folder stays in memory.
- **Backups** (`backups::history`, `backups::extra`, on the store's thread): see the product
  spec's Backups. `<data folder>/Backups/<book folder>/<YYYY-MM-DD HHMMSS>/<Name>.json`, each
  copy the book's file byte for byte (encrypted as it was that day, or readable), with
  `Backups/catalog.json` (this Mac's, never in a book): which folder is which book (names
  compared ignoring case; a renamed book's folder is renamed with it; a new book with a
  deleted one's name gets a folder of its own, `Cabin 2`), each book's colour and icon,
  when a book was deleted, the extra folder (`path`, `since`, `last_ok`, `failure`,
  `pending`) and every extra folder ever used. A catalog that can't be parsed is set aside
  and made again from the folders: only a folder holding copies in Money's own shape is
  taken as a history, named from its newest copy (a renamed book keeps its history), and it
  counts as deleted that day only when Books could be read and has no such book; the notice
  strip says once that the list was made again and that an extra folder must be chosen
  again (`backups::actions::REBUILT`). **What Money removes** (expiry, pruning, readable
  copies after a password): only a copy it identifies (`<one plain folder>/<stamp>/<file>.json`,
  `history::plain_copy`), then that copy's folder and the book's only when empty; a
  catalog's folder names are checked to be one plain path component inside Backups
  (`plain_folder`), so a damaged catalog naming `Books`, `..` or a path removes nothing. A
  book's newest copy is always kept, however old (`model::retention`). Inside
  `revision::replace`, the backup and catalog are staged and synced after read-back.
  The daily copy and extra-folder queue become visible only after checking both files
  exchanged. A failed replacement rolls them back. Pruning waits for success.
  If the copy can't be kept the save fails with "Money couldn’t keep a backup of
  {book}. Check free space and try
  saving again." (or, when the Backups folder can't be written, "…it can’t write to its
  Backups folder. Check the folder’s permissions and try saving again.") and the book's
  file is untouched. Ordinary saves can still keep a copy without the catalog. If the
  catalog can't be read, setting a password on a plain book must stop before making a
  readable copy in what may be a deleted book's folder.
  **At quit the owner's edits outrank the history**: a save that
  fails only because the copy can't be kept is written anyway (read back as always), the
  log says so, and the next launch's notice says the version it replaced wasn't kept
  (`Store::flush_quitting`, `view_prefs::unkept_words`). The extra folder is probed and
  written by a thread of its own (`extra::run`, answers back through the store's queue,
  `Msg::Folder`): no save or job waits on a slow or hung mount, and listing the history
  never probes a folder it merely remembers. Copies waiting for it follow a rename; one
  that can't be read stays waiting, one gone from this Mac is dropped. Temp files a crash
  left in the history are swept at start (not in the extra folder: another Mac may write
  there). The copy's time is the vault's clock in local time (`Worker::local_now`), so
  tests move it.
- **Migration** (`books::migrate`, run in `main` before the event loop): `money.json` from before
  books is parsed (unparseable: the corrupt-file rule, no book made); its exact bytes are
  written as a new `Books/Home.json` (`Home 2.json`… if Home exists with other contents; reused
  as is if it holds the same bytes, which is a move cut short), read back and compared, and only
  then is `money.json` renamed to `money.json.before-books` (kept). At every point either
  `money.json` is untouched or a verified copy exists, and the next launch finishes the job.
  If that last rename fails, `Books/.money-json-moved` records the old file's fingerprint, so
  later launches only retry the rename and never copy the same file in again as "Home 2".
- **Trash** (`books::trash`): on macOS `-[NSFileManager trashItemAtURL:resultingItemURL:
  error:]` called from the app's own process through `objc2-foundation`'s safe binding
  (Finder's Move to Trash, Put Back works; no permission is needed for the app's own file);
  on Linux the freedesktop Trash; in tests `Trash::Folder(dir)`. Always a rename/move, never
  a delete, and no delete fallback. **Whether it worked is what is true on disk afterwards,
  not what the call said**: a file gone from its place was moved (the first Mac build's
  `osascript` moved it and then reported a failure, so a delete that had happened was called
  failed and the book stayed listed), one still there wasn't, and the user is told. What the
  call answered goes in the log either way.
- **Import** (`books::folder::inspect`, `import`, `import_name`): the file is read and
  summarised before anything is created (accounts, snapshots and their range, bills, net
  worth, last saved, its colour and icon); `ReadError` says "This isn't a Money file" /
  "Money couldn't read this file" / "This file is from a newer Money" (what was wrong with
  its JSON is said in fixed words with the place in the file, `crypt::json_fault`, for a
  book and for an encrypted file's readable part alike: never serde's own message, which
  quotes the value it didn't expect, and these words reach the log). The book's name is
  the file's (`model::book::name_from_file`: as it is when that can be a book's name, else
  the nearest that can: slashes and colons to spaces, leading dots gone, cut at 40,
  "Imported book" for nothing), numbered on when a book has it (`numbered_name`: "Home 2",
  and a taken "Home 2" goes to "Home 3"). The import re-reads the source and writes a new
  book that keeps the file's own colour and icon; if a book took the name in the meantime
  the store counts on rather than fail, and never writes over a book. The source is never
  changed. A file that was encrypted when its preview was shown and isn't when Import is
  pressed is refused (the preview promised a book that keeps its password): the import is
  sent with the password that opened the preview (`ImportBook::opened_with`), whatever is in
  the field by then, and a file chosen again starts with nothing typed for it. The preview
  goes when the open book locks: it may show what an encrypted file holds; a file picked
  after the lock (the Open dialog was still up) opens none. An export (Settings › Export a copy) is refused inside the Books folder,
  writes through a temp file with a name of its own (`folder::export`: the destination
  folder isn't Money's), and only ever writes the book it was started from
  (`books.epoch`).
- **Tax tables** (`model::tax_tables`; nothing fetched by the app; a book holds only each
  person's filing status and state, `Person::filing` and `Person::state`, which Pay reads
  them with).
  `federal(year, Filing)` gives a year's schedule and standard deduction; `state(year, "CA")`
  gives `StateTax::Wages(table)`, `StateTax::NoWageTax { capital_gains }` (nine states;
  Washington's capital gains table is kept apart from wages) or `Err(Unavailable::
  NotPublished { latest })` / `NotBundled` / `UnknownState`; `Schedule::tax(taxable)` is the
  tax in cents, summed exactly (rates are parts per million) and rounded once, half away
  from zero. A state's standard deduction and exemptions are `Allowance::Deduction`,
  `Credit` (taken off the tax, not the income) or `None`. Sources, recorded in each file
  with URL, day fetched and SHA-256: **federal** from PolicyEngine-US's parameter files
  (AGPL-3.0; only the statutory figures, in our format), every figure checked in
  `spot_tests.rs` against Form 1040-ES (2025, 2026), Rev. Proc. 2025-32 (2025's standard
  deduction, which the 2025 form prints at its pre-OBBBA amount) and Rev. Proc. 2026-35
  (2027); **states** from the Tax Foundation's yearly spreadsheet (CC BY-NC 4.0:
  attribution, non-commercial only), which is *as of 1 January*, so a state that indexes
  later in the year carries the year before's brackets (California and Idaho, checked
  against their own schedules) and mid-year laws are missing; what was found is in each
  year's `caveats` (`tax_tables::caveats`). The sheet's footnotes are kept verbatim per
  state and not computed: local taxes, credits, phase-outs, recapture, payroll taxes.
  **Yearly:** add the year to `FEDERAL_YEARS` and the new spreadsheet to `STATE_SOURCES` in
  the script (or try one with `--state 2027=URL`), run it, read the diff, and add the new
  year's figures to `spot_tests.rs` from the primary documents. The script stops at
  anything it doesn't recognise (a moved column, a new kind of cell, a year without a value
  of its own) rather than guess. A workbook's sheet must be named for the year; a lone
  sheet with another name is taken only for a year listed in `UNNAMED_SHEET` (2025's is
  "Sheet1"), so last year's file can't be published as this year's. `--check` writes
  nothing, the download cache included, and fails if the files would change; an unchanged
  source keeps its "fetched" day, so a rerun gives no diff.
- **The log** (`src/log.rs`): `Money.log` in `~/Library/Logs/Money/` (`$MONEY_DATA_DIR/Logs/`
  when that is set; `$XDG_STATE_HOME/Money/` or `~/.local/state/Money/` on Linux), one line
  per event with a local timestamp to the millisecond, set aside as `Money.1.log` at 1 MB
  (two files at most). Written by a thread of the log's own; `Log::line` only formats and
  hands over, and a log that can't be written is dropped without a word. The newest 400
  lines (with the tail of the file from before this launch) are kept in memory for "Copy
  log". In it: the app starting (version, build, system, appearance, text size, data
  folder, what opened), every store job and its outcome with the full error text, saves
  that fail (once each) and recover, the Trash call's raw answer and whether the file was
  still in place, every Keychain and Touch ID call and what it answered (with
  LocalAuthentication's code and words), price refreshes (how many asked of which service,
  answered, repriced, and each kind of failure), file choosers and Finder reveals that
  failed, a panic. **Never in it:** passwords, keys, salts, what a Keychain item holds,
  amounts, balances, account names, ticker symbols, payees or notes. Book names and file
  paths are. Only `main` makes a `Log::file`, and only for a real window: scenes have
  `Log::off`, tests `Log::memory` (through the store's vault, which carries the log to the
  store's thread).
- A new file holds the 13 default categories and the three default scenarios (each with a
  `ScenarioPreset`, which supplies rates for accounts the user hasn't configured:
  `Scenario::assumption(&account)`). Rates are basis points (`annual_rate_bp: 725` = 7.25%).

## Product spec

**Net worth.** (Per book.) Accounts are assets (cash, investments, retirement, property, vehicle, other) or
liabilities (mortgage, loan, credit card, other). "Update balances" opens a form listing every
active account, prefilled with its latest balance, with a date (default today) and optional note;
saving records a **snapshot**. One snapshot per date: saving again on the same date replaces it.
A balance may be below zero wherever one is typed (Add account's opening balance as well as
Update balances): an overdrawn account, or a debt in credit (a card paid over). A liability
below zero is the lender owing you: it is written as a credit ("$120.00 credit") in the
ordinary ink, never with a minus or in the loss colour, and it raises net worth.
The screen shows current assets, liabilities and net worth; the change since the previous snapshot
(amount and percent) in total and per account; a net-worth-over-time line chart above what its
five tabs show, or beside it in a large window (**Overview**, **Accounts**, **Snapshots**,
**Saved vs grew**, **Holdings**); and the
snapshot history with edit and delete. **Overview** is the default first tab: for the latest
snapshot it shows **Liquid**, **Investable** and **Total** net worth (with a one-line summary of
the active debt rule and clickable drill-down pages showing the exact equation and every
contributing account) plus **Assets by class** as two rings (**All assets** and **Liquid
assets**) paired with one shared table whose rows drill into each class's contributors and
reconcile any split accounts. Every account starts from its category's default tier and asset
class and can be overridden in **Net worth choices** (from **Review accounts** or inline inside
Add/Edit account), including a fixed percentage split (`1..=9999` bps) of a mixed asset account
into a second distinct class (with `Commodities` available as an asset class). When comparing
earlier snapshots, Overview clearly labels the latest snapshot's figures and repeats Total net
worth on the latest snapshot alongside Liquid and Investable. **Accounts** is the compare view
for any two snapshots (default: latest against the one before), listing each account's balance
in both, the difference, and totals.

**Places.** An account may say where it is held ("Held at": Fidelity, a bank, a wallet): a
name on the account, nothing more, offered again under the field once used. When any active
account names one, Net worth's table lists Assets and Liabilities each under place headings
with a subtotal in both snapshots and the change (a heading folds its accounts; a bank with
savings and a mortgage shows in both halves and is never netted; accounts with no place sit
under "No place", last). Update balances, Projections' assumptions and Overview's "Biggest
changes" (a By account / By place switch) follow the same groups. A book that names no
places looks as it did.

**An account's page and its holdings.** A row of Net worth's table opens the account's own
page (keeping Net worth's fixed tab row; back with "‹ Accounts", or "‹ Holdings" when opened
from Holdings, or via the tabs or sidebar): its balance and change, its balance over time,
"Edit account", and for an asset what it holds. A holding is a ticker and a number of shares
(fractions allowed, with an optional value today from a statement), or without a ticker a
name and an amount. Whatever the holdings don't account for is Unallocated, worked out, never
typed and never negative; the total row is the balance. Holdings that come to more than the
balance are allowed and shown in amber (a note, a piece of the bar, their own row), and one
button records their total as today's balance. Holdings are the account's current make-up
(`Data::holdings`), not part of snapshots.

**Crypto and metals.** "Crypto" is an account kind whose place ("Held at") is the exchange or
the hardware wallet, so it groups like everything else. A holding can be a coin, picked from
a list bundled with the app that shows and stores its CoinGecko id, with how many; or
physical metal (gold, silver, platinum, palladium) with a weight in troy ounces or grams,
priced from the front-month futures symbol (`GC=F`, `SI=F`, `PL=F`, `PA=F`). The screen says
that this is the futures price, close to but not the spot price, and that coins and small
bars carry a premium the app doesn't know; the value can be typed instead. Metal held as a
fund is an ordinary ticker. Both are refreshed by the same button, under the same Prices
switch, with the same "as of" time and failure states.

**Refresh prices.** Settings › This book has a **Prices switch, off until the owner turns it
on**; turning it on is the agreement to both services (Yahoo Finance for tickers and metals,
CoinGecko for coins), and there is no dialog afterwards. What is sent and to whom is behind
the "i" beside the switch. **While the switch is on**, a button on Net worth and on an
account's page (when the book holds anything a price can be fetched for) asks Yahoo
Finance's chart endpoint for each ticker's price and CoinGecko's simple price for every
coin at once, off the UI thread, and can be stopped; with the switch off there is no
button and nothing can be sent. Turning it off stops a refresh under way: no other
request is made, and what the one already out answers is dropped, so nothing is repriced
or recorded in a book whose switch is off.
The book's currency is the one chosen in Settings and isn't asked
for; only a book whose file names none (or one outside the list) is asked, from the same list
of thirty, never free text (the list starts on what its symbol settles, if anything). Holdings of debts and of archived
accounts are neither asked for nor repriced (and the button isn't on their pages). Answers
that land while Update balances or a holding's form is open wait until it closes, and are
applied in the currency the refresh was started with, never one guessed afterwards. A holding priced in the book's currency becomes shares times price; one
in another currency is left as typed and says so. A refresh that priced something is the
day's snapshot (a later one the same day replaces it): a balance typed by hand that day
stands, other accounts with repriced holdings move by what their holdings moved, and the rest
are carried forward and labelled so rather than shown as a $0.00 change. Snapshots has a
"Recorded by" column (Typed / Price refresh / Typed, then prices refreshed). A banner says
what happened (how many prices, when they were quoted, what wasn't priced and why: not found,
no answer, refused for now, unreadable) with Undo, offered whenever something was repriced
and only while the holdings and that day's snapshot are still exactly what the refresh left
and nothing has been recorded for a later day since;
a refresh that priced nothing makes no snapshot, and neither does one that moved no recorded
balance (it repriced only accounts with no balance yet: the banner says so), unless the day
already has one. The button rests for a minute. The default comparison is still the snapshot before.

**Expenses.** Bills have a date, category, amount and optional payee/note. Categories are
user-editable and each is flagged utility or not (defaults: Electricity, Gas, Water, Internet,
Phone, Trash as utilities; Housing, Insurance, Groceries, Transport, Subscriptions, Health, Other
as non-utilities). Pick a year: see total spent, the utilities-only total, a month-by-category
grid, a monthly bar chart, and year-over-year comparison per category (this year, last year,
difference). A "utilities only" filter applies to all of it. Add, edit and delete bills quickly;
adding a run of bills in a row should not require the mouse. A bill can carry **tags** (free
text). The bill dialog's Tags field is a **chip input**: the bill's tags are chips in the
field (an "x" on each; Backspace in the empty field takes the last away); typing searches
the book's tags and lists the matches under the field, with `Create "…"` last when what is
typed is no tag yet; the arrows move in the list, and Tab or a click accepts a suggestion.
A comma commits exactly the typed text, normalizing existing tags just as paste does.
Return still saves the bill and Command-Return still adds another, taking any text not yet
a chip as a tag; Esc shuts the list before the dialog. **A tag is drawn as a chip wherever
it is named** (the bill list's column, the Tags dialog, the toolbar filter when one is
chosen). The toolbar's Tags menu ticks one or more to filter everything on the screen, as the
year and the utilities switch do (any of them by default, or all of them); one chosen tag
shows its total across all years in place of the monthly average. Tags are tidied in the
Tags dialog: rename, merge by renaming onto another, delete (the bills stay).

**Expenses' three views** (phase 2 of item 14): a fixed row under the toolbar holds the
switch **Spending / Budgets / Recurring bills** and the view's scope at its end (All spending
/ Utilities only; This month / This year / Grid). **Periods**: the year picker is a menu of
calendar years, the last 12 months, the last 12 full months and Choose dates…; a calendar
year keeps the year arithmetic; any other period shows its dates and what changes compare
("Which dates are compared?"), every amount the full period's and only changes over the
matched windows; the chart has one bucket per month the period touches. **Payees** is a tab
beside Bills and Month by category: the period's bills grouped by payee (case and spaces
ignored, blank as "No payee"), share, spent and the matched change, a search, and a row
opening its bills under a payee chip. **Budgets**: a target per category per year, monthly or
yearly, carried forward until changed (never rolled over), shown for a month, the year so
far, or a grid of months, against all the year's bills; a row opens its bills on Spending.
**Recurring bills**: reminders that a bill is usually logged by now (one at a time, with
Skip once, Use existing or Review, and Log bill opening the ordinary bill form
prefilled); a reminder never counts as a bill or adds one. **Pays debt**: a bill (and a
reminder) may say which mortgage, loan or other debt it pays; the bill counts in spending
in full as ever, and the link is what cash flow's loan checks read. **Export CSV** beside
the filters exports the list's bills.

**Cash flow.** A screen of its own (sidebar, View › Cash Flow ⌘4; File › Add Income… ⌘I),
with four views in its fixed tab row under the toolbar: **By month**, **Income**,
**Schedules**, and **Next 12 months**. By month and Income cover recorded receipts (date,
positive amount, source, note) against every logged bill once over Cash flow's own period
(B10's presets, never past today): By month gives income, spent, kept and the savings rate
(kept ÷ income, to a tenth of a percent) with loan-gap checks; Income lists the receipts
(with a lasting `From schedule` chip on automatically recorded ones, a source filter, two
recent entries to reuse, and a temporary `Just recorded` review batch). **Schedules** manages recurring income rules (`Daily` through `Yearly`, `Twice a month`, and
month-end `Last day`, starting today or later, optionally filled from Pay in New or Edit
schedule) and lists upcoming occurrences with per-occurrence `Change`, `Skip once`,
`Restore` and `Undo`; a schedule filled from Pay remembers which person and Pay figure were
copied (`IncomeSchedule::pay_link`), showing a quiet notice on the row and in Edit schedule
whenever Pay's take-home or frequency differs, without ever updating the schedule
automatically. When an occurrence's date arrives while an open book is writable, it is
recorded idempotently as an ordinary receipt (holding collisions for review, and never
recreating a deleted receipt).
**Next 12 months** totals scheduled income across the next 12 full calendar months against
one session-only monthly spending figure (seeded from the last 12 full months that have
bills), shows monthly income/spending bars and drill-down into Schedules, and shows one
comparison line against Projections' Expected scenario without changing Projections. Nothing
is inferred from balances or projections, and Pay never updates any schedule or receipt
automatically.

**CSV export** (bills or snapshots). One open book, one dataset, the period
and the list's filters, optional tags and notes, a preview, a note that anyone with the file
can read it (amber in a book with a password), the Mac's save panel, then a UTF-8 file with
CRLF ends, ISO dates, plain signed amounts and the formula guard. **Snapshots** are one row
per recorded balance (`Date, Account, Kind, Balance ({code})`, optionally `Snapshot note`),
newest snapshot first and the book's account order within it, archived accounts included,
nothing invented for a balance not recorded; a debt's cell is what was owed, so a credit is
negative ("A negative debt balance is a credit."). Bills and Snapshots each keep their own
period and options while the dialog is open; File › Export CSV… on Net worth starts on
Snapshots.

**Saved vs grew** (B4). A tab of Net worth: for two snapshots (adjacent by default, in either
order), each account's net paid in, its growth and costs (the change less what was paid in)
and the change to net worth, with totals. What was paid in between two adjacent snapshots
is typed once per account in "Money in and out" (blank is unknown, never zero), or, for a
debt, read from the bills linked to it with "Pays debt" in [earlier, later), plus an
optional adjustment (a debt's payments dialog: Link a bill, each bill opens its form). A
bill logged from a reminder counts with no entry at all. A span of several snapshots adds
its pairs; an account with any unknown pair shows its change only. Recording a snapshot
inside a span that has amounts asks first ("Change these snapshots?") and removes them.

**Holdings across accounts** (B8). A tab of Net worth: every holding in the book grouped by
holding (a ticker, a coin, a metal, a named holding) or by kind, with a ring, accounts,
shares, weight and value; a group opens its own page (each account's share). Weights use
holdings only. A note says which accounts' holdings differ from their balance, with Review
balances; Add holding asks where it goes first. A holding may carry an optional total cost
basis: the account page's Holdings select shows Cost and gain (value less cost for what is
still owned; a dash for no cost).

**Projections.** Starting from the latest snapshot. Each account has assumptions: an annual rate
(growth for assets, interest for liabilities; may be negative) and a monthly amount (contribution
for assets, payment for liabilities). Monthly compounding; a liability stops at zero. **Scenarios**
are named sets of these assumptions (defaults: Conservative, Expected, Optimistic); the user can
add, rename, duplicate and delete them and edit any account's assumptions per scenario. Choose a
horizon (1–40 years): a chart draws every scenario's net worth as its own line, and a table gives
each scenario's projected net worth at milestone years, with assets and liabilities.

**A regular investment.** Projections' second view (in Projections' fixed view row), apart from the
scenarios so the same money isn't counted twice: a starting amount (optional, already
invested today, growing for the whole term; the owner's call, 14 December 2026), an amount,
how often (weekly, every two weeks, monthly, quarterly, yearly), at the beginning or end of
each period, an annual rate and a number of years give what it grows to, what was paid in and the growth, a chart of the
two, and a table of the years along the way with the rate two points either side. Compounding
is yearly by default with a visible Yearly/Monthly switch; the screen states which is in use
and gives the other answer. The inputs are saved with the book (`Data::invest`).

**Pay.** A screen of its own (sidebar, View › Pay ⌘6), feeding nothing else **except**
draft fills and schedule-change notices in Cash flow: Add income offers a button per person
to fill a receipt draft (saved receipts keep no link to Pay), and Pay's `Schedule in Cash
flow` link plus Schedules' `Start from Pay` / `Fill from Pay` buttons (in both New and Edit
schedule) copy a person's take-home per payday, name and frequency into a schedule draft (no
bonuses, no what-if), editable and never saved by itself (refilling an existing schedule of
the same frequency kind preserves its `Last day` / custom `Twice a month` day choices; a
changed frequency kind follows the normal edit rules). A schedule saved from a draft
filled from Pay remembers that person and the Pay figure copied (`IncomeSchedule::pay_link`)
so Cash flow can quietly notice when Pay changes and offer to open Edit schedule ready to
fill; changing Pay never updates a schedule or receipt automatically, and deleting a person
clears the link cleanly. One or more
people, each with a salary, how often they are paid (weekly, every two weeks, twice a month,
monthly), and the taxes and deductions of their payslip as their own lines: a percentage or
an amount per payday, coming off before tax (lowers taxable pay), as a tax (on taxable pay)
or after tax. **Income tax can be worked out instead of typed**, opt-in per person: the
person form has an optional filing status (single, married filing jointly, married filing
separately, head of household) and an optional state, both chosen from lists. With a filing
status the payslip gains "Federal income tax" (taxable pay less the standard deduction for
the status and year, through that year's brackets); with a state as well, that state's
income tax from its table (its standard deduction and personal exemption off the taxable
amount where they are deductions, off the tax where they are credits); neither is ever
below zero, and a state with no tax on wages gets a note, not a line. **Two people who both
file married jointly are one return** (the owner's call, 14 December 2026, reversing "each
person on their own pay" for this case): when exactly two people in the book have that
status, federal income tax is worked out once on their combined taxable pay (one joint
standard deduction, the joint brackets) and shared between them in proportion to each one's
taxable pay, to the cent, the shares adding up exactly to the joint tax; their state income
tax the same way when both name the same state. When their states differ each state tax is
on its own pay; with one person filing jointly, or more than two, everyone is worked out on
their own pay, the way an employer withholds (said plainly, because it understates a
two-earner couple's tax). The what-if salary, the coming years (each year's tables, each
person's own raises) and the household total follow the joint figure; bonuses keep their own
withholding. The payslip says a joint row is the couple's tax and this person's share of it.
The payslip's Each payday column adds up to the take-home it shows, and every place that
states take-home per payday states that figure (`model::payday`). The worked-out lines are named with
the table year they come from, can't be edited or removed as lines (they go when the status
or state is cleared) and don't change what a typed percentage is of. Nobody's typed lines
are altered, so a federal or state income tax line typed by hand still counts: the form
and the page say to remove it, or that tax is taken off twice (an income tax line only: a
state's other typed taxes, such as disability insurance, stay). Social
Security, Medicare and everything else stay typed: the tables hold none of that. The
standard deduction and whatever deduction, personal exemption or credit a state's own table
gives (some give none), nothing else: no itemizing, no other credits, no dependents, no local taxes, none of the phase-outs or
recapture some states apply at higher incomes (the closing statement says so, and speaks of
state tax only when a state's table is in use; a state with no tax on wages is never said
to have an income tax, with or without a filing status). With
neither set the page is as it was. The page shows take-home a year and each payday, the
lines as a payslip from gross to take-home, "what if my salary were" (percentages scale,
fixed amounts stay, worked-out tax follows the brackets), bonuses (an amount or a percentage
of salary, every year or once, with their own withholding, never put through the brackets),
the coming five years under a yearly raise (a year can have its own; each year's tax from
that year's tables, or the latest there are, and the page says which year's stood in), and
past salaries with the date each took effect. Several people get a household total. It says
it is an estimate, not tax advice, and what the tables do and don't work out. Nothing of Pay
is on the Overview.

**Retirement.** A screen of its own (sidebar, View › Retirement ⌘7): from your age, the age
you would like to retire at and what you expect to spend each month, whether the money lasts
and the earliest age at which it would. It starts from this book's accounts (the latest
balances, with a tick-list of what counts: not the house or the car by default, never a
debt). Taxes are a rate per kind of money, typed with federal and state combined: taxed as
income (401(k), IRA), taxed on gains (brokerage), not taxed (Roth, HSA, cash); each account's
kind is asked for on this page, starting from a guess (`Account::tax`). Spending is in
today's money and rises with inflation (3% to start); results are in today's money. The test
is year by year until an end age (95 to start); growth and contributions before retirement
come from a Projections scenario (Expected to start), with one rate after; other income
(Social Security, a pension) is lines from an age, taxed or not; money is spent in a fixed
order (gains-taxed, income-taxed, untaxed); one or two people. **Money taxed on gains is
taxed on its gain only** (the owner's call, 14 December 2026, reversing the gains rate on the
whole withdrawal): it carries a cost basis, the costs of the counted accounts' holdings that
have one (each no higher than its value) plus every contribution before retirement; a
holding with no cost and the part of a balance not in holdings count as all gain. A
withdrawal is taxed on the share `1 − basis ÷ value` and takes that much of the basis with
it; the page says how much of the starting balance has a known cost. The 4% rule's figure sits
beside the answer as a cross-check. The page lists its assumptions and says it is an
estimate, not financial or tax advice. Inputs are saved in the book (`Data::retire`).

**Today's money** (B5). A switch under the Projections chart (and in the calculator and the
Goals question): every future amount shown in today's purchasing power, N ÷ (1 + p)^(t/12)
rounded to the cent (the chart, end labels, headline, milestones, year by year, each
account's future value, the first-crossing chip; the calculator counts each deposit at its
value when it goes in). Rates and payments stay as entered. The rate follows Retirement's
inflation (3% to start) unless the book sets its own in the Inflation popover (0–20%, two
decimals; Apply only). The switch is this Mac's, per book; it starts off.

**Goals** (B6). Projections' third view. Above: when each scenario's net worth first
reaches an amount (a million to start; the milestone chip brings its own), its value at the
horizon and over or short, in the units the switch says. Below: named goals, each a fixed
target on one or more asset accounts with an optional month: progress (the latest balances'
total, never inflated), the target, and under the chosen scenario the first month it is
reached and how it stands at the target month (short, ahead, on target). A goal opens its
own page (the accounts that count, every scenario's estimate). Goals are never added
together and set nothing aside. Add goal / Edit goal (a name, a target, a month, the
accounts); Delete asks first.

**Overview.** The landing screen: net worth now and its change since the last snapshot; assets and
liabilities, each with a bar of what it's made of; this year's spending and utilities against
last year's to the same date; the net-worth history chart; where the Expected scenario puts net
worth in 10 years; this month's section (below); the accounts that moved most since the last
snapshot; and the latest bills. Each block links to its screen. **This month's section**
(B3, B2, B6) sits between the tiles and the lists, headed with the month and "through" today,
and holds at most four rows in this order, each only when it applies: the earliest reminder
(Log bill or Review; several say how many), the monthly budget furthest over, this
month's cash flow when receipts were recorded (the savings rate, kept or short; a loan
known to be missing its payment this month in its place, with Log bill), and the nearest
unfinished goal with a target month. With none of them there is no section. Pay puts
nothing on the Overview. With no data (a new, empty book), it names the book, says nothing is shared with the others,
gives the three first steps and says where the book's file is. With no book at all the
first-launch screen asks for the first book's name, colour, icon and an optional password
(typed twice; with one the book is encrypted from the start), or imports a file. Just after the old
`money.json` became the first book, a one-time note says so (Rename, New book).

**Books.** Completely separate sets of finances, one file each. The switcher (first in the
sidebar; in the toolbar when the sidebar is hidden) names the open book in its colour and lists
every book with its net worth, a tick on the open one, a line adding them up (when they share a
currency: the same code, never just the same symbol), then New book…, Import a Money file…, Manage books… (also under File). Switching
saves the open book first. New book: a name, one of six colours, one of six icons (the book
to start with), an optional password, and always an empty book (standard categories and
scenarios, nothing from other books). **Import a Money file** (the switcher, the File
menu, the first-launch screen) is a flow of its own: the system's Open dialog, the file
read as soon as it is chosen, then one preview (the book's tile in the file's own colour
and icon, the name it will get, what the file holds) and one Import button. Nothing is
asked about the book: its name is the file's name (numbered, "Home 2", when a book has it,
and the preview says so), its colour and icon come from inside the file. An encrypted file
asks for its password before its contents are shown (its tile and name are known before).
Rename renames the file. Delete lists what goes and what stays, Cancel is the
default, and moves the file to the Trash; the next book opens, or the first-launch screen when
none is left. The book's colour tints the switcher, the toolbar dot, the selected sidebar icon
and single-series charts, and never stands for good or bad. The book's icon (book, house,
briefcase, piggy bank, sprout, star; any with any colour) is drawn on its tile wherever the
book is shown: the switcher and its list, Settings, the dialogs, the welcome and first-launch
screens, the lock screen. It is chosen under the colour in New book, on first launch and in
Settings, from a row that shows the six in the book's colour.

**A book with a password.** Optional, one per book, set when the book is made (typed twice)
or in Settings (Set / Change / Remove password). Its file is then encrypted; every save
encrypts it again. Opened without its key it shows a lock screen (name, colour, icon, "Locked",
the password field, Unlock on Return) and nothing of it is in memory. After a successful
unlock it stays unlocked on this Mac for a set time that survives quitting (this Mac's
setting in Settings: every time the app opens, 15 minutes, 1 hour, 4 hours, 12 hours by
default, 1 day, 1 week). Each timed book counts from its last input, independently
across switches and relaunch. A change of duration applies immediately to live books.
Every-launch has no countdown. Mac lock and sleep revoke all remembered unlocks
while Money is running. The switcher and Settings say "Protected" until the app
knows whether it will ask, and "Locked" after a confirmed lock. Neither shows a balance.
Straight after the password the app offers Touch ID, **once per book per Mac whatever is
answered and whether or not turning it on worked, and never again**; Settings has an
"Unlock with Touch ID" switch for a book with a password. Turning it on (the offer's "Use
Touch ID", or the switch) asks for a fingerprint first, and says once, above every screen,
why if it stays off. With it on, a fingerprint opens the book in place of the password,
when the time is up and after "Lock now" (File menu, the switcher, Settings), which locks
at once and leaves Touch ID as it is. **Opening the app on a locked book that a fingerprint
opens asks for the fingerprint at once, without a press** (the owner's call, December 2026);
a book locked while the app is open waits for its button. It stays on through a change of password and goes
with the password or the book. A book whose latest changes couldn't be saved, or whose file has been moved away,
isn't locked: it stays open and says why. A wrong password is said under the
field; a damaged file gets the corrupt-file rule. Changing the password warns that older
copies keep the old one; an export is encrypted the same; an encrypted file being imported
asks for its password before its preview and keeps it (under a key of its own). A locked
book shows "Locked", on its own tile (its colour and icon are readable in its file), in the
switcher and in Settings (where it can be opened, to its lock
screen) and isn't counted in the line adding books up. "A forgotten password cannot be
recovered" is said where a password is set (New book, first launch, the password dialogs),
on the lock screen, and behind the "i" of Settings' Password line. No hint.

**Backups.** (The owner's calls in TODO item 13; the design is Astra's, windows 01–12.)
**The history on this Mac** is always on, for every book, with no switch: before a save
replaces a book's file, the version it replaces is kept (the day's first change keeps the
day's version; a later save that day keeps nothing more; opening, reading, a failed save
or a save that changes nothing keep nothing; a change of password is a replacement too).
A copy is an ordinary Money file, encrypted exactly as the book was that day, or readable.
Copies younger than 30 days are kept as Daily; older, the latest of each of twelve months
as Monthly; the rest go. A deleted book's copies stay, as they were labelled on the day it
was deleted, until 60 days after, then go. **The extra folder** (one for this Mac, off
until chosen; Google Drive's or iCloud Drive's folder, Dropbox, a disk) gets a copy of
every backup made after it was chosen, of every book, as `<Book>/<when>/<Book>.json`,
never replacing a file there; a folder that isn't there never holds a save up (the copy
waits for Try again or the next backup). Choosing one shows what will happen first (who
can read the copies, that only files are written); Books and the history itself can't
be chosen, nor a folder that can't be written. Stop leaves both sets of files where they
are. **The Backups page** (Settings › This Mac › Backups › Manage backups, or This book ›
Backups › View backups; under Settings, which stays selected, with "‹ Settings" back):
where backups go; the history by book or deleted book (a list of each with its tile),
each copy's date, time, Kept as, Encrypted or Readable (from the file itself), size, and
Restore; a deleted book says when it was deleted and until when its copies stay.
**Restore** opens the import preview on the copy: an encrypted one asks for the password
the book had that day (even when the book is open with Touch ID), then shows what it
holds; Import makes a new book ("Home 2"), and neither the book nor the copy changes.
**Setting a password** with readable copies left on this Mac asks "Remove {n} readable
backups?" (Keep backups the default, Return and Escape; Remove only by a deliberate
press), naming the extra folders whose copies stay readable. If Money cannot check the
history, Check again recounts before offering removal. A pending decision is remembered
on this Mac by book name and salt, then checked again after unlocking. **Deleting a book** says
how many of its copies stay and until when. **With no book left** the first-launch screen
offers "Restore a backup" beside "Import a Money file" while a deleted book's copies
remain, with the date they go.

**A book from a newer Money** opens to look at: a line above every screen says so, with
"Export a copy" of the file as it is; nothing can be changed and nothing is written. One
this build can't read at all shows "Open this book in a newer Money to see all its data."
with the same copy. Neither is ever set aside. **A second copy of the app** says "Money is
already open" and quits.

**Settings.** This book: name (Rename), colour, icon, currency (a list of thirty, `CODE symbol`
rows by code; choosing one sets the book's code and symbol together), password (and, with
one, Lock now and the Touch ID switch), the Prices switch, its file (Show in Finder, Export
a copy), its backups (the most recent copy, View backups ›). All books: each with its file, size and when it last changed (Open, Rename,
Delete), New book, and the folder they live in. This Mac (kept with the view choices,
never in a book): **Appearance** (Auto, the default, follows the system; Light; Dark;
applied at once to every screen, first launch and the lock screen included, and to the
window's own chrome), **Text size** (a slider of five steps, 85% to 125%, the middle one
the size the app was designed at; the whole interface is zoomed, at once), how long books
with a password stay unlocked, **Backups** (on this Mac and in the extra folder, when the
last copy was made, Manage backups ›), and the **log file** (its path, Show in Finder, Copy log:
the newest 400 lines to the clipboard). The page keeps short labels and controls; each
longer explanation is behind an "i" (a button that opens a note). What a person must see
before acting stays in view where they act ("A forgotten password cannot be recovered" in
the dialogs that set one, in New book, on first launch and on the lock screen).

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
  audit fixes"); the money must last until the
  younger reaches the end age (that year not included). A retired year's spending comes out
  at the start of the year and the rest then grows. The gains rate is taken on the gain only
  (`model::retire`, Cost basis; said on the page with how much has a known cost). Income beyond
  a year's spending isn't saved. The inputs preview changes live. The owner hasn't
  confirmed the year-by-year test against the 4% rule; both are shown (see TODO.md). A plan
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
  empty Tags reaches Note, then the buttons with Keyboard navigation enabled. In the bill list a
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
  (the kit focuses the chosen row but leaves a long list at its top: `on_toggle_tx` scrolls
  it). Every symbol is in Rune's bundled Inter and IBM Plex Mono, which are the fonts the
  app draws with on macOS too. CoinGecko prices in 29 of the 30: not COP (its coins come
  back "unreadable" in a COP book).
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
  snapshots (TODO.md's design; the mockup drew one). Holdings in an account with no balance
  recorded yet say that, rather than "more than the balance of $0.00". Removing a holding asks first. Deleting
  an account that has no history deletes its holdings; archiving keeps them.
- Encrypted books (the choices beyond TODO.md are listed in `ENCRYPTION.md` and TODO.md):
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
  (`ioreg`), a Keychain item is not used and not deleted. The switch shows while Touch ID is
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
- Backups (the engineer's choices within item 13 and the design): the history lives beside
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

**Decided while building item 14's phase 2** (the engineer's choices within the designs):

- The Spending period, Budgets' place, Cash flow's period, the payee and budget drills and
  the CSV dialog are this session's, per open book (`App::open_book` resets them); nothing
  of them is saved. A calendar year in Expenses keeps the year arithmetic exactly; Overview
  keeps the calendar year whatever Expenses shows.
- The designed household (`model::household`) is `demo_more::paid()` with Home's house icon,
  the three loan bills a month from December 2024 (linked, answering three monthly
  reminders), Water, Fiberlink, City Power & Light and Waste Services reminders, 34 receipts
  and the 2026 budgets; `demo::data()` is unchanged.
- A budget's bills open on Spending under a temporary period and a category chip; the
  Budgets segment (or Back to budgets) puts Spending's own filter back.
- A bill saved from a reminder answers that occurrence only when it is positive and pays
  the reminder's debt (or the reminder has none); a refund, or a bill moved to another debt,
  says the reminder is still open. Deleting a bill that answered one, editing it into a
  refund or off the reminder's debt opens the occurrence again, said in the status line.
- Cash flow's month detail opens Spending's bills on that month's dates (with a "Linked
  loan bills" chip for that link); the receipts link opens Income on those dates.
- CSV: written by the store's thread through a temp file beside the destination (as an
  export is), refused inside Books or the backup history; the log names the destination
  and the row count, never a cell. File › Export CSV… and Settings start on every bill
  (on Net worth, File starts on every balance).

**Decided while building item 14's phase 3** (the engineer's choices within the designs):

- **Format level 3** adds four things to a book, all left out of the file when unused:
  `paid_in` (amounts between adjacent snapshots, per account, with a debt's optional
  adjustment), `holding.cost` (an optional total cost basis), `goals` and `inflation`
  (`custom_bp`, the book's own rate). A level-2 build opens such a book read-only.
- Switches the designs draw label-sized (Expenses' and Cash flow's view rows, the scope
  switches, Net worth's tabs, Projections' views) are measured to their labels
  (`theme::segments_width`), not the kit's equal segments.
- Saved vs grew: a debt's linked bills, when it has any in a pair, are what was paid in
  (their sum plus the adjustment). An edit that would bring the first linked bill into a
  pair holding an entered amount (saved, or typed in an open Money in and out), or take the
  last one out of a pair holding an adjustment, is first run on a copy
  (`model::saved_links::link_changes`): it asks "Use the linked bills instead?" (440 pt,
  Cancel the default, one line per pair oldest first, "Use bills") or, with only orphans,
  "Remove this adjustment?" ("Continue"), and the agreed edit clears the amount or the
  adjustment in the same edit (`networth::link_question`; saving or deleting a bill, Link
  bill, Update balances). Deleting a bill says it in its own confirmation ("This also
  removes the … adjustment for … from … through …."). Cancel aborts the edit and leaves its
  dialog open. A debt row with no bill in Money in and out offers Link a bill for the
  pair's own dates. Snapshot dates are the opening of their day: a bill on the later
  snapshot's date belongs to the next pair.
- Holdings across accounts: groups are by ticker (case-insensitive), coin id, metal or the
  holding's name; the ring's centre is one decimal at thousands ($116.5K). Its rows open the
  holding's own page; Review balances lists accounts whose holdings differ from the balance.
- Today's money is remembered by book name in this Mac's view choices; a rename carries it
  to the new name and a deleted book's goes with it. The Inflation popover has no "expanded" accessibility state (Rune has none).
  The chart's axis keeps Money's fitted ticks rather than the design's 1.048 ceiling.
- Goals: the month picker is a popover with a twelve-month grid and a year stepper (not two
  Selects: a kit Select's list opened inside a popover inside a dialog would draw beneath the
  popover). At 860 the question keeps the horizon's segmented control (it fits) and the list
  joins balance and target ("$35,053 of $40,000"). A goal whose accounts lack a balance in
  the latest snapshot (or are gone) is listed last with "Update the accounts for this goal."
  A passed target month shows what was recorded that month ("Recorded in Mar 2027: …") or
  "No snapshot for …". The milestone chip on Scenarios is a button to Goals with its target.
- The Overview's cash row opens Cash flow's month detail for this month; the budget row opens
  Budgets on this month with that category's row scrolled to the middle (Budgets has no
  selected row to put Gas in).

**Decided in review round 1** (2026-12-13; three outside reviews, every change tested):

- **A book from a newer Money, both ways** (`ui::edits`): the `Off` scope covers the screens
  and the dialogs they share (the bill form, Link a bill, the link question); a control's
  own `.disabled(..)` never turns the lock back off (`row_edit(..).disabled(x ||
  locked())`); Skip once, Use existing, Review, Link a bill, Log bill, Add cost, the
  Inflation Apply and the reminder and goal forms' choices are off; Export CSV is off with
  B7's "CSV export isn’t available in a read-only book." (`csv::NEWER`). What only looks,
  filters, navigates or makes another book stays on: `edits::looking()` lifts the scope
  (Choose dates, the Goals what-if, View reminders, New book, Show all bills, the Backups
  page) and `FormDialog::only_looks()` keeps a Done dialog's button on (Review balances,
  Review months, a month's detail; its Add income still goes).
- **Menu commands wait for every dialog**: each feature's `Ui::dialog_open()`, ORed in
  `menu::dialog_open`; `app_tests::every_scene_renders_in_both_themes` checks it for every
  scene whose accessibility tree is a modal's (a few menus and popovers excepted).
- **Entering a screen starts at its start** (`App::navigate`): Expenses on Spending (a
  drill ended), Cash flow on By month, Holdings and Goals on their lists. What opens a page
  sets it after navigating.
- **A reminder edited** (`Reminder::reschedule`): a new repeat or next date starts the
  schedule at that date exactly; an answer on or after it stays as the new schedule's
  occurrence in its month when there is one, every other is kept with its date and bill
  (`earlier`), so no bill is ever offered as a match twice. Resuming one on an archived or
  removed debt asks for another or None.
- **Linking a payment** (`Data::reminder_linked_by`): answers a reminder only when it is that
  reminder's bill (an active reminder for the debt, the bill's payee and category, the
  month's unanswered occurrence, exactly one), and Link a bill says "This also clears the
  {date} reminder for {payee}." first. A choice the search hides is never what Link bill or
  Use this bill links. Both lists show every candidate (virtual rows). From Saved vs grew
  the list is its exact dates and any bill but zero (a refund corrects the payments). Use
  this bill goes through the link question like every other linking edit, and Use bills
  over a saved amount shown in Money in and out clears both. A debt's payments close when
  their last bill goes.
- **A snapshot moved to a free date keeps its id** (`Data::save_snapshot`), so Saved vs
  grew's entries stay while it keeps its neighbours; the count asked about first is the
  save's own.
- **Accounts and categories that go**: archiving a debt pauses its reminders (bills keep
  their links); deleting one with no history unlinks its bills and pauses and unlinks its
  reminders, which its confirmation says. A goal never counts an account that is gone or is
  now a debt; the goal form lists it so it can be unticked and won't save it. A category a
  bill, a reminder or a budget names is in use (archived, never deleted).
- **Drills** (`App::start_drill`, `end_drill`): a budget's bills and a Cash flow month's open
  on Spending with Utilities only, a tag filter and the category set aside and put back when
  the drill ends; a Cash flow month is a removable date chip over Spending's own period.
  Choosing a period ends a drill.
- **Cash flow's loans**: a gap needs its due date inside the chosen dates and counts a payment
  anywhere in that elapsed month up to today. A month neither paid nor a gap
  (`Data::loan_notes`: a skipped occurrence, a paused schedule, no schedule and nothing yet
  this month) qualifies the rate as Logged bills only, on Cash flow and the Overview, and
  its detail says why; a payment outside the chosen dates is said in the detail. The
  Overview's cash row (or a missing loan in its place) needs income this month; without it
  the loan's reminder shows on its own. A net refund keeps its minus in Spent.
- **Budgets' This year** runs to the current month (December for a past year), whatever month
  This month last showed.
- **The milestone chip is the Goals question**: its target (typed, the chip's, or a million)
  is what the chip and the chart's marked month answer; "$1 million" or the grouped amount;
  "reached" at the start; "Future amounts" in a book not in dollars.
- **A holding's page**: one row per account (keyed by account), metal in troy ounces so one
  price compares like with like, prices in `Holding::price_words` and compared to eight
  decimals.
- **CSV**: Choose dates (Export dates, its own preview, Use dates; each dataset keeps its
  last dates on the list); the preview's cells are the file's (with the apostrophe), and
  whether any is guarded is asked without building the file; the formula guard looks past
  any leading whitespace; the managed-folder check compares resolved paths; an answer is
  said only for the write this book's dialog started, and Cancel waits while one is under
  way.
- **Payees** fold case as Unicode does where lowercasing differs (Straße, STRASSE); a payee
  typed as "No payee" reads "No payee (named)" beside unnamed bills. A bill or income added
  outside the period shown keeps the period and says so, with Show bill / Show entry.
  Income sources' ids are kept apart from All sources.
- **Return on a focused row** does what a click does, everywhere a row is a button; radio
  rows in dialogs keep Return for the default button.
- **Cash flow's Income list** works out its sources once a frame and builds only the rows in
  view (600 receipts: 174 ms a frame before, 12 ms after; a keystroke in Add income 167 ms
  before, 1.9 ms after, `perf_cash_flow_income_with_ten_years_of_receipts`).
- The original folder-lock warning has been superseded by the read-only policy above.
- The readable-copies question always says "Money can’t remove copies you saved
  elsewhere." when no extra folder was ever chosen. A book set aside by an older Money whose
  name is taken says where the file is and how to open it. Restoring an encrypted copy stays
  a restore through its password; importing or restoring a newer file is refused at its
  preview with the newer-Money words.

**Decided in review round 2** (2026-12-13; the same three reviewers; every change tested; no
new saved field, `LEVEL` stays 4):

- **Quote round trips** now keep the JSON decimal number itself
  (`model/prices/decimal.rs`). A holding and a snapshot share the same valuation,
  rounded once at the cent. Its unit price comes from the quote.
- **Nothing under Backups is followed through a link** (`history::copies_in`, adoption, the
  temp sweep, expiry, pruning, readable-copy removal; `history::linked` for the extra
  folder's reads): a link is never read, written or removed through, and a book whose
  folder's place is taken by one gets a folder of its own. A deleted book's expiry removes
  only copies made by the day it was deleted, and a copy kept while the catalog can't be
  read prunes nothing (the folder may be a deleted book's). The catalog's name is reserved
  only at the history's top (a book called "Catalog" is copied like any other). A Backups
  folder that can't be written keeps its error's kind (the permissions wording). Export a
  copy and a newer book's raw export are refused inside the history (`folder::in_history`,
  `MANAGED_EXPORT`), as a CSV is.
- **The extra folder's generation** (`extra::Generation`, shared by the store's thread and the
  folder thread): every choice of folder and Stop copying starts a new one; every ask and
  answer carries it; a copy checks it before each write and an older answer changes nothing.
  Start copying and Try again say "Checking folder…" until the folder thread has answered
  (`Reply::FolderDone`; Try again ends with `Ask::Settle`); a folder that can't be made the
  extra folder once its review has closed is said in the notice. One copy the folder won't
  take stays waiting and the others still go; a folder that has gone stops the run.
- **Startup notices add up**: the next launch's note about a book saved without a backup goes
  after whatever the start said.
- **Loan months** (B2, Loan gaps): an occurrence answered by a bill dated after today is still
  checked for a payment in its month; one answered by another month's actual bill is no gap
  but qualifies its month (`Unsure::Elsewhere`, "No payment recorded in …"); "outside these
  dates" looks at that month's own payment; a month detail opened from a mid-month start
  finds its notes.
- **Saved vs grew**: an adjustment staged in Money in and out (or typed in a debt's payments)
  is asked about like a saved one before an edit leaves it with no bill, and goes with it;
  an entry stands only while its pair is adjacent and its account recorded at both ends
  (clearing a balance breaks it, asked about with the balances proposed); Undo after Refresh
  prices is withdrawn once an entry hangs on the snapshot or a balance it would remove.
- **A debt bills pay made into another kind** (an asset, a credit card) is treated as deleting
  it is (`Data::unpayable_links`): bills keep their spending without the link, reminders
  pause and lose it, its adjustments go; Edit account says so under Category before Save.
- **A holding's page**: one price only when every holding has it, to eight decimals, a coin's
  fetched price while it gives the value, never one quoted in another currency
  (`portfolio::prices_of`); an account holding the same thing at two prices reads "Varies".
- **Goals**: an archived account recorded at zero is a known balance, flat at zero.
- **Reminders**: Resume shows the original schedule's first date on or after today; saved
  unchanged, the anchor (and its day of the month) stays and the occurrences passed while
  paused are recorded as skipped (`Reminder::resume_at`). Rescheduling maps answers kept
  from earlier schedules too. Deleting a bill that answered one says "The {date} reminder for
  {payee} will be open again." first, and the "is open again" line also shows on Spending.
  Reopening an answer kept from an earlier schedule is not done (a question for the owner).
- **Drills** keep the destination's own selection: a Spending drill sets aside and puts back
  the bill search, the payee, the payee search and the lower tab too; a Cash flow month's
  income entries open under a removable date chip (`cashflow::IncomeDrill`) over Cash flow's
  own period and source, put back when the chip goes, By month is chosen or the screen is
  entered. Show bill clears a filter that would hide its bill.
- **Cash flow**: Income with no receipt in the dates is 22, as By month is; Review loans
  opens "Loans without linked bills", every such loan with its actions; a review stays
  behind the edits made from it until nothing is left in it; the Overview's Review {month}
  opens over the current year; the Income list's Date header sorts newest or oldest first;
  Add income's Source suggests the book's sources by prefix (six, most recent first; the
  arrows, Return, Escape; Tab keeps what was typed); Cash flow's empty Add bill is off in a
  newer book (`EmptyState::before_edit_action`) and the Overview's Review {month} on.
- **Smaller**: Delete account says "nothing else changes" only when nothing else is listed;
  the No payee drill is named in the CSV dialog; Budgets' grid cells are keyed
  `expenses/budget-grid-{category}-{month}`; the goal form's total adds only accounts that
  count; Use an existing bill works out the answering bills once a frame
  (`Data::resolving_bills`); rows in dialogs' scrolling lists draw their focus ring inside.

**Decided in review round 3** (2026-12-13; the same three reviewers; every change tested; no
new saved field, `LEVEL` stays 4):

- **An approval is for the exact change it was asked about**: Update balances' "Change these
  snapshots?" Continue carries the date and balances it was given for (`update::Proposal`);
  any other proposal asks again, and cancelling a later question (the link question) drops
  it.
- **The extra folder while another is being looked at** (`Worker::choosing`): nothing is sent
  to the folder chosen before; once the new one is recorded the generation moves on again
  (so nothing asked under the choice's own generation writes to the old one); a choice that
  fails sends what waits to the old folder again.
- **A parent dialog waits behind its child, unmounted** (`cashflow::loans::editing_from_review`:
  Link a bill, the bill form, the match question, the link question, Add income): a month's
  detail and the reviews come back on the same month when the child finishes or is
  cancelled; Add income from a month keeps the month. A review closes itself only when
  nothing is left in it (Use this bill settles it too; Review loans when no loan is left).
- **Cash flow's dates**: Income for dates that haven't come is By month's "These dates
  haven't arrived yet"; the picker's tooltip and Choose dates name such dates as chosen
  (`App::cashflow_named_span`), never a range ending before it starts. With no receipt in
  the dates the page's Add income is the only primary one. Review loans only looks (on in
  a newer Money's book, its actions off).
- **Loans**: an occurrence answered by a bill that pays another debt belongs to that debt, so
  a reminder whose debt is changed raises nothing about its past for the new one (the new
  debt applies from the next unanswered occurrence); a bill edit reopens its occurrence only
  when the bill's own link changes or it becomes a refund. Log bill from a month's review is
  about that month's own occurrence. The period-wide Link a bill and Log bill (one unlinked
  loan, Review loans) are about the latest month of the dates chosen. An unlinked loan (no
  bill, no reminder) needs a balance owed recorded.
- **Spending**: the linked loan bills a Cash flow month opens are a subset of the bill list
  (`App::set_lower_tab`): leaving the list ends it, the month's dates stay. "Bill added
  outside this period." sits above the page's figures (with no bill in the period, on every
  tab); a budget's month with no bill keeps its chip and Back to budgets.
- **Budgets** count from the first bill dated on or before today (`Data::first_elapsed_bill`),
  January with none: a bill dated ahead starts nothing.
- **Holdings**: Review balances heads its column with a date only when every balance shown
  was recorded on it, otherwise "Last balance" with each one's date (`Review::on`); a
  holding's page says "—" for a price it can't compare (not "Prices vary") and no share
  percentages for a group worth nothing.
- **Smaller**: the same snapshot in both Saved vs grew pickers is "Choose two different
  snapshots" (no empty interval picker); a rebuilt catalog's notice adds to the startup
  notices; set-aside numbers compare as numbers (`-10` after `-9`).
- **Left as known limits** (TODO.md): a snapshot inserted between a pair with amounts by Add
  account or a price refresh asks nothing (the amounts stay in the book, come back if it is
  removed, and a later save that would remove them asks, counting them); two reminders for
  one loan can give a month two outcomes; the store doesn't itself refuse a password change
  on a newer book.

**Decided in review round 4** (2026-12-13; the same three reviewers, 9, 8 and 9.5 out of 10;
two findings, both where a debt link meets something already logged; no new saved field):

- **A debt first set on a reminder starts at its next occurrence too**
  (`Data::answered_for_another`): an occurrence answered by a bill that doesn't pay the
  reminder's debt, another debt *or none*, raises nothing for that debt. While a reminder
  has a debt its answers are always linked to it, so such a bill is from before the change.
  Giving an unlinked answering bill a debt keeps its answer (`save_bill_form`: an occurrence
  opens again only when the bill *had* a debt and it changed, or the bill became a refund).
- **Use existing says what Use this bill will do to the bill**: "This also links the bill
  to {debt}." under the question, for the bill chosen and shown, when it pays no debt yet
  (the month's review already said so).
- Review loans with one loan left says "1 loan has no linked bills."

**Decided in round 4's follow-ups** (2026-12-13; what the reviewers listed to follow, made in
one change; no new saved field, `LEVEL` stays 4):

- **Skip once's Undo** (`recurring::Status::undo`) carries the reminder, the occurrence and
  the date it was made for; `Data::unskip_reminder` refuses when that occurrence now falls
  on another date (the schedule moved). Undo goes at the next reminder action (any reminder
  dialog opening: New reminder, Repeat, Edit, Use existing, Review, Log bill) and on
  leaving Recurring bills (`set_expenses_view` to another view, so `navigate` too; choosing
  Recurring bills again keeps it); the "Skipped …" line stays on Recurring bills until
  dismissed (`App::forget_skip_undo`) and is never shown on Spending (`Status::skipped`).
- **A budget's month in a book with no bills at all** is the drill's chip, its dates and Back
  to budgets over "No bills for these dates" (Choose dates, Add bill), not the book's "No
  bills yet". Budgets with no bill dated on or before today reads "No bills logged yet"
  under Spent in place of the Through line (the spent amounts are nothing recorded). A
  month or year that hasn't begun (its first day after today) counts no bills, even one
  logged on that day, in the month, the year so far, the yearly lines and the grid
  (`Data::budget_spent`). Its row opens the bills of its first day ("Jan 1, 2027"), as a
  grid cell's does, never dates that end before they start; an empty period of one day
  reads "Home has no bills on Jan 1, 2027."
- **A Cash flow month with neither a receipt nor a bill** is four dashes (`Flow::spent_shown`;
  its row is named "No income or bills recorded", and the month's detail dashes Spent too). A
  month with bills that net to zero, or income and no bills, keeps `$0.00`. Totals are
  unchanged.
- **Update balances from a goal's page** (`App::update_balances_for_goal`) opens the form on
  Net worth as everywhere, carrying the goal (`UpdateBalances::back_to`); saved or cancelled
  (`App::close_update_balances`) it goes back to Projections, Goals, that goal (when the goal
  is still there). From anywhere else the form closes on Net worth. If no form can open (no
  active account, a newer Money's book) the goal's page stays.
- **Review months** lists every month still missing a payment: settling the month it shows
  moves it to the newest one left; it closes with the last (`settle_loan_reviews`).
- **Use an existing bill** shows three candidate rows when the window is under 700 points tall
  (five otherwise, as designed), so the question and "This also links the bill to …" stay
  above the footer at 860×560; both lines are keyed (`expenses/match/question`, `/links`).
- **Moving an answering bill to another debt** opens its occurrence again only when the new
  debt isn't the reminder's (`Data::edit_reopens`): a reminder whose debt was changed, its
  old bill brought to the new debt, keeps the answer. A reminder with no debt takes any
  positive bill, so no change of its bill's link reopens it (a refund still does).
- **FormDialog's Return hint** (↩ on the default button) is drawn only while the second action
  is there: a newer Money's book drops that action, so a read-only month's Done has none.
- **"Checking folder…"** shows for the first extra folder too, while it is looked at and not
  yet recorded (the page's Another folder line and Settings' Backups line), and still after
  going back to Settings and returning (`backups::Ui::close_page` keeps `checking`).
- **A goal's percentage rounds an exact half away from zero** (6.25% reads 6.3%), like every
  other figure in Money: the owner's call, a deliberate deviation from the handoff's shared
  half-to-even rule (`model::goals` tests pin it).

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
  with `-`, `$` and `€` prefixes); the caret rests after a comma. **Left as a known limit**
  (TODO.md): a double-click on a digit drawn with a comma after it selects only that digit,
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

**Decided fixing the audit's findings** (14 December 2026; two audits of the file layer and
of the arithmetic, every finding verified and covered by a test that failed before; the
three owner calls of the same day are in "Decisions" and the spec; `LEVEL` is 5):

- **Retirement's earliest age**: someone already past their typed age retires now whatever
  the move and bounds neither end of the search, in the ages reported too (`retire::answer`;
  review round 1 of the audit fixes made that hold for a later answer; review round 2 made
  each person move until they reach now, and someone exactly at their age is held at now
  too while anyone's is still ahead). The answer is each person's age (`Answer::earliest: Option<Vec<u32>>`, never
  below their age now, `retire::retire_ages`), compared with the ages the plan as asked
  retires them at (`Answer::asked_ages`), never with the typed ages; Try sets exactly those
  ages. The verdict names a partner past their age "now (at 67)", and the line under it says
  the typed age has passed ("Your partner's…", "Your…", "Both ages…").
- **A goal's target month more than 480 months after the latest snapshot** (a snapshot
  deleted or moved back after the goal was set) is *said*, not worked out: Money projects 40
  years (`Status::beyond`). The list reads "Target past 40 years" (plain, in its date order);
  the goal's page heads its columns with the last month projected ("In Nov 2065", "Gap at the
  end") and says the target month is more than 40 years after the latest snapshot.
- **Gaps under half a unit** are written to the cent ("$0.30 above target"), never "$0 short"
  (`projections::goals::gap_amount`); the goal page already wrote cents.
- **Overview's spending and utilities tiles** count bills from January 1 through today (the
  headline, its spoken label, the month bars and the average's "nothing logged" test), as
  the comparison beside them does (`Figure::to_date`, `Data::monthly_totals_to_date`). The
  recommendation in the brief; Budgets and Cash flow already left dates that haven't come out.
- **Set budgets' "In {year}"** for the current, unfinished year counts bills through today,
  monthly over the months elapsed (today's month whole, from the first tracked month), and
  yearly as the year so far; a finished year is unchanged; a year that hasn't begun has none.
- **Money::parse** refuses a sign inside brackets ("(-50)", "(−$50.25)", "(+5)") as Invalid.
- **The payslip's Each payday column** shares gross less take-home over the rows by the
  largest remainder (`model::payday`): take-home per payday is still `round(take-home ÷ n)`,
  which every screen states.
- **A debt's holdings**: `Data::holdings_of` gives none for an account that is now a debt, so
  no figure counts them (its page, allocations, the one-button fix, the price time, the
  known cost Retirement reads); Holdings across accounts and a refresh already skipped debts.
- **Short money labels** (`format_compact`) round in integers, half away from zero, roll a
  figure that rounds to a thousand of its unit into the next (`$999,950` is `$1M`, `$999.99`
  is `$1K`), and never write `−$0`; Holdings' ring centre (`portfolio::ring_centre`) and Cash
  flow's Kept (a minus only when the figure shown isn't `$0`) follow; a compact change that
  rounds to nothing has no `+`.
- **Joint returns** (`model::pay_joint`): the first of the two in the book takes the rounded
  share, the second the rest; a partner with no salary that year makes the return the
  earner's alone (100%). A payslip row of a joint return reads "2026 table · joint, 59.6%",
  and its accessible name gives the couple's tax and the partner. The disclosure under the
  payslip says the couple's tax is worked out together and this person's share shown.
- **Retirement's cost basis**: an account's known cost is its holdings' costs, each at most
  its value, the whole at most the balance in the latest snapshot (`Data::known_cost`); a
  contribution adds to it every month, a negative monthly amount (only a file) takes its share
  of the grown balance out; at retirement an account below zero adds neither value nor basis.
- **A starting amount** is left out of the file while zero; the example shows only with
  neither amount; the year-zero point of the chart is the starting amount.
- **File layer**: a folder sync after every publish, failures logged ("couldn't sync the
  folder after writing: …", the folder and the error) by the store's thread, which collects
  them from every thread (`write::take_unsynced`; at most 32 kept between looks); one balance per account in a snapshot; `folder::claim_free` claims a
  set-aside or `money.json.before-books` name with the exclusive rename, trying the next name
  when one appears meanwhile; Retirement floors each account at zero when pooling;
  `Money::change_ratio` subtracts in `i128`.
- **Not verified on a Mac**: whether a directory's `sync_all` (Rust's `F_FULLFSYNC` on
  macOS) succeeds on APFS and on network or FAT volumes; a failure is only logged.

**Decided in review round 1 of the audit fixes** (15 December 2026; three outside reviews;
every change covered by a test that failed before it; no new saved field, `LEVEL` stays 5):

- **Ids: counting is made safe instead of files refused.** The 2^53 rule set a newer
  Money's book aside and made a book at or just under it fail every save's read-back (any
  threshold has that edge). It is gone (`MAX_ID`, `highest_id`): any id a file holds opens,
  and `Data::new_id` hands out the largest free id once it can't count on (Data rules, Ids).
- **A couple's earliest age**: those not yet past their typed age move; while anyone does,
  someone already past theirs is held at their age now for every shift: in the search's
  lower bound, its upper bound (`MAX_RETIRE_AGE` less the movers' ages only), the ages
  reported, the sentence and what Try sets ("…13 years later, at 78, with your partner
  retiring now (at 67)", Try 78 & 67). Only with everyone past do all move
  (`retire::retire_ages`). (Review round 2 replaced the rule for someone exactly at their
  age: see below.)
- **Retirement's known cost** is counted against each account's balance in the latest
  snapshot, the one the plan starts from (`Data::known_cost`), so the page's line and the
  pots' basis are one figure: an account that snapshot doesn't record has no known cost. A
  negative monthly amount takes `|m| ÷ the grown balance` of the basis, as `AccountStart::step`
  grows first.
- **A starting amount** in A regular investment grows by the compounding alone,
  `(1 + r)^years` or `(1 + r/12)^(12 × years)`, whatever the cadence (it differed by a cent
  between weekly and monthly); the chart, the table and today's money read the same figure.
- **The joint-return wording**: with one state on a person's pay alone the notes say federal
  tax is the joint return's "after the standard deduction" (the state's own allowances only
  when the state is on the return too), the state note says "{partner} has no state set"
  when the partner has none, and the line under the payslip says "Money works out federal
  income tax on … as one joint return …; Oregon income tax is on Alex's pay alone."
- **The payday column** takes its rows in the payslip's order (before-tax lines, worked-out
  taxes, typed taxes, after-tax lines, each kind as entered), so a tie for a cent goes to the
  row shown higher.
- **Holdings across accounts**: the tab's grouping control and Add holding show only when
  the body has something to show (`Data::has_portfolio`: a holding of an active asset
  account), never over "No holdings yet".
- **An amount that reads "$0" as shown** (under half a unit, whole or compact) has no gain or
  loss colour: muted for a change or a muted figure, the ordinary ink for a plain one
  (`MoneyText::ink`).
- **Folder syncs**: a case-only rename (`folder::rename_case`) and a catalog put back after a
  failed save sync their folder too. A test-only record of synced folders
  (`write::take_synced_under`) shows that saving a book, a new book, a rename, a backup copy
  and the catalog each sync the folder they publish into; the set-aside test meets a dangling
  link at the first name, which only the exclusive rename keeps.
- **Not reachable here**: the case-insensitive branch of `folder::rename` (this host's disk
  is case-sensitive); its step, `rename_case`, is tested directly.

**Decided in review round 2 of the audit fixes** (15 December 2026; three outside reviews, 8,
8.5 and 9 out of 10; every change covered by a test that failed before it; no new saved
field, `LEVEL` stays 5):

- **A couple's earliest age: each person moves earlier until they reach now**
  (`retire::retire_ages`, `retire::answer`). "Ahead" are those whose typed age is above
  their age now. While anyone is ahead, at shift `s` each of them retires at `max(typed + s,
  age now)` and everyone else (at or past their typed age) retires now at every shift; the
  search runs from the shift that brings the *last* of those ahead to now (everyone retiring
  now) to the one that takes the first of them to `MAX_RETIRE_AGE`. With nobody ahead,
  everyone retires now, or all move later (round 3, below); the search always holds the plan
  as asked, so a plan that lasts as asked always has an answer (a partner aged 111 found
  none). 65 typed at 65 beside 65 typed at
  60 now answers 65 & 60 (it said 65 & 65); 60 and 62 both typed 65 answer 60 & 62 (it said
  62 & 62). Try stays stable: someone it brought to now is no longer ahead and is held
  there, and for those still ahead the new shifts are the old search's earlier ones
  (`every_couples_answer_lasts_…` checks it over many couples, with "everyone now when that
  lasts"). `plan` is unchanged: its years to retire is already the latest of those ages.
- **A book put back after a conflicting save** syncs its folder in both outcomes (put back,
  or the displaced file left and named): whichever names are left survive a power cut
  (`revision::publish`).
- **A headline that reads "$0"** takes the ordinary ink: Net worth's headline, household
  take-home and Cash flow's Spent (and Kept) ask `Money::is_negative_whole` /
  `Money::reads_zero_whole`, the one test of "zero in whole units" (`MoneyText::ink`,
  `ChangeText`, `owed_words_whole` and Expenses' small figures use it too). Scenes:
  `networth-headline-zero`, `pay-household-zero`, `cashflow-refund-zero`.
- **The payday column** gives a spare cent only to a row with an amount for the year: a row
  that is nothing for the year (a federal tax of zero beside a negative take-home) is nothing
  each payday (`payday::shares`; all rows only if none has an amount).
- **Today's money under A regular investment** names what goes in: "the starting amount
  counts at its value today" with no regular amount, "… and each deposit at its value when
  it goes in" with both, as the nominal note does.

**Decided in review round 3 of the audit fixes** (15 December 2026; three outside reviews, 8,
9 and 8.5 out of 10; no new saved field, `LEVEL` stays 5):

- **With nobody ahead, everyone moves later from their age now**, by the same number of
  years (`retire::retire_ages`, `least_past`): round 2 moved each from their typed age, so
  a typed age long passed held its person at "now" while the other moved. 67 and 69, both
  typed 65 and a year short, answer 68 & 70 (it said "at 68, with your partner retiring now
  (at 69)"); both 70, typed 60 and 68, five years short, answer 75 & 75 (it said 70 & 75).
  Someone already at `MAX_RETIRE_AGE` stays at now and bounds nothing (60 beside a partner
  of 111 found no age). The household's year is unchanged: at shift `s` the plan retires
  `s − least_past` years from now, which is what the ages now say. Try is stable as before
  (those it moved are ahead afterwards, and their earlier shifts are the ones that came
  short).
- **A change badge with no percentage** (last year's bills came to nothing) shows the
  amount, so it follows the amount's rule: one that reads "$0" is "No change" in the muted
  ink, with no arrow (`ChangeText`; Overview's spending and utilities tiles).
- **Retirement's gains note** says "No counted account holds money taxed on gains now." when
  the counted gains-taxed accounts come to nothing: true with no such account and with one
  at zero (it said no account "is taxed on gains").
- **Looked at and left** (reviewers' findings not taken, each for the reason given):
  a starting amount whose exact value is a half-cent tie can land a cent either way
  ($157 at 3.5% for a year: $162.49), as every projection can (f64, rounded once at the
  edge); A regular investment's end value stops at Money's largest amount while "paid in"
  doesn't, which a regular amount alone already reached before the starting amount; at the
  top of a u64 ids count down, so recent-entry suggestions there are in the other order;
  `payday::shares` takes a cent off the largest remainder when asked to take one off, which
  a payslip never asks; a goal already reached whose month is past 40 years says "above
  target".

**Decided: one fixed view row across screens** (December 2026; no saved fields changed,
`LEVEL` stays 5):

- Every screen with views (**Net worth**, **Expenses**, **Cash flow**, **Projections**) puts
  its view switch in `TopBar::fixed_row` via `ui::view_row` with `SegmentedControl::as_tabs`,
  so the tabs sit at the same `(x, y)` on every screen and detail page (sidebar shown or
  hidden). Screens without views (Overview, Pay, Retirement, Settings) and Net worth before
  the first snapshot show no row.
- Net worth moves **Accounts / Snapshots / Saved vs grew / Holdings** out of the section
  heading into the fixed row; section headings (`Accounts`, `Saved vs grew`, `Current
  holdings`) keep each view's own table controls (comparison date pickers, interval pickers
  and `Edit amounts`, `By holding / By kind` and `Add holding`). An account's page and a
  holding's page keep the row with the tab they were opened from selected; an account's back
  link names its return tab (`‹ Accounts` or `‹ Holdings`, and opening an account from a
  goal selects `Accounts`).
- Cash flow moves **By month / Income** out of the toolbar into the fixed row.
- Projections moves **Scenarios / Regular investment / Goals** out of the toolbar into the
  fixed row, with the shared horizon (`1Y`–`40Y`, `Custom`) at the row's trailing edge on
  Scenarios and Goals; the custom stepper wraps under the presets without shifting the tabs.
  A goal's page keeps the row with `Goals` selected.

**Decided while building recurring income schedules and Next 12 months** (21 December 2026;
raises `LEVEL` from 5 to 6, `VERSION` stays 2):

- **Fixed view row over toolbar switch:** following PR #14, Cash flow puts `By month`,
  `Income`, `Schedules`, and `Next 12 months` in `TopBar::fixed_row` (`ui::view_row`) rather
  than in the toolbar as drawn in the earlier mockups; the period picker stays in the
  toolbar context on By month and Income and is hidden on Schedules, Next 12 months, and
  during `Just recorded` batch review.
- **No silent cap in `All dates`:** Upcoming payments loads 12 months at a time and offers a
  `Show more` button in the footer whenever any matching schedule has occurrences beyond the
  loaded range, so distant schedules (or multi-year scrolling) are always reachable without
  building unbounded lists.
- **Idempotency watermark + early-consumption list:** each schedule persists
  `processed_through` (monotonic high-water mark for nominal slots), `consumed_early` (for
  occurrences moved earlier than their nominal date so they never double-record when the
  nominal date passes), and `pending_matches` (collisions held on return until resolved),
  while `Data::record_ids()` also retains schedule ids referenced by surviving receipts'
  `scheduled_origin` so deleting a schedule can never cause id reuse even at `u64::MAX`.
- **Read-only newer book guard:** `books::guard::banner` appends the overdue unrecorded
  payment count (`Data::overdue_schedule_count`) when a read-only newer book has due
  schedules, while `Next 12 months`'s session-only Monthly spending field and `Schedules`'s
  filters stay usable under `ui::edits::looking()`.

**Decided while building Net worth › Overview** (21 December 2026; raises `LEVEL` from 7 to
8, `VERSION` stays 2):

- **Fixed view row and summary continuity:** `Overview` is segment 0 of Net worth's fixed
  view row (`Overview / Accounts / Snapshots / Saved vs grew / Holdings`) with accessible
  description `"Net worth overview"`; the existing summary block and history chart remain
  above all five tabs (beside their contents in a large window, `Layout::wide`). When viewing the latest snapshot on Overview, the headline
  `Total net worth on {date}` is a clickable drill-down into Total net worth.
- **Wire invariants with `serde_ignored` preserved:** `Account` deserializes through a
  private `RawAccount` struct so `books::folder` still catches unfamiliar fields via
  `serde_ignored` while rejecting invalid `Account::breakdown` invariants (asset fields on a
  liability, `share_bps` outside `1..=9999`, or `second_class == primary`) as `Damaged` at
  `<= LEVEL` and `Newer` at `> LEVEL`.
- **Single-modal child flow:** opening `Net worth choices` from Add account or Edit account
  unmounts the parent dialog while preserving its draft, applies changes on `Apply`, and
  restores the parent on close so only one modal is active at a time.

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
- **Long names beside another column** are cut at their own (Holdings, Saved vs grew: wide
  layout only); in Retirement's list one too long to sit beside the tax choice sends the
  choices below, as in a small window.
- **A Select's placeholder keeps its "…"** ("Choose…"), like progress words and menu rows. The
  growing-debt warning names Assumptions rather than "below", which it may be beside.

**Decided in council round 2** (21 December 2026; no saved field, `LEVEL` stays 8; every change
tested; smaller windows byte-identical): the lists a large window puts beside something else
are narrower than the page they came from, so there, and only there (`Layout::wide()`):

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
- **Known, the same at every size:** Projections' monthly cells clip a long amount behind a wide
  symbol (`CHF`), and an account page's holdings cut a long quantity or value.

## Quality bar

- Looks like a calm, native Mac app: generous spacing, clear type hierarchy, numbers right-aligned
  in tabular figures, negative amounts and losses clearly distinguished, light and dark both
  correct. Check both themes at `--scale 2`.
- Every screen has a useful empty state.
- Amount input accepts what people type (`1234.5`, `1,234.50`, `$1,234.50`, `-50`) and rejects the
  rest with an inline message, never a panic.
- Keyboard: Tab order follows the visual order; Enter submits a dialog; Esc cancels it.
- No `unwrap`/`expect` on anything derived from user input or the data file.
- Keep source files under about 500 lines; put tests in a sibling `tests.rs`.

## Git

Commit your work in small, described commits on the branch you were started on. Do not push, add
remotes, or rewrite history. Do not commit `target/`, `dist/`, snapshots or data files.
