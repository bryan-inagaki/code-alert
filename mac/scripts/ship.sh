#!/bin/sh
# Takes a release from main to a draft on GitHub, in order, and never further (Shell MA15.13):
#   sh mac/scripts/ship.sh VERSION            # a day's release
#   sh mac/scripts/ship.sh VERSION --urgent   # a fix that cannot wait for tomorrow
#
# It runs the release build (release-build.sh, which asks preflight.sh first), waits while the app
# is tried by hand, makes the feed (release.sh), and uploads both files as a DRAFT release. It never
# publishes: a draft is seen by nobody, makes no tag, and is offered to no copy of the app. The
# maintainer reads the draft on GitHub and publishes it there.
#
# It runs only in a terminal where someone can answer, and has no flag that answers for them. Run it
# again after any stop and it carries on: a build and a try already made from this commit are kept.
set -eu
cd "$(dirname "$0")/../.."

fail() {
  echo "" >&2
  echo "Stopped: $1" >&2
  exit 1
}
step() {
  echo ""
  echo "== $1"
}

# --- Who may run it, and for what -------------------------------------------------------------

[ -t 0 ] && [ -t 1 ] \
  || fail "ship.sh asks questions, so it runs only in a terminal where you can answer them."
[ -z "${CI:-}" ] || fail "ship.sh does not run in CI."
[ -z "${CLAUDECODE:-}" ] || fail "ship.sh is run by the maintainer, not by an agent."

ASKED=${1:-}
URGENT=""
case "${2:-}" in
  "") ;;
  --urgent) URGENT=--urgent ;;
  *) fail "Usage: sh mac/scripts/ship.sh VERSION [--urgent]" ;;
esac
[ $# -le 2 ] || fail "Usage: sh mac/scripts/ship.sh VERSION [--urgent]"
[ -n "$ASKED" ] || fail "Name the version to release: sh mac/scripts/ship.sh VERSION"

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml | head -1)
printf '%s' "$VERSION" | grep -Eq '^[0-9]{1,6}(\.[0-9]{1,6}){1,3}$' \
  || fail "app/Cargo.toml does not name a plain version (found '$VERSION')."
[ "${ASKED#v}" = "$VERSION" ] \
  || fail "You asked for $ASKED, but app/Cargo.toml says $VERSION. Raise the version in its own pull request first."
TAG="v$VERSION"
DIST=mac/dist
NOTES="$DIST/release-notes-$VERSION.md"
ZIP="$DIST/Code-Alert-$VERSION.zip"
FEED="$DIST/appcast.xml"
BUILT="$DIST/.built-$VERSION"
TRIED="$DIST/.tried-$VERSION"

[ -s "$NOTES" ] || fail "$NOTES is missing or empty. Write the notes and agree them before building."

# --- The GitHub account ------------------------------------------------------------------------

command -v gh >/dev/null 2>&1 || fail "The gh program is needed."
ORIGIN=$(git remote get-url origin)
OWNER=$(printf '%s' "$ORIGIN" | sed -n 's#^.*github\.com[:/]\([A-Za-z0-9-]*\)/.*$#\1#p')
[ -n "$OWNER" ] || fail "Could not read the GitHub owner from the remote '$ORIGIN'."
# The token of the account that owns this repository, for this run only: gh's active account is
# never switched.
GH_TOKEN=$(gh auth token --user "$OWNER" 2>/dev/null) \
  || fail "gh is not signed in to $OWNER, which owns this repository. Run: gh auth login"
export GH_TOKEN
[ "$(gh api user --jq .login 2>/dev/null)" = "$OWNER" ] \
  || fail "gh's token for $OWNER does not sign in as $OWNER."

HEAD_SHA=$(git rev-parse HEAD)

# A release with this tag already: published means there is nothing to do; a draft means this
# script has done its part.
if STATE=$(gh release view "$TAG" --json isDraft,targetCommitish,url \
  --jq '"\(.isDraft) \(.targetCommitish) \(.url)"' 2>/dev/null); then
  IS_DRAFT=${STATE%% *}
  REST=${STATE#* }
  DRAFT_SHA=${REST%% *}
  LINK=${REST#* }
  [ "$IS_DRAFT" = true ] || fail "$TAG is already published: $LINK"
  [ "$DRAFT_SHA" = "$HEAD_SHA" ] \
    || fail "A draft of $TAG exists, made from $DRAFT_SHA, not from this commit. Delete it on GitHub, then run this again."
  echo "The draft of $TAG is already made from this commit: $LINK"
  DRAFT_URL=$LINK
else
  DRAFT_URL=""
fi

if [ -z "$DRAFT_URL" ]; then

  # --- Build (release-build.sh asks preflight.sh first) ----------------------------------------

  if [ -f "$BUILT" ] && [ "$(cat "$BUILT")" = "$HEAD_SHA" ] && [ -f "$ZIP" ]; then
    step "The build of this commit is already made. Asking again whether main is ready."
    sh mac/scripts/preflight.sh $URGENT || fail "main is not ready (see each no above)."
  else
    step "Building, signing and notarising $VERSION from $(git rev-parse --short HEAD)."
    rm -f "$BUILT" "$TRIED"
    sh mac/scripts/release-build.sh $URGENT || fail "The release build did not finish (see above)."
    [ -f "$ZIP" ] || fail "The build finished but $ZIP is not there."
    echo "$HEAD_SHA" > "$BUILT"
  fi

  # --- Try it by hand --------------------------------------------------------------------------

  if [ -f "$TRIED" ] && [ "$(cat "$TRIED")" = "$HEAD_SHA" ]; then
    step "This build was already tried."
  else
    step "Try it. Opening $DIST/Code Alert.app."
    open "$DIST/Code Alert.app" || echo "Could not open it; open $DIST/Code Alert.app yourself."
    echo "Try each thing that changed since the last release."
    printf 'When it works, type yes (anything else stops here): '
    read -r ANSWER || ANSWER=""
    [ "$ANSWER" = yes ] || fail "Not tried. Nothing was uploaded. Run this again when it is."
    echo "$HEAD_SHA" > "$TRIED"
  fi

  # --- The feed --------------------------------------------------------------------------------

  step "Making the update feed."
  sh mac/scripts/release.sh || fail "The feed could not be made (see above)."
  [ -f "$FEED" ] || fail "release.sh finished but $FEED is not there."

  # --- The draft -------------------------------------------------------------------------------

  [ "$(git rev-parse HEAD)" = "$HEAD_SHA" ] || fail "This checkout moved while the release was made."
  step "Ready to upload the draft of $TAG, for $OWNER, from $(git rev-parse --short HEAD)."
  echo "  $ZIP"
  echo "  $FEED"
  echo "  notes: $NOTES"
  printf 'Type the version, %s, to upload the draft (anything else stops here): ' "$VERSION"
  read -r ANSWER || ANSWER=""
  [ "$ANSWER" = "$VERSION" ] || fail "Nothing was uploaded."
  gh release create "$TAG" --draft --target "$HEAD_SHA" \
    --title "Code Alert $VERSION" --notes-file "$NOTES" "$ZIP" "$FEED" >/dev/null \
    || fail "The draft could not be made (see above)."
  DRAFT_URL=$(gh release view "$TAG" --json url --jq .url)
fi

step "Done. Nothing is published yet."
echo "Left for you:"
echo "  1. Read the draft, then publish it: $DRAFT_URL"
echo "  2. Install the last release and update from the panel to $VERSION (docs/releasing.md, step 9)."
echo "  3. Close the milestone $VERSION."
