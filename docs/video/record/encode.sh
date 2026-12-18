#!/bin/sh
# Turns the recorded frames into assets/panel.webm: an even 30 frames a second, from one second in,
# cropped to the panel, with a see-through background.
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
OUT=${FILM_DIR:-${TMPDIR:-/tmp}/code-alert-film}
rm -rf "$OUT/seq"; mkdir -p "$OUT/seq"
python3 - "$OUT" <<'PY'
import os, sys
d = sys.argv[1]
frames = sorted(os.listdir(d + "/frames"))
times = [float(f[2:9]) for f in frames]
j = 0
for i in range(int((16.2 - 1.0) * 30)):
    t = 1.0 + i / 30
    while j + 1 < len(times) and times[j + 1] <= t:
        j += 1
    os.symlink(f"{d}/frames/{frames[j]}", f"{d}/seq/{i:04d}.png")
PY
ffmpeg -loglevel error -y -framerate 30 -i "$OUT/seq/%04d.png" -vf "crop=1200:900:300:0" \
  -c:v libvpx-vp9 -pix_fmt yuva420p -b:v 0 -crf 16 -g 15 -auto-alt-ref 0 "$HERE/../assets/panel.webm"
