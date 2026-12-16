# engine/

## Solar preview

`spell-overlay` hosts [Pyre and Solar](../blender_pipeline/pyre_asm/README.md).
The Rust client owns the click-through Wayland layer. It subscribes to the
pointer while casting or choosing a spell and unmaps the layer at idle.
The C++ renderer borrows the device and graphics/compute queue on the same
thread. The presenter drains that queue before releasing its views. Keep
the device alive until both the presenter and simulation have been dropped.
The archived rift uses `--legacy` and the original `--offscreen` harness.
Use the player’s `--render` for current visuals.

For a source build add GNU Make, g++ with C++20 and OpenMP, binutils,
pkg-config, Python 3, `libshaderc1`, `libvulkan-dev` and `libsdl2-dev` to
the dependencies below. Run Cargo from `engine/` for its shaderc configuration.
`spell-overlay/build.rs` builds the shared static archive. It embeds the
same SPIR-V as `make -C ../blender_pipeline/pyre_asm`. Shader compilation
and the development headers are only needed at build time.

### Desktop settings

These environment variables apply before starting the AppImage with
`--desktop`. For a separate `--overlay` process pass `--hdr` explicitly.

| Setting | Effect |
| --- | --- |
| `SPELL_RENDERER=auto` | Prefer Solar on a compatible discrete Vulkan 1.3 GPU. `solar` requires acceleration. `cpu` selects the original x86-64-v3 renderer. |
| `SPELL_HDR=auto` | Choose between premultiplied scRGB and Vulkan SDR using the output description. `on` prefers scRGB regardless of the reported range. `sdr` requests Vulkan SDR and `off` selects the 720p shared-memory path. |
| `SPELL_HZ=auto` | Request 120 image slots per second for Solar with Vulkan presentation on outputs reporting ≥119 Hz, otherwise 60. Override with `60` or `120` to disable adaptation. The simulation always ticks at 60 Hz. |
| `SPELL_WIDTH` | Shade at the hero output width rounded down to 16 pixels, clamped to 1280 through 3840. A smaller explicit multiple of 16 saves fill cost. |
| `SPELL_GRID=1280` | Coarse simulation width, multiple of 16 between 320 and 1920. All internal canvases are 16∶9. |
| `SPELL_VOLUME=auto` | Select a stable smoke tier on startup. Explicit options are `low`, `medium`, `high`, `ultra` and `off`. |
| `SPELL_SPIRITS=on` | Set `off` to keep the smoke and omit its figures. Volume off also removes the figures. |
| `SPELL_SOLVER=auto` | Prefer GPU projection. `host` uses the assembly grid with GPU shading. `gpu` requires the extra device descriptors when running Solar. |

At matching dimensions the last compute pass writes directly into a
writable scRGB swapchain image. Smaller surfaces and SDR use an FP16
intermediate and blit. The wheel and CPU renderer upload at 1280×720.
Three shared-memory buffers with wp_viewporter cover the final SDR fallback.
The desktop renders a transparent surface and never reads other windows.
On compatible outputs, `--peak-nits` and `--sdr-white-nits` configure
`spell-overlay` in nits. The defaults are 1000 and 203 respectively.

In automatic mode Solar requests the [Wayland output image description](https://wayland.app/protocols/color-management-v1)
when opening the overlay. It prefers SDR if the target maximum is at or below
the higher of the reported reference white and `--sdr-white-nits`. This keeps
detail in the sun when a compositor accepts scRGB on an SDR output.
With extra headroom or incomplete information, it prefers scRGB if supported.
The overlay samples this description again on its next wake. Telemetry records
`output_target_nits` and `output_reference_nits` when available. They describe
the output signal. Physical display brightness is unmeasured.

At 120 Hz in auto mode, [the overlay](spell-overlay/src/assembly/pacing.rs)
temporarily skips the intermediate views when the client repeatedly spends
an entire 8.33 ms slot working or waiting on Vulkan. A full step keeps its
deadline. Recovery takes 45 consecutive frames below 4.17 ms with less than
25 ms of presentation lag when fresh monotonic feedback is available.
The wheel still renders at 60 Hz. This policy leaves player exports alone.

The live telemetry file contains render and output sizes, refresh in
millihertz, requested rate (`target_hz`), current scheduling rate
(`render_hz`, zero while asleep), automatic transitions (`rate_changes`),
actual backend, present mode, direct GPU path, native swapchain writes,
intermediate-frame count and cast state. These are client observations.
Use [the timing tools](../qa/solar/README.md) to
distinguish render completion from compositor feedback.

Live defaults use Side Back for the Konsole eight and Side Forward for
`--element fire|water|wind|confluence`. Bare-desktop gestures are opt-in
with `--freehand`. Hold the middle mouse button on the hero display to open
the spell wheel. The daemon computes selection on release and sends
`spell_wheel` controls to the assembly overlay, including while it sleeps.
The wheel takes over the surface while held. Returning to the center keeps
the current element and any latched orbit. Inhibition and loss of the input
device dismiss the wheel. `spell-ctl element NAME` also changes the element. `spell-ctl cancel` clears Confluence. See the
[release guide](../README.md) for controls and limitations.

## Original runtime reference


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
cargo test                 # 60 tests, no compositor, GPU or sound card needed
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
spell-ctl status [--json]     daemon, pointer, inhibitor and audio state
spell-ctl pause | resume      manual inhibitor
spell-ctl watch [--pointer]   print IPC traffic
spell-ctl replay [--seed N] [--variant 1..4] [--x PX --y PX] [--height PX]
                 [--aspect R] [--duration S] [--respect-windows] [--json]
spell-ctl sweep [--from X --to X] [--duration S]
spell-ctl cast [--x PX --y PX]
spell-ctl reload-assets
spell-ctl debug-overlay on|off
```

`replay` draws a seeded 1000 Hz vertical 8 centred on the hero output,
follows the cast to `Decay` and prints the cast-relative event times (with
`--json`, also the wall-clock time of the onset for lining up a recording).
The same seed gives the same cast: same bounding box, confidence and origin.

`sweep` is a QA aid: it moves the pointer in a straight horizontal line
across the hero output (X as a fraction of its width, default 0.10 to 0.90
in 3.2 s) with the trace bed held, so stereo pan and the bed's loop wrap
can be recorded. It never casts, and prints the pan RTPC along the way and
the number of loop wraps (`audio.bed_wraps` in status).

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

**Offscreen.** `spell-overlay --offscreen DIR [--size WxH] [--seed N]
[--keys T,...] [--raw-video FILE]` renders one cast with no compositor at a
fixed 120 Hz step through the same passes, writes the keyframes as PPM (SDR,
over black), optionally every frame as raw RGBA8, and prints GPU timings.
`tools/replay_gesture.sh` uses it for the picture of `capture.mp4`, because
`wf-recorder` cannot record on KWin.

Not implemented: desktop refraction behind the rift. It needs a live copy
of the desktop (PipeWire screencast through the portal, which asks for
consent, plus `libpipewire-0.3-dev`), so the overlay always runs the
"degrade" path the spec allows.
