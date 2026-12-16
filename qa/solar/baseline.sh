#!/usr/bin/env bash
# Build the unmodified v0.2.1 C++/assembly player and the common timing driver.
# Neither the working tree nor its build directory is checked out or cleaned.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
base=${1:?pass an empty output directory}
mkdir -p "$base"
if [[ -n "$(ls -A "$base")" ]]; then echo "baseline output must be empty" >&2; exit 1; fi
git -C "$root" archive v0.2.1:blender_pipeline/pyre_asm | tar -x -C "$base"
cd "$base"
make build/pyre
"${CXX:-g++}" -O3 -std=c++20 -Wall -Wextra -ffast-math -fopenmp -I. \
    "$root/qa/solar/benchmark.cpp" build/pyre.o confluence.cpp confluence.S elements.cpp elements.S flame.S \
    -o build/benchmark
