#!/usr/bin/env bash
# scripts/sheet.sh <scene>...: for each scene, one contact sheet in target/snaps-todo/sheets/:
# light and dark at the default size above, light and dark at the smallest (860x560) below.
# scripts/sheet.py tiles the four PNGs (standard library only).
set -euo pipefail
HERE="$(cd "$(dirname "$0")/.." && pwd -P)"
OUT="$HERE/target/snaps-todo/sheets"
mkdir -p "$OUT/parts"
"$HERE/dev" bash -c 'cargo build -q 2>/dev/null; BIN="${CARGO_TARGET_DIR:-target}/debug/money"; for scene in "$@"; do for theme in light dark; do for size in 1180x760 860x560; do "$BIN" --snap "'"$OUT"'/parts/$scene-$theme-$size.png" --scene "$scene" --theme "$theme" --settle --scale 1 --size "$size" --chrome >/dev/null 2>&1 || echo "failed: $scene $theme $size" >&2; done; done; done' _ "$@"
for scene in "$@"; do
  P="$OUT/parts/$scene"
  python3 -I "$HERE/scripts/sheet.py" "$OUT/$scene.png" "$P-light-1180x760.png" "$P-dark-1180x760.png" "$P-light-860x560.png" "$P-dark-860x560.png"
  echo "$OUT/$scene.png"
done
