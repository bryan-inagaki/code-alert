#!/bin/sh
# Makes the release build: asks preflight.sh whether main is ready, then builds, signs and
# notarises (Shell MA15.12).
#   sh mac/scripts/release-build.sh            # a day's release
#   sh mac/scripts/release-build.sh --urgent   # a fix that cannot wait for tomorrow
#
# The signing identity and the notary profile come from mac/release.local, which git ignores. It
# holds two lines, with nothing around the values:
#   identity=Developer ID Application: NAME (TEAMID)
#   profile=profile-name
# Neither is a password: that stays in the Keychain. Ordinary builds (build.sh) never read the
# file, so they stay signed for this Mac only and are not sent to Apple.
set -eu
cd "$(dirname "$0")/.."
VALUES=release.local

fail() {
  echo "$1" >&2
  exit 1
}

case "${1:-}" in
  "" | --urgent) ;;
  *) fail "Usage: sh mac/scripts/release-build.sh [--urgent]" ;;
esac

if [ ! -f "$VALUES" ]; then
  cat >&2 <<'HELP'
mac/release.local is missing. Make it with these two lines, and your own values:

  identity=Developer ID Application: NAME (TEAMID)
  profile=profile-name

identity: the text in quotes from  security find-identity -v -p codesigning
profile:  the name given to        xcrun notarytool store-credentials
HELP
  exit 1
fi

# Read as text, never run.
value() {
  sed -n "s/^$1=//p" "$VALUES" | head -1
}
IDENTITY=$(value identity)
PROFILE=$(value profile)
[ -n "$IDENTITY" ] || fail "mac/release.local has no line that starts with identity="
[ -n "$PROFILE" ] || fail "mac/release.local has no line that starts with profile="

# Both are tried before anything is built, so a wrong one is found in seconds.
case "$IDENTITY" in
  "Developer ID Application: "*) ;;
  *) fail "The identity in mac/release.local must start with 'Developer ID Application: '; another kind cannot be notarised." ;;
esac
security find-identity -v -p codesigning | grep -Fq "\"$IDENTITY\"" \
  || fail "No signing identity '$IDENTITY' in the Keychain. See: security find-identity -v -p codesigning"
xcrun notarytool history --keychain-profile "$PROFILE" >/dev/null \
  || fail "Apple's notary service did not accept the profile '$PROFILE' (see above)."

sh scripts/preflight.sh "$@"

CODE_ALERT_SIGN_IDENTITY="$IDENTITY" CODE_ALERT_NOTARY_PROFILE="$PROFILE" sh scripts/build.sh
echo "Next: open the app above and try what changed, then: sh mac/scripts/release.sh"
