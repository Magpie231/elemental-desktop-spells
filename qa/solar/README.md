# Solar review and regression checks

[Measurements on the RX 7900 XT](RESULTS.md) ·
[Renderer walkthrough](../../blender_pipeline/pyre_asm/README.md) ·
[Runtime controls](../../engine/README.md)

![Fire held through tick 201](dawn.png)

The extended Fire replay begins the stroke at tick 12. A sun emerges behind
the plume, two phases of backlighting reveal the skull and the jaw opens.
Release at tick 216 pulls the entire plume into a pressure front. At tick
229 the bright shell crosses the old seal. Embers cool in the cleared wake.
An interactive cast can release earlier or keep drawing.

![Clockwise from the top left, Tide, Gale, Confluence and Arcane Rift](moments.png)

| Cast | Inspect these zero-based ticks at 60 Hz |
| --- | --- |
| Pyre with `--ceremony` | 44 ignition, 94 first face, 168 corona, 201 held radiance, 216 release, 229 blast, 244 broken seal, 285 embers, 389 clear |
| Tide | 115 translucent crown and droplets, 147 rebound jet, 170 airborne bead and two wave fronts |
| Gale | 105 blade, 133 three figures forming, 147 separated eddies with falling leaves |
| Arcane Rift | 76 traced eight, 98 opening, 135 lens and rotating instrument, 161 collapse |
| Confluence | 84 and 124 orbit, 158 collapse request, 178 fusion, 205 expanding pigments, 323 clear |

## Build and automated checks

Run from the repository root. The assembly tests require x86-64-v3. GPU
tests require the Vulkan features in the [renderer guide](../../blender_pipeline/pyre_asm/README.md).
Use Python 3.10 or newer. NumPy is required for motion and reel analysis.

```sh
p=blender_pipeline/pyre_asm
make -C "$p" -j4 build/pyre build/benchmark build/window-test
make -C "$p" test
make -C "$p" test-gpu
for shader in "$p"/build/*.spv; do spirv-val --target-env vulkan1.2 "$shader"; done
python3 -B -m unittest discover -s qa/solar
python3 qa/solar/motion.py "$p/build/pyre"
(cd engine && cargo test --release --locked)
(cd engine && cargo test --release --locked -p spell-daemon --lib gesture::tests::calibration -- --ignored)
```

`make test` covers CPU replay and the SIMD reference tests, sentinels and
tile ordering. `test-gpu` exercises the real shaders and output formats,
including reads before the first step, repeated resets, odd grid heights,
120 Hz random access, zero-alpha tails, freehand recovery, overlapping
bursts, smoke figures on and off, and fallback when the driver is absent.
`motion.py` compares the mean absolute change from each tick to the next
half frame with the change from that half frame to the following tick.

On a machine with the Khronos validation layer and SPIR-V Tools installed,
also check both pressure solvers. Keep instrumentation off for timing runs.

```sh
for solver in gpu host; do
    VK_INSTANCE_LAYERS=VK_LAYER_KHRONOS_validation VK_LAYER_VALIDATE_SYNC=1 \
        SPELL_RENDERER=solar SPELL_SOLVER=$solver OMP_NUM_THREADS=4 "$p/build/materials"
done
```

## Compare the original build and Solar

```sh
qa/solar/bench.sh build/Solar/measurements
python3 qa/solar/stats.py build/Solar/measurements/{v021-4k,solar-4k,direct}.csv
python3 qa/solar/profile.py build/Solar/measurements/gpu.csv
```

For simultaneous device telemetry on Linux, use this wrapper around the
same command. Choose the card associated with the Vulkan device.

```sh
out=build/Solar/measurements
python3 qa/solar/amdgpu.py --card /sys/class/drm/card0 "$out/metrics.csv" qa/solar/bench.sh "$out"
```

