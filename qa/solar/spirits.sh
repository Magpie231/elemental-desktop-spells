#!/usr/bin/env bash
# Render both versions of each cast. Play 120 samples per second at 60 fps
# for a half-speed view of the silhouettes forming and returning to smoke.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
player=$(realpath "${1:-$root/blender_pipeline/pyre_asm/build/pyre}")
out=$(realpath -m "${2:-$root/build/Solar}")
mkdir -p "$out"
work=$(mktemp -d "$out/.spirits.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
export OMP_NUM_THREADS=${OMP_NUM_THREADS:-8}
unset SPELL_GPU_TIMINGS
flags=(--renderer solar --solver gpu --stage --volume ultra --hz 120 --render --width 2560 --grid 1280 --seed 4301)
for view in off on; do
    echo "Rendering with --spirits $view"
    {
        "$player" "${flags[@]}" --spirits "$view" --spell fire --ceremony
        "$player" "${flags[@]}" --spirits "$view" --spell wind
    } | ffmpeg -hide_banner -loglevel error -f rawvideo -pixel_format rgba -video_size 2560x1440 \
        -framerate 60 -i - -vf "select='between(n,108,491)+between(n,952,1287)',setpts=N/(60*TB),\
crop=1408:1056:596:0,scale=960:720:flags=lanczos,format=rgb24" \
        -c:v libx264rgb -crf 0 -preset ultrafast -threads 5 "$work/$view.mkv"
done
font="font='Noto Sans':fontsize=28"
ffmpeg -nostdin -loglevel error -i "$work/off.mkv" -i "$work/on.mkv" \
    -filter_complex_threads 4 -filter_complex "
    [0:v][1:v]hstack,pad=1920:800:0:80:0x080d16,
    drawbox=x=959:y=80:w=2:h=720:color=0x4c5260:t=fill,
    drawtext=$font:fontcolor=0xb5bfcb:x=40:y=(80-th)/2:text='Smoke only',
    drawtext=$font:fontcolor=0xf6eddf:x=(w-tw)/2:y=(80-th)/2:text='Pyre    /    Half speed':enable='lt(n,384)',
    drawtext=$font:fontcolor=0xfbc383:x=w-tw-40:y=(80-th)/2:text='Smoke + skull':enable='lt(n,384)',
    drawtext=$font:fontcolor=0xf6eddf:x=(w-tw)/2:y=(80-th)/2:text='Gale    /    Half speed':enable='gte(n,384)',
    drawtext=$font:fontcolor=0x9ce9d9:x=w-tw-40:y=(80-th)/2:text='Smoke + spirits':enable='gte(n,384)',
    scale=out_color_matrix=bt709,format=yuv420p,
    setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=limited[paired]" \
    -map '[paired]' -c:v libx264 -preset fast -threads 8 -crf 15 -colorspace bt709 \
    -color_trc bt709 -color_primaries bt709 -movflags +faststart "$work/Solar-Spirits.mp4"
test "$(ffprobe -v error -select_streams v -show_entries stream=nb_frames -of csv=p=0 "$work/Solar-Spirits.mp4")" -eq 720
mv "$work/Solar-Spirits.mp4" "$out/"
echo "$out/Solar-Spirits.mp4"
