#!/usr/bin/env bash
# Runs inside the cross-build container (see build-mac.sh): compiles the macOS binary (Apple silicon),
# wraps it in a .app with the Info.plist Rune's scripts/mac-app writes, ad-hoc signs it, and
# produces a .dmg plus a .zip of the same bundle.
#
#   package-mac.sh        both parts
#   package-mac.sh app    only dist/stage/Money.app
#   package-mac.sh pack   only the .zip and .dmg of the app that is there: scripts/release signs it
#                         for Apple in between
set -euo pipefail
PART="${1:-all}"

APP_NAME="Money"
BUNDLE_ID="local.money.app"
EXE="money"
MIN_MACOS="13.0"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"

TARGET_DIR="${CARGO_TARGET_DIR:-target}"
DIST="dist"
STAGE="$DIST/stage"
APP="$STAGE/$APP_NAME.app"
BASENAME="Money-$VERSION"
TARGET="aarch64-apple-darwin"

if [ "$PART" != pack ]; then
# What people install is compiled from source, never taken from the cache every checkout writes to.
export RUSTC_WRAPPER=
MACOSX_DEPLOYMENT_TARGET="$MIN_MACOS" \
  cargo zigbuild --locked --release --target "$TARGET"

rm -rf "$DIST"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m755 "$TARGET_DIR/$TARGET/release/$EXE" "$APP/Contents/MacOS/$EXE"

# The app icon, made by packaging/icon/make_icon.py from packaging/icon/Money.png
# (Contents/Resources/Money.icns).
python3 -I packaging/icon/make_icon.py "$DIST/icon" >/dev/null
install -m644 "$DIST/icon/Money.icns" "$APP/Contents/Resources/Money.icns"
rm -rf "$DIST/icon"
install -m644 assets/Inter-LICENSE.txt "$APP/Contents/Resources/Inter-LICENSE.txt"

# Stamp the SDK actually linked against (zig writes its own bundled version otherwise).
SDK_VERSION="$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["Version"])' "$SDKROOT/SDKSettings.json")"
python3 -I packaging/set-sdk-version.py "$APP/Contents/MacOS/$EXE" "$SDK_VERSION"

APP_NAME="$APP_NAME" BUNDLE_ID="$BUNDLE_ID" EXE="$EXE" VERSION="$VERSION" MIN_MACOS="$MIN_MACOS" \
python3 - "$APP/Contents/Info.plist" <<'PY'
# macOS wants a CFBundleVersion too. Money has no build numbers, so it is the version again.
import os, plistlib, sys
e = os.environ
with open(sys.argv[1], "wb") as f:
    plistlib.dump(dict(
        CFBundleName=e["APP_NAME"], CFBundleDisplayName=e["APP_NAME"],
        CFBundleIdentifier=e["BUNDLE_ID"], CFBundleExecutable=e["EXE"],
        CFBundlePackageType="APPL", CFBundleInfoDictionaryVersion="6.0",
        CFBundleShortVersionString=e["VERSION"], CFBundleVersion=e["VERSION"],
        LSMinimumSystemVersion=e["MIN_MACOS"], NSHighResolutionCapable=True,
        CFBundleIconFile="Money.icns", LSApplicationCategoryType="public.app-category.finance",
    ), f)
PY

# Ad-hoc signature: seals Info.plist and the executable. A release replaces it with the Developer ID's.
rcodesign sign "$APP"
fi
[ "$PART" != app ] || exit 0

# Zip of the bare .app, before the Applications link joins the stage.
(cd "$STAGE" && zip -qry "../$BASENAME.zip" "$APP_NAME.app")

# HFS+ volume with a drag-to-Applications link, then compressed into a UDIF .dmg.
ln -s /Applications "$STAGE/Applications"
xorrisofs -quiet -V "$APP_NAME $VERSION" -D -R -hfsplus -no-pad -o "$DIST/raw.img" "$STAGE"
dmg dmg "$DIST/raw.img" "$DIST/$BASENAME.dmg" >/dev/null
rm "$DIST/raw.img"

ls -l "$DIST"
