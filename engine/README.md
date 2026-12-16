# engine/

Runtime for Elemental Desktop Spells (owner: Fable 5.2). A Cargo workspace:

| Crate | Path | What it is |
| :--- | :--- | :--- |
| `spell-ipc` | `spell-ipc/` | The frozen wire structs of PRODUCTION_BIBLE §5.1 and the `SOCK_SEQPACKET` transport. Sizes and field offsets are asserted at compile time. |
| `spell-daemon` | `spell-daemon/` | Binaries `spell-daemon` and `spell-ctl`. |
| `spell-audio` | `audio/` | Realtime stem mixer with live cursor-to-DSP modulation. |

| `spell-overlay` | `spell-overlay/` | Click-through Vulkan overlay on the hero output. Shaders live in `../shaders/` and are compiled into the binary at build time. |
| `spell-poke` | `qa-poke/` | QA only, not installed: one synthetic pointer click through KWin's `org_kde_kwin_fake_input`, for the click-through self-test in `tools/capture_composite.sh`. KWin offers that protocol only to clients it trusts, so it does nothing in a normal session. |

## Build, test, run

```sh
cd engine
cargo test                 # 103 tests, no compositor, GPU or sound card needed
cargo build --release
target/release/spell-daemon --assets ../assets
target/release/spell-overlay --assets ../assets
target/release/spell-ctl status
engine/install.sh          # ~/.local/bin + systemd user units (not enabled)
```

Build needs only what is already on the target machine: `rustc`/`cargo`,
`libasound2-dev`, `libwayland-dev`, `libvulkan-dev` and the `libshaderc1`
runtime library. `glslc` and the shaderc headers are not packaged here, so
`third_party/shaderc/libshaderc_shared.so` is a symlink to Debian's
`/usr/lib/x86_64-linux-gnu/libshaderc.so.1` and `.cargo/config.toml` points
the `shaderc` crate at it; on another distribution, repoint that symlink. Crates come from crates.io (`Cargo.lock` is committed).

## spell-daemon

One main loop fed by three threads over a channel; nothing polls while the
desktop is idle.

| Module | Role |
| :--- | :--- |
| `input.rs` | Reads every mouse event device with `CLOCK_MONOTONIC` timestamps. No grab: nothing is taken from the compositor. |
| `fusion.rs` | Absolute position at device rate: evdev counts integrated with an estimated counts-to-pixels gain, pulled towards the true cursor position KWin reports at up to 125 Hz. |
| `kinematics.rs` | Velocity, acceleration, jerk, curl. Filter coefficients come from measured `dt`. |
| `kwin/spell-bridge.js`, `bridge.rs` | A KWin script, loaded ad hoc at start and unloaded at exit, reports screens, work area, visible windows (stacking order) and the cursor to `org.elementalspells.Daemon` `/Bridge`. `bridge.rs` is also the client of the `KWinSummon1` contract. |
| `world.rs` | Window rects, bare-desktop hit test, origin clamping. |
| `inhibitor.rs` | Fullscreen 3D / game inhibitor rules. |
| `gesture.rs` | Vertical-8 recogniser. |
| `timeline.rs` | The cast phase schedule of SPEC §3. |
| `server.rs` | Accepts clients on `$XDG_RUNTIME_DIR/elemental-spells/overlay.sock` (0600, directory 0700). |

Options: `--hero NAME`, `--chord side|rmb|none`, `--summon-cmd CMD`,
`--no-spawn`, `--no-bridge`, `--no-audio`, `--no-evdev`, `--assets DIR`,
`--status`. `--no-evdev` leaves the input devices alone, so the daemon
reacts to replays only; `tools/capture_composite.sh` uses it for its nested
session.

### Input permission

The daemon needs read access to the mouse's `/dev/input/event*` node. On the
target machine the DeathAdder node is owned by group `plugdev` (openrazer's
udev rule) and the user is in it, so nothing is needed. Elsewhere, install
`systemd/70-elemental-spells-input.rules`. Without access the daemon falls
back to KWin's cursor reports: about 125 Hz, no button state, so the drag
chord is unavailable. `spell-ctl status` shows which source is live.

