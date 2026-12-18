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
#
# A copy can install a newer version from the app only when it carries the public half of the
# update key, mac/scripts/update-key.pub (Settings ST8.9, ST8.15). Without that file the build
# still works, but a copy that is to be notarised, and so handed out, is refused.
set -e
cd "$(dirname "$0")/.."
ROOT=$(pwd)

KEY_FILE="$ROOT/scripts/update-key.pub"
UPDATE_KEY=""
if [ -f "$KEY_FILE" ]; then
  UPDATE_KEY=$(tr -d ' \t\r\n' < "$KEY_FILE")
fi
if [ -n "$UPDATE_KEY" ] && ! printf '%s' "$UPDATE_KEY" | grep -Eq '^[A-Za-z0-9+/]+={0,2}$'; then
  echo "$KEY_FILE does not hold a public key (expected the base64 text that Sparkle's generate_keys prints)." >&2
  exit 1
fi
if [ -z "$UPDATE_KEY" ] && [ "$1" != "--no-app" ] && [ -n "$CODE_ALERT_NOTARY_PROFILE" ]; then
  echo "$KEY_FILE is missing or empty. A copy to be notarised and handed out must be able to install updates; not building it." >&2
  exit 1
fi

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
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$APP/Contents/Frameworks"
cp .build/release/code-alert "$APP/Contents/MacOS/code-alert"
cp ../app/target/native/release/code-alert-bridge "$APP/Contents/MacOS/code-alert-bridge"
# The icon is drawn by scripts/make-icon.swift and kept in Resources.
cp Resources/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"

# The updater (Shell MA15.6): Sparkle.framework, as the package's binary target unpacked it, copied
# with ditto so its symbolic links and permissions survive. Its XPC services serve sandboxed apps
# only, so they are left out.
SPARKLE="$ROOT/.build/artifacts/sparkle/Sparkle/Sparkle.xcframework/macos-arm64_x86_64/Sparkle.framework"
if [ ! -d "$SPARKLE" ]; then
  echo "Sparkle.framework is not at $SPARKLE; did swift build fetch the Sparkle package?" >&2
  exit 1
fi
FRAMEWORK="$APP/Contents/Frameworks/Sparkle.framework"
ditto "$SPARKLE" "$FRAMEWORK"
rm -rf "$FRAMEWORK/XPCServices" "$FRAMEWORK"/Versions/*/XPCServices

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
  <key>SUEnableAutomaticChecks</key><false/>
  <key>SUAllowsAutomaticUpdates</key><false/>
  <key>SUAutomaticallyUpdate</key><false/>
  <key>SUEnableSystemProfiling</key><false/>
  <key>SUVerifyUpdateBeforeExtraction</key><true/>
</dict>
</plist>
PLIST

# The feed's address is written once, as update::FEED in the engine; it is read from there.
if [ -n "$UPDATE_KEY" ]; then
  FEED=$(sed -n 's/^pub const FEED: &str = "\(https:\/\/[^"]*\)";$/\1/p' ../app/src/update.rs)
  if [ -z "$FEED" ] || [ "$(printf '%s\n' "$FEED" | wc -l | tr -d ' ')" != 1 ]; then
    echo "Could not read update::FEED from app/src/update.rs." >&2
    exit 1
  fi
  # With the key, the feed itself must be signed with it too (Settings ST8.11): Sparkle then reads
  # no feed that is not. It must also name this app's bundle id (release.sh writes it), so a feed
  # signed with the same key for another app is refused. Sparkle 2.11 otherwise falls back to an
  # unsigned feed 20 days after the first failure; an expiry of exactly 0 turns that off for good
  # (SUAppcastDriver.m: a zero interval means it can never recover), and with a signed feed it also
  # turns off taking an archive that fails the key because its Developer ID team matches
  # (SUHost.m allowsKeyRotationBeforeExtraction), which is also switched off by name.
  /usr/libexec/PlistBuddy -c "Add :SUFeedURL string $FEED" -c "Add :SUPublicEDKey string $UPDATE_KEY" \
    -c "Add :SURequireSignedFeed bool true" -c "Add :SURequireFeedBundleIdentifier bool true" \
    -c "Add :SUSignedFeedFailureExpirationInterval real 0" \
    -c "Add :SUAllowsKeyRotationBeforeExtraction bool false" \
    "$APP/Contents/Info.plist"
else
  echo "No update key in $KEY_FILE: this copy cannot install updates from the app; it will offer the release page." >&2
fi

if [ -z "$CODE_ALERT_SIGN_IDENTITY" ]; then
  # Sign for this Mac only, so macOS remembers the permissions you grant it.
  if ! codesign --force --deep --sign - "$APP" >/dev/null 2>&1; then
    echo "Could not sign $APP. It will still run, but macOS may ask for its permissions again after each build." >&2
  fi
  echo "Built $APP"
  exit 0
fi

# A copy for other people: signed with the hardened runtime and a timestamp, each part by itself
# and from the inside out (never --deep): Sparkle's Autoupdate program, its Updater.app, then the
# framework, then the helper and the app around them. Any failure from here on stops the build;
# a half-signed app must not be handed out.
for part in "$FRAMEWORK/Versions/B/Autoupdate" "$FRAMEWORK/Versions/B/Updater.app" "$FRAMEWORK"; do
  codesign --force --options runtime --timestamp --sign "$CODE_ALERT_SIGN_IDENTITY" "$part"
done
codesign --force --options runtime --timestamp --sign "$CODE_ALERT_SIGN_IDENTITY" \
  --identifier "$BUNDLE_ID.bridge" "$APP/Contents/MacOS/code-alert-bridge"
codesign --force --options runtime --timestamp --sign "$CODE_ALERT_SIGN_IDENTITY" \
  --entitlements "$ROOT/scripts/entitlements.plist" "$APP"
codesign --verify --strict --deep "$APP"

ZIP="$ROOT/dist/Code-Alert-$VERSION.zip"
# The zip carries no extended attributes: ditto would otherwise pack each one as a "._name" file
# beside the real one, and a tool that unpacks those as plain files (unzip, some archive apps)
# leaves them inside the app, which breaks its signature and makes macOS refuse it.
rm -f "$ZIP"
if [ -z "$CODE_ALERT_NOTARY_PROFILE" ]; then
  echo "Built and signed $APP. It is not notarised (no CODE_ALERT_NOTARY_PROFILE), so other Macs will still warn about it."
  exit 0
fi
ditto -c -k --norsrc --noextattr --keepParent "$APP" "$ZIP"
xcrun notarytool submit "$ZIP" --keychain-profile "$CODE_ALERT_NOTARY_PROFILE" --wait
xcrun stapler staple "$APP"
# The zip to hand out holds the app with Apple's ticket attached.
rm -f "$ZIP"
ditto -c -k --norsrc --noextattr --keepParent "$APP" "$ZIP"
spctl --assess --type execute "$APP"
echo "Built, signed and notarised $APP"
echo "To share: $ZIP"
