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
command in a Docker container (Rust 1.99.1 with clippy, the `rune` CLI, software Vulkan):

```sh
./dev cargo test                    # unit and headless UI tests
./dev cargo clippy --all-targets    # lints (must be clean)
./dev rune check --pins-only        # Rune pin consistency (run after touching Cargo.toml)
./dev cargo run -- --list-scenes    # every scene name
./dev cargo run -- --snap /abs/path/out.png --scene <scene> --settle --scale 2 [--theme dark] [--size 1180x760]
./dev cargo run -- --tree /abs/path/tree.json --scene <scene> --settle
scripts/snaps.sh [prefix]           # every scene (or those starting with prefix), light + dark, into target/snaps/
```

- The first build in a fresh target directory compiles Rune: about 2 minutes alone, about 6 when
  four run at once. After that, seconds.
- **You cannot open a window here.** Check your UI by rendering a PNG with `--snap` and looking at
  it with your image-reading tool, by dumping the element tree with `--tree`, and by headless tests
  that drive clicks and keys (see "Headless UI tests" below). Do not claim a screen works without
  having looked at a render of it, in both themes (`--theme light|dark`) and at the minimum window
  size (`--size 860x560`) as well as the default.
- `scripts/snaps.sh` passes `--chrome`, which draws the macOS traffic lights (outlined in cyan) so
  you can see that nothing sits under them. `SIZE=860x560 scripts/snaps.sh networth` checks the
  minimum size; `SNAPS=/abs/dir` writes elsewhere.
- Write snapshots outside the repo or under `target/` so they are never committed.
- `packaging/build-mac.sh` cross-builds the macOS dmg. It is slow; leave it to the orchestrator
  unless your task says otherwise.
- Never read or write the real user data file in tests or snaps. Headless runs (`--snap`, `--tree`,
  tests) never load or save it: `main` checks `rune::is_headless()`, and scene/test `App`s have no
  store. Tests that need a real file use `testutil::TempDir` and an explicit `Store`.

## Per-feature builds (parallel work in one checkout)

The four screens are Cargo features, all on by default: `overview`, `networth`, `expenses`,
`projections`. Build and test **only your screen** with your own target directory, so another
engineer's half-finished directory can't break your build and two builds never fight over
`target/`:

```sh
# Net worth engineer
CARGO_TARGET_DIR=target/networth ./dev cargo test --no-default-features --features networth
CARGO_TARGET_DIR=target/networth ./dev cargo clippy --all-targets --no-default-features --features networth
CARGO_TARGET_DIR=target/networth FEATURES="--no-default-features --features networth" scripts/snaps.sh networth

# Expenses: same with expenses (target/expenses); Projections: projections (target/projections);
# Overview: overview (target/overview).
```

- With a feature off, its module, its `App` field, its sidebar entry, its route arm and its scenes
  are compiled out. `Route` keeps every variant; a compiled-out route shows Settings.
- `model/`, `store.rs`, `ui/`, `settings/` and the shell are always built. If you change one of
  them (additively, and say so in your report), also run the full build: `./dev cargo test`.
- Each target directory costs a first build (see above) and about 5 GB of disk. `dev` passes
  `CARGO_TARGET_DIR` (relative to the checkout) into the container. Four such builds were run at
  once while setting this up, each in its own target directory, and all passed.
- **The gating is temporary.** Every gate is marked `// feature-gate: remove when screens merge`,
  in `main.rs`, `app.rs` and `shell.rs` only, plus the `[features]` block in `Cargo.toml`. To
  remove: delete the four features and `default`, delete every marked `#[cfg(...)]` line (keep the
  item under it), delete the `cfg_attr(..., allow(dead_code, unused_imports))` at the top of
  `main.rs` and the `#[allow(unreachable_patterns)]` arm in `shell::screen`.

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
  series colours run through success/danger: use `MoneyLineChart`.
- **Text alignment** is `.align(Align::End)` on a `text(..)` that has a width; there's no
  `text-align` on the parent. Per-side borders are `.border_sides([top, right, bottom, left], c)`.
