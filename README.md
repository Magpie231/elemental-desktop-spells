# Elemental Desktop Spells

Draw a burning trail, throw a crown of water, shear a ribbon of mist, summon
Konsole through an arcane rift or fuse three orbiting elements into one core.

**Solar preview** builds on Pyre's hand-written assembly. A discrete Vulkan
1.3 GPU now simulates the flow, lights the smoke and shades particles at
the output resolution. The original x86-64 renderer is still available.
See [measurements and review frames](qa/solar/README.md) for the RX 7900 XT
and Ryzen 7 9800X3D. The release links below cover earlier builds.

[Download the Linux AppImage](https://github.com/Magpie231/elemental-desktop-spells/releases/latest) ·
[Watch the five spells](https://github.com/Magpie231/elemental-desktop-spells/releases/download/v0.2.0/Elemental-Showcase.mp4) ·
[Roadmap](docs/ROADMAP.md)

![A skull forms in the smoke as the sun lifts over the water](qa/solar/dawn.png)

## Try the player

On x86-64 Linux use a CPU supporting x86-64-v3 (AVX2, FMA and F16C), a
modern desktop with glibc 2.39 or newer and standard SDL2 platform libraries.
The AppImage includes SDL2 and the OpenMP and C++ runtimes. Make it executable
and open it from your download directory.

```sh
chmod +x Elemental-Desktop-Spells-x86_64.AppImage
./Elemental-Desktop-Spells-x86_64.AppImage
```

For a build from this branch, try the extended Fire study over a reflective
shore. Use `--scrgb` for an FP16 HDR window on a compatible compositor.
The default player and video export use SDR. Both modes contain bright flashes.

```sh
./Elemental-Desktop-Spells-x86_64.AppImage --fullscreen --ceremony --stage
./Elemental-Desktop-Spells-x86_64.AppImage --fullscreen --ceremony --stage --scrgb
```

| Key | Cast | What to try |
| --- | --- | --- |
| 1 | Pyre | Hold near the lower centre for three seconds. Watch the sky darken and the skull form, then release the shock front. |
| 2 | Tide | Throw a glassy crown. Watch the droplets strike the pool and a second jet rise from the centre. |
| 3 | Gale | Cut a jade blade through the mist. Three figures ride the counter-rotating wake. |
| 4 | Arcane Rift | Trace a vertical eight. Follow the ink into a rotating ring around a gravitational lens. |
| 5 | Confluence | Move the pointer as fire, water and wind enter orbit. Right click to fuse them. |

For 1–4 use either thumb button inside the window. Space restarts the selected
cast, F11 toggles fullscreen and Esc exits. The player is silent. It never
launches a terminal or monitors global input. The clips have mixed audio.
For systems without FUSE, pass `--appimage-extract-and-run` first.

The smoke figures are on by default. Use `--spirits off` in the player or
`SPELL_SPIRITS=off` on the desktop. `--volume ultra` increases smoke detail
for close inspection. `--renderer cpu` selects the original assembly effects.
The extended take, water reflections and mountains are optional player
features. Desktop casts always use the transparent layer.

## Cast on the desktop

The live overlay targets KDE Plasma 6 Wayland, KWin scripting and layer shell,
with readable mouse events and ALSA/PipeWire for sound. Install Konsole for
the summon. The original binary KWin window-deformation plugin is optional
and stays external because it depends on the installed KWin ABI.

```sh
./Elemental-Desktop-Spells-x86_64.AppImage --desktop --element confluence
```

### Switch spells with the mouse

**Hold the mouse-wheel button** on the main display to open the radial
menu. Move toward **Fire ↑**, **Water →**, **Wind ↓** or **Confluence ←**
and release to select. A diamond marks the current spell. Release over the
center to cancel. Near a screen edge the wheel shifts inward to stay visible.

![Spell wheel with Confluence active and Water highlighted](qa/assembly/spell-wheel.png)

Selection never casts. Switching to another element clears an existing
orbit. The overlay stays click-through, so apps beneath the wheel may
still paste, open a link or perform their usual middle-click action.

### Cast the selected spell

* Tap **Side Forward** to start Confluence. Release it and move the pointer.
  Fire enters first, then water, then wind. **Right click** to collapse
  the orbit. The effect remains click-through, so the underlying application
  can also open its context menu. A second forward press after fusion starts
  a fresh orbit.
* For fire, water and wind, hold **Side Forward**, move and release.
  A fast directional stroke also triggers the wind slash.
* Hold **Side Back** and draw a vertical eight to summon a real Konsole
  window. Pass `--no-spawn` to preview the effect alone.
* The default display is DP-1. Set `--hero NAME` to change it.
  Stop with Ctrl+C. Avoid running a second copy of the daemon.

You can also switch spells, cancel an orbit or check status from another terminal.

```sh
./Elemental-Desktop-Spells-x86_64.AppImage --ctl element water
./Elemental-Desktop-Spells-x86_64.AppImage --ctl element wind
./Elemental-Desktop-Spells-x86_64.AppImage --ctl element fire
./Elemental-Desktop-Spells-x86_64.AppImage --ctl element confluence
./Elemental-Desktop-Spells-x86_64.AppImage --ctl cancel
./Elemental-Desktop-Spells-x86_64.AppImage --ctl status --json
```

The simulation advances at 60 Hz. Solar shades at up to 3840×2160. On
outputs reporting at least 119 Hz it renders an extra image between ticks.
The live overlay suspends those extra images during sustained stalls.
`SPELL_HZ=60` or `SPELL_HZ=120` fixes the requested rate. The Vulkan
overlay checks the output's reported luminance range when it wakes.
It prefers SDR on displays with no room above white and scRGB elsewhere.
`SPELL_HDR=on` requests scRGB, `SPELL_HDR=sdr` requests Vulkan SDR and
`SPELL_HDR=off` selects 1280×720 shared memory.
See [runtime settings](engine/README.md) for details.
The effects refract their own light and internal layers. The overlay never
captures application pixels or models window collisions. The archived
Vulkan rift remains available from a full checkout via `--legacy`.

## Build and verify

See [the assembly source guide](blender_pipeline/pyre_asm/README.md),
[engine dependencies](engine/README.md) and [Solar checks](qa/solar/README.md).
From a checkout with the audio files materialized by Git LFS, run
`packaging/build.sh` on Debian x86-64. The AppImage and its SHA-256 file
appear under `build/`.

## Project directories

| Directory | Owner | Responsibility |
| :--- | :--- | :--- |
| `docs/PRODUCTION_BIBLE.md`, `dispatch/STATUS.md`, `spells/*/SPEC.md`, `spells/*/*_PROMPT.md` | **Gemini Neon (Lead)** | Global contracts, IPC/asset schemas, Ban List, sprint dispatch |
| `blender_pipeline/`, `audio_pipeline/`, `assets/`, `qa/`, `spells/*/QA_REPORT.md` | **Astra 6.3 (Tech-Art & QA)** | Assembly VFX, release QA and headless `bpy` + Cycles HIP/OpenVDB/Mantaflow bakes, KTX2 BC6H/BC7/BC5 packing, 48kHz/24-bit modular WAV stems, automated asset gate & video/audio look-dev QA |
| `engine/`, `shaders/`, `kwin_effect/`, `tools/` | **Fable 5.2 (Engine & Shaders)** | `spell-daemon`, `spell-overlay`, fluid/particle/flipbook/bloom shaders, KWin 6 summon hook, PipeWire SFX runtime, `replay_gesture.sh` QA capture harness |

## Core Documents

- [Production Bible](docs/PRODUCTION_BIBLE.md) — Frozen schemas, color/HDR pipeline, 6-way flipbook channel contract, IPC protocol, Ban List, and Done Means.
- [Sprint Dispatch Status](dispatch/STATUS.md) — Active vertical slice sprint, baton holders, and prompt links.
