# Spell 01 Specification — Pyromancy: Flame Trail & Ignition Burst

> **Owner:** Gemini Neon (Lead)
> **Sprint:** Sprint 1 (`feat/01-fire`)
> **Spell ID:** `1` (`01_fire`)
> **Mode:** Continuous Channeling (Flame Trail) + Discrete Flourish (Ignition Burst)
> **Target Display:** `DP-1` (`3840x2160` @ `120Hz` HDR)

---

## 1. Concept & Visual Direction

Pyromancy proves **continuous 1000Hz cursor channeling** paired with **high-jerk discrete combustion bursts**. Deliberate cursor sweeps ignite a trailing volumetric flame ribbon and buoyant soot plumes reacting live to cursor velocity, curvature, and open KWin window borders, shimmering the desktop behind the flames with convective **heat-haze refraction** and casting flickering **1-bounce warm rim light** onto nearby windows. A crisp high-jerk whip or ignition flourish detonates a physical radial **Ignition Burst** fireball that ejects tumbling incandescent cinders into the 2.5D fluid grid.

### Physical Blackbody Palette (Scene-Referred Linear Rec.709)
- Driven physically by a **1D Planckian Blackbody HDR Thermal LUT** (`800 K` -> `6500 K`, unclipped linear radiance `0.0 – 16.0`):
  - **Cool Soot / Volumetric Smoke Shell (6-Way Lightmap):** Deep carbon-charcoal `(0.035, 0.030, 0.028)` lit internally by the fire's blazing core so dense dark billows catch fiery orange-red under-scatter (`Bottom`/`Front`) and cool ambient rim (`Top`).
  - **Smoldering Coals & Outer Licks (`1100–1800 K`):** Rich crimson-ember `(1.8, 0.18, 0.02)` -> molten orange `(5.5, 1.35, 0.08)`.
  - **Core Combustion Flame (`2400–4200 K`):** Blazing solar amber `(10.5, 4.8, 0.85)` -> incandescent pale gold `(14.0, 9.8, 4.2)`.
  - **Ignition Detonation Flash (`5500–6500 K`):** Brief white-hot linear peak `(16.0, 14.5, 11.5)` driving 3-layer analytical HDR bloom without washing out the surrounding charcoal smoke.
- **Prohibited Look:** Zero procedural GLSL plasma noise, zero yellow-orange flat additive blobs, zero un-lit dark soot halos.

---

## 2. Activation & Kinematic Channeling Contract

1. **Continuous Flame Trail (`Channeling`):**
   - Activates on bare desktop space during deliberate high-velocity/high-curvature cursor flourishes (`speed >= 650 px/s` sustained for `>= 80 ms` or active elemental fire stance / chord `BTN_EXTRA`), emitting continuous `PointerSamplePayload` velocity/accel/curl vectors into the fluid solver and flame sprite ribbon emitter.
   - Trail width, flame temperature, emission rate, and heat-haze intensity scale smoothly with cursor speed; slows down to smoldering embers when cursor decelerates; extinguishes cleanly after `250 ms` idle dwell.
2. **Discrete Ignition Burst (`Impact` / `CastOnset`):**
   - Triggered on a crisp high-jerk directional whip (`jerk >= threshold` while channeling) or quick closed-circle/spark-flick rune (`cooldown 0.90 s`), detonating `fire_burst` at the whip apex `(originX, originY)` and injecting a radial thermal buoyancy + velocity blast into the 2.5D fluid solver.
3. **Zero Click Stealing & Fullscreen 3D Inhibitor:**
   - Identical guarantees to Sprint 0 (`empty wl_region` click-through, `0%` GPU/CPU and `50 ms` audio fade-out when any fullscreen 3D/game app is active).

---

## 3. Master Timeline & Choreographed Behavior (`0.00 s – 2.00 s` Replay Sequence)

