#!/bin/sh
# Says whether main is ready to be released (Shell MA15.9). Run it before the release build:
#   sh mac/scripts/preflight.sh
#
# It changes nothing: no file, no tag, no release. It reads this checkout and asks GitHub, through
# the gh program, about this project's own checks and milestones. Every reason not to release is
# printed, not only the first, and any one of them makes it exit with 1.
set -u
cd "$(dirname "$0")/../.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml | head -1)
if ! printf '%s' "$VERSION" | grep -Eq '^[0-9]{1,6}(\.[0-9]{1,6}){1,3}$'; then
  echo "app/Cargo.toml does not name a plain version (found '$VERSION')." >&2
  exit 1
fi
TAG="v$VERSION"
command -v gh >/dev/null 2>&1 || { echo "The gh program is needed to ask GitHub about the checks." >&2; exit 1; }

PROBLEMS=0
no() {
  echo "  no   $1"
  PROBLEMS=$((PROBLEMS + 1))
}
yes() {
  echo "  yes  $1"
}

echo "Is main ready to be released as Code Alert $VERSION?"

BRANCH=$(git branch --show-current)
if [ "$BRANCH" = main ]; then
  yes "This checkout is on main."
else
  no "This checkout is on '$BRANCH', not main."
fi

if [ -z "$(git status --porcelain)" ]; then
  yes "No file here differs from what is committed."
else
  no "There are changes here that are not committed."
fi

HEAD_SHA=$(git rev-parse HEAD)
if git fetch --quiet origin main 2>/dev/null; then
  if [ "$HEAD_SHA" = "$(git rev-parse origin/main)" ]; then
    yes "This checkout is the newest main on GitHub."
  else
    no "This checkout is not the newest main on GitHub; pull, or push through a pull request."
  fi
else
  no "Could not fetch main from GitHub."
fi

# The tag is made when the release is published, so it must not be there yet.
if [ -n "$(git tag --list "$TAG")" ]; then
  no "The tag $TAG already exists here. Has the version in app/Cargo.toml been raised?"
elif REMOTE_TAG=$(git ls-remote --tags origin "refs/tags/$TAG" 2>/dev/null); then
  if [ -z "$REMOTE_TAG" ]; then
    yes "There is no tag $TAG yet."
  else
    no "The tag $TAG already exists on GitHub. Has the version in app/Cargo.toml been raised?"
  fi
else
  no "Could not ask GitHub whether the tag $TAG exists."
fi

# On main the Mac build always runs and "CI passed" waits for it (.github/workflows/ci.yml), so
# this one answer covers the Rust tests and the Mac build of this very commit.
if CHECK=$(gh api "repos/{owner}/{repo}/commits/$HEAD_SHA/check-runs?per_page=100" \
  --jq '[.check_runs[] | select(.name == "CI passed")] | sort_by(.started_at) | last | "\(.status) \(.conclusion)"' 2>/dev/null); then
  case "$CHECK" in
    "completed success") yes "The checks passed on this commit, the Mac build among them." ;;
    "completed "*) no "The checks did not pass on this commit (CI passed: ${CHECK#completed })." ;;
    "null null" | "") no "The checks have not run on this commit." ;;
    *) no "The checks have not finished on this commit." ;;
  esac
else
  no "Could not ask GitHub about the checks on this commit."
fi

# A release is ready when the milestone named after its version has nothing left open.
if OPEN=$(gh api "repos/{owner}/{repo}/milestones?state=all&per_page=100" \
  --jq "[.[] | select(.title == \"$VERSION\")] | first | .open_issues" 2>/dev/null); then
  case "$OPEN" in
    0) yes "Nothing is left open in the milestone $VERSION." ;;
    null | "") no "There is no milestone named $VERSION. Has the version in app/Cargo.toml been raised?" ;;
    *) no "The milestone $VERSION still has $OPEN open." ;;
  esac
else
  no "Could not ask GitHub about the milestone $VERSION."
fi

if [ "$PROBLEMS" -gt 0 ]; then
  echo "Not ready: see each no above."
  exit 1
fi
echo "Ready. Next: the release build (build.sh with the signing identity and notary profile), then release.sh."
