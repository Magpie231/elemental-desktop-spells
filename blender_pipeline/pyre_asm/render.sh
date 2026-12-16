#!/usr/bin/env bash
# Match the default 60 Hz demo. Use the existing 01_fire mix stems.
set -euo pipefail
cd "$(dirname "$0")"
out=../../qa/01_fire/pyre_asm
audio=../../assets/01_fire/audio
mkdir -p "$out"
make build/pyre
render=(build/pyre --width 3840 --grid 1280 --seed 4301)
input=(-f rawvideo -pixel_format rgba -video_size 3840x2160 -framerate 60 -i -)
"${render[@]}" --render | ffmpeg -hide_banner -loglevel error -y "${input[@]}" \
    -i "$audio/loop_bed.wav" -i "$audio/accent_whoosh.wav" -i "$audio/onset_01.wav" \
    -i "$audio/sub_weight.wav" -i "$audio/tail_decay.wav" \
    -filter_complex '
    [1:a]volume=0.66,afade=t=in:d=0.07,afade=t=out:st=1.48:d=0.55[bed];
    [2:a]volume=0.5,adelay=1390[swish];
    [3:a]volume=0.92,adelay=1600[crack];
    [4:a]volume=0.82,adelay=1600[sub];
    [5:a]volume=0.72,adelay=1940:all=1,afade=t=out:st=2.87:d=0.47[tail];
    [bed][swish][crack][sub][tail]amix=inputs=5:normalize=0,alimiter=limit=0.86:level=false:latency=true,apad=whole_dur=4.5,atrim=duration=4.5[mix]' \
    -t 4.5 -map 0:v -map '[mix]' -c:a aac -b:a 256k \
    -vf scale=out_color_matrix=bt709,format=yuv420p -color_primaries bt709 -colorspace bt709 -color_trc bt709 \
    -c:v libx264 -preset veryfast -crf 15 -threads 8 -movflags +faststart build/preview.mp4
mv build/preview.mp4 "$out/pyre.mp4"
for shot in trail:33 ignition:115; do
    "${render[@]}" --frame "${shot#*:}" | ffmpeg -loglevel error -y "${input[@]}" \
        -frames:v 1 -pix_fmt rgb24 -update 1 "$out/${shot%:*}.png"
done
