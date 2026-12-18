#!/bin/sh
# Builds the Mac app: the Rust core as a static library, then the Swift app around it, then
# "Code Alert.app" in mac/dist. Run from anywhere:
#   sh mac/scripts/build.sh            # everything
#   sh mac/scripts/build.sh --no-app   # just the program, in mac/.build/release/code-alert
#
# To make a copy other people can open, name a Developer ID certificate, and to have Apple
# notarise it, a notarytool profile (made once with `xcrun notarytool store-credentials`):
#   CODE_ALERT_SIGN_IDENTITY="Developer ID Application: NAME (TEAMID)" \
#   CODE_ALERT_NOTARY_PROFILE=profile-name sh mac/scripts/build.sh
# Without them the app is signed for this Mac only.
set -e
cd "$(dirname "$0")/.."
ROOT=$(pwd)

# Rust writes the folders its source came from into the program, for its error messages. Those
# would name the person who built it, so they are replaced with plain ones.
REPO=$(cd .. && pwd)
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$REPO=/code-alert --remap-path-prefix=$HOME=/home $RUSTFLAGS"
(cd ../app && cargo build --release --lib --target-dir target/native)
(cd ../app && cargo build --release --bin code-alert-bridge --target-dir target/native)
swift build -c release
for program in .build/release/code-alert ../app/target/native/release/code-alert-bridge; do
  if strings -a "$program" | grep -q "$HOME"; then
    echo "$program still names this Mac's home folder; not building an app from it." >&2
    exit 1
  fi
done

[ "$1" = "--no-app" ] && exit 0

APP="$ROOT/dist/Code Alert.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp .build/release/code-alert "$APP/Contents/MacOS/code-alert"
cp ../app/target/native/release/code-alert-bridge "$APP/Contents/MacOS/code-alert-bridge"
# The icon is drawn by scripts/make-icon.swift and kept in Resources.
cp Resources/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"

BUNDLE_ID=us.inagaki.code-alert
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' ../app/Cargo.toml | head -1)
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Code Alert</string>
  <key>CFBundleDisplayName</key><string>Code Alert</string>
  <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
  <key>CFBundleExecutable</key><string>code-alert</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>15.0</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSAppleEventsUsageDescription</key><string>Code Alert uses this only to bring the terminal tab of a session to the front when you click it.</string>
</dict>
</plist>
PLIST

if [ -z "$CODE_ALERT_SIGN_IDENTITY" ]; then
  # Sign for this Mac only, so macOS remembers the permissions you grant it.
  if ! codesign --force --deep --sign - "$APP" >/dev/null 2>&1; then
    echo "Could not sign $APP. It will still run, but macOS may ask for its permissions again after each build." >&2
  fi
  echo "Built $APP"
  exit 0
fi

# A copy for other people: signed with the hardened runtime, the helper first and then the app
# around it. Any failure from here on stops the build; a half-signed app must not be handed out.
codesign --force --options runtime --timestamp --sign "$CODE_ALERT_SIGN_IDENTITY" \
  --identifier "$BUNDLE_ID.bridge" "$APP/Contents/MacOS/code-alert-bridge"
codesign --force --options runtime --timestamp --sign "$CODE_ALERT_SIGN_IDENTITY" \
  --entitlements "$ROOT/scripts/entitlements.plist" "$APP"
codesign --verify --strict --deep "$APP"

ZIP="$ROOT/dist/Code-Alert-$VERSION.zip"
rm -f "$ZIP"
if [ -z "$CODE_ALERT_NOTARY_PROFILE" ]; then
  echo "Built and signed $APP. It is not notarised (no CODE_ALERT_NOTARY_PROFILE), so other Macs will still warn about it."
  exit 0
fi
ditto -c -k --keepParent "$APP" "$ZIP"
xcrun notarytool submit "$ZIP" --keychain-profile "$CODE_ALERT_NOTARY_PROFILE" --wait
xcrun stapler staple "$APP"
# The zip to hand out holds the app with Apple's ticket attached.
rm -f "$ZIP"
ditto -c -k --keepParent "$APP" "$ZIP"
spctl --assess --type execute "$APP"
echo "Built, signed and notarised $APP"
echo "To share: $ZIP"
