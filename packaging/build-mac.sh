#!/usr/bin/env bash
# Cross-build the macOS .dmg from this Linux host. Output lands in dist/.
set -euo pipefail
PROJ="$(cd "$(dirname "$0")/.." && pwd -P)"
cd "$PROJ" && exec ./dev packaging/package-mac.sh
