# Headless UI tests

How to drive the real app in a test.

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
- `testutil::boxed_runtime(app)` is `runtime` on the heap, for a test that makes many of them
  (each one costs an unoptimised test about 150 KB of its 2 MB of stack).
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
