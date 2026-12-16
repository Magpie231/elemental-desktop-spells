#!/usr/bin/env bash
# Lossless review images selected by simulation tick. Keep full-resolution
# exports under build/ and two smaller illustrations beside this guide.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
player=$(realpath "${1:-$root/blender_pipeline/pyre_asm/build/pyre}")
out=$(realpath -m "${2:-$root/build/Solar/Stills}")
mkdir -p "$out"
cd "$root"
unset SPELL_GPU_TIMINGS
export OMP_NUM_THREADS=${OMP_NUM_THREADS:-8}
take() {
    local name=$1 spell=$2 frame=$3
    shift 3
    "$player" --renderer solar --solver gpu --volume ultra --spirits on --width 3840 --grid 1280 \
        --seed 4301 --spell "$spell" --frame "$frame" "$@" |
        ffmpeg -v error -y -f rawvideo -pixel_format rgba -video_size 3840x2160 -i - \
            -frames:v 1 -update 1 "$out/$name.png"
}
take Dawn fire 201 --ceremony --stage
take Pressure fire 229 --ceremony --stage
take Tide water 115 --stage
take Gale wind 133 --stage
take Rift konsole 135 --stage
take Confluence confluence 124 --stage
take Fusion confluence 205 --stage
take Pyre-alpha fire 201 --ceremony --transparent --volume auto
take Pressure-alpha fire 229 --ceremony --transparent --volume auto
take Gale-alpha wind 133 --transparent --volume auto
take Tide-alpha water 115 --transparent --volume auto
take Rift-alpha konsole 135 --transparent --volume auto
take Confluence-alpha confluence 124 --transparent --volume auto
take Fusion-alpha confluence 205 --transparent --volume auto

ffmpeg -v error -y -i "$out/Dawn.png" -vf 'scale=1280:720:flags=lanczos,format=rgb24' \
    -frames:v 1 -update 1 qa/solar/dawn.png
ffmpeg -v error -y -i "$out/Tide.png" -i "$out/Gale.png" -i "$out/Rift.png" -i "$out/Confluence.png" \
    -filter_complex '[0]scale=640:360:flags=lanczos[t]; [1]scale=640:360:flags=lanczos[g];
        [2]scale=640:360:flags=lanczos[r]; [3]scale=640:360:flags=lanczos[c];
        [t][g]hstack[top]; [r][c]hstack[base]; [top][base]vstack,format=rgb24' \
    -frames:v 1 -update 1 qa/solar/moments.png