### Conventions the contracts leave open

These are the choices made where the Bible and SPEC are silent. The overlay
and the KWin effect are written against them.

- **Hero space.** Every coordinate on the IPC, and `originX`/`originY` passed
  to `ArmNextWindowSummon`, is in physical pixels with the origin at the
  top-left of the hero output (Bible §3.2). `WindowRect`s on side outputs
  keep their place in that frame, so they can be negative or exceed 3840,
  and carry their own `output_id`.
- **`output_id`** follows connector names (0 = hero, 1 = `DP-2`,
  2 = `HDMI-A-1`, 3 = anything else). On the target machine the roles are
  the reverse of Bible §1.2: `HDMI-A-1` is the landscape 1080p panel left of
  `DP-1`, `DP-2` is the portrait panel on the right.
- **`WindowRect.flags`.** `collider_enabled` is set for every listed window
  (normal windows, dialogs, panels) except the window being summoned, which
  carries `summon_target` instead so the rift does not deflect off the
  window it is producing. Minimised windows and windows on other virtual
  desktops are not listed. `z_order` is the index in KWin's stacking order.
- **`event_id`** is `(cast number << 8) | step`, so all events of one cast
  share their upper 56 bits. Steps: 0 TracePreview, 1 CastOnset,
  2 PortalTear, 3 Sustain, 4 Impact, 5 Decay, 0xff Cancel.
- **`timestamp_ns`** of a timeline event is its scheduled time (onset + offset),
  not the time the datagram was sent.
- **Phase schedule.** CastOnset 0.00 s, PortalTear 0.20 s, Sustain 0.50 s,
  Impact 0.95 s (or earlier, the moment KWin emits `SummonCompleted`),
  Decay 1.00 s. `duration_sec` is the length of the phase.
- **`intensity`** is the stroke's mean speed / 1600 px/s, clamped to 0..2.
  `param0` is recognition confidence, `param1` the tilt of the figure's long
  axis from vertical in radians.
- **Clients talk back** on the same socket with `ControlJson`:
  `status`, `pause`, `resume`, `subscribe` (`{"pointer": false}` stops the
  1000 Hz stream for that client), `inject_replay_start`/`_stop`, `cast`
  (debug), `reload_assets`, `set_debug_overlay`. Unknown commands are
  rebroadcast to all clients, which is how `reload_assets` and
  `set_debug_overlay` reach the overlay.
- **Replay.** Between `inject_replay_start` and `inject_replay_stop` a client
  may send `PointerSamplePayload`s with `replay_synthetic` set; physical
  input is ignored meanwhile. Only position, timestamp and buttons are
  read: kinematics are recomputed by the daemon.

### Gesture recogniser