- **Wrapping rows** are `.flex_wrap()`; `.wrap()` is text wrapping.
- **Big figures in narrow cards** overflow at the minimum window size; `StatCard` shows whole
  units. Check `--size 860x560`.
- **Attach button handlers on the kit builder** (`Button::new(..).on_press(..).build(k)`) so the
  kit can drop them when the button is disabled.
- **Lens closures** (`on_edit(|s: &mut App| &mut s.x.edit)`) are higher-ranked
  (`for<'a> Fn(&'a mut S) -> &'a mut T`): write them inline at the call. A generic helper that
  composes lenses needs `'static` bounds on its type parameters (see `lens` in `ui/amount.rs`).
- **`AppSpec::scenes` wants a `&'static` slice**: `main.rs` builds a `Vec` and leaks it once.
- **Headless runs skip `App::on_ready`**, and `rune::is_headless()` answers before `run`: that's
  how `main` avoids reading the real data file in `--snap`/`--tree`.
- **`std::env::set_var` is `unsafe` in edition 2024** and the crate forbids unsafe: functions that
  read the environment take a lookup closure (`store::data_dir_with`) so tests can inject values.
- **`--theme light|dark`** is Rune's flag for the system appearance in headless runs;
  `Env::new(dark, scale)` in tests.
- Concurrent `./dev cargo` runs share the registry cache in `~/.cache/rune-cross`; a second run may
  print "Blocking waiting for file lock" briefly. That's expected; separate `CARGO_TARGET_DIR`s
  keep the builds themselves apart.

## Architecture

One crate. Modules are split by feature so several engineers can work at once without touching the
same files. **Stay inside the files your task owns.** If you must change a shared file, make the
smallest additive change and say so in your final report.

```
src/main.rs            mods, spec() (AppSpec), rune_app() (chrome + quit hook), scenes(), main
src/app.rs             App, Route, Scene; edit/poll/flush save plumbing          (shared)
src/shell.rs           window: sidebar nav, notice banner, route → screen, keys  (shared)
src/store.rs           data folder, load (corrupt-file rule), background saver   (shared)
src/testutil.rs        test helpers: TempDir, headless runtime, a11y-tree queries
src/model/             pure domain code, no Rune imports, fully unit-tested
  mod.rs               Data (the saved document), Settings, VERSION, normalize, new_id
  ids.rs               AccountId, SnapshotId, CategoryId, BillId, ScenarioId
  money.rs             Money (i64 cents): parse, format, format_signed/whole/compact/plain
  date.rs              Date (calendar date): today, month arithmetic, iso/short formats
  accounts.rs          Account, AccountCategory, AccountKind, Snapshot, Balance, Totals  (net worth)
  expenses.rs          ExpenseCategory, Bill, DEFAULT_CATEGORIES                         (expenses)
  projection.rs        Scenario, ScenarioPreset, Assumption                              (projections)
  demo.rs              realistic deterministic sample document; demo::today() = 2026-11-20
src/ui/                shared widgets (see "Shared widgets"), theme, icons, the widget gallery
src/overview/mod.rs    STUB  — overview engineer
src/networth/          worked example — net worth engineer
  mod.rs               Ui, SCENES, view (header, totals, account list)
  add_account.rs       the "Add account" FormDialog
  actions.rs           impl App { open_add_account, cancel_add_account, submit_add_account }
  tests.rs             headless tests driving the dialog end to end
src/expenses/mod.rs    STUB  — expenses engineer
src/projections/mod.rs STUB  — projections engineer
src/settings/          currency symbol, data file location (complete)
scripts/snaps.sh       render scenes in light and dark
```

### `App`

