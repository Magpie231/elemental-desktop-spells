# Elemental assembly renderer

The original Pyre directory now hosts the default renderer for the entire
release. [The player guide](../../README.md) covers the five modes and
[the roadmap](../../docs/ROADMAP.md) tracks their interactions.

* [flame.S](flame.S) supplies the six original combustion, transport,
  projection, cinder, radiance and display kernels.
* [elements.S](elements.S) adds a directional optical response for wind,
  slope-dependent water highlights and a nonlinear rift discharge.
* [confluence.S](confluence.S) shades sphere chords, filaments and luminous
  rims with AVX2, then supplies the common half-float scRGB conversion.
* [wheel.S](wheel.S) computes radial and diagonal distances eight samples
  at a time. [wheel.cpp](wheel.cpp) draws the live selector at twice the
  reference resolution on each axis and resolves to SDR or FP16 scRGB.
* [bridge.cpp](bridge.cpp) exposes a single-owner C ABI for the Wayland client.
  The renderer is CPU-based. Vulkan presents the HDR output.

`--spell fire|water|wind|konsole|confluence` selects the initial mode.
Confluence’s interactive orbit waits indefinitely for a right press.
Its 480-frame offline take triggers collapse at frame 158, with impact
20 ticks later. Other takes are 270 frames long. Use `--frame N` to
sample the same seeded trajectory. `make test` covers all twelve kernels,
the three-body latch, color checks, deterministic reset and idle alpha.

## Pyre · Spell 01

[4K motion study](../../qa/01_fire/pyre_asm/pyre.mp4) · [Flame Trail](../../qa/01_fire/pyre_asm/trail.png) · [Ignition Burst](../../qa/01_fire/pyre_asm/ignition.png)

Pyre is an alternate, standalone treatment of the two Fire casts. The cursor
draws a braided flame with two smaller tongues that curl away from the main
channel. When the cast ends, a rotating gold seal expands around the burst.
The outer flame breaks apart first. Air carries the lighter cinders into the
plume as the heavier ones fall and cool to red.

## Play

Build on x86-64 Linux with an x86-64-v3 CPU (including AVX2 and FMA), GNU
Make, GCC with C++20 and OpenMP, GNU assembler, pkg-config and SDL2.

```sh
cd blender_pipeline/pyre_asm
make
./build/pyre
```

The 4.5-second demo plays once. Press Space to replay or Esc to close.
Hold either mouse thumb button over the window and sweep to draw a trail.
Release it to ignite at the pointer. The player uses local SDL events and
waits after the effect fades. It has no global input hooks or audio output.

For lighter playback, try `./build/pyre --width 960 --grid 640`. Both widths
default to 1280. Set `OMP_NUM_THREADS` to override the default cap of ten.
The solver advances in 1/60-second steps. Presentation can skip frames on
slower systems. The 4K video is an offline SDR export from a 1280×720 flow
grid with shading, particles, seal and bloom resolved at 3840×2160.

## Reproduce the footage

Run `make preview` in this directory with FFmpeg (libx264 and AAC) and
the Git LFS WAV files from `assets/01_fire/audio` available. The script
replaces the MP4 and the two PNGs under `qa/01_fire/pyre_asm`. It layers the
existing loop, whoosh, onset, sub and decay stems. Frame 96 at 1.60 s carries
the onset and sub hit. The extended timing shows smoke dissipation. It is
separate from the project's two-second compositor replay.

For a transparent layer, pipe the stream to a codec that preserves alpha.
This example exports the burst as a single PNG.

```sh
./build/pyre --width 1920 --transparent --frame 115 |
    ffmpeg -f rawvideo -pixel_format rgba -video_size 1920x1080 -i - \
        -frames:v 1 -update 1 build/burst.png
```

Use `--render` in place of `--frame 115` for all 270 frames. The stream is
headerless, top-down, straight RGBA8 at 60 fps. Pass `-framerate 60` before
`-i` for motion. The default seed is 4301. Keep the seed, build and grid fixed
to replay the same simulation.

## Implementation and checks

The six hand-written System V routines in [flame.S](flame.S) cover the
following work.

| Routine | Operation |
| --- | --- |
| pyre_inject | Deposit heat and soot with weighted drift and a tangential impulse |
| pyre_advect | Backtrace the velocity, heat and soot field, then apply lift, stirring and cooling |
| pyre_pressure | Solve eight pressure cells per AVX2 vector during each Jacobi iteration |
| pyre_cinder | Update ember velocity and position from local air drag and gravity |
| pyre_radiance | Map heat to unclamped linear RGB with an artistic red-to-gold curve |
| pyre_resolve | Compress highlights, compute straight alpha and pack RGBA bytes |

[pyre.cpp](pyre.cpp) orchestrates the 2D flow, pressure projection, particle
trails, seal geometry, smoke lighting and multiscale bloom. [main.cpp](main.cpp)
handles playback and export. A host can call `Pyre::step` with a position in
1280×720 reference coordinates, a held flag and a one-step ignition flag.
`render(true)` returns a buffer owned by Pyre, valid until the next render
or destruction. The standalone player leaves the KWin effect and existing shaders unchanged. It does not model desktop window collisions or HDR
display output.

`make test` compares the assembly kernels with scalar calculations, checks
the palette and transparent decay, exercises edge casts, checks repeatability
after reset, rejects invalid arguments and runs the player with SDL's dummy
video driver.
