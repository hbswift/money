# Building and rendering

The build container, snapshots, the icon and the build number. The everyday commands are in [AGENTS.md](../AGENTS.md).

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

- **The `rune` CLI is built from the pinned revision** and knows that revision's rules, so a bump
  needs it built again (into `./dev`'s cache, outside the repo): `./dev cargo install --locked
  --force --git https://github.com/anomalyco/rune --rev <rev> rune-cli`.
- The first build in a fresh target directory compiles Rune: about 2 minutes alone, about 6 when
  four run at once. After that, seconds.
- **You cannot open a window here.** Check your UI by rendering a PNG with `--snap` and looking at
  it with your image-reading tool, by dumping the element tree with `--tree`, and by headless tests
  that drive clicks and keys (see [testing](testing.md)). Do not claim a screen works without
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