```rust
pub struct App {
    pub data: Data,            // the document; read freely, change only via App::edit
    pub today: Date,           // fixed at start (demo::today() in scenes): use this, never Date::today()
    pub route: Route,          // Overview | NetWorth | Expenses | Projections | Settings | Widgets
    pub notice: Option<String>,// shown above every screen (load problem, save failure)
    pub data_path: Option<PathBuf>,
    pub sidebar: PaneState,
    pub overview: overview::Ui,     // one per feature, defined in the feature's module,
    pub networth: networth::Ui,     // the feature's to extend (open dialogs, drafts,
    pub expenses: expenses::Ui,     // selections, chart hover, chosen year/horizon…)
    pub projections: projections::Ui,
    pub settings: settings::Ui,
    pub gallery: ui::gallery::Ui,
    /* private: store, dirty flag, last save error */
}
App::new(data, Option<Store>, today)   App::scene(data, route)   App::from_loaded(loaded, dir)
app.edit(|d: &mut Data| …) -> R        app.symbol()   app.navigate(route)   app.is_dirty()   app.saves()
```

- **Mutations.** Every change to saved data is `self.edit(|d| …)`. It marks the document dirty;
  `poll` (start of each frame and right after handlers) hands a clone to the `Store`'s thread, which
  coalesces bursts (writes 400 ms after the last edit, at most 2 s after the first) and writes
  atomically. `on_quit` calls `App::flush`, which writes now and waits (≤ 5 s). Views never write.
- **Feature methods** live in the feature's own `actions.rs` as `impl App { … }` blocks (Rust allows
  impl blocks anywhere in the crate), so nobody edits `app.rs` to add one. Pure data operations go
  on `Data` in the feature's model file, with unit tests, and the `App` method wraps them in `edit`.
- Feature `Ui` structs must be `Default` (`App::new` builds them with `Default::default()`).

### A screen

```rust
// src/<feature>/mod.rs
#[derive(Default)]
pub struct Ui { /* transient state */ }
pub const SCENES: &[Scene] = &[("<feature>", |s| *s = App::scene(demo::data(), Route::X)), …];
pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> El
```

- `k` is this frame's kit (light or dark, built by `ui::theme::kit`). Read colours from `k.c`, type
  from `k.ty` and `ui::theme`, never raw colours.
- `layer` collects overlays: pass it to `FormDialog::build`, `ConfirmDialog::build`, `Select::build`,
  `DateInput::build`, menus, popovers. The shell mounts it above the window (`rune_kit::root`).
- Return `ui::page(k, "<feature>", header, sections)`: it scrolls, pads, caps the width and keeps
  scroll position per screen.
- Keys are feature-prefixed: `networth/add-account`, `networth/account-{id}`, `expenses/bill-{id}`.
  Use record ids, never list indices. Shared widgets don't key their root, so **key what you put
  in a list** (`StatCard…build(k).key("overview/net-worth")`); duplicate sibling keys panic in tests.

### Scenes

Every screen has at least `<feature>` (demo data) and `<feature>-empty` (`Data::new_file()`),
listed in its own `SCENES` and collected by `main.rs::scenes()`. Current scenes:

| Scene | Shows |
| --- | --- |
| `overview`, `overview-empty` | Overview stub with demo data / empty state |
| `networth`, `networth-empty` | Net worth with demo data / empty state |
| `networth-add`, `networth-add-invalid` | the Add account dialog, empty / with inline errors |
| `expenses`, `expenses-empty` | Expenses stub |
| `projections`, `projections-empty` | Projections stub |
| `settings`, `settings-invalid` | Settings, valid / invalid currency symbol |
| `notice` | the corrupt-file notice banner |
| `widgets`, `widgets-confirm` | every shared widget; the confirm dialog open |

To add one, append `("networth-compare", |s| { *s = App::scene(demo::data(), Route::NetWorth); s.networth.… = …; })`
to your `SCENES`. Name it `<feature>-<state>`. Scenes start from `App::scene`, so they use
`demo::today()` and have no store: they can never touch the real data file. Light and dark are
not separate scenes: pass `--theme light|dark` (the snaps script does both).
`app_tests::every_scene_renders_in_both_themes` builds every scene in both themes with strict keys,
so a broken scene fails `cargo test`.

### Headless UI tests

`networth/tests.rs` is the example to copy. The pattern:

