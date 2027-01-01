# Rune

Where Rune's source is, the rules it sets, and the pitfalls met so far.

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
- Keep `rune` and `rune-kit` on the same git URL and `rev`. Rune patches no crates, so there is
  no `[patch.crates-io]` block. `rune-kit` has its defaults off (syntax highlighting and
  every optional group of widgets), so each group Money uses is a feature named in `Cargo.toml`
  (`chart`, `menu`, `shell-layout`, `table`). Do not bump the Rune revision without asking.

### Rune pitfalls met while setting up (and what to do)

- **Duplicate sibling keys** are renamed silently in the app but panic in our tests (strict keys).
  A widget that keys its own root breaks when used twice in a row (`DeltaBadge` did); shared
  widgets leave their root unkeyed and callers key them.
- **Conditional children ahead of unkeyed siblings** shift later unkeyed identities: an
  absolutely positioned sibling snaps to the inserted child's place, an in-flow one springs
  there, its descendants exit, and a new copy fades in (non-interactive subtrees emit no
  "unkeyed sibling shift" warning). Key dynamic siblings and peers, or keep a hover/selection
  tint mounted at zero alpha.
- **Keeping a live text row still on hover/focus:** keep the outer row and fixed columns
  mounted (so outside layout changes such as the sidebar still ease them), key the changing
  text or branch by what it describes (the month, or `"hint"`), and give it
  `.transition(Transition::none())` (plus `.mount_whole()` when it holds children, and
  `.ride_trailing()` on right-aligned content so a swap mid-resize stays pinned to the
  trailing edge). Fresh elements start at their target ink (so no colour spring runs) and take
  their final width, so a row that truncates can briefly overrun a container that is still
  growing. Avoid `.instant_changes()` here: it also lands the container's own layout (jumping
  ahead of easing siblings on a sidebar toggle) and leaves colour springs easing both inside and
  outside it.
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
- **`std::env::set_var` is `unsafe` in edition 2024** and the crate denies unsafe (two modules
  excepted: `books/touch_id.rs` and `receipts/heic.rs`): functions that read the environment take a lookup closure
  (`store::data_dir_with`, `log::dir_with`, `app::scene_text_size`) so tests can inject values.
- **`--theme light|dark`** is Rune's flag for the system appearance in headless runs;
  `Env::new(dark, scale)` in tests.
- Concurrent `./dev cargo` runs share the registry cache in `~/.cache/rune-cross`; a second run may
  print "Blocking waiting for file lock" briefly. That's expected; separate `CARGO_TARGET_DIR`s
  keep the builds themselves apart.

Met moving to `1e8b886a0770` (December 2026):

