#!/bin/sh
# Makes the update feed for a release (Shell MA15.7, Settings ST8.15). Run after a build that was
# signed and notarised (see build.sh):
#   sh mac/scripts/release.sh          # the release's tag is v<version>
#   sh mac/scripts/release.sh TAG      # another tag, such as 0.3.0
#
# It checks that the app inside mac/dist/Code-Alert-<version>.zip is the notarised app in mac/dist,
# signs the zip with the update key, through Sparkle's sign_update, which reads the private half
# from the login Keychain of the person releasing, and writes mac/dist/appcast.xml, signed too. Both files are then attached to the GitHub release by hand. This script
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

# A scratch folder for the unpacked zip and the feed being written; gone on every way out.
WORK=$(mktemp -d "${TMPDIR:-/tmp}/code-alert-release.XXXXXX") || fail "Could not make a scratch folder."
trap 'rm -rf "$WORK"' EXIT
trap 'exit 1' HUP INT TERM

# The checks a release's app must pass: notarised (Apple's ticket stapled, the signature holds),
# this version, and the update key and the feed's address in its Info.plist.
check_app() {
  plist="$1/Contents/Info.plist"
  read_key() {
    /usr/libexec/PlistBuddy -c "Print :$1" "$plist" 2>/dev/null || true
  }
  [ "$(read_key CFBundleShortVersionString)" = "$VERSION" ] \
    || fail "$2 is not version $VERSION; build it again."
  [ -n "$(read_key SUFeedURL)" ] \
    || fail "$2 has no SUFeedURL in its Info.plist, so it could not install updates. Add mac/scripts/update-key.pub and build again."
  [ -n "$(read_key SUPublicEDKey)" ] \
    || fail "$2 has no SUPublicEDKey in its Info.plist, so it could not install updates. Add mac/scripts/update-key.pub and build again."
  # The settings that keep the update key the only lock (build.sh): a signed feed for this app,
  # no fallback to an unsigned one, no archive taken on its Developer ID alone.
  for setting in SURequireSignedFeed=true SURequireFeedBundleIdentifier=true \
    SUVerifyUpdateBeforeExtraction=true SUAllowsKeyRotationBeforeExtraction=false; do
    [ "$(read_key "${setting%%=*}")" = "${setting#*=}" ] \
      || fail "$2 does not have ${setting%%=*} set to ${setting#*=} in its Info.plist; build it again."
  done
  read_key SUSignedFeedFailureExpirationInterval | grep -Eqx '0(\.0*)?' \
    || fail "$2 does not have SUSignedFeedFailureExpirationInterval set to 0 in its Info.plist; build it again."
  codesign --verify --strict --deep "$1" 2>/dev/null || fail "$2 is not validly signed."
  xcrun stapler validate "$1" >/dev/null 2>&1 || fail "$2 is not notarised (no valid stapled ticket)."
}

# The code directory hash of an app's signature: the same app gives the same one.
cdhash() {
  codesign --display --verbose=3 "$1" 2>&1 | sed -n 's/^CDHash=//p' | head -1
}

check_app "$APP" "$APP"

# The zip is what gets signed, so the app inside it is checked too, and must be the app just
# checked: unpacked into the scratch folder, put through the same checks, and compared by its
# signature's hash (Settings ST8.15).
mkdir "$WORK/unzipped"
# Unpacked with plain unzip, not ditto: it is the stricter reader. A zip that holds "._name" files
# passes ditto, which folds them away, and then fails on a Mac whose unpacker keeps them.
unzip -q "$ZIP" -d "$WORK/unzipped" 2>/dev/null || fail "$ZIP could not be unpacked."
[ -d "$WORK/unzipped/Code Alert.app" ] || fail "$ZIP does not hold Code Alert.app."
[ "$(find "$WORK/unzipped" -mindepth 1 -maxdepth 1 | wc -l | tr -d ' ')" = 1 ] \
  || fail "$ZIP holds more than Code Alert.app."
check_app "$WORK/unzipped/Code Alert.app" "The app in $ZIP"
# The feed names the app it is for; the app (with SURequireFeedBundleIdentifier) reads no other.
BUNDLE_ID=$(/usr/libexec/PlistBuddy -c "Print :CFBundleIdentifier" "$APP/Contents/Info.plist" 2>/dev/null || true)
printf '%s' "$BUNDLE_ID" | grep -Eq '^[A-Za-z0-9.-]+$' || fail "$APP has no plain bundle identifier."
HASH=$(cdhash "$APP")
[ -n "$HASH" ] && [ "$(cdhash "$WORK/unzipped/Code Alert.app")" = "$HASH" ] \
  || fail "The app in $ZIP is not the app in $APP; build again."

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

# Written in the scratch folder, signed there, and only then put in mac/dist: a feed that could
# not be signed is never left behind.
TEMP="$WORK/appcast.xml"
cat > "$TEMP" <<XML
<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>Code Alert</title>
    <sparkle:bundleIdentifier>$BUNDLE_ID</sparkle:bundleIdentifier>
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
# The feed as a whole is signed with the update key too; sign_update embeds the signature in it.
"$SIGN_UPDATE" "$TEMP" >/dev/null || fail "sign_update could not sign the feed (is the update key in this Mac's login Keychain?)."
grep -q '<!-- sparkle-signatures:' "$TEMP" || fail "sign_update did not put a signature in the feed."
mv "$TEMP" "$FEED_FILE" || { rm -f "$FEED_FILE"; fail "Could not write $FEED_FILE."; }
echo "Wrote $FEED_FILE for $URL"
echo "Attach it and $ZIP to the GitHub release $TAG."
