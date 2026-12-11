#!/usr/bin/env bash
# Renders headless scenes to PNGs in light and dark, in one build container run.
#
#   scripts/snaps.sh                   # every scene
#   scripts/snaps.sh networth          # scenes whose name starts with "networth"
#   SNAPS=/abs/dir scripts/snaps.sh    # somewhere other than target/snaps
#
# Uses the same features and target dir as your other commands: pass FEATURES="--no-default-features
# --features expenses" and CARGO_TARGET_DIR=target/expenses to snap only your screen's build.
# Writes <SNAPS>/<scene>-light.png and <scene>-dark.png at scale 2 with the macOS traffic lights
# drawn in (--chrome), so title-bar insets can be checked.
set -euo pipefail
HERE="$(cd "$(dirname "$0")/.." && pwd -P)"
PREFIX="${1:-}"
OUT="${SNAPS:-$HERE/target/snaps}"
SIZE="${SIZE:-1180x760}"
mkdir -p "$OUT"
exec "$HERE/dev" bash -c '
  set -euo pipefail
  cargo build -q '"${FEATURES:-}"'
  BIN="${CARGO_TARGET_DIR:-target}/debug/money"
  for scene in $("$BIN" --list-scenes); do
    case "$scene" in '"$PREFIX"'*) ;; *) continue ;; esac
    for theme in light dark; do
      "$BIN" --snap "'"$OUT"'/$scene-$theme.png" --scene "$scene" --theme "$theme" --settle --scale 2 --size '"$SIZE"' --chrome >/dev/null 2>&1 \
        || { echo "failed: $scene ($theme)" >&2; exit 1; }
      echo "'"$OUT"'/$scene-$theme.png"
    done
  done
'
