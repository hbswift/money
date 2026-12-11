# Money

A personal-finance desktop app for one person on their Mac: track net worth, log bills to see annual
utility and overall expenses, compare net-worth snapshots, and project net worth forward. Built with
[Rune](https://github.com/anomalyco/rune), a native GPU-rendered Rust UI framework, pinned to `dev`
revision `8aed060e62bc`.

## Decisions already made (by the owner)

- **Platform:** a Rune app shipped as a macOS `.dmg` (universal, macOS 13+). Developed and built on
  this Linux server.
- **Data entry is manual.** No bank connections, no CSV import, no network access at all. All data
  lives in one local file.
- **Expenses are logged bill by bill** (date, category, amount), not estimated from recurring amounts.
- **Projections are per account, with scenarios.** Each account has its own growth rate and monthly
  contribution or payment, and named scenarios are drawn side by side.
- Single user, single currency (symbol configurable, default `$`), no login, no encryption.

## Build environment

This host has **no Rust toolchain and no display**. Run everything through `./dev`, which executes a
command in a Docker container (Rust 1.99.1, the `rune` CLI, software Vulkan):

```sh
./dev cargo test                    # unit and headless UI tests
./dev cargo clippy --all-targets    # lints
./dev rune check --pins-only        # Rune pin consistency (run after touching Cargo.toml)
./dev cargo run -- --snap /abs/path/out.png --scene <scene> --settle --scale 2 [--size 1180x760]
./dev cargo run -- --tree /abs/path/tree.json --scene <scene> --settle
```

- The first build in a fresh checkout compiles Rune and takes about 4 minutes; after that, seconds.
- **You cannot open a window here.** Check your UI by rendering a PNG with `--snap` and looking at
  it with your image-reading tool, by dumping the element tree with `--tree`, and by headless tests
  that drive clicks and keys (`rune::Runtime`, `App::headless_runtime`; see the test in Rune's
  `examples/hello` and "Agent tooling" in the Rune README). Do not claim a screen works without
  having looked at a render of it.
- Write snapshots outside the repo or under `target/` so they are never committed.
- `packaging/build-mac.sh` cross-builds the macOS dmg. It is slow; leave it to the orchestrator
  unless your task says otherwise.
- Never read or write the real user data file in tests or snaps. Tests use in-memory data or a temp
  directory through `MONEY_DATA_DIR`.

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
- No file I/O on the UI thread during frames or input. Saving happens off-thread (`rune::task`).
- `poll` returns true only when visible state changed; an idle window draws nothing.
- Lists that can grow (bills, snapshots) use `virtual_rows` or the kit `Table`.
- Theme with `rune_kit::Kit` built from our own palette (`Kit::neutral` / `Kit::from_palette`),
  following the system light/dark setting. Do not depend on `rune-theme-opencode`.
- Keep `rune` and `rune-kit` on the same git URL and `rev`, with the `[patch.crates-io]` block
  unchanged. Do not bump the Rune revision.

## Architecture

One crate. Modules are split by feature so several agents can work at once without touching the
same files. **Stay inside the files your task owns.** If you must change a shared file, make the
smallest additive change and say so in your final report.

```
src/main.rs          entry point: AppSpec, scenes, window
src/app.rs           App state (shared): data, route, per-feature UI state, save plumbing
src/model/           pure domain code, no Rune imports, fully unit-tested
  mod.rs             Data (the whole saved document), ids, Money (cents), Date
  accounts.rs        Account, AccountKind, AccountCategory, Snapshot       (net worth)
  expenses.rs        ExpenseCategory, Bill                                 (expenses)
  projection.rs      Assumption, Scenario, projection engine               (projections)
  demo.rs            realistic sample data for scenes and tests; never saved
src/store.rs         load/save of Data as versioned JSON, atomic, off the UI thread
src/shell.rs         sidebar navigation and page frame
src/ui/              shared widgets: money formatting and parsing, amount field, stat card,
                     delta badge, empty state, confirm dialog, page header
src/overview/        dashboard across all features
src/networth/        accounts, balance updates, snapshots, comparison, history chart
src/expenses/        bill log, categories, annual totals, year-over-year
src/projections/     per-account assumptions, scenarios, projection chart
src/settings/        currency symbol, data file location
```

- Each feature module owns a `Ui` struct (its transient view state: open dialogs, form drafts,
  selections) stored as a field on `App`, and exposes one `view` function that the shell calls.
  Adding a feature is one field and one match arm.
- `model/` holds data types and all arithmetic (totals, deltas, rollups, projections) as pure
  functions with unit tests. Views format and lay out; they do not compute.
- Every mutation of saved data goes through `App` methods that mark the document dirty so the
  store saves it. Views never write files.
- Each screen has a headless **scene** (registered in `main.rs`) that shows it filled with the demo
  data, plus an empty-state scene. Keep scenes working; they are how screens get reviewed.

## Data rules

- Amounts are `i64` **cents**. Never store or sum money as floating point. Projections compute in
  `f64` and round to cents at the edge.
- Liabilities are stored as positive balances owed; net worth = assets − liabilities.
- Dates are calendar dates (`YYYY-MM-DD`) in local time, no time-of-day.
- The saved file is JSON with a top-level `"version"`. Unknown fields must not make loading fail
  destructively: if a file cannot be parsed, keep it (rename to a `.corrupt-<timestamp>` copy), tell
  the user, and start empty. Never silently overwrite data that failed to load.
- Saves are atomic (write a temp file, then rename).
- Deleting an account that has snapshot history archives it instead, so history stays intact.

## Product spec

**Net worth.** Accounts are assets (cash, investments, retirement, property, vehicle, other) or
liabilities (mortgage, loan, credit card, other). "Update balances" opens a form listing every
active account, prefilled with its latest balance, with a date (default today) and optional note;
saving records a **snapshot**. One snapshot per date: saving again on the same date replaces it.
The screen shows current assets, liabilities and net worth; the change since the previous snapshot
(amount and percent) in total and per account; a **compare** view for any two snapshots (default:
latest against the one before), listing each account's balance in both, the difference, and totals;
a net-worth-over-time line chart; and the snapshot history with edit and delete.

**Expenses.** Bills have a date, category, amount and optional payee/note. Categories are
user-editable and each is flagged utility or not (defaults: Electricity, Gas, Water, Internet,
Phone, Trash as utilities; Housing, Insurance, Groceries, Transport, Subscriptions, Health, Other
as non-utilities). Pick a year: see total spent, the utilities-only total, a month-by-category
grid, a monthly bar chart, and year-over-year comparison per category (this year, last year,
difference). A "utilities only" filter applies to all of it. Add, edit and delete bills quickly;
adding a run of bills in a row should not require the mouse.

**Projections.** Starting from the latest snapshot. Each account has assumptions: an annual rate
(growth for assets, interest for liabilities; may be negative) and a monthly amount (contribution
for assets, payment for liabilities). Monthly compounding; a liability stops at zero. **Scenarios**
are named sets of these assumptions (defaults: Conservative, Expected, Optimistic); the user can
add, rename, duplicate and delete them and edit any account's assumptions per scenario. Choose a
horizon (1–40 years): a chart draws every scenario's net worth as its own line, and a table gives
each scenario's projected net worth at milestone years, with assets and liabilities.

**Overview.** The landing screen: net worth now and its change since the last snapshot; assets and
liabilities; this year's spending and utilities against last year's to the same date; a small
net-worth history chart; and where the Expected scenario puts net worth in 10 years. Each block
links to its screen. With no data, it explains the first step (add accounts) instead of zeros.

**Settings.** Currency symbol, and where the data file lives.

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
