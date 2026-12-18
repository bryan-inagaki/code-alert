#!/bin/sh
# Makes the update feed for a release (Shell MA15.7, Settings ST8.15). Run after a build that was
# signed and notarised (see build.sh):
#   sh mac/scripts/release.sh          # the release's tag is v<version>
#   sh mac/scripts/release.sh TAG      # another tag, such as 0.3.0
#
# It signs mac/dist/Code-Alert-<version>.zip with the update key, through Sparkle's sign_update,
# which reads the private half from the login Keychain of the person releasing, and writes
# mac/dist/appcast.xml. Both files are then attached to the GitHub release by hand. This script
# uploads nothing and calls no network address, and the private key is never read from a file or
# from the environment.
set -e
cd "$(dirname "$0")/.."
ROOT=$(pwd)

APP="$ROOT/dist/Code Alert.app"
FEED_FILE="$ROOT/dist/appcast.xml"
SIGN_UPDATE="$ROOT/.build/artifacts/sparkle/Sparkle/bin/sign_update"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' ../app/Cargo.toml | head -1)
ZIP="$ROOT/dist/Code-Alert-$VERSION.zip"
TAG=${1:-v$VERSION}

fail() {
  echo "$1" >&2
  exit 1
}

# A feed left from an earlier run must not be mistaken for this one's.
rm -f "$FEED_FILE"

printf '%s' "$VERSION" | grep -Eq '^[0-9]{1,6}(\.[0-9]{1,6}){1,3}$' \
  || fail "app/Cargo.toml does not name a plain version (found '$VERSION')."
# The tag is part of the archive's address: a version, with or without a leading v, and the same
# one as the app's.
[ "${TAG#v}" = "$VERSION" ] || fail "The tag '$TAG' does not name version $VERSION."

[ -f "$ZIP" ] || fail "$ZIP is missing. Build it with CODE_ALERT_SIGN_IDENTITY and CODE_ALERT_NOTARY_PROFILE set (see build.sh)."
[ -d "$APP" ] || fail "$APP is missing; it is the app the zip was made from."

PLIST="$APP/Contents/Info.plist"
read_key() {
  /usr/libexec/PlistBuddy -c "Print :$1" "$PLIST" 2>/dev/null || true
}
[ "$(read_key CFBundleShortVersionString)" = "$VERSION" ] \
  || fail "$APP is not version $VERSION; build it again."
[ -n "$(read_key SUFeedURL)" ] \
  || fail "$APP has no SUFeedURL in its Info.plist, so it could not install updates. Add mac/scripts/update-key.pub and build again."
[ -n "$(read_key SUPublicEDKey)" ] \
  || fail "$APP has no SUPublicEDKey in its Info.plist, so it could not install updates. Add mac/scripts/update-key.pub and build again."

# Notarised: Apple's ticket is stapled to the app and its signature holds.
codesign --verify --strict --deep "$APP" 2>/dev/null || fail "$APP is not validly signed."
xcrun stapler validate "$APP" >/dev/null 2>&1 || fail "$APP is not notarised (no valid stapled ticket)."

# The archive's address, under update::ARCHIVES in the engine (Settings ST8.11).
ARCHIVES=$(sed -n 's/^pub const ARCHIVES: &str = "\(https:\/\/[^"]*\/\)";$/\1/p' ../app/src/update.rs)
[ -n "$ARCHIVES" ] && [ "$(printf '%s\n' "$ARCHIVES" | wc -l | tr -d ' ')" = 1 ] \
  || fail "Could not read update::ARCHIVES from app/src/update.rs."
URL="$ARCHIVES$TAG/Code-Alert-$VERSION.zip"

[ -x "$SIGN_UPDATE" ] || fail "Sparkle's sign_update is not at $SIGN_UPDATE; run build.sh first."
# Only the archive is given: sign_update takes the private key from the login Keychain.
SIGNATURE=$("$SIGN_UPDATE" -p "$ZIP") || fail "sign_update could not sign $ZIP (is the update key in this Mac's login Keychain?)."
printf '%s' "$SIGNATURE" | grep -Eq '^[A-Za-z0-9+/]+={0,2}$' \
  || fail "sign_update did not give a signature for $ZIP."
LENGTH=$(stat -f %z "$ZIP")

TEMP="$FEED_FILE.partial"
trap 'rm -f "$TEMP"' EXIT
cat > "$TEMP" <<XML
<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>Code Alert</title>
    <item>
      <title>Code Alert $VERSION</title>
      <sparkle:version>$VERSION</sparkle:version>
      <sparkle:shortVersionString>$VERSION</sparkle:shortVersionString>
      <sparkle:minimumSystemVersion>15.0</sparkle:minimumSystemVersion>
      <enclosure url="$URL" length="$LENGTH" type="application/octet-stream" sparkle:edSignature="$SIGNATURE"/>
    </item>
  </channel>
</rss>
XML
mv "$TEMP" "$FEED_FILE"
echo "Wrote $FEED_FILE for $URL"
echo "Attach it and $ZIP to the GitHub release $TAG."
