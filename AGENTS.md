# Money

A personal-finance desktop app for one person on their Mac: net worth, bills, income, and
projections. Each set of finances is a **book**: one file, and a folder for its receipts once it
has any, kept completely apart from the others. Built with [Rune](https://github.com/anomalyco/rune), a native GPU-rendered Rust UI
framework, pinned to `dev` revision `1e8b886a0770`. Nothing else depends on this repo.

**This file is short on purpose.** Codex and Antigravity cut instruction files off at 32 KB and
24 KB, so it stays under 20,000 bytes and the detail lives in `docs/`. Put new detail there,
not here.

## Read before you change something

| Changing | Read first |
| --- | --- |
| What a screen does | its page in `docs/spec/`: [net worth](docs/spec/net-worth.md), [expenses and CSV](docs/spec/expenses.md), [cash flow](docs/spec/cash-flow.md), [projections](docs/spec/projections.md), [pay](docs/spec/pay.md), [retirement](docs/spec/retirement.md), [overview](docs/spec/overview.md), [books, passwords and backups](docs/spec/books.md), [settings](docs/spec/settings.md), [updates](docs/spec/updates.md) |
| Behaviour that looks odd or wrong | search `docs/choices/` for it: it may have been chosen. Start with [behaviour](docs/choices/behaviour.md); the others are [item 14](docs/choices/item-14.md), [grouping and switching](docs/choices/grouping-and-switching.md), [audit fixes](docs/choices/audit-fixes.md), [view row](docs/choices/view-row.md), [income schedules](docs/choices/income-schedules.md), [Cash flow's Calendar](docs/choices/cash-flow-calendar.md), [Net worth's Overview](docs/choices/net-worth-overview.md), [large windows](docs/choices/large-windows.md), [privacy mode](docs/choices/privacy-mode.md), [split purchases](docs/choices/split-purchases.md), [receipts](docs/choices/receipts.md), [subscriptions](docs/choices/subscriptions.md), [life events](docs/choices/life-events.md), [saved forecasts](docs/choices/saved-forecasts.md), [milestones](docs/choices/milestones.md), [monthly review](docs/choices/monthly-review.md). Limits left on purpose are in [known limits](docs/choices/known-limits.md) |
| Anything the owner decided | [decisions](docs/decisions.md) |
| Saved data, books, backups, the log, tax tables | [data](docs/data.md), and [encryption](src/books/ENCRYPTION.md) |
| Any UI | [shared widgets](docs/ui.md) and [Rune's pitfalls](docs/rune.md) |
| Where code goes, `App`, saving, menus | [architecture](docs/architecture.md) |
| UI tests | [headless tests](docs/testing.md) |
| Scenes | [scenes](docs/scenes.md) |
| The build, the icon, packaging, releasing | [build](docs/build.md) |
| Speed | [performance](docs/performance.md) |

When you change behaviour, update its page in `docs/spec/`. A choice worth remembering goes in
`docs/choices/`, a decision of the owner's in `docs/decisions.md`.

## Layout and layering

One crate, split by feature. [Architecture](docs/architecture.md) has every module.

- `src/model/`: the domain: arithmetic, parsing, the saved document. **Pure:** no Rune, files,
  network or other modules of the crate.
- `src/ui/`: shared widgets, theme, layout. **Never imports a screen.**
- `src/{overview,networth,expenses,cashflow,projections,pay,retirement,settings}/`: the screens.
  They format and lay out; the arithmetic is in `model/`.
- `src/books/`, `src/backups/`, `src/store*.rs`: files, on the store's one background thread.
- `src/receipts/`: receipts on bills: previews, the viewer, exporting. Their files are in `books/`.
- `src/prices/` and `src/updates/`: **the only network code**. Prices runs only from the Refresh
  prices button; updates once per launch, then only when asked.
- `src/app.rs`, `shell.rs`, `menu.rs`, `main.rs`: hold it together. Shared, so keep changes small.

`unsafe` is denied everywhere except two macOS-only places: the macOS half of
`src/books/touch_id.rs`, and `src/receipts/heic.rs`.

## Commands

This host has **no Rust toolchain and no display**. Run everything from the repo root through
`./dev`, which uses a container:

```sh
scripts/guardrails                  # the quick checks: seconds, no build
./dev cargo test                    # unit and headless UI tests
./dev cargo clippy --all-targets    # lints (must be clean)
./dev rune check --pins-only        # after touching Cargo.toml
./dev cargo run -- --snap /abs/path/out.png --scene <scene> --settle --scale 2 [--theme dark] [--size 1180x760]
scripts/snaps.sh [prefix]           # scenes, light and dark, into target/snaps/
```

- While iterating, run only the tests you need (`./dev cargo test <name>`) and
  `scripts/guardrails`. **Run the whole suite and clippy once, at the very end**: after the last
  review round when there is a review (not after each round), and before merging. If that run
  leads to a code change, run them again. The suite takes about 10 minutes.
- Checkouts share compiled libraries through [the build cache](docs/build.md#the-build-cache), so
  a new worktree doesn't compile Rune again.
- **You cannot open a window here.** Don't claim a screen works without looking at a render of
  it: both themes, the default size, the smallest (`--size 860x560`), and a large one
  (`--size 2316x1417`) where the layout changes there.
- `packaging/build-mac.sh` is slow. Run it only when asked.

## Decided by the owner

Don't reverse any of these without asking. The reasons and details are in
[decisions](docs/decisions.md).

- A macOS app, built on this Linux host. One person, no login, no bank connections. Data entry
  is by hand, plus CSV files the person chooses, read on the Mac, with nothing posted until they
  confirm.
- The only network access is Refresh prices, in a book whose Prices switch is on, and updating
  Money: one check per launch, then only the person's own checks and downloads. Nothing else runs
  in the background, and nothing repeats by itself.
- A check never downloads, and only "Restart and install" installs: an ordinary quit never does.
- The update signing key is never printed, copied, committed or replaced ([build](docs/build.md)).
- Books are separate: no shared categories, no merged dashboard. A password is optional, per book.
- Bills are logged one by one. Income is only the receipts recorded, typed or from a schedule.
- Pay feeds nothing by itself; a button can copy its take-home into a receipt or a schedule.
- Pay uses the bundled tax tables, opt-in per person. Retirement takes typed rates.
- A book from a newer Money opens read-only and is never written. Restoring makes a new book.
- Switching a screen, page, view or tab is instant. Dialogs and menus keep their motion.
- Screens with views show them as tabs in one fixed row under the toolbar.
- Windows under 1850 points wide keep their original layout, sidebar shown or hidden;
  large-window changes sit behind `Layout::wide()` or `Layout::size(..)` (and columns that fit
  long names and amounts behind `Layout::roomy()`).
- Dark mode is a blue slate, with no neutral greys.
- Escape goes back one step and never discards anything typed.
- Buttons and links in the window don't end in "…"; menus do.
- Don't bump the Rune revision.

## Rune

There is no documentation site: the source, at the pinned revision, is in
`~/.cache/rune-cross/rune-src`. [Rune's pitfalls](docs/rune.md) says what to read.

- State is one `App` struct. Views are plain functions `fn(&App, &mut Cx<App>) -> El`; handlers
  mutate `&mut App`. There are no component instances and no hidden local state.
- Give every interactive or animated element an explicit, feature-prefixed `.key("networth/…")`.
- No file I/O on the UI thread during frames or input. Saving happens off-thread (`store.rs`'s
  saver thread; loading happens once in `main`, before the event loop).
- `poll` returns true only when visible state changed; an idle window draws nothing.
- Lists that can grow (bills, snapshots) use `virtual_rows` or the kit `Table`.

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
- **Amounts.** Display with `MoneyText` or `Money::format*` using `s.money_fmt()` (or
  `s.money_fmt_for(sym)` for another book) — never format cents yourself or check `hide_amounts`
  per call site; only non-display code (saving, CSV files, prefilling editable text) calls
  `Money::format_plain*` or `MoneyFmt::visible`. Liabilities are positive amounts owed, shown
  without a minus. A drop in a liability or in spending is good: use `good_when_down`. The
  display minus is U+2212 (`−`); parsing accepts it and `-`.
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
- **Files** are at most 500 lines (`scripts/guardrails` checks); tests go in a sibling
  `*_tests.rs` or `tests.rs`. Longer files are listed with a ceiling in
  `scripts/guardrails-ceilings.txt`. Ceilings only go down: split the file rather than raise one
  or add an entry, unless the owner agrees.
- **New schema fields** go in with `#[serde(default)]` **and raise `model::LEVEL`** (no version
  bump); don't rename or remove fields. A build that knows a lower level opens the book
  read-only and writes nothing (`books::guard`), so nothing it doesn't know is dropped.

## Data rules

How the code implements these is in [data](docs/data.md).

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
- **One folder per book for its receipts**, `Books/<Name> Receipts/`, only once it has one. A file
  there is written once, before the book that lists it is saved, and removed only after the book
  that doesn't is. A missing one never stops anything, and its entry is never dropped. In a book
  with a password no receipt is ever written readable but by Save a copy and Export receipts.

## Testing

- **`model/`**: every rule and calculation has tests, without a runtime.
- **Files, books, backups, encryption**: the real code on a `testutil::TempDir`. Only the Trash,
  the Keychain, Touch ID, the price services, GitHub and the app swap are stood in for.
- **Screens**: headless tests that click and type in the real app, plus a look at the renders.
- Never read or write the real data folder in a test or a snapshot.

## Quality bar

- Looks like a calm, native Mac app: generous spacing, clear type hierarchy, numbers right-aligned
  in tabular figures, negative amounts and losses clearly distinguished, light and dark both
  correct. Check both themes at `--scale 2`.
- Every screen has a useful empty state.
- Amount input accepts what people type (`1234.5`, `1,234.50`, `$1,234.50`, `-50`) and rejects the
  rest with an inline message, never a panic.
- Keyboard: Tab order follows the visual order; Enter submits a dialog; Esc cancels it.

## Changes

- Money has no feature flags. New features ship without one.
- Commit in small, described commits on a branch, never on `main`. Push and open a PR when the
  owner asks. Don't add remotes or rewrite history.
- A pre-push hook runs `scripts/guardrails`. Turn it on once per clone:
  `git config core.hooksPath .githooks`.
- Never commit `target/`, `dist/`, snapshots (but for the README's, in `docs/images/`), QA
  reports from a Mac, data files, secrets or home-folder paths.