The wrapper reads the [amdgpu sensors](https://docs.kernel.org/gpu/amdgpu/thermal.html)
about every 100 ms. The two busy counters are percentages across the whole
device. Memory use is in bytes, clocks in Hz, temperatures in millidegrees
Celsius and average power in microwatts. Missing optional readings stay
blank. On this Debian build the sample timestamp and the timing driver's
`start_ns` column share Linux's monotonic clock. The counters include
other clients. They cannot attribute a stall to a particular process.

The script extracts `v0.2.1:blender_pipeline/pyre_asm` into a temporary
directory and links the same timing driver against both versions.
It also compares five original CPU frame hashes with today's fallback.
The full comparison requires that tag locally. Set `BENCH_BASELINE=0` for
a standalone Solar run. The acquired desktop, codec, sound mixer, compositor
and display are outside this measurement. A direct sample includes a queue
wait. It measures one completed output frame with no CPU image download.
Use the separate timed presentation run below for actual compositor feedback.

The driver takes `width grid runs sdr|hdr|direct [ticks]`. `BENCH_SPELL`
selects a single spell. `BENCH_FIRST` rotates the order of all five spells
to start with `fire`, `water`, `wind`, `rift` or `confluence`. Use it when
checking whether an early slowdown follows a particular spell.
To stress a held cast, run the following in Bash.

```sh
mkdir -p build/Solar
BENCH_SPELL=fire BENCH_HOLD=1 BENCH_PACED_HZ=120 BENCH_STAGE=1 SPELL_VOLUME=ultra \
    SPELL_RENDERER=solar OMP_NUM_THREADS=8 "$p/build/benchmark" 3840 1280 1 direct 360 \
    >build/Solar/ultra.csv
python3 qa/solar/stats.py --start 106 build/Solar/ultra.csv
```

Omit `BENCH_STAGE` for the transparent overlay workload. The benchmark
accepts `BENCH_STAGE=1` for the direct path. Set `SPELL_VOLUME=auto` for
the default desktop resolution of the simulation.

`SPELL_GPU_TIMINGS=path` records four Vulkan timestamp intervals for each
step and draw. `profile.py` reports the medians for active ticks. The
medium column includes the gas solver, scattering and optional ink or wave work. Consecutive GPU
timestamps can include earlier work completing in the pipeline. The
individual column medians are diagnostic and need not sum to the wall time.

To inspect the generated instructions with Mesa RADV, disable the shader
cache for this single run. The report assumes the pipeline creation order
in `Solar::Impl::initPipelines`. Recheck that order if the source or Mesa
log format changes. See [Mesa's environment variables](https://docs.mesa3d.org/envvars.html).

```sh
MESA_SHADER_CACHE_DISABLE=true RADV_DEBUG=shaders,shaderstats SPELL_VERBOSE=1 \
    SPELL_RENDERER=solar SPELL_SOLVER=gpu BENCH_SPELL=fire BENCH_STAGE=1 OMP_NUM_THREADS=8 \
    "$p/build/benchmark" 320 320 1 direct 1 >/dev/null 2>build/Solar/radv.log
python3 qa/solar/profile.py --isa build/Solar/radv.log
```

This includes the three optional pipelines `terrain`, `wake` and `stage`. A
desktop capture omits all three. A host solver capture omits the four
gesture-grid pipelines. With volumes disabled the four gas pipelines
are absent. Keep verbose output so the parser can distinguish those cases.

## Isolated KDE and player runs

Package with the audio banks materialized. The harness requires KWin's
virtual backend, dbus-run-session and Python. Install kscreen-doctor for
the virtual 120 Hz mode. It runs on a private Wayland socket, bus and XDG
directories with physical input disabled. The optional Konsole check
uses a marker file and an ALSA null device. No input is injected into the
normal desktop.

```sh
ELEMENTAL_BUILD_DIR="$PWD/build/Solar/package" packaging/build.sh
app="$PWD/build/Solar/package/Elemental-Desktop-Spells-x86_64.AppImage"
desk=qa/assembly/desktop.sh
SPELL_RENDERER=solar SPELL_HDR=on SPELL_TEST_PRESENT=hdr "$desk" "$app"
SPELL_RENDERER=solar SPELL_HDR=auto SPELL_TEST_TARGET_NITS=80 SPELL_TEST_PRESENT=sdr "$desk" "$app"
SPELL_RENDERER=solar SPELL_HDR=sdr SPELL_TEST_PRESENT=sdr "$desk" "$app"
SPELL_RENDERER=solar SPELL_HDR=off SPELL_TEST_PRESENT=shm "$desk" "$app"
SPELL_RENDERER=cpu SPELL_HDR=off SPELL_TEST_PRESENT=shm "$desk" "$app"
SPELL_TEST_KONSOLE=1 "$desk" "$app"
SPELL_TEST_PLAYER=resize "$desk" "$p/build/window-test"
SPELL_TEST_PLAYER=fullscreen "$desk" "$app"
SPELL_TEST_PLAYER=fullscreen SPELL_TEST_HZ=120 SPELL_TEST_PRESENT=hdr "$desk" "$app"
```

The HDR tests require scRGB support in the virtual surface. The auto test
above assumes KWin's virtual output reports an 80-nit target. Adjust
`SPELL_TEST_TARGET_NITS` and the expected format on other systems.
On the test machine KWin advertised a 119.94 Hz mode for the requested 120 Hz timing.
`SPELL_TEST_NATIVE=1` can additionally require direct storage writes.
`SPELL_NATIVE=0` forces the blit comparison. `SPELL_PRESENT_MODE=fifo`
disables mailbox. `SPELL_LEAD_US=0` disables phase alignment to monotonic
feedback. The default lead is 5,400 µs. The correction is limited to
400 µs per submission and ignores stale or mismatched feedback.

```sh
out="$PWD/build/Solar"
SPELL_HDR=on SPELL_TEST_HOLD=1 SPELL_TEST_SETTLE=1 SPELL_TEST_HZ=120 SPELL_TEST_PRESENT=hdr \
    SPELL_CLIENT_TIMINGS="$out/client.csv" SPELL_GPU_TIMINGS="$out/live-gpu.csv" \
    SPELL_PRESENT_TIMINGS="$out/present.csv" "$desk" "$app"
python3 qa/solar/presentation.py "$out/present.csv" "$out/client.csv"
```

The hold test sends a slow six-second sweep and waits for natural unmapping.
It can decay without an impact under the daemon's gesture policy. The
[Wayland feedback protocol](https://wayland.app/protocols/presentation-time)
reports presentation or discard for each instrumented commit. The report
counts duplicate timestamps once, splits sequences at spell changes, and
only computes lag on CLOCK_MONOTONIC. Lag starts at client frame work.
It excludes the mouse hardware and panel response. The separate client log
times API work including acquire, queue submission and queue present.
Both logs include the current scheduling rate. The `>1.5T` column counts
intervals over 1½ display refreshes. The `late` column allows half a
refresh of jitter beyond the scheduled interval, using the longer interval
across a rate change. For example, on a 120 Hz display a pair of 60 Hz
views two refreshes apart increments only the first column. The raw counts
of discards and repeated timestamps are independent of both columns.

## Rebuild the footage

Use FFmpeg with libx264, libx265, libvpx, libopus, zscale, drawtext and AAC.
The scripts also use FFprobe and a sans-serif font. Run these outside the
benchmark. The films contain flashes.
The player renders every frame. FFmpeg only converts colour, mixes the
existing WAV stems and encodes. The comparison adds labels and pairs
the two studio views.

```sh
qa/solar/reel.sh "$app" "$out" sdr
qa/solar/reel.sh "$app" "$out" fire120
qa/solar/reel.sh "$app" "$out" hdr
qa/solar/reel.sh "$app" "$out" alpha
qa/solar/compare.sh "$app" "$out"
qa/solar/spirits.sh "$app" "$out"
qa/solar/check_reel.py "$app" "$out"
qa/solar/stills.sh "$app" "$out/Stills"
python3 qa/solar/coverage.py "$out/Stills"
qa/solar/review.sh "$out"
```

The three stage takes use Ultra smoke. The two full landscape reels give
Confluence 345 ticks, including 22 quiet ticks after the final fade.
The player still exports the complete 480-tick demo. Fire's hit is at
3.600 s in the stage reel. The other elements hit at 1.600 s within their
takes and Confluence fuses at 2.967 s. The silent comparison uses the
original 270-tick Fire demo, both builds at 1920×1080 with seed 4301,
and no stage. `spirits.sh` pairs matching crops of Pyre and Gale with
the figures disabled and enabled. The 120 Hz renderer supplies all 720
images for each side of the half-speed film, including the wake at the
end of Gale. `stills.sh` refreshes the
two small PNGs here and writes lossless 4K files. The stage images use
Ultra. The matching straight-alpha images use automatic quality.
`coverage.py` reports the area above several alpha thresholds and checks
for RGB leakage in completely transparent pixels. It also tests a model
of a thin spark crossing a pixel. Use `REEL_WIDTH=1280` for an encoding rehearsal.
The highlight tolerances in `check_reel.py` are for the full 4K masters.

The 1080p WebM follows the same timeline with the player in automatic
quality, using straight RGBA pixels. VP9 encodes the additional alpha
plane and Opus carries the soundtrack. This is a lossy preview.
`check_reel.py --alpha-only` decodes the transparency with libvpx and
compares six shots against the raw player. Use `--render --transparent`
or the PNGs for exact alpha.

Open `Solar-Review.html` in a browser with local H.264 support. The
viewer uses relative paths and needs no network access. Pause and use
the shot markers or the ±1 buttons to seek. Comma and period step
backward and forward one video frame. The display reports the
requested position on the encoded timeline. Decoders can drop video
frames during playback. Use the stills tab to compare the stage and
the transparent render, change the background or inspect the alpha
channel in greyscale. Click the image to see a crop at one CSS pixel
per source pixel. The mask uses the same PNG as the transparent view.
The Overlay tab supports brightness and checkerboard changes during
playback in a browser with VP9 transparency support. Open the HEVC master
in an HDR player.

The HDR exporter writes unclamped linear GBR planes. [Wayland's Windows-scRGB
definition](https://wayland.app/protocols/color-management-v1) puts nominal
1.0 at 80 cd/m². [FFmpeg zscale](https://ffmpeg.org/ffmpeg-filters.html#zscale-1)
converts that linear BT.709 signal to a BT.2020 container with PQ, using
`npl=80`. The test checks a neutral ramp against [BT.2100](https://www.itu.int/rec/R-REC-BT.2100/en),
decodes six live-rendered reference poses and compares their luminance with
the original float data. The container describes an encoded signal. No
physical mastering-display metadata or panel measurements are assumed.