- **Two virtual lists on one page no longer trip `rune-runtime-paint`'s debug assertion**
  (upstream #12350 sorts `virtual_list_nodes` by slot order in `fill_fits`), so `Cargo.toml` no
  longer turns debug assertions off for that crate.
- **Single-line non-secure fields join pasted lines with a space** (upstream #13442,
  `crates/rune-edit/src/replace.rs`): leading and trailing line breaks are dropped, and an interior
  run becomes one space unless a space is already beside it. So two lines of digits pasted into an
  amount are refused, not run together. Secure fields still strip line breaks and add no space.
- **Plain-text edits and undo/redo clear `TextEdit::is_pristine()`** (upstream #13626). In Update
  balances a note that was edited and put back now counts as a hand edit and stays when the date
  changes, as the amounts already did (`networth::update::untouched`).
- **`TextInput::clear_button()` shows nothing while the field is empty**
  (`crates/rune-kit-core/src/controls/text_input/input.rs`).
- **A field's clear button takes its size from the theme's `icon_button`** (upstream #12396), 32
  points in ours and no taller than the field; it was 28 whatever the theme said. In the two
  searches of Expenses the ✕ sits 2 points further left, and its hover fills the field's end.
- **A kit `Select` opened with the pointer highlights its chosen row** (upstream #12952), as one
  opened from the keyboard did.
- **On a Mac, Edit's Undo and Redo grey out** when the focused field has nothing to undo or redo,
  and always in a password field (`crates/rune-host/src/app/menu/undo.rs`); they never did.

Met moving to `60692252b953` (December 2026):

- **Text inside a labelled button is not in the accessibility tree by default** (upstream #11121;
  it used to be, unless the label already said it). A row that is one button has to say its
  figures itself: `ui::describe_row` puts what it draws in its description. (`1e8b886a0770` also
  adds opt-in `Cx::labelled_buttons_keep_text()`, set on every run of the view.)
- **`rune::prefs` takes Rune's own JSON values, not serde types.** `ViewPrefs` goes through
  `serde_json` text, so `prefs.json` has the shape it always had.
- **`rt.accessibility_json()` is a `rune::rune_json::Value`**: indexed like serde's, but
  `.get(..)` takes a key only (`.index(i)` for a place in an array).
- **Unoptimised tests are short of stack.** A test's own frame keeps a place for every
  `Runtime` it makes (some 150 KB each) and its thread has 2 MB: one that makes more than about
  six uses `testutil::boxed_runtime`. The app makes one runtime.
- **A list's rows cut off whole by its viewport** are mounted a frame or more after the ones
  on show; `ElementInfo::visible` tells them apart.
- **Closing the window asks twice**: `on_close_request`, then `on_quit_request`. Both are
  `App::may_quit`, which can be asked again.

Met building updates (December 2026; `rune-update` at the pinned revision):

- **`UpdaterService` goes from a check straight to the download** (`machine/settle.rs`). The
  `Platform` trait's `check`, `stage` and `install` are the same work in steps; `updates/` calls
  those.
- **Prewarming runs the staged app** (`UpdaterConfig::prewarm`, on by default) as soon as it is
  downloaded. Money turns it off.
- **The swap's helper ends other processes of the same app** unless
  `excluded_sibling_binaries` names them: `money` is named, for a copy open on another data folder.
- **The new copy has 5 seconds to start and 5 to draw** by default, or the swap is undone; Money
  allows 30 (`SupervisorOptions`).
- **`rt.quitted()` follows `rt.request_quit` only**, not a handler's `Tx::quit`.
- **`IconButton`'s Contrast is black or white**, not `k.c.bg_contrast` as `Button`'s is.

Met while building the screens (each checked against Rune's source or a headless test):

- **Button icons:** `Button::icon(&icons::X)` (or `ui::buttons::section_add`), never
  `.leading(rune::icon(..).color(fixed))`: a fixed colour vanishes on a primary (contrast)
  button in one theme. For a custom leading element use `.leading_with(|ink| …color(ink))`.
- **`Button::size(ButtonSize)` is deprecated**; use `.control_size(ControlSize::Small)`.
- **`rune::Key` has no `Space`:** Space is `Key::Text(" ".into())`.
- **Shortcut keys in tests** are `KeyEvent { key: Key::Command('n'), mods: Mods::CMD }`.
- **Headless `rt.click` misses elements below the fold** (the test window is 1180×760). Scroll
  first, `rt.update(|_, tx| tx.scroll_center_in_instant("<feature>/page", key))`, use a taller
  runtime, or focus the control and press Space (`tx.focus(key, true)`).
- **`TextInput`** has `.select_all_on_focus(..)` and `.autofocus()` (exposed on `AmountField`).
- **A vertical list inside a scrolling dialog** needs a `col()` viewport. A plain `el()`
  lays out a row and stretches its child to the viewport height, leaving no way to scroll
  to later fields. Reveal the whole row inside the list, then the list inside the dialog
  (see `expenses/budget_editor.rs`).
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
  its password; Touch ID shows off). `Vault::read` logs which. Releases have a
  Developer ID signature, which should end that (and is what 1Password's Universal Autofill
  requires before it fills an app); neither has been seen on a Mac yet. What `./dev` and
  `packaging/build-mac.sh` build is still ad hoc.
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
- **A kit `Select` with many rows** shows about seven. It opens at the chosen row now; Money's
  still reveal it themselves from `.on_toggle_tx`, from when it didn't, with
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
  the node through `rt.accessibility_tree()` (`rune::rune_a11y`). The `--tree` dump leaves a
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
  none for a subtree that spares a sidebar or period change: `Kit::motion` only feeds the
  kit's own controls, Reduce Motion swaps slides for fades, `El::time_scale` speeds up
  everything under it, and `El::instant_changes` (though it spares colour springs) lands the
  container's own layout and every change inside it.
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
  only that digit ([known limit](choices/known-limits.md)).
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
  count stays). `TextEdit` exposes `content_revision()` and `history_group_id()`;
  `ui::grouping::draw` currently still checks that a remembered text is one edit behind by undoing
  a clone and comparing.
- **Telling motion apart in tests:** `rt.elements()` gives each element's drawn `rect`, its
  layout `target`, `opacity`, colours and `exiting`; compare a frame with the same window
  after `rt.settle_all()` (`instant_tests.rs`). A kit `Table`'s virtual rows below the window
  are mounted over the next frames (not motion): compare only what is inside the window.

Met while building books and the Open Book screens:

- **Native file dialogs are Rune's `native-file-dialog` feature** (AppKit's `NSOpenPanel` and
  `NSSavePanel` on macOS). It is **enabled** in `Cargo.toml` (the owner's call, December 2026)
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

Met building receipts (January 2027):

- **Decoding without a cache:** `rune::raster_rgba_contain(bytes, w, h, limits)` is synchronous,
  bounded, turns photos upright and never upscales; `Pixels::from_rgba` shows what it gives.
  `ImageCache` isn't needed, nor its persistent store. `rune::probe_raster` reads a size from the
  header alone. `rune::PdfPreview` is the Mac's only and answers `Unsupported` elsewhere.
- **HEIC** in Rune needs libheif, which a Mac doesn't have; stills are ImageIO in `receipts/heic.rs`.
- **Drops on a dialog, and a paste no field takes, go to the modal's own panel**, not to the centring
  layer `Dialog::build` pushes. That layer's one child is the panel: `bill_form::dialog` puts
  `on_drop_files` and `on_paste_content` on it.
- **A text field hears only text unless it has `on_input_paste`**, which then gets files and pictures
  too. A spreadsheet cell arrives as text and a picture, so text wins in a field.
- `rt.drop_files(paths, at)`, `rt.paste_content(content)` and `rt.resolve_file_dialog_files(..)`
  drive these in tests.
- **Virtual rows can be one section of a scrolling page** among others; several lists can share it.