Freehand strokes have no button to mark their start, so on every new sample
the recogniser looks backwards for a window of recent motion that ends where
it began and passes the SPEC §2.1 gates in order: duration 0.22 to 1.80 s,
height >= 160 px, aspect 1.30 to 3.30, closure within 22 % of the height,
mean speed >= 250 px/s; then a genuine central crossing (y within 0.30 to
0.70 of the box) that splits the stroke into one lobe above and one below;
then the $P point-cloud match against the four stroke-direction templates
(generated at the stroke's own aspect), confidence >= 0.82; then the 1.20 s
cooldown.

Three things here are mine rather than the SPEC's, each to cut false
positives or to make "$P normalised score" concrete:

- Confidence is `1 - d / 0.34`, where `d` is the $P greedy cloud distance per
  unit weight, in units of the larger bounding-box side. On synthetic
  strokes: exact curve 1.00, light hand wobble 0.93 to 0.98, 20 % lobe
  mismatch plus 7° tilt 0.80 to 0.89.
- Each lobe must cover at least 9 % of the bounding box and the smaller at
  least a quarter of the larger; the stroke's path length must be within
  0.75 to 1.30 of the ideal figure's; its turning direction may reverse at
  most three times.
- $P compares unordered point clouds, so the four direction templates score
  alike; which direction was drawn is classified separately (start position
  and first sideways excursion) and reported in the daemon log and status.

Measured false-positive rate: at most one cast in 20 minutes of continuous
random scribbling over bare desktop (`random_wandering_rarely_casts`).

The drag chord is read, not grabbed: `BTN_SIDE` still reaches the
application under the pointer as "Back". Intercepting it would need an
exclusive grab plus a uinput re-emitter for every other event.

### Inhibitor

`reason_flags` bits and what sets them, always judged on the **active** window:

| Bit | Set when |
| :--- | :--- |
| `kwin_fullscreen` | its `fullScreen` is true (plasmashell and our overlay excluded) |
| `gamescope` | its class starts with `gamescope` |
| `steam_app` | its class starts with `steam_app_`, or it is fullscreen / covers its output and its process has a non-zero `SteamAppId` |
| `vulkan_direct` | borderless, covers its whole output without the fullscreen state, and its process environment marks a game (Steam, Wine/Proton, gamemode, MangoHud, Lutris, gamescope) |
| `manual_pause` | `spell-ctl pause` |

KWin does not tell clients whether a surface is on direct scanout, so
`vulkan_direct` is a heuristic for the borderless-fullscreen case, not a
reading of DRM state.

On entry: `InhibitorStatePayload` is broadcast, a running cast is cancelled
(phase `Cancel`), the evdev reader closes its devices and sleeps, the KWin
script stops sending cursor reports, audio fades over 50 ms and the stream
is corked. The main loop then wakes twice a second to re-check. Measured on
the target machine while inhibited: 4 wake-ups in 2 s, no measurable CPU
time over 5 s, zero audio callbacks.

## spell-audio

Bible §5.4 **option B**, with one deviation to flag: the DSP graph is written
directly on `cpal` (ALSA, served by PipeWire through `pipewire-alsa`), not on
`kira` or `fundsp`. Reason: every mapping in the contract needed
per-sample control tied to the cast timeline in output frames, and the
graph is small (one state-variable filter, linear-interpolated resampling,
pan, a read-offset Haas delay). A native PipeWire client would need
`libpipewire-0.3-dev`, which is not installed.

- Stems and RTPC ranges come from `audio_manifest.json`; nothing is
  synthesised. With no stems the engine is inert and says so in status.
- One `cast` call schedules everything inside the mixer, counted in output
  frames: onset (round-robin, ±5 % micro-pitch, ±8 ms release jitter, both
  seeded by the cast seed) and sub on the same frame; accent at 0.18 s;
  bed-to-tail equal-power crossfade 0.85 to 1.05 s; exact silence at 2.00 s.
- Cursor speed drives bed pitch (-2 to +3 st), low-pass cutoff (400 Hz to
  18 kHz, exponential) and the bed/accent balance. During a cast the rift's
  own energy curve stands in for speed when the cursor rests, so the filter
  is fully open through PortalTear and Sustain.
- Cursor X drives pan (±0.75, equal power) and a far-ear Haas delay of up to
  12 ms on onset, accent and bed. The sub bypasses pan, delay and pitch and
  is bit-identical on both channels.
- A jerk spike above 3e6 px/s³ fires the accent, scaled by speed and jerk,
  no more often than every 150 ms, and only while a stroke is being traced
  or a spell is running.
- The stream is started when motion first becomes gesture-eligible, corked
  after 3 silent seconds, and corked 80 ms after the inhibitor engages.

**Latency.** The stream is opened with a 128-frame buffer (2.67 ms
callbacks) and `PIPEWIRE_LATENCY=128/48000` unless that variable is already
set; `systemd/spell-daemon.service` sets the same. On this machine the ALSA
default device is the PulseAudio plug-in served by `pipewire-pulse`, where
the request arrives as the stream's `node.latency`. It is a request only:
the PipeWire graph never runs below the system's `clock.min-quantum`, which
is a per-machine setting the engine does not touch. With a 1024-frame
minimum (21.3 ms) the sound leaves one graph cycle after the mixer renders
it whatever the stream asks for; getting under 25 ms end to end needs a
quantum of 256 frames or less on the sink.

Measured on the target machine at quantum 1024: cast recognised to first
rendered onset frame 5 to 20 ms on a warm stream (a drawn gesture always
warms it first), 36 ms when the stream has to be opened cold (only
`spell-ctl cast` does that). `output_delay_ms` reads 0: the ALSA route does
not report device delay. `tools/replay_gesture.sh` adds the graph quantum
actually in force and the sink's ALSA headroom and reports the sum.

## spell-ctl

```
spell-ctl status [--json] [--spell S]
                              daemon, pointer, inhibitor and audio state
                              (S picks whose mixer is reported under "audio")
spell-ctl pause | resume      manual inhibitor
spell-ctl watch [--pointer]   print IPC traffic
spell-ctl replay [--seed N] [--variant 1..4] [--x PX --y PX] [--height PX]
                 [--aspect R] [--duration S] [--respect-windows] [--json]
spell-ctl replay --spell 01_fire [--seed N] [--json]
spell-ctl replay --spell 02_wind_smoke [--seed N] [--json]
spell-ctl element fire|wind|water  # which element the stance chord channels
spell-ctl sweep [--spell S] [--from X --to X] [--duration S]
spell-ctl cast [--x PX --y PX]
spell-ctl reload-assets
spell-ctl debug-overlay on|off
```

`replay` draws a seeded 1000 Hz vertical 8 centred on the hero output,
follows the cast to `Decay` and prints the cast-relative event times (with
`--json`, also the wall-clock time of the onset for lining up a recording).
The same seed gives the same cast: same bounding box, confidence and origin.

`replay --spell 01_fire` feeds the Pyromancy sequence (`spell-ipc/src/firepath.rs`,
default seed 4301): an S-curve sweep with the fire stance chord held for
0.65 s, then a whip-flick. The daemon lights the trail on the first sample
and detects the burst from the jerk of the whip's reversal; the command
prints the events relative to the ignition and exits 3 if no burst came.

`sweep` is a QA aid: it moves the pointer in a straight horizontal line
across the hero output (X as a fraction of its width, default 0.10 to 0.90
in 3.2 s) with the trace bed held, so stereo pan and the bed's loop wrap
can be recorded. It never casts, and prints the pan RTPC along the way and
the number of loop wraps (`audio.bed_wraps` in status). With `--spell 01_fire`
the bed is the flame roar, held by the fire stance chord instead.

## spell-overlay

A `zwlr_layer_shell_v1` surface (namespace `spell-overlay`, overlay layer,
anchored to all four edges of the hero output, exclusive zone -1, keyboard
interactivity none, empty input region) drawn with Vulkan 1.3.

**Sleep.** The process holds no surface and no swapchain while nothing is
playing: it blocks in `poll()` on the daemon socket. A `TracePreview` or
`CastOnset` event creates the layer surface and swapchain; they are
destroyed again when the spell has ended, the last shard has died and the
fluid grid's mean energy has been below 1e-4 for a frame, and at once when
the inhibitor engages. It also unsubscribes from the 1000 Hz pointer stream
while asleep.

**Frame.** Half-resolution fluid solve (advect + impulses, vorticity
confinement, divergence, 16 warm-started Jacobi iterations, projection)
with window rectangles rasterised into an obstacle mask; 512-slot compute
shard pool advected by the fluid; scene into linear RGBA16F (lit smoke,
6-way motion-vector flipbook, PBR sigil with erosion burn front, lit
shards); three-level bloom of everything above reference white; composite
with a highlight shoulder and blue-noise dither.

**Timeline.** Everything is a function of time since the `CastOnset`
timestamp (`src/choreo.rs`), never of frame count: sigil burns in over
0.00-0.20 s from the central crossing outwards, the rift flipbook runs
0.20-1.20 s on a monotone cubic through frame 0 at 0.20 s, 29 at 0.85 s, 35
at 1.00 s and 63 at 1.20 s (the Hero atlas keeps its luminous core to about
frame 29, so the bright part spans the summon and the smoke-only tail is
spent in the collapse), 180-320 shards (by `intensity`)
are emitted over 0.20-0.50 s, the sigil erodes tips-first over
0.90-1.20 s, and the stage is empty by 2.00 s. Sigil height is the gesture
bounding-box height clamped to 420-760 px. `Cancel` fades everything in
0.15 s.

**Colour.** With `--hdr auto` (default) the swapchain is
`R16G16B16A16_SFLOAT` / `EXTENDED_SRGB_LINEAR` when the compositor offers
it, with 1.0 taken as reference white and highlights rolled off towards
`--peak-nits / --sdr-white-nits`; otherwise 8-bit sRGB with the same
shoulder to 1.0. Alpha is premultiplied throughout.

**Hot reload.** `spell-ctl reload-assets` makes the overlay re-read
`manifest.json` and every KTX2 it names and swap them between frames. A set
that fails to load is rejected and the loaded one stays.

**Telemetry.** `$XDG_RUNTIME_DIR/elemental-spells/overlay_telemetry.json`
is rewritten on every sleep and on the `dump_telemetry` control command:
GPU frame time percentiles from Vulkan timestamp queries, frame intervals,
wake time, and for the last cast its onset timestamp and the latency from
there to the first frame and to the first frame that draws the rift.

**Offscreen.** `spell-overlay --offscreen DIR [--spell NAME] [--size WxH]
[--seed N] [--keys T,...] [--rects X,Y,W,H;...] [--backdrop RRGGBB]
[--raw-video FILE]` renders one cast (or, for `01_fire`, its replay
sequence, with `--rects` standing in for windows) with no compositor at a
fixed 120 Hz step through the same passes, writes the keyframes as PPM (SDR,
over black), optionally every frame as raw RGBA8, and prints GPU timings.
`tools/replay_gesture.sh` uses it for the picture of `capture.mp4`, because
`wf-recorder` cannot record on KWin.

Not implemented: desktop refraction behind the rift. It needs a live copy
of the desktop (PipeWire screencast through the portal, which asks for
consent, plus `libpipewire-0.3-dev`), so the overlay always runs the
"degrade" path the spec allows.

## 01_fire: Pyromancy

Spell id 1 runs beside the summon (spell id 0, unchanged: its offscreen
keyframes are bit-identical to Sprint 0's). The two share the fluid grid and
the particle pool, so one has the stage at a time: a trace preview or cast
of the 8 puts the fire out, and fire events are ignored while a summon plays.

**Activation** (`spell-daemon/src/fire.rs`, pure and unit-tested):

| What | Rule |
| :--- | :--- |
| Trail lights | speed >= 650 px/s for >= 80 ms over bare desktop with no button held, or at once with the fire stance chord `BTN_EXTRA` (anywhere on the hero output). If `--chord` is set to that same button, the summon keeps it. |
| Stays lit | any motion over bare desktop above 60 px/s, or the chord held |
| Goes out | 250 ms without that (also with no samples at all: a timer, not the next sample) |
| Ignition Burst | jerk >= 1.2e7 px/s^3 while channelling, not in the first 150 ms after lighting, 0.90 s cooldown. A steady stroke stays below 1e6; the replay's sweep peaks below a quarter of the threshold. |

Events carry `spell_id = 1`. `param1` tells the two timelines apart: 0 is
the trail (`Sustain` when it lights, `Decay` when it goes out), 1 is the
burst (`CastOnset` and `Impact` together at the whip, `Decay` 0.70 s later).
`Cancel` cuts both. Pointer samples carry `CHANNELING` while the trail burns.
`status` has a `fire` object.

A consequence of the two activation rules: drawing the summon's 8 quickly
over bare desktop lights the trail for the first part of the stroke, until
the recogniser's trace preview puts it out.

**Audio.** The engine holds one mixer per spell (`Engine::new` takes the
list; their outputs are summed into the one stream) and each has a
`Profile`, its cast timeline. The fire's: the bed (`loop_bed`) plays at
-2 dB for as long as the trail is channelled (`Cmd::Channel`), with the same
speed-to-pitch/low-pass and position-to-pan/Haas modulation as the summon;
the burst starts onset, sub and accent on the same frame, hands the bed over
to `tail_decay` between 0.10 and 0.45 s, and is exactly silent 1.30 s after
the burst (2.00 s on the replay timeline).

**Picture** (`spell-overlay/src/pyro.rs` decides, `render.rs` draws):

- *Trail.* `fire_plume` instances laid along the 1000 Hz path (every sample
  the daemon sends is used, not one per frame), about every 40 px, each
  leaning back along the stroke, starting at its own frame of the plume and
  living 0.3 to 0.6 s. Size, temperature, heat and soot injection, spark
  rate and haze all grow with speed up to 2400 px/s. A head flame at the
  cursor is two phase-shifted instances cross-faded, because the plume is
  not a loop. At rest the head sheds a small cool puff every 70 ms.
- *Burst.* `fire_burst`, frames 0 to 63 linear over 1.30 s (about 1.6x the
  native 30 fps) with optical-flow blending, 220 to 360 cinders from the
  shared pool (radial ejection, carried upward by the flow, bouncing off
  window rects), a radial push and heat into the fluid.
- *Blackbody LUT.* `fire_flipbook.frag`: at the baked temperature
  (`bbf_e.A`) the emission is exactly the HDR atlas; a cooler instance moves
  every texel down the ramp by the ratio `lut(T_now) / lut(T_baked)`, and
  heat in the fluid around it holds the temperature up. The fluid's own heat
  field is drawn through the LUT in `fire_smoke.frag` (up to about 2400 K).
  The LUT is sampled at `u = (0.5 + 255 T) / 256`.
- *Highlights.* Radiance reaches 16x reference white with a strong red
  excess; rolling each channel off separately clips amber to flat yellow.
  While the fire is on screen the composite rolls off the largest channel
  (hue kept) and runs to white only towards white-hot. The summon's path is
  untouched.
- *Heat haze.* In the composite: where the fluid carries heat, the scene is
  sampled through `heat_haze_normal` (two scales, scrolling upward, `ny`
  negated). There is no picture of the desktop behind the layer, so it is
  the spell's own layers that shimmer, as the work order allows.
- *Rim light.* `fire_rim.*`: one quad per window rect, a line on the border
  with inverse-square falloff to the flame cursor and the burst core, only
  on edges that face the light, never where a higher window covers the
  border, colour (2.4, 0.95, 0.20), flickering with the flame.

Not verified: how it looks in HDR on the real display (the captures are
SDR), and the speed rule with a real mouse (the replay uses the chord).

## 02_wind_smoke: Aeromancy

Spell id 2. Fire and wind are two **elements** of one channelling mechanism:
the trail rules of `fire.rs` (speed, stance chord `BTN_EXTRA`, 250 ms
linger) light whichever element is selected, so only one of them answers the
hand at a time. The contracts do not say how the user picks; this engine's
choice is a daemon setting: `spell-daemon --element fire|wind` (default
fire), `spell-ctl element NAME` at run time, `"element"` in status. A replay
with `--spell` of the other element switches for its own duration and
switches back when its timelines have played out. The summon (spell 0) is
untouched: its offscreen keyframes are still bit-identical to Sprint 0's.

**Wind Slash** (`spell-daemon/src/wind.rs`, pure and unit-tested). A stroke
is the stretch of motion at or above 1800 px/s (at 2160p; scaled by the hero
height), ending when the speed falls under 60 % of that or no sample arrives
for 12 ms. When it ends, it is a slash if it lasted 80 to 280 ms, was
straight (chord / path >= 0.95), the trail was channelling, and 0.75 s have
passed since the last one. The arc is launched from the stroke's end along
its chord, so the slash is recognised at the end of the stroke, not during
it.

Events carry `spell_id = 2` and the fire's `param1` convention: 0 is the
smoke trail (`Sustain` / `Decay`), 1 is the slash (`CastOnset` and `Impact`
together, `Decay` 0.85 s later; the timeline ends at 1.40 s). A slash's
`param0` is its direction as an angle in radians (screen space, y down).
`Cancel` cuts both. `status` has a `wind` object.

**Replay** (`spell-ipc/src/windpath.rs`): a 560 px curved sweep (at 2160p)
that ends at the top-left corner of the neighbouring window
(`windpath::NEIGHBOUR`: x 56 %, y 48 %, 30 % x 42 % of the output), then a
straight 440 px stroke up and to the left from 0.49 to 0.59 s. The slash
launches at 0.60 s; the chord is released at 0.62 s.

**Audio**: `assets/02_wind_smoke/audio` is a third bank with its own mixer
(`Profile::WIND`): the gale bed loops while channelling at 0.8 gain with
pointer pan and speed RTPCs, the slash plays onset, sub and whoosh together,
its tail crossfades in from 0.10 to 0.85 s and everything of the slash is
silent by 1.40 s. The inhibitor's 50 ms fade applies as for the others.

**Picture** (`spell-overlay/src/aero.rs`, drawn by the fire's renderer path
with `Frame.wind`):

| Layer | From |
| :--- | :--- |
| Smoke ribbon | `flipbooks.smoke_ribbon` puffs laid every 84 px of travel, 6-way lit, drawn by `wind_flipbook.frag`: `flipbook_6way_body.glsl` plus a clip against the window mask, so sprites stop at a window's edge like the fluid does |
| Mist | fluid dye injected along the path with the stream's velocity and a pair of counter-rotating swirls; vorticity confinement 26 (fire: 6), no buoyancy. Windows are solid cells of the solver, so the mist piles up against an edge and curls round a corner |
| Wind Slash | `flipbooks.wind_slash`, rotated to the stroke, its 64 frames mapped over the 1.40 s; it travels 300 to 420 px (2160p) along the stroke; jet impulses for 90 ms and a wake with an eddy pair until 0.75 s push the mist ahead of it |
| Slivers | 180 to 280 `flipbooks.wind_debris` particles thrown in a cone along the stroke (`particles.comp` gained a cone and direction; about a fifth are thrown back), carried by the fluid, bouncing off windows |
| Slipstream | the composite pass refracts along `pbr_sets.wind_shear` (BC5, OpenGL Y-up, green negated), scrolled along the slash direction (`hazeDir`), 11 px at launch easing to nothing by 0.90 s |

Everything fades from 0.70 s (dye half-life shortened in three steps) and
the overlay is asleep by 2.00 s.

**Backdrop windows.** The bridge now reports `keepBelow`, and a window that
is kept below and covers the whole hero output is no longer a collider: it
is a backdrop, and as a collider it left the fluid nowhere to be. (The QA
backdrop of `tools/capture_composite.sh` is such a window; before this, the
nested takes of the earlier spells ran with the whole output solid, so their
fluid layers were absent from those takes.)

**Not verified here**: the look in HDR on the real output (captures are the
SDR path), and gestures from a real mouse (all timing comes from replays).

## 03_water_refraction: Hydromancy

Spell id 3, the third **element** of the channelling mechanism described
under 02_wind_smoke: `spell-daemon --element water`, `spell-ctl element
water`, and a replay with `--spell 03_water_refraction` switches for its own
duration. The summon's offscreen keyframes are still bit-identical to
Sprint 0's and the wind's and fire's to their own (apart from the two Stage 2
fixes at the end of this section).

**Crown Splash** (`spell-daemon/src/water.rs`, pure and unit-tested). A
stroke is the stretch of motion at or above 1800 px/s (at 2160p), ending when
the speed halves or no sample arrives for 12 ms. When it ends it is a splash
if it lasted 50 to 300 ms, was straight (chord / path >= 0.90), the stream
was channelling, 0.80 s have passed since the last one, and it was either a
plunge (pointing down: direction y >= 0.70) or a sharp stop (full speed no
more than 20 ms before the end). The splash goes off where the stroke ended;
if that is within 120 px above or 40 px below a window's top border (2160p)
and inside its width, it is moved onto the border. Like the Wind Slash it is
recognised at the end of the stroke.

Events carry `spell_id = 3` and the `param1` convention of the other
elements: 0 is the stream (`Sustain` / `Decay`), 1 is the splash (`CastOnset`
and `Impact` together, `Decay` 0.90 s later; the timeline ends at 1.40 s).
`status` has a `water` object.

**Replay** (`spell-ipc/src/waterpath.rs`): a 620 px arc (at 2160p) across the
middle of the output from 0.00 to 0.48 s, then 380 px straight down from 0.49
to 0.59 s, stopping 8 px above the top border of the neighbouring window
(`waterpath::NEIGHBOUR`: x 50 %, y 56 %, 32 % x 36 % of the output). The
splash goes off at 0.60 s; the chord is released at 0.62 s.

**Audio**: `assets/03_water_refraction/audio` is a fourth bank with its own
mixer (`Profile::WATER`): the stream bed loops while channelling, the splash
plays onset, sub and whoosh together, its tail crossfades in from 0.05 to
0.85 s and everything of the splash is silent by 1.40 s.

**Picture** (`spell-overlay/src/hydro.rs`; shaders `water_*.vert/frag`,
`water_body.glsl`):

| Layer | From |
| :--- | :--- |
| Stream | `flipbooks.water_stream` puffs laid every 48 px of travel and turned along the stroke |
| Crown | `flipbooks.water_splash`, its 64 frames mapped over the 1.40 s, standing on the border it struck and clipped below it |
| Droplets | 200 to 320 `flipbooks.water_droplets` particles thrown up from the strike, plus a few shed along the stream; gravity 4200 px/s2 (2160p), no fluid drag; on a window's top edge they rebound with restitution 0.35 to 0.45 and a sideways scatter (`particles.comp`) |
| Refraction | the same sprites are drawn a second time into a half-resolution "wet" target as screen-space normal x thickness (the atlases' animated BC5 normals, OpenGL Y-up, green negated). The composite pass shifts what is behind the water by it, up to 68 px (2160p), plus the scrolling `pbr_sets.water_surface.ripple_normal` |
| Glints | `water_caustics.ktx2` under the liquid, and the BC6H emissive atlases for the specular highlights; the body itself is drawn at low opacity with a faint tint |
| Border reflection | `water_rim.frag`: a strip along the struck window's top border, driven by the ripple normal and the caustics map, spreading from the strike and gone by 2.00 s |

**What is behind the water.** A layer-shell client cannot read the desktop
under it. The overlay therefore refracts a *photograph* of the desktop if it
is given one: a binary PPM of exactly the output's size at
`$XDG_RUNTIME_DIR/elemental-spells/backdrop.ppm` (`--backdrop-file PATH`),
read when a stream starts and ignored if older than 10 s. Where the water is,
the bent photograph is drawn under the overlay's own layers; elsewhere the
layer stays transparent. `tools/capture_composite.sh` takes that photograph
with KWin's ScreenShot2 just before the replay. Nothing in this repository
writes the file on a real session, so there the layer stays transparent and
the liquid bends only the spell's own layers (stream, crown, caustics,
reflection). The photograph is a still: a desktop that changes during the
spell is not followed.

**Harness.** `tools/replay_gesture.sh --spell 03_water_refraction` and
`tools/capture_composite.sh --spell 03_water_refraction`; the latter uses
`tools/qa_window.py backdrop grid` (grid and ruler lines on the split
backdrop) and measures the bending on those lines, the droplets along the
window's top border, the reflection on it, and that nothing gets darker on
the light half.

**Stage 2 fixes carried on this branch.** 01_fire: `fire_flipbook.frag` now
cuts a sprite's soot coverage at the window colliders. Its emission is not
cut, but in the nested take the compositor showed nothing of the fireball
over the window (light with no coverage under it is not drawn there), so the
burst ends at the window's edge. The composite report measures the 40 columns just inside the
window through the whole decay. 02_wind_smoke: the slipstream's normal map
now travels *with* the slash (`composite.frag` subtracts the scroll offset;
the fire's haze passes (0, -1) and rises as before).

**Not captured yet**: the live benchmark (`tools/replay_gesture.sh`) for
this spell, and with it `capture.mp4`, the `t_*` keyframes,
`pan_loop_verify.wav` and every live number (GPU p99 on the real output,
audio onset, pan and loop, inhibitor). `qa/03_water_refraction` holds the
nested composite take only. The `capture.mp4` and `t_*` keyframes of 01_fire
and 02_wind_smoke predate the two fixes above.

**Not verified here**: the look in HDR on the real output, gestures from a
real mouse, single droplets rebounding (seen in the takes, not measured), and
the direction of the wind's lensing in a picture (changed by sign, not
measured). The reflection's spread along the border is a timed envelope, not
driven by where droplets land.
