# Building and rendering

The build container, snapshots, the icon, the version and releasing. The everyday commands are in [AGENTS.md](../AGENTS.md).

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
- The first build in a fresh target directory takes about a minute with [the build
  cache](#the-build-cache), which supplies Rune, and about two and a half without it. After that,
  seconds.
- **You cannot open a window here.** Check your UI by rendering a PNG with `--snap` and looking at
  it with your image-reading tool, by dumping the element tree with `--tree`, and by headless tests
  that drive clicks and keys (see [testing](testing.md)). Do not claim a screen works without
  having looked at a render of it, in both themes (`--theme light|dark`) and at the minimum window
  size (`--size 860x560`) as well as the default, and in a large one (`--size 2316x1417`) where
  the layout changes there (`ui::layout`).
- `scripts/snaps.sh` passes `--chrome`, which draws the macOS traffic lights (outlined in cyan) so
  you can see that nothing sits under them. `SIZE=860x560 scripts/snaps.sh networth` checks the
  minimum size; `SNAPS=/abs/dir` writes elsewhere.
- Write snapshots outside the repo or under `target/` so they are never committed. The README's are the exception:
  `docs/images/` holds `overview` (light and dark), `networth`, `expenses-spending`, `projections`
  and `retirement` in light, rendered at `--scale 2 --size 1180x760` without `--chrome`. Render them
  again when those screens change.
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
- **The version** is the one in `Cargo.toml` (`menu::VERSION`), and there is no build number.
  About Money shows "Version 0.1.0", the log says it on the first line of each session, and
  `package-mac.sh` writes it to `Info.plist` as `CFBundleShortVersionString` and
  `CFBundleVersion` (macOS wants both) and names the packages by it
  (`Money-0.1.0.dmg`). About passes AppKit an empty build, or the panel would add
  `CFBundleVersion` in brackets. Unseen on a Mac since.
- Never read or write the real data folder in tests or snaps. Headless runs (`--snap`, `--tree`,
  tests) never load or save it: `main` checks `rune::is_headless()`, and scene/test `App`s have no
  store. Tests that need real files use `testutil::TempDir` with `testutil::store(dir)` (deleted
  books go to `dir/Trash`, never the real Trash) or `testutil::start(dir, last)` (as `main`
  starts), `testutil::saved(dir, name)` to read a book back, and `testutil::settle(rt)` to wait
  for the store's thread.

## The build cache

Every checkout has its own `target/`, so a new worktree used to compile Rune and every other
library from scratch. `./dev` now runs the compiler through
[sccache](https://github.com/mozilla/sccache), which keeps each compiled library and hands it to
the next checkout that needs the same one. Money's own code is always compiled.

Measured on this host in fresh checkouts (1 January 2027):

| | Without | With |
| --- | ---: | ---: |
| First `cargo test --no-run` | 145 s | 67 s |
| `cargo clippy --all-targets` after it | 71 s | 28 s |
| First builds of three checkouts at once | 306 s | 100 s |

- **Install it once per machine**, into the folder `./dev` already shares:
  `./dev cargo install --locked --version 0.23.0 --no-default-features sccache`. Without it `./dev`
  works as before, only slower.
- **It lives in** `~/.cache/rune-cross/sccache` (`$RUNE_BUILD_CACHE/sccache`), outside the repo, and
  drops its oldest entries past 20 GB. Deleting the folder is always safe: the next build fills it.
- **Nothing that ships uses it.** `package-mac.sh` and the signing tool `scripts/release` builds
  turn it off, since any checkout can write to it.
- To build without it: `./dev env RUSTC_WRAPPER= cargo …`.

## Releasing

A release is a commit on `main`, a version in `Cargo.toml` and the owner's words in
[RELEASES.md](../RELEASES.md). `scripts/release` does the rest, on this host:

```sh
scripts/release              # builds, signs, notarizes and checks everything into dist/release/; publishes nothing
scripts/release --publish    # the same, then puts it on GitHub
```

1. Raise `version` in `Cargo.toml` (three numbers, each below 1000), run `./dev cargo check` so
   `Cargo.lock` follows, and write what changed under a `## <version>` heading in `RELEASES.md`,
   one line per bullet. The app shows the lines of the version on offer only, whatever versions a person skipped.
2. Merge it, check out `main` and run `scripts/release`. Try the DMG on a Mac.
3. Run `scripts/release --publish`. It makes a draft, uploads the DMG, the ZIP and `latest.json`,
   and publishes the draft last, so no copy of Money sees half a release. **It builds again:** see
   that the commit it prints is the one you tried. If it fails partway, the next run says how to
   remove the draft it left.

It refuses to run with uncommitted changes, without the key or the notes, for a version that is on
GitHub already or isn't newer than those that are, without Apple's files (below), and to publish a commit that isn't on GitHub's
`main`. Before anything is published, the app's own code checks the finished files with the key
the app carries (`updates::github::tests::the_release_just_made_…`).

`latest.json` is `rune-update`'s signed manifest. The signature covers the app, the channel, the
version, its sequence, and the ZIP's size and SHA-256; not the notes or the address. Its one entry
is for Apple silicon. **Never change or replace a published
release's files:** copies that have seen the release refuse another file for the same version.
Withdraw a bad release by publishing a newer one; a lower version is refused as well.

**The signing key** is `~/.config/money-release/update-signing.key` (the file 0600, its folder
0700), made once with `scripts/release --make-key`. Its public half is in `PUBLIC_KEYS` in
`src/updates/github.rs`. `./dev` never sees it: signing runs in a container of its own with no network,
the key, the signing tool (kept in `~/.cache/money-release/`) and the files to sign.

- **Back it up**, somewhere that isn't this server: the file's one line in a password manager is
  enough. To restore it, put that line back in the file with the same permissions.
- **Without it no copy of Money already installed can be updated again**: each trusts only that
  key. People would have to download a new DMG by hand.
- Anyone who has it can sign an update every copy will accept. If it leaks, change keys in two
  releases. For the first, rename the old key file, run `--make-key`, **add** the new public half to
  `PUBLIC_KEYS` after the old one (the script's check takes only the first), then rename the new file and give the old one its name back, so that this release is
  signed with the old key: copies out there accept it, and from then on know both. For the second,
  put the new key file in place and take the old public half out. A copy that never got the first
  needs the DMG.
- Never print it, commit it, or give it to an agent or a reviewer.

**Apple's signature.** A release is signed with the owner's Developer ID and notarized: first the
app, so the ZIP and the DMG both carry one with Apple's ticket in it, then the DMG. It takes
`rcodesign` and Apple a minute or two (a first submission can take hours); the script waits an hour. `./dev` and
`packaging/build-mac.sh` never see these files, and what they build is signed ad hoc. Beside the
update key, all 0600:

| File | What it is | If it is lost |
| --- | --- | --- |
| `developer-id.key` | the certificate's private key, made on this server | make another (`openssl genpkey`, `openssl req -new`) and ask Apple for a certificate for it |
| `developer-id.cer` | the Developer ID Application certificate, **until 23 January 2028** | download it again from Apple's certificates page |
| `notary.json` | the App Store Connect API key (Developer role) as `rcodesign encode-app-store-connect-api-key` writes it from its `.p8` | revoke it in App Store Connect and make another |

What is signed and notarized before the certificate ends goes on working after it; a release after
that needs a new certificate, of the same team. The update key above is separate: Apple's
signature doesn't replace it. The app asks for no entitlements.

**What the app needs to be updatable:** `updates::mac::at_launch()` first in `main`. The new copy
is started as the helper that swaps itself in, so a release without that line could not be
installed by the one before it. A Mac's Keychain knows an app by its signature
([Rune](rune.md)): between two releases, both with the Developer ID, it shouldn't ask for the login
password again. Unseen on a Mac since.
