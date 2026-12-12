#!/usr/bin/env bash
# One scene, one theme, any size and scale: scripts/snap1.sh <scene> <light|dark> <WxH> [scale] -> target/snaps-todo/<scene>-<theme>-<WxH>.png
set -euo pipefail
HERE="$(cd "$(dirname "$0")/.." && pwd -P)"
OUT="${SNAPS:-$HERE/target/snaps-todo}"
mkdir -p "$OUT"
"$HERE/dev" bash -c "cargo build -q 2>/dev/null && \${CARGO_TARGET_DIR:-target}/debug/money --snap '$OUT/$1-$2-$3.png' --scene '$1' --theme '$2' --settle --scale '${4:-1}' --size '$3' --chrome >/dev/null 2>&1"
echo "$OUT/$1-$2-$3.png"