For deterministic Stage 2 QA (`tools/replay_gesture.sh --spell 01_fire --seed 4301`), the replay macro executes an S-curve continuous channeling sweep across `DP-1` (`t = 0.00s – 0.65s`, passing right beside an open window edge to prove 1-bounce warm rim light + fluid window collision), terminates in a crisp whip-flick **Ignition Burst** at `t = 0.70s`, and lets smoke, embers, and heat haze dissipate cleanly by `t = 2.00s`:

| Time (`t`) | Phase | Overlay Visuals | Audio (PipeWire DSP) |
| :--- | :--- | :--- | :--- |
| `t = 0.00s – 0.65s` | `Sustain` (Trail) | Continuous volumetric `fire_plume` 6-way optical-flow ribbon spawns along the S-curve; desktop pixels above the flames shimmer via `heat_haze_normal.ktx2` refraction; 1-bounce warm `2400 K` rim glow flickers along nearby KWin `WindowRect` edges; fluid solver advects rising soot around window corners. | `loop_bed.wav` roars continuously with real-time velocity -> pitch (`-2..+3` st), LPF (`400 Hz -> 18 kHz`), and `DP-1` X-position stereo pan (`-0.75..+0.75` + `<= 12 ms` Haas). |
| `t = 0.70s` | `CastOnset` / `Impact` | **Ignition Burst:** Detonates `fire_burst` 64-frame 6-way flipbook (`native_fps = 30`, optical-flow blended to `120Hz`) with `blackbody_lut` thermal color ramp; ejects `220–360` GPU compute `fire_embers` shards into the buoyant fluid plume. | Round-robin `onset_01..04.wav` (`<= 25 ms` sync) + synthesized `sub_weight.wav` furnace thump + jerk-triggered `accent_whoosh.wav`. |
| `t = 0.70s – 1.40s` | `Sustain` -> `Decay` | Fireball transitions from blinding `5500 K` core into rolling charcoal smoke billowing upward and deflecting off window borders; glowing embers spiral upward and cool along the blackbody LUT. | `loop_bed.wav` crossfades smoothly into crackling `tail_decay.wav`. |
| `t = 1.40s – 2.00s` | `Decay` -> Idle | Remaining smoke wisps and heat haze dissipate; fluid solver sleeps at `< 1e-4` energy -> `0.0 ms` idle GPU. | `tail_decay.wav` fades cleanly to `-inf dB` by `t = 2.00s`. |

---

## 4. Blender Asset Targets (Astra 6.3 Deliverables)

All assets compile to KTX2 under `assets/01_fire/` per `docs/PRODUCTION_BIBLE.md` Section 4 (with corrected camera-side `Front` = `bbf_e.B` / rim `Back` = `bbf_e.G` 6-way rig from Sprint 0 Hero!):

