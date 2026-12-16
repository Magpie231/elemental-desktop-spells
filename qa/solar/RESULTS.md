# Solar on the RX 7900 XT

**16 December 2026 · Debian x86-64 · Plasma Wayland**
[Reproduction commands](README.md) · [Renderer](../../blender_pipeline/pyre_asm/README.md) · [Controls](../../engine/README.md)

At 3840×2160, simulation and drawing of Fire took **62.415 ms** at the
median on v0.2.1 and **8.041 ms** on Solar with the same HDR output
format returned to the CPU. Drawing alone took 60.187 and 8.003 ms respectively.
The live path leaves the image on the GPU. In a separate paced test of
a continuously held Fire cast, the entire full tick and draw took **3.647 ms**
at the median and **3.731 ms** at p99. Under contention the same card took
up to **30.114 ms** to complete a single offscreen frame. See also
[compositor feedback](#what-kwin-presented).

## Test conditions

- Ryzen 7 9800X3D, 8 cores, 16 logical CPUs, one 96 MiB L3. Radeon RX 7900 XT,
  20 GB, RADV NAVI31. Linux 7.3.8+deb14-amd64, Mesa 26.3.2-2,
  KWin 6.7.4-3, GCC 16.2 and libshaderc 2026.5-1.
- The original source is tag `v0.2.1` at `9f8ef02ec2b8c494354c7fb29c5942314a9dec83`.
  [One timing driver](benchmark.cpp) links against each build. Seed 4301,
  1280×720 coarse grid, 12 warmup ticks and a reset per take. The clock
  brackets input, simulation and a completed draw. The tables use nearest-rank
  percentiles. They exclude initialization, file I/O, audio, encoding and
  window presentation. The test machine was in normal desktop use.
- For comparable output both versions return pixels to the caller, using
  ten OpenMP threads. Direct runs use eight threads, a device-local FP16
  image and a queue wait after every sample. That wait includes GPU execution.
  Live presentation has no such per-frame queue drain.
- At 4K the automatic tier uses a 1920×1080 fine velocity field, a
  128×72×24 air grid, a 640×360×48 volume with 32 ray samples and
  full-resolution shading. The direct run allocated 444.60 MiB of
  device memory and 0.38 MiB of host-visible memory in the renderer.
  The largest recorded upload was
  40,224 bytes. The swapchain and compositor have separate allocations.
  The particle pool has 131,072 slots. The living count varies with the cast.

## Paired measurements with pixels returned to the CPU

All timings are milliseconds for simulation plus drawing. Both builds write
3840×2160 premultiplied scRGB into the caller's FP16 buffer. Each entry
covers the same first 158 ticks of the original gesture, so this comparison
ends before Confluence fuses. The older desktop usually rendered at 720p.
This 4K export measures the cost of matching the new output dimensions.

| Spell | v0.2.1 p50 | Solar p50 | v0.2.1 p99 | Solar p99 | Solar over 8.33 ms | Solar over 16.67 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Pyre | 62.415 | 8.041 | 74.516 | 8.722 | 27 | 0 |
| Tide | 60.136 | 6.932 | 64.441 | 7.317 | 0 | 0 |
| Gale | 58.795 | 7.437 | 64.583 | 7.851 | 0 | 0 |
| Arcane Rift | 59.940 | 6.889 | 67.927 | 7.182 | 0 | 0 |
| Confluence | 61.419 | 7.508 | 67.975 | 7.958 | 0 | 0 |

For a closer match to the original desktop resolution the next comparison
uses 1280×720 and two full takes per spell. All columns are medians in ms.
These include the quieter tails.

| Spell | Samples per path | v0.2.1 SDR | Solar SDR | v0.2.1 HDR | Solar HDR |
| --- | ---: | ---: | ---: | ---: | ---: |
| Pyre | 540 | 8.211 | 0.977 | 8.060 | 1.246 |
| Tide | 540 | 7.573 | 0.472 | 7.356 | 0.878 |
| Gale | 540 | 7.544 | 0.801 | 7.317 | 1.205 |
| Arcane Rift | 540 | 7.725 | 0.464 | 7.681 | 0.869 |
| Confluence | 960 | 8.034 | 0.682 | 7.787 | 1.085 |

These tables use the paired session `release-3`. In the 720p SDR test the
GPU reported a median of 100% busy. Of 3,120 Solar frames, 208 exceeded
8.33 ms and 207 exceeded 16.67 ms. The `release-extra-4` SDR run stayed
under 8.33 ms throughout, with a Pyre median of 0.839 ms. I kept the
whole paired session here, including the slow intervals.

## Direct 4K rendering

Each demo ran three times. **258 of 4,680** completed frames took more
than 8.33 ms. All 258 were at the start of the first Pyre take and also
exceeded 16.67 ms. None of the direct timings include the
optional landscape, a swapchain, the compositor or physical scanout.

| Spell | Frames | p50 ms | p95 ms | p99 ms | Max ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Pyre | 810 | 1.887 | 29.222 | 29.626 | 30.114 |
| Tide | 810 | 0.534 | 0.801 | 0.816 | 0.863 |
| Gale | 810 | 1.163 | 1.566 | 1.608 | 1.845 |
| Arcane Rift | 810 | 0.504 | 0.782 | 0.805 | 0.819 |
| Confluence | 1,440 | 1.048 | 1.494 | 1.516 | 1.859 |

To keep the medium full, a second test continuously moves a held Fire cast
around the lower centre for six seconds. It sleeps until each deadline and
measures work from tick 106 through 359, excluding the sleep itself. The
extra view predicts motion from the latest state. Only a full tick advances
the inputs, particles, solver and spell clock.

| Schedule | Samples | p50 ms | p95 ms | p99 ms | Max ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| 60 Hz | 254 | 3.657 | 3.731 | 3.785 | 3.809 |
| 120 Hz full tick | 254 | 3.647 | 3.715 | 3.731 | 3.750 |
| 120 Hz intermediate view | 254 | 2.356 | 2.454 | 2.478 | 2.486 |

In a separate run, Vulkan timestamps isolated the two expensive Fire passes.
The medium took 689.1 µs and shading took 638.1 µs at the median.
Solve and flow took 163.6 µs, particle integration 17.4 µs, particle
drawing 101.9 µs, bloom 76.5 µs and resolve 145.7 µs.
[The profiler](profile.py) uses active ticks 13–156, through 206 for
Confluence. Different passes can overlap. Summing independent medians
does not give the wall time.

### Repeated trials and GPU load

The first three sessions below used the filtered cinders before the 3D
air grid. The next three used the 3D solver before adjusting how quickly
cold smoke disperses. The four `final-*` sessions included cooling.
The `release-*` runs also use the depth-varying fuel source in the
delivered build. The counts use 4,680
direct samples and 254 full ticks plus 254 intermediate views in the
paced test. The 4K HDR column includes readback. The other columns use
the direct path. Row names match the folders in the measurement archive.

| Session | 4K HDR Pyre p50 ms | Direct over 8.33 ms | Held full p50 ms | Held full p99 ms | Full over 8.33 ms | Intermediate over 8.33 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| production-active | 8.074 | 148 | 3.482 | 30.565 | 42 | 39 |
| quiet | 7.972 | 706 | 3.483 | 3.561 | 0 | 0 |
| production | 8.224 | 0 | 3.482 | 3.562 | 0 | 0 |
| solar-a | 8.345 | 313 | 3.699 | 17.701 | 75 | 72 |
| solar-extra-b | 8.197 | 0 | 3.722 | 3.875 | 0 | 0 |
| solar-c | 8.151 | 648 | 3.679 | 12.316 | 89 | 89 |
| final-extra-1 | 8.516 | 0 | 3.653 | 3.771 | 0 | 0 |
| final-2 | 8.189 | 0 | 3.651 | 3.753 | 0 | 0 |
| final-extra-3 | 8.184 | 0 | 3.637 | 3.759 | 0 | 0 |
| final-4 | 8.320 | 0 | 3.720 | 7.780 | 0 | 0 |
| release-1 | 8.069 | 233 | 3.655 | 3.799 | 0 | 0 |
| release-extra-2 | 8.127 | 3 | 3.613 | 8.821 | 8 | 1 |
| release-3 | 8.041 | 258 | 3.647 | 3.731 | 0 | 0 |
| release-extra-4 | 8.095 | 253 | 3.640 | 3.723 | 0 | 0 |
| release-extra-5 | 8.087 | 253 | 3.652 | 3.740 | 0 | 0 |

Load changed during each run. I sampled
[amdgpu sensors](https://docs.kernel.org/gpu/amdgpu/thermal.html)
every 100 ms. In the paced 120 Hz window of `release-3`, 42 readings
gave medians of 39% busy, a 1,314.5 MHz graphics clock and 110 W power.
In the uncapped direct window, 112 readings gave 100%, 2,099 MHz and 290 W.
During the slow `solar-c` direct trial, 143 readings gave 100%, 2,060 MHz
and 290 W. These are device-wide observations.
The timers cannot separate the cost of other applications, scheduling
and clock changes. No clocks, voltages or power limits were overridden.

### Did Fire cause the stalls?

All five direct runs started with Fire. To isolate order effects I
rotated the opening spell and ran each order twice. The first process
in each pair followed the CPU transport benchmark. The second started
immediately afterwards with a new instance, pipelines, buffers and the
same 12 warmup ticks. Each process rendered 4,680 frames across three
repetitions of the five casts. In the first process every deadline miss
fell inside the first take of the first spell.

| Opening spell | Opening take p50 ms | Later two takes p50 ms | First process over 8.33 ms | Repeat process over 8.33 ms |
| --- | ---: | ---: | ---: | ---: |
| Tide | 23.486 | 0.534 | 220 | 0 |
| Gale | 1.129 | 1.163 | 0 | 0 |
| Arcane Rift | 24.047 | 0.502 | 264 | 0 |
| Confluence | 24.073 | 1.049 | 254 | 0 |
| Pyre | 24.434 | 1.451 | 258 | 0 |

In the four slow starts, device memory use rose by about 860 MB close
to launch, followed by about 476 MB for the direct renderer. In the Tide
case the GPU was already at 100% in both samples immediately before
launch. Gale started with 3% utilization and only the second allocation
was apparent. The association with other activity is strong. These
observations cannot identify the owner of any particular allocation.

Across **23,400** frames in the five repeat processes, the worst time was
3.167 ms. Pyre's five medians were between 1.445 and 1.458 ms. The paired
runs above retain the slower starts. The archive contains the order,
launch times, raw frames and counters in `order`. The [timing driver](benchmark.cpp)
supports `BENCH_FIRST` to repeat this check.

## Where the time went

These are **development experiments** on intermediate builds. Each pair
compares variants of the same build. Art, quality tiers and workloads changed
between studies. Use the preceding tables for the final renderer.

| Experiment | Observation on this machine | Decision |
| --- | --- | --- |
| Host curl working set | A 1280-wide Fire grid took 1.687 and 1.663 ms per host step with the extra forcing plane. Private aligned rows took 1.112 and 1.068 ms in the middle runs. | Reuse one row per worker, at most 30 KiB. The 96 MiB L3 is shared. No cache hit rate was measured. |
| Device-local flow | At 4K, switching from host projection to the GPU took the Fire median from 3.082 to 1.464 ms and Tide from 1.963 to 0.539 ms, 760 samples per spell and path. | Upload ordered sources and solve on the GPU by default. Preserve the assembly solver. |
| Pressure solver | Eight individual Jacobi passes took 107.0 µs including flow on a 1280 grid. Two dispatches of four steps took 90.5 µs. At 1920 the same change gave 228.8 to 205.2 µs. One dispatch for all eight cost 100.9 µs at 1280 in a separate trial. | Use a shrinking 22×22 apron with 3,872 bytes of workgroup storage. Nine poses across three grid sizes matched the reference. |
| Redundant CPU particles | Preserving the random counter while skipping replaced particle batches reduced host step cost from 68.4 to 26.5 µs at Fire tick 96 and 82.6 to 16.5 µs at fusion tick 178. | Keep the emission order. Run the particle pool, collisions and wakes on the GPU. |
| Shading outside the sun | Skipping surface detail beyond the outer prominence reduced the active Fire shading median from 1,034 to 729 µs. | Avoid noise reads outside the visible solar limb. |
| Empty smoke | For an early 640×360×64 volume the Fire medium took 911 µs across ticks 13–156. Skipping empty bricks brought it to 769 µs. Gale went from 761 to 584 µs. | Keep the occupancy mask. Reuse its storage for the water impulse grid in Tide. |
| Extra compute queue | The two-queue prototype overlapped the medium and particle drawing with shared resources and semaphores. At 512×288×40 it took 1.775 and 1.779 ms against 1.751 and 1.747 ms on one queue. The paced pair also favoured one queue, 2.895 and 2.888 ms against 2.964 and 2.943 ms. | Keep one ordered queue, fences per slot and GPU-resident images. |
| Particle compaction | A 128-lane prefix scan and indirect draw saved under 0.02 ms in the paced Fire test and slightly increased the Rift median. | Keep one instanced draw, reject inactive particles and avoid the extra pass. |

### x86-64 and RDNA 3

The assembly tests use scalar references, guard values and both vector
widths. The benchmark pinned OpenMP workers close to physical cores.
These measurements come from `release-3/transport.txt`.
A 3,601-entry prefix scan took 780 ns scalar, 350 ns with AVX2 and 230 ns
with AVX-512. On eight threads the 1280-wide radial impulse took 105.42 µs
with AVX2 and 52.39 µs with AVX-512. Packing the same grid took 26.58 and
26.83 µs respectively. Wider vectors did not win every kernel.

Single-thread conversion of a 4K half-float image to unclamped planar GBR
took 4.941 ms in C++, 3.217 ms in AVX2 and 2.925 ms in AVX-512BW. Eight
threads converged around 1.99–2.04 ms. This conversion is for HDR video
export. No frame is converted to planar RGB during live play.

Following the [AMD RDNA performance guide](https://gpuopen.com/learn/rdna-performance-guide/),
I checked register pressure, occupancy costs and workgroup memory. The
[Mesa RADV dump](https://docs.mesa3d.org/envvars.html) reported zero
spilled VGPRs, zero spilled SGPRs and zero scratch bytes across the 28
default desktop stages and three optional landscape stages. The final
particle simulator used 48 VGPRs and 1,182 static instructions, and its
spark vertex shader used 36 VGPRs and 379 instructions. Fire used 96
VGPRs and 2,730 static instructions. The 3D air kernels used 24–48 VGPRs
each. The lake simulation used 48 VGPRs and 472 instructions, and the
landscape resolve used 48 VGPRs and 2,983 instructions.

Forcing wave32 compute reduced the Fire shader to 2,394 instructions
including 424 VOPD instructions. The register count for the volume shader
rose from 60 to 96 VGPRs. I alternated modes on the final renderer at
4K with GPU timestamps enabled. Each column reports the median wall
time in ms across three takes of ticks 12–205 with automatic quality.

| Mode | Pyre | Tide | Gale | Rift | Confluence |
| --- | ---: | ---: | ---: | ---: | ---: |
| Default 1 | 1.783 | 0.630 | 1.202 | 0.542 | 1.292 |
| Wave32 2 | 1.978 | 0.728 | 1.336 | 0.615 | 1.445 |
| Wave32 3 | 1.989 | 0.732 | 1.328 | 0.613 | 1.447 |
| Default 4 | 1.786 | 0.634 | 1.200 | 0.541 | 1.294 |

All five spells were slower under the compute override.
The application leaves wave selection to RADV. These are compiler statistics
and wall times. No hardware occupancy or V-Cache counter data is implied.

### Finding the 120 Hz quality limit

This first study predates the separate 3D air solver and the filtered
cinders. In the 4K Fire stress test, each row covers 112 full ticks
from 106 through 217, with intermediate views also rendered on the same
120 Hz schedule. The coarse solve stayed at 1280×720. Some rows are
experimental resolutions only. The memory column counts renderer device
allocations.

| Fine width | Smoke volume | Samples per ray | MiB | p50 ms | p99 ms | Over 8.33 ms |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1920 | 640×360×48 · auto | 32 | 434.60 | 3.510 | 3.587 | 0 |
| 2560 | 640×360×48 | 32 | 460.23 | 3.620 | 3.717 | 0 |
| 3840 | 640×360×48 | 32 | 530.23 | 3.880 | 3.974 | 0 |
| 1920 | 800×450×48 | 36 | 543.35 | 4.262 | 4.355 | 0 |
| 1920 | 960×540×64 · Ultra | 48 | 788.98 | 6.169 | 6.285 | 0 |
| 1920 | 1280×720×64 | 64 | 1204.60 | 7.793 | 8.107 | 0 |
| 3840 | 1280×720×64 | 64 | 1300.23 | 8.494 | 8.693 | 80 |

The largest combined grid exceeded the full slot budget **80 times out of
112**, even without a compositor. The 4K fine grid also introduced more
high-frequency grain in the wake. I compared 792×630 crops at Fire tick
201 and Gale tick 138 against the largest smoke volume at fixed 1920 fine
width. Mean absolute differences in 8-bit RGB were 0.552 and 0.913 at
auto, 0.129 and 0.250 at Ultra. This measures the pixel error against a
denser reference. I also inspected the figures in motion.

Auto sizes the fields at creation. In live use the client can change the
number of views per tick without reallocating the volume or losing its
history. Ultra is available for the review player and for users willing to
spend more time on the smoke. The larger experimental grids stay out of
the shipping presets.

### Additional depth and resolution trials

When more VRAM became available, I repeated the sweep with projected 3D
air and the cooling model. This study came just before the last change
to how Fire lifts fuel into the volume. To keep the occupancy flags in
one word at 96 or 128 slices, I gave each bit a depth of eight voxels
instead of four. The two 16-bit masks still represented the full ray.

These are 138 consecutive full ticks of held Fire at 4K, ticks 106–243
on a 60 Hz schedule, with the result left on the GPU. Each row gives
the renderer's device allocations, the p50 and p99 in ms, and the number
of ticks over 16.67 ms. The two right columns measure mean absolute
8-bit RGB differences from the densest image, using 792×630 native
crops of the skull and hoods at ticks 201 and 138. A smaller value
means closer to that reference. It cannot establish artistic quality.

| Grid | Ray steps | MiB | p50 | p99 | Over | Pyre crop | Gale crop |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 640×360×48, busy | 32 | 444.60 | 28.394 | 30.242 | 138 | 0.671 | 1.513 |
| 640×360×96 | 64 | 617.10 | 5.138 | 5.379 | 0 | 0.356 | 1.193 |
| 960×540×64 | 48 | 798.98 | 6.478 | 7.211 | 0 | 0.377 | 0.875 |
| 960×540×96 | 72 | 1053.98 | 8.460 | 8.956 | 0 | 0.217 | 0.638 |
| 1280×720×64 | 64 | 1214.60 | 8.587 | 9.093 | 0 | 0.345 | 0.720 |
| 1280×720×96 | 72 | 1664.60 | 9.887 | 10.499 | 0 | 0.171 | 0.419 |
| 1600×900×96 | 72 | 2485.23 | 14.831 | 15.873 | 0 | 0.156 | 0.320 |
| 1920×1080×128 | 96 | 4464.60 | 28.017 | 30.586 | 138 | 0 | 0 |

The GPU was already at 100% busy when the first row started. Utilization
stayed at 100% through that sample. A second 640×360×48 pass at 120 Hz
had 55 full ticks above 8.33 ms. A third pass at that same setting ran
at 3.686 ms median and 3.804 ms p99, with median device load of 53%.
Those first two attempts demonstrate the cost of contention.

Clocks also changed with cadence. At 1280×720×64, the 120 Hz test
measured 7.310 ms median and 7.571 ms p99 for full ticks and had a
median graphics clock of 2,111 MHz. The 60 Hz run above had a median
clock of 1,535 MHz. This is too little margin at 120 Hz to recommend
the larger grid for a desktop. Increasing resolution alone also left
a sharp line near the skull. Changing the source of the light and
density made a more visible difference.

### Transport through smoke

I tested giving the smoke its own pressure grid in addition to the
gesture solver. The earlier version projected the stroke in two dimensions
and carried gas through a volume with independently evolving depth velocity.
The new version transports all three components of velocity, entrains gas
near the fuel and lets the rest drift under buoyancy and turbulent forcing.
In Gale, the hoods separate from the veil of mist and leave smaller curls
of gas in their wake. In Pyre, the smoke clears around the eye sockets
and rolls past the jagged shoulders of the fire.

These development runs interleaved the old and new transport. I held
Fire at 4K with automatic volume quality, two passes and 348 full ticks
per row after warmup. The timings include GPU timestamp queries and a
completed draw. The optical grid stayed at 640×360×48.

| Air grid | Pressure steps | p50 ms | p99 ms |
| --- | ---: | ---: | ---: |
| Earlier transport K | 0 | 2.187 | 2.299 |
| 192×108×36 | 6 | 2.482 | 2.572 |
| 192×108×36 | 18 | 2.611 | 2.695 |
| 128×72×24 | 6 | 2.302 | 2.420 |
| 320×180×60 | 6 | 2.894 | 3.010 |
| Earlier transport P | 0 | 2.188 | 2.489 |

The 128-wide version kept the billows, with ten reference pixels per
cell along each axis. The larger grids changed individual wisps without
improving the overall silhouette. Adding separate curl and confinement
passes to the gas had little visible effect. A stronger sharpening
filter on the density exposed a repeating pattern near the end of Gale.
I kept the smaller grid and linear sampling.

I next measured mean absolute divergence across 194,040 interior cells
per tick. A separate instrumented shader sampled the FP16 velocity after
projection with the same backward differences as the input. It summed
absolute values rounded to 1/512 in reference velocity units. Each row
includes all 390 ticks of extended Fire and 270 of Gale. The driving
turbulence was increased for this study. Each scheme starts from reset
and feeds its result into the next tick, so its input also evolves.

| Iteration scheme | Fire before | Fire after | Gale before | Gale after |
| --- | ---: | ---: | ---: | ---: |
| 6 Jacobi | 0.7011 | 0.4536 | 0.5936 | 0.3728 |
| 12 Jacobi | 0.6197 | 0.3476 | 0.5371 | 0.2908 |
| 18 Jacobi | 0.5830 | 0.2964 | 0.5096 | 0.2495 |
| 8 weighted, momentum 0.60 | 0.5584 | 0.2654 | 0.4904 | 0.2241 |
| 12 weighted, momentum 0.65 | 0.5230 | 0.2088 | 0.4620 | 0.1773 |
| 18 weighted, momentum 0.75 | 0.4836 | 0.1425 | 0.4300 | 0.1216 |

The [selected scheme](../../blender_pipeline/pyre_asm/solar/gas_relax.comp)
uses a relaxation factor of 1.38 and carries 65% of the previous pressure
increment in a spare channel. Twelve steps reduced the average divergence
by 60% and 62%. Increasing to eighteen changed little in close inspection.
The three weighted variants took 2.337, 2.357 and 2.383 ms respectively in
a separate 4K run, between two controls of 2.195 and 2.197 ms. The
instrumented counters were disabled during these timings.

The result is still compressible. The test covers the air grid only,
before the detail field and shock displace the higher-resolution gas.
This is an artistic fluid model. It does not conserve mass or model the
chemistry of combustion.

### How many sparks help the shot?

I tested one, two, four and eight independently seeded banks of 131,072
slots in ascending and descending order. Emission per particle was divided
by the bank count. These were uncapped, instrumented 4K held Fire draws
with automatic smoke and no landscape, before the final cinder pass.
Each wall-time entry covers 348 frames from tick 106 onwards. The two
timestamp columns pool GPU ticks 107–278 from the paired runs, 688
samples per column.

| Slots | First p50 ms | Return p50 ms | Integration µs | Drawing µs |
| ---: | ---: | ---: | ---: | ---: |
| 131,072 | 2.185 | 2.193 | 18.64 | 234.46 |
| 262,144 | 2.412 | 2.420 | 33.20 | 448.94 |
| 524,288 | 2.857 | 2.854 | 63.88 | 876.38 |
| 1,048,576 | 3.761 | 3.757 | 124.24 | 1,725.86 |

Even the largest pool fit the paced 120 Hz Ultra landscape trial.
The two 134-tick runs peaked at 6.374 ms and 6.300 ms on full ticks.
Intermediate views rose from 2.808 and 2.780 ms with one bank to 3.558
and 3.521 ms at eight banks. At tick 225 fine red spray crowded out the
bright individual streaks. A separate bank of lighter needles gave more
detail during the hold and produced dotted lines at detonation.

I kept the single bank. About 42% of the held Fire births use lower
inertia, curl-driven turbulence and a shorter cooling time. Larger coals
still carry through the pressure wave. The two medians with this change
and the new pixel filter were 2.181 and 2.187 ms against 2.181 and
2.191 ms in the controls. This difference is within run-to-run variation.

The [spark test](coverage.py) sweeps the Gaussian part of a long streak
across 4,096 pixel phases. At a native radius of 0.39 pixels, the
coefficient of variation of the summed transverse brightness fell from
61.29% to 2.80%. The mean stayed within 0.1% of the continuous integral.
This models the thin central stroke in isolation. It excludes the caps,
bloom, occlusion and tone mapping. I also inspected the actual diagonal
streaks at 1920 and 3840 pixels wide.

I counted births and surviving particles in a separate build with shader
atomics, excluded from timing runs. Births include slot replacements.
The last column counts centres inside the display at the live peak.
Particles can overlap or be hidden in the smoke.

| Take | Births | Peak tick | Alive | In frame |
| --- | ---: | ---: | ---: | ---: |
| Pyre | 130,628 | 102 | 66,782 | 66,320 |
| Pyre extended | 286,148 | 216 | 72,408 | 72,181 |
| Tide | 53,708 | 122 | 16,804 | 16,796 |
| Gale | 28,858 | 113 | 16,570 | 16,523 |
| Arcane Rift | 63,270 | 105 | 19,202 | 18,808 |
| Confluence | 186,341 | 178 | 50,981 | 50,981 |

### Landscape and reflected light

The optional player stage originally evaluated 21 extra volume samples per
sky pixel for three mountain silhouettes. Their heights depend only on the
horizontal coordinate. [One compute dispatch](../../blender_pipeline/pyre_asm/solar/terrain.comp)
now generates a 1.17 MiB table with 16 samples per 4K column and a margin
on both sides. The current heat and pressure displacement still determines
the lookup coordinate. Rock lighting, fog and water reflection are dynamic.
The desktop never requests this table.

I interleaved original, cached, cached and original draws within each of
two 4K runs. At the median the final pass fell from 770–772 µs to 575–577 µs.
Across 14 4K SDR poses the largest mean absolute RGB change was 0.00051
of an 8-bit code value. At most 0.132% of pixels changed in a pose. A few
refracted edges differed by up to 10 levels. A four-times-larger table
reduced the mean error at the pressure wave from 0.00036 to 0.00013 and
slightly increased cost. The smaller table is sufficient here.

With [the wave simulation](../../blender_pipeline/pyre_asm/solar/wake.comp)
enabled, the falling stream in Tide strikes the lake, redirects into a
travelling pressure ridge and leaves a trail of foam. In Gale the two
vortices depress the surface and wind their wakes in opposite directions.
The lake stores two additional images totalling 2.5 MiB. At 4K I ran
four 190-tick takes per configuration, automatic quality. Between
controls of 0.998 and 1.005 ms, Tide with wakes took 1.044 and 1.047 ms
at the median. Median resolve rose from 522 to 555 µs. Gale went from
1.464 and 1.462 ms to 1.493 and 1.491 ms. These draws include the stage
and GPU timestamps. The earlier Tide control had 198 frames affected by
stalls, so I repeated the complete four-run comparison.

The same six-second held Fire workload with `BENCH_STAGE=1` includes
the landscape and reflected light in an FP16 image. No display or codec
is involved. The table covers ticks 106–359. Each row has 254 full
ticks and 254 intermediate images. Runs were sequential.

| 4K at 120 Hz | Full p50 ms | Full p99 ms | Intermediate p50 ms | Intermediate p99 ms | Max ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Auto E | 4.241 | 19.455 | 3.117 | 18.844 | 19.812 |
| Ultra F | 6.569 | 6.807 | 2.816 | 3.040 | 6.825 |
| Ultra G | 6.540 | 6.797 | 2.801 | 3.060 | 6.851 |
| Auto H | 4.255 | 4.374 | 3.119 | 3.234 | 4.402 |
| Auto I | 4.258 | 4.378 | 3.113 | 3.227 | 4.402 |
| Ultra J | 6.553 | 6.850 | 2.817 | 3.056 | 6.868 |
| Ultra K | 6.547 | 6.797 | 2.821 | 3.058 | 6.818 |
| Auto L | 4.266 | 4.382 | 3.117 | 3.241 | 4.387 |
| Auto M | 3.173 | 5.780 | 2.229 | 3.277 | 8.263 |
| Ultra N | 4.546 | 5.486 | 5.314 | 7.254 | 7.733 |
| Ultra O | 6.727 | 6.978 | 2.700 | 2.882 | 7.053 |
| Auto P | 4.424 | 4.538 | 3.163 | 3.296 | 4.610 |
| Auto Q | 4.428 | 4.578 | 3.158 | 3.279 | 4.615 |
| Ultra R | 6.734 | 6.936 | 2.720 | 2.963 | 7.075 |
| Ultra S | 6.750 | 6.981 | 2.743 | 2.974 | 7.051 |
| Auto T | 4.429 | 4.568 | 3.159 | 3.277 | 4.591 |

Auto E had 30 full and 30 intermediate samples over 8.33 ms. The
remaining E–T runs had none. E–L predate 3D air projection. I–T
include the dynamic water surface. M–T also include 3D air and the
final cooling model. Q–T used the delivered shaders. A full simulation
tick and the following intermediate view took 7.588 and 7.591 ms per
pair at the median on Auto and 9.488 and 9.523 ms on Ultra.
The Ultra stage allocated 802.65 MiB of device
memory. The driver controlled clock frequencies throughout. Full and
intermediate times changed considerably between Ultra N and O. Summing
each adjacent pair gave medians of 9.852 and 9.424 ms per 16.67 ms
simulation cycle. That still requires each individual draw to fit in its
own refresh interval for even pacing. Earlier, with the GPU already reporting
100% busy at launch, even the lighter stage at the time took 14.674 ms
at the median. Other clients can dominate the available budget.

## What KWin presented

The desktop and fullscreen tests used a private KWin virtual display on
the RX 7900 XT. The output reported 119,944 mHz with a refresh period of
8,337,224 ns. A physical desktop configuration of 3840×2160 at 120 Hz
with HDR enabled was visible to the system. All test input went to the
private display. These checks do not establish physical refresh stability,
panel luminance, input-device latency or the behaviour of a different
compositor.

A six-second freehand sweep plus its natural tail drove the transparent
4K scRGB overlay. [Presentation feedback](https://wayland.app/protocols/presentation-time)
is counted once per distinct compositor timestamp. Several commits can
share a timestamp. The lag statistic begins when the client starts frame
work. In auto mode, a late interval exceeds its scheduled time by more
than half a display refresh. A turn at 60 Hz deliberately uses two
refreshes per image.

| Trial | Commits | Distinct | Discarded | Repeated | Late intervals | Lag p99 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Fixed schedule, clear run 1 | 982 | 979 | 2 | 1 | 2 | 13.735 |
| Fixed schedule, clear run 2 | 982 | 980 | 1 | 1 | 3 | 13.735 |
| Fixed schedule, variable load | 938 | 923 | 6 | 9 | 56 | 41.058 |
| Fixed schedule, heavy contention | 785 | 578 | 205 | 2 | 232 | 58.804 |
| Fixed schedule, variable load | 912 | 869 | 5 | 38 | 107 | 58.453 |
| Adaptive, clear | 982 | 979 | 2 | 1 | 2 | 13.735 |
| Adaptive, variable load | 731 | 724 | 0 | 7 | 26 | 37.522 |
| Filtered cinders A | 980 | 979 | 1 | 0 | 0 | 13.735 |
| Filtered cinders B | 982 | 981 | 1 | 0 | 0 | 13.735 |
| Filtered cinders C | 982 | 981 | 1 | 0 | 0 | 13.735 |
| Cooled smoke A | 980 | 978 | 1 | 1 | 1 | 13.735 |
| Cooled smoke B | 982 | 979 | 3 | 0 | 2 | 13.735 |
| Cooled smoke C | 964 | 962 | 2 | 0 | 1 | 13.735 |
| Auto 1 | 927 | 918 | 9 | 0 | 9 | 22.073 |
| Ultra 2 | 982 | 982 | 0 | 0 | 0 | 13.735 |
| Ultra 3 | 475 | 356 | 118 | 1 | 135 | 68.226 |
| Auto 4 | 775 | 731 | 21 | 23 | 65 | 49.306 |
| Final smoke 1 | 982 | 980 | 2 | 0 | 1 | 13.735 |
| Final smoke 2 | 529 | 485 | 15 | 29 | 115 | 51.345 |
| Final smoke 3 | 526 | 499 | 0 | 27 | 99 | 55.419 |
| Final smoke 4 | 575 | 515 | 8 | 52 | 114 | 49.320 |
| Final smoke 5 | 528 | 490 | 10 | 28 | 108 | 47.080 |

The three cooled smoke runs used automatic pacing and stayed at 120 Hz.
KWin reported 2,919 distinct timestamps for 2,926 submissions. It
discarded six commits and reported one repeated timestamp. Four of
the 2,916 intervals exceeded one and a half refresh periods.

I then left renderer selection automatic and alternated quality settings
before the last change to the fuel source. Ultra 2 delivered 982 distinct
updates with no late intervals. Ultra 3 under contention fell back to
60 Hz after nine slots and still missed its new budget. Median submission
work was 16.26 ms and p99 was 23.79 ms. Acquiring an image took up to
41.41 ms. Auto 4 dropped to 60 Hz and recovered to 120 Hz. The different
load in these four runs rules out ranking tiers by their averages.

The last five rows used the delivered shaders before the change to
automatic colour selection. All used scRGB. The first stayed at 120 Hz.
The next four all reduced the schedule to 60 Hz and then recovered.
They spent 451, 455, 400 and 450 slots at the lower frequency respectively.
During the fourth test the longest observed image acquisition took
36.046 ms. The largest recorded draw on the GPU took 1.990 ms.
Reducing the shader cost alone would leave the acquisition delay.

Treat the rows as separate examples because external load varied
between takes. GPU utilization was still 100% in the sampled
interval after the first five tests stopped. During the worst take the
client waited up to 32.919 ms for an image. No individual instrumented
draw in those five trials exceeded 1.56 ms. Draw timestamps exclude
the simulation and waits outside the recorded commands.

To control the load I ran the host solver at 1536×864 with eight passive
OpenMP workers and low smoke. Only the isolated test overlay was temporarily
restricted to one logical CPU for two seconds. In two forced 120 Hz runs,
209 of 239 and 201 of 240 commits received distinct timestamps during that
window. The two auto runs yielded 120 of 123 and 123 of 124. Once the
fallback engaged, **116 of 116** submissions in each restricted segment
received distinct timestamps with no late intervals. After restoring the CPU
affinity both runs resumed 120 Hz after 45 healthy ticks. This trades image
count for regular pacing. At a 1280 grid the host step could take 6.6 ms
and still present almost every image at 120 Hz. That ruled out the first
6.25 ms threshold. The final policy looks for repeated 8.33 ms stalls.

The presenter follows [Khronos swapchain semaphore reuse guidance](https://docs.vulkan.org/guide/latest/swapchain_semaphore_reuse.html)
and the [Vulkan synchronization examples](https://docs.vulkan.org/guide/latest/synchronization_examples.html).
A ready semaphore belongs to one acquired swapchain image. A command slot
has its own retirement fence. The overlay prefers storage writes to FP16
swapchain views and keeps separate paths for blitting and shared memory.

### Packaged overlay with automatic colour selection

I repeated the six-second sweep and tail with the packaged renderer at
`a1c3fba`. On this virtual output, automatic mode chose SDR and the
explicit `SPELL_HDR=on` request chose scRGB. A through F are separate
sessions with varying background load. D through F include the median
device-wide GPU busy reading. The 60 Hz column counts commits made while
the adaptive limiter was active.

| Output | Commits | Distinct | Discarded | Repeated | Late intervals | 60 Hz | Lag p99 ms | GPU busy |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| scRGB A | 151 | 151 | 0 | 0 | 150 | 146 | 147.954 | — |
| scRGB B | 502 | 488 | 8 | 6 | 95 | 477 | 46.495 | — |
| scRGB C | 185 | 150 | 34 | 1 | 148 | 176 | 139.911 | — |
| scRGB D | 982 | 977 | 1 | 4 | 4 | 0 | 22.067 | 80% |
| scRGB E | 982 | 973 | 2 | 7 | 9 | 0 | 13.736 | 79% |
| scRGB F | 982 | 980 | 1 | 1 | 1 | 0 | 13.735 | 81.5% |
| SDR A | 656 | 639 | 7 | 10 | 44 | 323 | 36.516 | — |
| SDR B | 982 | 884 | 8 | 90 | 97 | 0 | 22.073 | — |
| SDR C | 982 | 880 | 5 | 97 | 103 | 0 | 22.073 | — |
| SDR D | 982 | 911 | 14 | 57 | 71 | 0 | 22.072 | 71% |
| SDR E | 982 | 909 | 0 | 73 | 73 | 0 | 13.735 | 59% |
| SDR F | 982 | 953 | 2 | 27 | 28 | 0 | 13.735 | 60% |

In scRGB A, advancing input and simulation took 58.443 ms at the
median on the host. The longest measured individual GPU simulation
step was 1.044 ms. The GPU timestamps exclude queue and host waits.
These trials show why render timings alone cannot predict how many
frames a compositor will display.

I also ran a second 4K renderer with a 1920×1080×128 volume and 96
ray samples. During overlap the GPU busy counter reached a median of
100%. With three simulation upload slots the overlay delivered 17.7
and 17.6 distinct updates per second. Six slots cut median host step
time from over 36 ms to at most 0.050 ms, yet delivered only 13.9
and 14.7 updates per second. KWin discarded 54 of 104 and 51 of 101
commits in those two six-slot runs. Grouping simulation and draw
submissions also failed to give a consistent gain. The release keeps
three slots and separate submissions.

### Checking actual output on a 4K desktop

I ran the packaged overlay over a synthetic sixteen-step grey ramp inside
the private 3840×2160 KWin session. A local test sender supplied a stationary
Fire hold or a Gale onset with seed 4301 at (1920, 1284). I paused the
test client after submission, captured the virtual output with Spectacle,
resumed it and sent a cancel. The test reads the corresponding simulation
tick from Vulkan timestamps. Completed draws and simulation ticks can differ.
No window from the user's session participated.

The virtual compositor accepts scRGB while describing its output as an
80 cd/m² target with 80 cd/m² reference white. **2.37% of the display**
was pure white inside the effect at Fire tick 175 with scRGB forced.
This SDR capture clipped away much of the solar surface. I changed
[automatic selection](../../engine/spell-overlay/src/wl/color.rs) to
read the [Wayland output image description](https://wayland.app/protocols/color-management-v1)
at wake-up. When a reported target has no room above the larger of paper
white and reference white, the overlay prefers the SDR film curve.
On the same pose automatic and explicit SDR produced identical screenshots,
with zero fully white effect pixels. The white count includes only pixels
with exported alpha above 1% and R, G and B all at 255.

A separate read-only query on this system gave target maxima of 2,000
cd/m² on the main output and 200 cd/m² on each secondary output. With
the default 203 cd/m² paper white the main display keeps the scRGB
preference. These numbers describe the signal. No screen capture or
measurement of emitted light was made on the physical monitors.

I also compared four automatic SDR captures with independent straight
RGBA exports of the same inputs. I used the captured bare ramp for the
background, blended in encoded RGB and measured absolute differences
inside the region with exported alpha above 1%. Values are in 8-bit
channel codes. The later Gale image used 46 draws to advance 79 ticks.
I sampled a second cast using the GPU tick counter to see the figures
before they dispersed.

| Pose | Mean error | p99 error | Max error | Pixels with zero alpha |
| --- | ---: | ---: | ---: | ---: |
| Pyre 175 | 0.365 | 1.176 | 2.32 | 1,608,511 |
| Pyre 202 | 0.364 | 1.180 | 2.32 | 1,662,450 |
| Gale 46 | 0.356 | 1.122 | 2.02 | 4,860,681 |
| Gale 79 | 0.348 | 1.071 | 2.06 | 5,593,636 |

No pixel with zero exported alpha changed by more than two codes in
any channel. In all six captures, including the two forced modes, the
image after cancellation was byte-identical to the original ramp. I did
not score the scRGB screenshot against the SDR blend model. The virtual
compositor performs additional colour conversion.

## Reviewing the images

I used the seeded player to inspect full sequences, side-by-side takes
and crops at native resolution. My visual choices are subjective.
The numerical checks below are repeatable.

- **Pyre.** Early heat stays close to the stroke. The two outward-moving
  beds of fuel leave room for the central disc. The skull leans, turns
  in depth and opens its jaw as the disc lights it from below. The
  sockets absorb light. A moving patch of smoke erodes the teeth and
  crown. The pressure wave drives old coals outwards and carries a new
  burst of 29,220 particles. The extended replay falls from 72,408 live
  particles on release to 21,867 at tick 244, 3,948 at 285 and zero at 389.
- **Gale.** Three staggered figures rise from the folded vapour. The hoods,
  elbows and strips of cloth change angle as they cross the shear layer.
  The figures disappear into the two counter-rotating wakes. Both spells
  inject the forms into the transported volume. Turning off spirits
  leaves the early shot and the other three spells pixel-identical in
  the material tests.
- **Tide.** I checked the rim, broken crown and refracted droplets, then
  followed the rebound jet and the rings left by the falling spray. The
  wet, rounded highlights keep the spray distinct from Fire's streaks.
- **Arcane Rift.** The traced eight opens into a brass instrument with
  a dark centre. Light bends around the hole while particles accelerate
  inwards. The centre stays dark through the brightest phase.
- **Confluence.** Each orbit deposits its own colour. Their trails overlap
  in depth, tighten during collapse and spread as a luminous mixture.
  The input-controlled collapse and the delay to fusion are unchanged.

### Transparent area and timing

These are percentages of a 3840×2160 straight-alpha SDR frame, automatic
quality, seed 4301. The thresholds are 8-bit code values. Alpha measures
the coverage of an overlay on a desktop. A faint halo can affect many
pixels without obscuring the window beneath it.

| Still | Tick | Alpha > 96 | Alpha > 128 | Fully opaque |
| --- | ---: | ---: | ---: | ---: |
| Pyre, held | 201 | 54.45 | 50.19 | 2.53 |
| Pyre, pressure | 229 | 79.28 | 70.00 | 0.13 |
| Tide | 115 | 16.51 | 14.87 | 0.36 |
| Gale | 133 | 22.73 | 18.70 | 0.07 |
| Arcane Rift | 135 | 28.82 | 25.93 | 1.85 |
| Confluence | 124 | 29.69 | 26.90 | 3.50 |
| Fusion | 205 | 50.99 | 42.47 | 2.63 |

The first 3D air build pushed the held frame to 65.89% above alpha
128. The outer smoke obscured too much of a bright desktop. I tested
shorter lifetimes for cool vapour, both with and without a distance
limit. Cooling based on local heat preserved the sockets and flame
detail without imposing a circular boundary. At 1920×1080 I sampled
one pixel in each 4×4 block over ticks 160–215. The average area above
128 fell from 66.70% to 49.49%. The final smoke treatment brought that
average to 50.10%. All three builds fell below 10% area at alpha above
96 on tick 258. [The export test](exports.py) checks the
held composition on the transparent layer.

All seven plates had zero RGB where alpha was zero. Only the optional
landscape has a physical surface for the water reflection. The overlay
does not read, distort or relight pixels from other desktop clients.

I checked motion between 60 Hz updates with the [120 Hz export](motion.py)
at 480×270. For mean absolute changes A and B on either side of the
intermediate view, the score is `abs(A−B)/(A+B)`. The test skips quiet
intervals with A+B at or below 0.078 code values. Median imbalance was
6.83% in Pyre, 3.17% in Tide, 6.73% in Gale, 5.13% in Rift and 6.86% in
Confluence. This helps catch repeated or badly spaced images. It cannot
determine whether a predicted position is physically correct.

The packaged fullscreen player logged 390 simulation steps and 390
draws for the 60 Hz extended Fire replay on the private display. The
120 Hz scRGB replay logged the same 390 steps and 779 draws. It exits
after the last whole tick. A file export also includes the last half
frame, for 780 frames in total.

### Removing the edge above the fire

The dense reference revealed a horizontal ridge extending from the
right eye socket. To trace it I rendered the material and its inputs
in a 4×4 diagnostic view. The abrupt change came from fuel and vertical
velocity, upstream of the skull and particles. All slices of smoke were
also drawing from the same point on that flat field.

I tried a longer backtrace, a wider filter and several ways to attenuate
the fuel sheet. The backtrace moved the ridge. The wide filter took eight
extra texture samples and still left the outline visible. In the selected
version each slice takes a single sample displaced by its **own** eddies
with increasing height. The lower flames remain anchored to the stroke.
Above them, scattered light and smoke coverage gradually replace the
flat sheet. This preserved the eye sockets and the sharp cinders passing
in front. The 60 and 120 Hz transparent Gale movies still matched the
preceding build byte for byte at 1280×720.

At Ultra, 4K tick 201, I measured the largest change between adjacent
row means over pixels 2314–2361, rows 553–593, in the opaque player
without the landscape. It fell from 8.21 to 2.31 red codes. The mean
absolute RGB difference in a 195×136 crop of the eye was only 0.27.
I also compared lossless 1920×1080 Ultra stage captures at 120 Hz in a
336×299 crop of the upper smoke starting at (1248, 13). For each tick
from 145 to 214 I compared the red channel of the intermediate view to
the average of its two neighbours. The fraction differing by at least
10 codes fell from 5.31% to 4.48%. Sparks, motion and changes in
illumination all affect this diagnostic.

### Motion and colour in the films

The [smoke comparison](spirits.sh) shows matching crops from the same
cast, filmed at 120 Hz and played at 60 Hz. I extended the shot of Gale
by two seconds after seeing a plume still crossing the last frame. The
two views agree before the first figure, between the two appearances in
Fire and after the smoke clears. At the 99th percentile, the difference
between the two halves of Gale fell from 172 luma codes at frame 512
to 77 in the wake at 599 and 1 at 719. The [check](check_reel.py)
compares downsampled 8-bit luma inside the crops, excluding the captions
and central divider.

For the transparent 1080p film I decoded the VP9 alpha plane and compared
six frames with direct straight-alpha exports. Mean absolute error ranged
from 0.403 to 1.575 codes on a scale of 0 to 255. The largest change in
area above alpha 128 was about 0.26 percentage points at the pressure front.
I also tested the offline review page in Chromium, including playback on
multiple backgrounds, stepping to the last frame, mask view and zoom.

The following table compares linear scRGB exports from the 4K Ultra
stage with the independently decoded 10-bit HEVC master. All measurements
are luminance in cd/m² represented by the signal. MAE is the mean
absolute per-pixel error. A neutral test ramp from 0 to 1,000 cd/m²
reproduced all eight expected PQ luma codes exactly.

| Pose | Source mean | Decoded mean | Source p99.9 | Decoded p99.9 | MAE |
| --- | ---: | ---: | ---: | ---: | ---: |
| Pyre 201 | 45.80 | 45.68 | 655.18 | 654.82 | 1.97 |
| Pyre 216 | 97.11 | 97.09 | 852.34 | 849.36 | 1.59 |
| Tide 116 | 14.36 | 14.26 | 417.82 | 402.72 | 0.85 |
| Gale 131 | 16.27 | 16.24 | 293.39 | 293.52 | 0.47 |
| Arcane Rift 133 | 25.66 | 25.54 | 681.94 | 681.70 | 1.13 |
| Confluence 184 | 68.84 | 68.70 | 805.23 | 805.94 | 2.20 |

A direct seek close to an HEVC random access point returned frame 1,066
for Rift instead of 1,063, which gave a false error of 9.81 cd/m².
The check now decodes half a second before the requested pose. All six
decoded YUV frames then matched a linear decode of the entire movie
byte for byte. The check also verifies frame count, duration, colour
tags and the length, sample rate and peak of the stereo tracks. Display
tone mapping and physical brightness remain unmeasured.

## Regression checks

- Ten original CPU replays matched the SHA-256 digest of v0.2.1 for
  every complete image stream. I checked all five spells at 1280×720,
  transparent seed 4301 and opaque seed 737373, for 3,120 frames per
  build. The GPU has different artwork and its own replay tests.
- A clean application of the source patch to the original tree rebuilt
  the same stripped player and the same 30 SPIR-V modules byte for byte.
  SPIR-V validation, the [assembly and GPU tests](README.md) and random
  access to all five 120 Hz exports passed. With the driver disabled,
  automatic mode fell back to the original CPU pixels.
- Khronos validation, including synchronization checks, covered each
  pressure solver, the volume quality settings and presentation. C++
  address, undefined-behaviour and float-cast-overflow sanitizer runs
  passed. Leak detection was enabled on the CPU runs only. Hand-written
  assembly has separate sentinel and scalar-reference tests.
- The isolated KWin matrix passed 26 cases, covering HDR, automatic colour
  selection, Vulkan SDR,
  shared memory, the assembly fallback, the wheel, the Konsole marker,
  fullscreen, window resizing, pacing and smoke figures disabled. The
  [desktop harness](../assembly/README.md) uses synthetic input.
- Rust workspace tests passed 88 checks and the separately invoked
  calibration test. Four Python tests passed for presentation accounting.
  Clippy still reported nine warnings in the pre-existing overlay code
  for unused members, slice iteration and map insertion.
