# Elemental Desktop Spells

Realtime AAA elemental desktop spells conjured via mouse movements and gestures on **KDE Plasma 6 Wayland**, combining film/game-studio offline asset authoring (headless Blender Cycles HIP / Mantaflow / OpenVDB / Geometry Nodes) with a 4K/120Hz HDR Wayland layer-shell overlay, physical 2.5D fluid advection, screen-space refraction/reflections, dynamic window-edge lighting, velocity-mapped PipeWire SFX, and an isolated KWin 6 window-summon compositor effect.

## Target Hardware & Platform

- **OS / Compositor:** Debian (`forky/sid`), KDE Plasma 6.7+ (Wayland), KWin 6, Konsole, PipeWire
- **GPU / CPU:** AMD Radeon RX 7900 XT (20GB VRAM, RDNA3, Vulkan compute + ROCm/HIP Cycles) + AMD Ryzen 7 9800X3D
- **Primary Hero Display:** `DP-1` 43" 4K (`3840x2160` @ 120Hz HDR)
- **Side Monitors:** `DP-2` (`1920x1080` landscape), `HDMI-A-1` (`1080x1920` portrait) — lightweight/no heavy hero compute passes

## Architecture (Path C — Hybrid Overlay + Lean KWin 6 Hook)

1. **`spell-daemon` (`engine/`)** — 1000Hz+ raw pointer ingestion, automatic Fullscreen 3D/Game Inhibitor (0% CPU/GPU overhead when gaming), hybrid discrete-rune (`$P`/Dollar-Q) + continuous-channeling kinematics engine, KWin window-rect streaming, and low-latency PipeWire 4-stem SFX mixer.
2. **`spell-overlay` (`engine/`, `shaders/`)** — Click-through 4K/120Hz HDR `zwlr_layer_shell_v1` Vulkan/WGPU overlay running half-res 2.5D Navier-Stokes fluid compute with KWin window-rect solid colliders, 6-way directional lightmap flipbooks with optical-flow 120Hz blending, GPU compute particles, desktop-framebuffer refraction/reflections, 3-layer analytical HDR bloom, and blue-noise OLED dithering.
3. **`kwin-summon-effect` (`kwin_effect/`)** — Isolated KWin 6 C++ compositor effect triggered over D-Bus (`SummonWindow`) that applies a ~0.8s vertex-displacement + glowing rift-burn + 1-bounce specular-rim shader to newly summoned windows, then releases them to normal compositing.

## Multi-Agent Workflow & Directory Ownership

| Directory | Owner | Responsibility |
| :--- | :--- | :--- |
| `docs/PRODUCTION_BIBLE.md`, `dispatch/STATUS.md`, `spells/*/SPEC.md`, `spells/*/*_PROMPT.md` | **Gemini Neon (Lead)** | Global contracts, IPC/asset schemas, Ban List, sprint dispatch |
| `blender_pipeline/`, `audio_pipeline/`, `assets/`, `qa/`, `spells/*/QA_REPORT.md` | **Astra 6.3 (Tech-Art & QA)** | Headless `bpy` + Cycles HIP/OpenVDB/Mantaflow bakes, KTX2 BC6H/BC7/BC5 packing, 48kHz/24-bit modular WAV stems, automated asset gate & video/audio look-dev QA |
| `engine/`, `shaders/`, `kwin_effect/`, `tools/` | **Fable 5.2 (Engine & Shaders)** | `spell-daemon`, `spell-overlay`, fluid/particle/flipbook/bloom shaders, KWin 6 summon hook, PipeWire SFX runtime, `replay_gesture.sh` QA capture harness |

## Core Documents

- [Production Bible](docs/PRODUCTION_BIBLE.md) — Frozen schemas, color/HDR pipeline, 6-way flipbook channel contract, IPC protocol, Ban List, and Done Means.
- [Sprint Dispatch Status](dispatch/STATUS.md) — Active vertical slice sprint, baton holders, and prompt links.
