# Solar and the Pyre assembly renderer

The [player](../../README.md) and [Wayland client](../../engine/README.md)
share one cast timeline and the same visual code. The desktop never reads
the windows under it. The optional landscape is rendered by the player.
See [benchmarks, image checks and capture instructions](../../qa/solar/README.md).

## Build on Debian x86-64

Use an x86-64-v3 CPU with AVX2, FMA and F16C. The AVX-512 kernels are
dispatched at runtime. Building needs Make, binutils, a C++20 g++ with
OpenMP, pkg-config, SDL2 and Vulkan development headers, Python 3 and
`libshaderc.so.1`. [compile.py](solar/compile.py) embeds SPIR-V into the
player and the overlay. The standalone renderer loads the Vulkan driver
on demand. CPU playback works without a Vulkan ICD.

```sh
cd blender_pipeline/pyre_asm
make
make test
make test-gpu
./build/pyre --fullscreen --stage --ceremony
./build/pyre --fullscreen --stage --ceremony --scrgb --peak-nits 1000
./build/pyre --spell wind --spirits off
./build/pyre --renderer cpu --spell fire
```

Select Fire, Tide, Gale, Rift or Confluence with 1–5. Space replays, F11
toggles fullscreen and Esc exits. Use either thumb button for a local
gesture and release to cast. Confluence follows the pointer and waits for
a right press. The player uses SDL events. Audio and global mouse input
belong to the desktop services.

The Vulkan player fits the 16∶9 image inside the window, including pointer
mapping in a letterbox. Its default canvas is 1280×720. Starting fullscreen
sizes the canvas to the drawable up to 3840×2160. `--width` overrides it.
A later window resize scales this canvas without discarding live state.
`--scrgb` requires a compatible FP16 Vulkan surface for interactive use.
A display mode alone cannot confirm the luminance produced by a monitor.

## Replaying a gesture

The default seed is 4301. Per-spell demos use 270 ticks. The Confluence
demo uses 480, requests collapse on tick 158 and impacts on tick 178.
`--ceremony` replaces just the Fire demo's pointer track with a longer
hold from tick 12 through 215 and release on tick 216. The take runs for
390 ticks. Interactive Fire grows with the live hold and bursts on release.
No fixed-duration cutscene takes control of the pointer.

The uncompressed stream goes to stdout, top row first, with no header.
`--render` writes a whole take. `--frame N` writes one zero-based image.
Each tick takes 1/60 s. Passing `--hz 120` explicitly doubles the export
count and uses odd indices for intermediate images. For example, frames
402 and 403 show tick 201 and halfway to 202. Live environment settings
never change the raw stream length. Keep the driver, build, grid, output
size, seed and quality settings fixed for image comparisons.

| Player export | Pixel layout |
| --- | --- |
| Default | Opaque RGBA8, studio background or `--stage` |
| `--transparent` | Straight-alpha RGBA8 |
| `--scrgb` | Little-endian linear RGBA16F, 1.0 maps to 80 nits |
| `--scrgb --transparent` | Premultiplied linear RGBA16F, as for the HDR overlay |
| `--scrgb --planar` | Opaque extended-range GBR float32 planes for FFmpeg `gbrpf32le` |

```sh
./build/pyre --renderer solar --ceremony --width 1920 --transparent --frame 201 |
  ffmpeg -f rawvideo -pixel_format rgba -video_size 1920x1080 -i - -frames:v 1 -update 1 build/pyre.png
```

The former [4K Pyre study](../../qa/01_fire/pyre_asm/pyre.mp4),
[trail](../../qa/01_fire/pyre_asm/trail.png) and [ignition](../../qa/01_fire/pyre_asm/ignition.png)
remain as CPU references. `make preview` overwrites those historical files.
Use [reel.sh](../../qa/solar/reel.sh) to generate new previews under `build/`.

## How one frame works

1. [pyre.cpp](pyre.cpp), [elements.cpp](elements.cpp) and
   [confluence.cpp](confluence.cpp) advance the existing host choreography
   in 1280×720 reference coordinates. [source.cpp](solar/source.cpp) adds
   travelling combustion lobes and an inertial anchor for the smoke.
   A 128-byte [Cue](solar/solar.hpp) passes the poses, gesture, seed and
   time through push constants. Whole CPU particle batches can be skipped
   while advancing the same random counter for subsequent source stamps.
2. With `--solver gpu`, [bins.hpp](solar/bins.hpp) counts ordered source
   records per 16×16 tile. [transport.S](solar/transport.S) scans the
   counts into end offsets with an AVX2 or AVX-512 prefix sum. Reverse
   filling restores emission order. Only this compact list crosses the bus
   after initialization. [advect](solar/advect.comp), [diverge](solar/diverge.comp),
   [pressure](solar/pressure.comp) and [inject](solar/inject.comp) operate
   on device-local images. Each pressure dispatch evaluates four Jacobi
   steps in a shrinking tile, including the boundary apron.