| Asset Package | Source Authoring (Headless Blender 5.2+ Cycles HIP) | Runtime KTX2 Files | Preview Tier | Hero Tier |
| :--- | :--- | :--- | :--- | :--- |
| **`fire_plume`** | Mantaflow buoyant turbulent flame & soot simulation (`density`, `flame`, `temperature`, `velocity`) -> OpenVDB -> 6-way Cycles HIP rig + OIDN + Dual-TVL1 optical flow. Peak coverage `65–80%` inside tile gutters. | `fire_plume_rlt_a.ktx2` (`BC7`), `fire_plume_bbf_e.ktx2` (`BC7`, `A` = normalized temperature), `fire_plume_emissive_hdr.ktx2` (`BC6H`, peak `12–15`), `fire_plume_mv.ktx2` (`BC5`) | `8x8` (64f), `256px` tile (`>=4px` gutter), 32 spp | `8x8` (64f), `512px` tile (`>=4px` gutter), 128 spp |
| **`fire_burst`** | Mantaflow explosive radial ignition fireball transitioning from white-hot core (`f=0..18`) into turbulent billowing charcoal smoke (`f=19..52`) and clean dissipation (`f=53..63`). Peak coverage `70–85%` inside gutters. | `fire_burst_rlt_a.ktx2` (`BC7`), `fire_burst_bbf_e.ktx2` (`BC7`), `fire_burst_emissive_hdr.ktx2` (`BC6H`, peak `14–16`), `fire_burst_mv.ktx2` (`BC5`) | `8x8` (64f), `256px` tile (`>=4px` gutter), 32 spp | `8x8` (64f), `512px` tile (`>=4px` gutter), 128 spp |
| **`fire_embers`** | Tumbling 3D charred cinder/ash flakes with incandescent fractured edges rendered in Cycles + 6-way + HDR emissive + motion vectors. | `fire_embers_rlt_a.ktx2` (`BC7`), `fire_embers_bbf_e.ktx2` (`BC7`), `fire_embers_emissive_hdr.ktx2` (`BC6H`, peak `10–12`), `fire_embers_mv.ktx2` (`BC5`) | `4x4` (16f), `128px` tile (`>=4px` gutter), 32 spp | `4x4` (16f), `256px` tile (`>=4px` gutter), 128 spp |
| **`blackbody_lut`** | Physically accurate Planckian blackbody HDR thermal curve (`800 K` -> `6500 K`, linear Rec.709 radiance `0.0 -> 16.0`) generated deterministically. | `blackbody_lut.ktx2` (`256x4` `BC6H_UFLOAT_BLOCK` linear HDR, clamped UV) | `256x4` | `256x4` |
| **`heat_haze_normal`** | Headless Blender torus-mapped tileable convective rising heat-plume normal field (**OpenGL Y-up**, zero seams in X/Y) for screen-space refraction. | `heat_haze_normal.ktx2` (`BC5_UNORM_BLOCK`, OpenGL Y-up) | `512x512` | `1024x1024` |

---

## 5. Audio Frequency & Stem Budget (Astra 6.3 & Fable 5.2 Deliverables)

Directory: `assets/01_fire/audio/` (`48000 Hz / 24-bit` PCM WAV, EBU R128 `-14.0 ± 1.0 LUFS`, `<= -1.0 dBTP`, indexed in `audio_manifest.json`). Onset sync target: **`<= 25 ms`**.

| Band | Frequency Allocation | Owned Stem(s) | Channels | Source / Synthesis Role | Mastering & Engine DSP Rules |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Sub-Bass Weight** | `20 Hz – 80 Hz` | `sub_weight.wav` (~0.90s) | Mono (`corr >= +0.95`) | **Pure deterministic synthesis** (concussive combustion pressure drop `72 Hz -> 34 Hz` + warm soft-clipped harmonic chest punch) — **AI sub-bass banned** | Clean rolloff above `90 Hz`; triggers phase-locked with `onset_01..04.wav` on Ignition Burst (`<= 25 ms`) |
| **Flame Roar Body** | `100 Hz – 4 kHz` | `loop_bed.wav` (~2.40s), `tail_decay.wav` (~1.40s) | Stereo | **Stable Audio 3.0** / approved local **MMAudio** fallback + picture-locked foley from `fire_burst` Blender preview MP4 | Steep `100 Hz` `24 dB/oct` HPF; `loop_bed.wav` MUST maintain continuous stationary `100–700 Hz` body (`<= 2.5 dB` RMS variation across 100ms windows including the `250 ms` equal-power zero-cross wrap) |
| **Ignition Crack & Ember Air** | `100 Hz – 20 kHz` (peak `4 kHz+`) | `onset_01..04.wav` (~0.45s), `accent_whoosh.wav` (~0.35s) | Mono (positional) | **ElevenLabs SFX v2** / approved local **MMAudio** / **Stable Audio** dry combustion snaps, ember pops, and flame whip flares | Steep `100 Hz` `24 dB/oct` HPF; `<= 5 ms` attack on `onset_*`; round-robin + `±5%` micro-pitch + `±8 ms` jitter; live `DP-1` X-panning (`-0.75..+0.75`) + Haas (`<= 12 ms`) |
