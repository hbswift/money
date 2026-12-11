# Money

A personal-finance desktop app built with Rune: net worth and snapshots, bill-by-bill expenses
with annual and utility totals, and per-account projections with scenarios. The product spec,
architecture and working rules are in [AGENTS.md](AGENTS.md).

This host has no Rust toolchain: prefix the commands below with `./dev` to run them in the build
container.

## Develop

```sh
rune dev
```

Edits to view function bodies in the screens, `src/ui/` and `src/shell.rs` patch live (see `rune.toml`). Struct/state or signature changes automatically trigger a rebuild and relaunch.

## Verify

```sh
rune check
cargo test
cargo run -- --snap preview.png --scene networth --theme dark
```

`scripts/snaps.sh` renders every scene in light and dark into `target/snaps/` (run it from this
host; it calls `./dev` itself). AGENTS.md lists the scenes and the per-feature build commands.

## Rune pin

Pinned to Rune `dev` revision `8aed060e62bc`. Update `rune` and every `[patch.crates-io]` entry together, then run `rune check --pins-only`.

## Package for macOS

```sh
packaging/build-mac.sh
```

Cross-compiles a universal release binary, wraps it in `Money.app`, ad-hoc signs it, and writes
`dist/Money-<version>-<build>-universal.dmg` and a `.zip`. The bundle is not notarized: if macOS quarantines
it, allow it under System Settings → Privacy & Security → Open Anyway.