```rust
use crate::testutil::{TempDir, frames, node, press, runtime, shows_text, type_text};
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
- To test saving, give the `App` a real store on a temp dir (`App::new(data, Some(Store::open(dir)),
  demo::today())`), then `rt.state.flush()` and `store::load(&dir)`.
- `rt.update(|s, tx| tx.focus("key", false))` focuses a field directly.
- Pure logic (model, parsing, arithmetic) is tested without a runtime, in `*_tests.rs` beside the
  file (`#[cfg(test)] #[path = "foo_tests.rs"] mod tests;`) or `tests.rs` in a module directory.

## Shared widgets (`src/ui/`)

Built once on the kit so every screen matches. Use them instead of styling your own; if one is
missing something, add an option (additively) rather than forking it. `--scene widgets` shows them
all.

| Need | Use |
| --- | --- |
| Any amount on screen | `MoneyText::new(m, sym)` — tabular figures, end-aligned in the width you give it, negatives in the loss colour. `.change()` for signed, gain/loss-coloured deltas (`.good_when_down()` for debt and spending), `.muted()`, `.compact()` (`$1.25M`), `.whole()` (`$461,876`), `.style(..)`, `.align_start()` |
| A change with its percent | `DeltaBadge::new(change, old.change_ratio(new), sym)` (`.good_when_down()`) |
| A headline figure | `StatCard::new(label, amount, sym).delta(..).caption(..).on_press(..)`; whole units unless `.cents()`. Put several in a `row().gap(16.0)` with `.grow(1.0).w(0.0)` each |
| The top of a screen | `PageHeader::new(title).subtitle(..).action(button)`, inside `page(k, key, header, sections)` |
| A titled block | `section(k, key, title, trailing, body)`: a card with a heading |
| Nothing to show yet | `EmptyState::new(title, message).icon(..).action(key, label, handler)` |
| A form | `FormDialog::new(key, title).open(..).field(..).submit(label, handler).on_cancel(handler).build(k, layer)` — Enter submits, Esc/scrim cancel, Tab follows field order, first field focused on open; buttons keyed `{key}/submit`, `{key}/cancel` |
| Typing an amount | `AmountDraft` in your `Ui`; `AmountField::new(&draft, sym).label(..).help(..).key(..).build(k, lens)`; on submit `draft.validate(sym, allow_negative) -> Option<Money>` |
| Typing text | `TextDraft` in your `Ui`; `LabeledInput::new(&draft, label).key(..).build(k, lens)`; on submit `draft.require(message)` |
| Picking a date | `DateDraft::new(app.today)` in your `Ui`; `DateInput::new(&draft).label(..).build(k, layer, lens)`; `draft.validate() -> Option<Date>` (kit `DateField`, YYYY-MM-DD with a calendar) |
| Choosing from a list | kit `Select` with a `SelectState` in your `Ui` (`add_account.rs` shows it); `SegmentedControl` for 2–4 options |
| Destructive confirm | `ConfirmDialog::new(key, title, consequence).open(..).confirm(label, handler).on_cancel(handler).build(k, layer)` |
| Charts | `MoneyLineChart` / `MoneyBarChart` (below) |
| Growing lists (bills, snapshots) | kit `Table` (see `crates/rune-kit/examples/table.rs`); render amount cells as `Cell::el(MoneyText…build(k).w_full())` |
| Icons | `ui::icons::*` (16-point line icons; add new ones there) |
| Colours | `ui::gain(k)`, `ui::loss(k)`, `k.c.*`; `ui::theme::card_fill(k)` for custom cards |

`lens` is a closure from `&mut App` to the draft, written inline:
`|s: &mut App| &mut s.expenses.form.amount`. Typing in a field clears its error; `validate`/`require`
set it. While a dialog's form is `Option<Form>` in your `Ui`, reach it with
`s.expenses.form.get_or_insert_with(Default::default)` in lenses (see `networth/add_account.rs`) so
a late event can't panic.

### Charts

