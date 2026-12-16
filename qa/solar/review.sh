#!/usr/bin/env bash
# Copy the offline viewer alongside the finished footage. The compact copy
# keeps all frames and the original audio from the 4K SDR film.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out=$(realpath "${1:-$root/build/Solar}")
cd "$out"
for f in Solar-{Showcase,Spirits,Comparison,Pyre-120,HDR}.mp4 Solar-Overlay.webm Stills/{Dawn,Pyre-alpha,Fusion-alpha}.png; do
    [[ -s "$f" ]] || { echo "Missing $f" >&2; exit 1; }
done
work=$(mktemp -d "$out/.review.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
ffmpeg -nostdin -loglevel error -i Solar-Showcase.mp4 \
    -vf 'scale=1920:1080:flags=lanczos,format=yuv420p,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=limited' \
    -c:v libx264 -preset medium -crf 16 -threads 8 -c:a copy -movflags +faststart "$work/Solar-1080p.mp4"
test "$(ffprobe -v error -select_streams v -show_entries stream=nb_frames -of csv=p=0 "$work/Solar-1080p.mp4")" -eq 1545
mv "$work/Solar-1080p.mp4" .
cp "$root/qa/solar/review.html" Solar-Review.html
echo "$out/Solar-Review.html"
