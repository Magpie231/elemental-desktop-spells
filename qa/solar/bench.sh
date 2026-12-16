#!/usr/bin/env bash
# Run sequentially so the two renderers never contend with one another.
# Offscreen full-frame timings include the queue fence, never file encoding.
set -euo pipefail
cd "$(dirname "$0")/../.."
out=$(realpath -m "${1:-build/Solar/measurements}")
mkdir -p "$out"
player=blender_pipeline/pyre_asm
make -C "$player" build/benchmark build/pyre build/transport
unset BENCH_PACED_HZ BENCH_HOLD BENCH_SPELL BENCH_STAGE BENCH_FIRST SPELL_GPU_TIMINGS SPELL_AVX2 SPELL_BAR
unset RADV_PERFTEST RADV_DEBUG
export SPELL_SOLVER=auto SPELL_RENDERER=solar SPELL_VOLUME=auto SPELL_SPIRITS=on SPELL_VERBOSE=1
{
    date --utc
    uname -srmo
    lscpu | grep -E '^(Model name|CPU\(s\)|L3 cache):' || true
    g++ --version
    git rev-parse HEAD
    dpkg-query -W mesa-vulkan-drivers kwin-wayland libshaderc1 || true
} >"$out/environment.txt"

compare() {
    local tag=$1 driver=$2
    for mode in sdr hdr; do
        OMP_NUM_THREADS=10 "$driver" 1280 1280 2 "$mode" >"$out/$tag-$mode.csv" 2>"$out/$tag-$mode.log"
    done
    # Match both the reference and candidate on the 158-tick active excerpt.
    OMP_NUM_THREADS=10 "$driver" 3840 1280 1 hdr 158 >"$out/$tag-4k.csv" 2>"$out/$tag-4k.log"
    python3 qa/solar/stats.py "$out/$tag-"{sdr,hdr,4k}.csv
}

if [[ ${BENCH_BASELINE:-1} == 1 ]]; then
    archive=$(mktemp -d)
    trap 'rm -rf "$archive"' EXIT
    qa/solar/baseline.sh "$archive"
    compare v021 "$archive/build/benchmark"
    # The fallback must still reproduce the original seeded CPU images.
    for spell in fire water wind konsole confluence; do
        frame=120
        if [[ "$spell" == confluence ]]; then frame=188; fi
        flags=(--width 1280 --grid 1280 --spell "$spell" --frame "$frame" --transparent)
        for backend in "$archive" "$player"; do
            OMP_NUM_THREADS=8 SPELL_RENDERER=cpu "$backend/build/pyre" "${flags[@]}" | sha256sum
        done >"$out/cpu-$spell.sha256"
        [[ $(sort -u "$out/cpu-$spell.sha256" | wc -l) == 1 ]] || { echo "$spell CPU mismatch" >&2; exit 1; }
    done
fi
driver=$player/build/benchmark
compare solar "$driver"
export OMP_NUM_THREADS=8
OMP_PROC_BIND=close OMP_PLACES=cores "$player/build/transport" bench >"$out/transport.txt"
"$driver" 3840 1280 3 direct >"$out/direct.csv" 2>"$out/direct.log"
python3 qa/solar/stats.py "$out/direct.csv"
# Timestamp queries are deliberately off during the wall-clock comparison.
SPELL_GPU_TIMINGS="$out/gpu.csv" "$driver" 3840 1280 3 direct >"$out/instrumented.csv" 2>"$out/instrumented.log"
python3 qa/solar/profile.py "$out/gpu.csv"
for hz in 60 120; do
    BENCH_SPELL=fire BENCH_HOLD=1 BENCH_PACED_HZ=$hz "$driver" 3840 1280 1 direct 360 \
        >"$out/held-$hz.csv" 2>"$out/held-$hz.log"
    python3 qa/solar/stats.py --start 106 "$out/held-$hz.csv"
done