- `MoneyLineChart::new(key, sym).label(a11y name).labels(x labels).series(name, Vec<Money>)…
  .hovered(ui.hover).on_hover(|s: &mut App, i| s.<feature>.hover = i).build(k)`. Add one `.series`
  per line (projections: one per scenario); colours follow `series_color(k, i)`: the accent, then
  violet, amber, teal, rose, slate — never the gain/loss green and red, so a line's colour doesn't
  read as good or bad. A legend appears with two or more series and becomes the hover readout.
- The value axis is fitted to the data (`nice_range`) rather than the kit's always-from-zero, so a
  net worth between $400K and $450K isn't a flat line. `.include_zero()` when zero matters.
- Ticks and readouts are compact money (`$450K`). `.height(..)` (default 160), `.max_x_labels(..)`.
- `MoneyBarChart::new(key, sym).bars((label, Money)…)` is zero-based, accent-coloured (`.color(..)`),
  `.horizontal()` for long labels.
- Hover state is app state (`Option<usize>` in your `Ui`), like everything else.

## Conventions

- **Theme.** `ui::theme::kit(dark)` builds the kit from Money's palette (`Kit::from_palette` with
  a warm off-white / deep slate ground and a calm blue accent), with `success`/`danger` replaced by
  the gain green and loss red and `warning` by an amber, each tuned per theme. Cards are white on
  the light page and a step lighter on the dark one. Primary buttons are `ButtonVariant::Contrast`,
  secondary `Neutral`, dismissive `Ghost`, destructive `Danger`.
- **Amounts.** Display with `MoneyText` or `Money::format*`; never format cents yourself. Liabilities
  are positive amounts owed, shown without a minus. A drop in a liability or in spending is good:
  use `good_when_down`. The display minus is U+2212 (`−`); parsing accepts it and `-`.
- **Dates.** `app.today` for "today"; `Date::short()` (`Nov 1, 2026`) in text, `month_year()` /
  `month_short()` for chart labels, `iso()` only for storage.
- **Arithmetic** belongs in `model/` as pure functions with tests; views only format and lay out.
- **Ids, not indices**, in keys, closures and UI state.
- **No `unwrap`/`expect`** on anything derived from input or the file; tests may panic freely.
- **Files** under ~500 lines; tests in a sibling `*_tests.rs` or `tests.rs`.
- **New schema fields** go in with `#[serde(default)]` (no version bump); don't rename or remove
  fields. The schema should not need changing for the specified features.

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

How the code implements these:

- `Money` is `i64` cents (`serde`: a plain number). `Money::from_units_f64` is the one way back from
  `f64` (rounds half away from zero). `Money::parse(text, symbol)` accepts `1234.5`, `1,234.50`,
  `$1,234.50`, `-50`, `−$50`, `($50)`, the symbol before or after; it rejects anything else with a
  `ParseMoneyError` whose `Display` is the inline message.
- `Date` wraps `chrono::NaiveDate` (saved as `"YYYY-MM-DD"`); `Date::today()` is the local date and
  only `App`'s constructor calls it.
- Ids come from `Data::new_id()`, one counter across all record kinds; never reused.
- Snapshots stay sorted by date, one per date: use `Data::upsert_snapshot` (replaces that date's)
  or `Data::record_balance` (one account; carries the others forward). `Data::delete_account`
  archives an account with history. `Data::normalize` restores the invariants after loading.
- The file is `money.json` in `$MONEY_DATA_DIR` or the platform data folder
  (`~/Library/Application Support/Money/` on macOS); `Settings` shows the path. `store::load`
  implements the corrupt-file rule: an unparseable file, a file without a version, or one from a
  newer version is renamed to `money.json.corrupt-<YYYYMMDD-HHMMSS>` (never overwritten), the
  app starts from `Data::new_file()` and shows a notice. If it can't be renamed or read, the app
  runs with saving off and says so. Writes go to `money.json.tmp`, fsync, rename.
- A new file holds the 13 default categories and the three default scenarios (each with a
  `ScenarioPreset`, which supplies rates for accounts the user hasn't configured:
  `Scenario::assumption(&account)`). Rates are basis points (`annual_rate_bp: 725` = 7.25%).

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
