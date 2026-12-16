# Elemental Desktop Spells

Draw a burning trail, throw a crown of water, shear a ribbon of mist, summon
Konsole through an arcane rift or fuse three orbiting elements into one core.

**Assembly is the project standard for VFX.** In a side-by-side review the
project owner preferred Pyre's rolling flame, suspended embers and cooling
smoke over every earlier fire treatment. That visual result set the direction
for all four elemental spells and the Konsole summon. The decision is about
the rendered work. Performance still needs measurement for each effect and CPU.

[Download the Linux AppImage](https://github.com/Magpie231/elemental-desktop-spells/releases/latest) ·
[Watch the five spells](https://github.com/Magpie231/elemental-desktop-spells/releases/download/v0.2.0/Elemental-Showcase.mp4) ·
[Roadmap](docs/ROADMAP.md)

![Three summoned elements before fusion](qa/assembly/confluence.png)

## Try the player

On x86-64 Linux use a CPU supporting x86-64-v3 (AVX2, FMA and F16C), a
modern desktop with glibc 2.39 or newer and standard SDL2 platform libraries.
The AppImage includes SDL2 and the OpenMP and C++ runtimes. Make it executable
and open it from your download directory.

```sh
chmod +x Elemental-Desktop-Spells-x86_64.AppImage
./Elemental-Desktop-Spells-x86_64.AppImage
```

| Key | Cast | What to try |
| --- | --- | --- |
| 1 | Pyre | Sweep a flame trail and release for the ignition burst. |
| 2 | Tide | Throw a water crown with ballistic spray and expanding ripples. |
| 3 | Gale | Turn a curling silver wake into a jade wind slash. |
| 4 | Arcane Rift | Trace a vertical eight and release to preview the opening. |
| 5 | Confluence | Move the pointer as fire, water and wind enter orbit. Right click to fuse them. |

For 1–4 use either thumb button inside the window. Space restarts the selected
cast and Esc exits. The windowed player is a silent SDR preview. It never
launches a terminal or monitors global input. The clips have mixed audio.
For systems without FUSE, pass `--appimage-extract-and-run` first.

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

The overlay runs a 60 Hz simulation at 1280×720 and scales to the selected
output. It chooses a Vulkan FP16 scRGB surface when available. Set
`SPELL_HDR=off` for premultiplied SDR via Wayland shared memory. The assembly
version shades liquid, smoke and sparks internally. It does not sample the
desktop for refraction or simulate collisions with window borders. The
archived Vulkan rift remains available from a full checkout via `--legacy`.

## Build and verify

See [the assembly source guide](blender_pipeline/pyre_asm/README.md),
[engine dependencies](engine/README.md) and [release checks](qa/assembly/README.md).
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