3. With `--solver host`, the original assembly solves the coarse flow.
   Every worker reuses one private row for the curl forcing. The new
   assembly shock kernel displaces and cools the field. A separate kernel
   packs it to half floats. Both variants feed the same persistent
   [fine field](solar/flow.comp), with midpoint backtracing, limited
   sharpening and vorticity confinement. A periodic 128³ lattice supplies
   animated detail. Grid widths are multiples of 16 from 320 through 1920.
4. [motes.comp](solar/motes.comp) integrates a rotating pool of 131,072
   slots. Birth rates, lifetimes, drag and impacts determine the live
   count. Lighter cinders ride the Fire updraft and burn out sooner than
   the ballistic fragments. [mote.vert](solar/mote.vert) widens narrow
   emissive trails in pixel space and compensates their brightness for
   the added area. This reduces flicker on diagonal paths. The folding
   leaves and refracting droplets keep their own geometry.
   Water deposits momentum into a 512² grid. [ripples.comp](solar/ripples.comp)
   integrates two damped wave steps per tick. Other spells reuse that
   scratch space for the [smoke occupancy mask](solar/occupancy.glsl).
5. Fire and Gale [advect air](solar/gas_advance.comp) on a 128×72×24
   grid. Each cell spans ten reference pixels in all directions. The
   gesture drives the dense gas while detached smoke keeps its momentum.
   [Divergence](solar/gas_diverge.comp), twelve [pressure iterations](solar/gas_relax.comp)
   and a [gradient subtraction](solar/gas_project.comp) reduce compression.
   This is an approximate projection. The expanding shock also displaces
   the fine material directly. [volume.comp](solar/volume.comp) uses the
   resulting velocity to transport heat and smoke at the selected quality.
   The hot roots follow the original stroke. Above them each depth pulls
   in soot from a different point in the flow. [Fire](solar/fire.comp)
   transfers the light and opacity of the upper plume to that volume.
   [spirits.glsl](solar/spirits.glsl) contributes signed concentrations.
   Dark cavities absorb and bright contours scatter. Both travel with the
   gas. [scatter.comp](solar/scatter.comp) skips empty depth ranges, refines
   thin silhouettes and integrates light and extinction. Confluence
   instead carries three pigments in [nebula](solar/nebula.comp) and
   lights the mixture in [opal](solar/opal.comp). Its depth transport
   follows the orbits. Both gesture solvers support all volume effects.
6. Five separate material shaders write unclamped FP16 radiance. The
   instanced particle draw uses the same queue. The water pass borrows
   the first bloom image to refract a filtered snapshot of its crown.
   Six [bloom](solar/bloom.comp) levels carry light and opacity. The
   optional [shore](solar/shore.glsl) reflects this frame's light and
   responds to shock displacement. Tide and Gale also drive a separate
   [wave field](solar/wake.comp) in the lake. Two 512×320 images carry
   height, vertical velocity, pressure history and entrained air between
   ticks. Slopes distort reflections and concentrate foam. The desktop
   omits this surface. [output.glsl](solar/output.glsl)
   produces SDR, scRGB or a premultiplied shared-memory layer.
7. The high-rate view projects current particle, flow and orbit motion
   half a tick forward. Smoke uses the projected velocity at one
   representative depth per spell. The extra water step writes scratch state only.
   It predicts motion between input samples, so sudden direction changes
   can differ from the next actual tick. No additional input is consumed.

[renderer.cpp](solar/renderer.cpp) uses three upload slots and two draw
command buffers. Each has its own fence and optional timestamp queries.
The native Wayland path binds a borrowed full-size FP16 swapchain view
only after its slot retires. CPU readback buffers grow on demand. The
player uses [window.cpp](solar/window.cpp) for Vulkan presentation, with
an SDL streaming texture fallback. `SPELL_WINDOW=sdl` forces that path.
`SPELL_AVX2=1` selects narrow transport kernels. `SPELL_VERBOSE=1` reports
the device, allocations, precision and selected resolutions.

## Original assembly and fallback

The CPU renderer remains selectable with `--renderer cpu`. [elements.S](elements.S)
handles wind, water and rift optics. [confluence.S](confluence.S) shades
sphere chords and converts to FP16. [wheel.S](wheel.S) and
[wheel.cpp](wheel.cpp) build the live selector. [bridge.cpp](bridge.cpp)
exposes the single-owner C ABI. The six original [flame.S](flame.S)
routines are listed below.

| Routine | Operation |
| --- | --- |
| pyre_inject | Deposit heat and soot with weighted drift and a tangential impulse |
| pyre_advect | Backtrace the velocity, heat and soot field, then apply lift, stirring and cooling |
| pyre_pressure | Solve eight pressure cells per AVX2 vector during each Jacobi iteration |
| pyre_cinder | Update ember velocity and position from local air drag and gravity |
| pyre_radiance | Map heat to unclamped linear RGB with an artistic red-to-gold curve |
| pyre_resolve | Compress highlights, compute straight alpha and pack RGBA bytes |

The player passes each live stroke to `Pyre::step`. `render(true)` returns
an owned buffer valid until the next render or destruction. `make test`
checks the CPU path and both SIMD widths when supported. `make test-gpu`
also checks deterministic reset, alpha, HDR bounds, idle, solver recovery,
smoke figures, random access, frame counts and driver fallback.
