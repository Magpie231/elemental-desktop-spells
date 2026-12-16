#!/usr/bin/env bash
# Render the actual AppImage. Clip boundaries are fixed 60 Hz simulation ticks.
set -euo pipefail
cd "$(dirname "$0")/../.."
player="$PWD/build/Elemental-Desktop-Spells-x86_64.AppImage"
out="$PWD/build/reel"
mkdir -p "$out"
specs=(fire:01_fire water:03_water_refraction wind:02_wind_smoke konsole:00_konsole_summon confluence:01_fire)
for spec in "${specs[@]}"; do
    name=${spec%:*}
    audio=assets/${spec#*:}/audio
    at=1600
    seconds=4.5
    bed=1.55
    extra=()
    mix=""
    channels=5
    if [[ $name == confluence ]]; then
        at=2967
        seconds=8
        bed=2.85
        extra=(-i assets/03_water_refraction/audio/onset_02.wav -i assets/02_wind_smoke/audio/accent_whoosh.wav -i assets/00_konsole_summon/audio/tail_decay.wav)
        mix='[6:a]volume=0.4,adelay=450[blue];[7:a]volume=0.44,adelay=900[green];[8:a]volume=0.5,adelay=4100:all=1[pulse];[blue][green][pulse]'
        channels=8
    fi
    "$player" --spell "$name" --width 1920 --render |
        ffmpeg -loglevel error -y -f rawvideo -pixel_format rgba -video_size 1920x1080 -framerate 60 -i - \
        -stream_loop 1 -i "$audio/loop_bed.wav" -i "$audio/accent_whoosh.wav" -i "$audio/onset_01.wav" \
        -i "$audio/sub_weight.wav" -i "$audio/tail_decay.wav" "${extra[@]}" \
        -filter_complex "
        [1:a]volume=.58,afade=t=in:d=0.08,afade=t=out:st=$bed:d=0.62[a];
        [2:a]volume=.52,adelay=$((at-196))[b];
        [3:a]volume=.94,adelay=$at[c];
        [4:a]volume=.8,adelay=$at[d];
        [5:a]volume=.74,adelay=$((at+350)):all=1[e];
        ${mix}[a][b][c][d][e]amix=inputs=$channels:normalize=0,alimiter=limit=.84:level=false:latency=true,apad=whole_dur=$seconds,atrim=duration=$seconds[sound]" \
        -t "$seconds" -map 0:v -map '[sound]' -c:a pcm_s16le -ac 2 -ar 48000 \
        -vf scale=out_color_matrix=bt709,format=yuv420p -color_primaries bt709 -colorspace bt709 -color_trc bt709 \
        -c:v libx264 -preset veryfast -crf 15 -threads 6 "$out/$name.mkv"
done
printf "file '%s.mkv'\n" fire water wind konsole confluence >"$out/sequence"
ffmpeg -v error -y -f concat -safe 0 -i "$out/sequence" -c:v copy -c:a aac -b:a 256k -movflags +faststart build/Elemental-Showcase.mp4
ffmpeg -v error -y -i "$out/confluence.mkv" -c:v copy -c:a aac -b:a 256k -movflags +faststart build/Confluence.mp4
