#!/bin/sh
# Records the real panel for the demo film, in a throwaway home folder so nothing of yours is read
# or changed. Needs the test build (`swift build` in mac/) and its helper beside it.
#   sh docs/video/record/run.sh            # then: sh docs/video/record/encode.sh
# The story is in events.sh; the pointer and its click are in SCRIPT below, in seconds of recording.
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
M=$(cd "$HERE/../../../mac" && pwd)
OUT=${FILM_DIR:-${TMPDIR:-/tmp}/code-alert-film}
SCRIPT="5.2:in,6.6:click@647;136,7.4:out,11.2:in,14.0:click@350;53,14.15:out"
rm -rf "$OUT/home" "$OUT/frames"; mkdir -p "$OUT/home/.code-alert" "$OUT/frames"
echo '{"onboarded": true, "volume": 0.0, "expand_when_done": false}' > "$OUT/home/.code-alert/settings.json"
export HOME="$OUT/home"
# The second click is on a session, which goes to its terminal. In a recording that must not bring
# an app of yours forward, so the two programs a jump runs are stand-ins that do nothing.
mkdir -p "$OUT/bin"
for p in open osascript; do printf '#!/bin/sh\nexit 0\n' > "$OUT/bin/$p"; chmod +x "$OUT/bin/$p"; done
export PATH="$OUT/bin:$PATH"
export B="$M/.build/debug/code-alert-bridge"
"$M/.build/debug/code-alert" --film "$OUT/frames" --seconds 16.4 --script "$SCRIPT" &
APP=$!
sleep 0.5   # the recording's clock starts half a second after launch
sh "$HERE/events.sh" &
wait $APP
echo "frames in $OUT/frames"
