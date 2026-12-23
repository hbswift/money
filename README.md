# Money

A personal-finance desktop app built with Rune: net worth and snapshots, bill-by-bill expenses
with annual and utility totals, and per-account projections with scenarios. The working rules are
in [AGENTS.md](AGENTS.md), which links to the product spec, architecture and the rest in `docs/`.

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
host; it calls `./dev` itself). [docs/scenes.md](docs/scenes.md) lists the scenes.

## Check on a Mac

[QA.md](QA.md) is a checklist for a computer-use agent (or a person) to run against a build
on a real Mac: 245 checks on a throwaway data folder, with the figures to expect and a JSON
report of what passed and what didn't.

## Rune pin

Pinned to Rune `dev` revision `6e57ad774e94`. Give `rune` and `rune-kit` the same `rev`, then run `./dev rune check --pins-only` with the `rune` CLI built from that revision ([build](docs/build.md)).

## Package for macOS

```sh
packaging/build-mac.sh
```

Cross-compiles a universal release binary, wraps it in `Money.app`, ad-hoc signs it, and writes
`dist/Money-<version>-<build>-universal.dmg` and a `.zip`. The bundle is not notarized: if macOS quarantines
it, allow it under System Settings → Privacy & Security → Open Anyway.
