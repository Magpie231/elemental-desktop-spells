#!/usr/bin/env bash
# Same seed, grid, gestures and timing. Two complete 1080p views at 60 Hz.
# Encode a lossless RGB intermediate to avoid concurrent measurements, two
# unbounded FIFOs or tens of GB of temporary raw video.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
new=$(realpath "${1:-$root/blender_pipeline/pyre_asm/build/pyre}")
out=$(realpath -m "${2:-$root/build/Solar}")
mkdir -p "$out"
work=$(mktemp -d "$out/.compare.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
cd "$root"
if [[ -n "${BASE_PLAYER:-}" ]]; then
    old=$BASE_PLAYER
else
    qa/solar/baseline.sh "$work/original"
    old="$work/original/build/pyre"
fi
export OMP_NUM_THREADS=${OMP_NUM_THREADS:-8}
unset SPELL_GPU_TIMINGS
render() {
    local spell
    for spell in fire water wind konsole confluence; do
        local flags=(--spell "$spell" --grid 1280 --width 1920 --seed 4301 --render)
        if [[ $spell == confluence ]]; then
            "$@" "${flags[@]}" | { head -c $((345*1920*1080*4)); cat >/dev/null; }
        else
            "$@" "${flags[@]}"
        fi
    done
}
for view in before after; do
    if [[ $view == before ]]; then
        cmd=("$old")
    else
        cmd=("$new" --renderer solar --solver gpu --volume auto --spirits on --hz 60)
    fi
    echo "$view"
    render "${cmd[@]}" | ffmpeg -hide_banner -loglevel error -f rawvideo -pixel_format rgba \
        -video_size 1920x1080 -framerate 60 -i - -vf format=rgb24 -c:v libx264rgb -crf 0 \
        -preset ultrafast -threads 6 "$work/$view.mkv"
done
font="font='Noto Sans':fontsize=42"
labels=""
start=0
for title in Pyre Tide Gale 'Arcane Rift' Confluence; do
    stop=$((start + 269))
    if [[ "$title" == Confluence ]]; then stop=1424; fi
    labels+=",drawtext=$font:fontcolor=0xf6eddf:x=(w-tw)/2:y=(120-th)/2:text='$title':enable='between(n,$start,$stop)'"
    start=$((stop+1))
done
ffmpeg -nostdin -loglevel error -i "$work/before.mkv" -i "$work/after.mkv" \
    -filter_complex_threads 6 -filter_complex "
    [0:v][1:v]hstack,pad=3840:1200:0:120:0x080d16,
    drawbox=x=1919:y=120:w=2:h=1080:color=0x4c5260:t=fill,
    drawtext=$font:fontcolor=0xb5bfcb:x=64:y=(120-th)/2:text='v0.2.1     /     CPU',
    drawtext=$font:fontcolor=0x9ce9d9:x=w-tw-64:y=(120-th)/2:text='Solar     /     Vulkan'
    $labels,scale=out_color_matrix=bt709,format=yuv420p,
    setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=limited[paired]" \
    -map '[paired]' -c:v libx264 -preset veryfast -threads 8 -crf 14 -colorspace bt709 \
    -color_trc bt709 -color_primaries bt709 -movflags +faststart "$work/Solar-Comparison.mp4"
test "$(ffprobe -v error -select_streams v -show_entries stream=nb_frames -of csv=p=0 "$work/Solar-Comparison.mp4")" -eq 1425
mv "$work/Solar-Comparison.mp4" "$out/"
echo "$out/Solar-Comparison.mp4"
