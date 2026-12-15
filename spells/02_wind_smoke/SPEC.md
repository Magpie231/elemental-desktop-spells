# Spell 02 Specification — Aeromancy: Physical Smoke & Wind Slash

> **Owner:** Gemini Neon (Lead)
> **Sprint:** Sprint 2 (`feat/02-wind-smoke`)
> **Spell ID:** `2` (`02_wind_smoke`)
> **Mode:** Continuous Fluid Channeling (Physical Smoke Ribbons) + High-Velocity Slash (Wind Slash)
> **Target Display:** `DP-1` (`3840x2160` @ `120Hz` HDR)

---

## 1. Concept & Visual Direction

Aeromancy showcases **high-vorticity 2.5D physical fluid dynamics interacting directly with open KWin windows**. Sweeping the cursor carves curling, silky **volumetric smoke & mist ribbons** that billow with crisp Kelvin-Helmholtz vortices and physically shear, wrap, and deflect around neighboring desktop window edges. A sharp high-velocity straight or curved slash cleaves the air with a glowing **Mach condensation Wind Slash arc**, subtle air-lensing refraction, and fluttering aerodynamic dust/leaf motes riding the slipstream.

### Atmospheric Palette (Scene-Referred Linear Rec.709)
- **Volumetric Smoke & Mist Ribbons (6-Way Lightmap):** High-albedo cool alabaster-silver mist `(0.76, 0.81, 0.86)` with subtle slate-teal shadows in dense folds `(0.14, 0.19, 0.23)`, dramatically sculpted by the 6-way directional lightmap so desktop ambient light + cool slash rim light reveal crisp rolling smoke tendrils on BOTH light (`#D8D8D8`) and dark (`#181818`) wallpapers without dark matte fringes!
- **Wind Slash Condensation Arc (HDR Emissive):** Razor-thin pearlescent pale-jade / silver-cyan ionization edge `(1.4, 4.8, 5.6)` peaking `5.5–8.5` linear (intentionally subtler, airier HDR bloom than Pyromancy's `16.0` solar core—reads as pressurized mist and sheared air, not neon laser!).
- **Prohibited Look:** Zero procedural Perlin smoke blobs, zero flat additive white lines, zero dark halo fringes on bright desktop surfaces.

---

## 2. Activation & Fluid Collision Contract

1. **Continuous Smoke Channeling (`Sustain`):**
   - Deliberate curved cursor sweeps inject high-vorticity curl-noise velocity + volumetric `smoke_ribbon` emitters along the pointer path, coupling directly into the half-res `1920x1080` 2.5D Navier-Stokes fluid solver with live KWin `WindowRect` solid colliders (`no-slip / slip boundary deflection` around window edges).
2. **High-Velocity Wind Slash (`CastOnset` / `Impact`):**
   - Triggered on a crisp, linear or shallow-arc high-speed slash (`speed >= 1800 px/s`, low curvature, duration `80–280 ms`, cooldown `0.75 s`), launching a directional `wind_slash` 6-way optical-flow arc + slipstream `wind_shear_normal.ktx2` air-lensing wake + `180–280` `wind_debris` compute particles that swirl around open KWin windows.
3. **Zero Click Stealing & Fullscreen 3D Inhibitor:**
   - Identical guarantees to Sprints 0 & 1 (`empty wl_region` click-through, `0%` GPU/CPU and `50 ms` audio fade-out when inhibited).

---

## 3. Master Timeline (`0.00 s – 2.00 s` Deterministic Replay Sequence)

For Stage 2 QA (`tools/replay_gesture.sh --spell 02_wind_smoke --seed 4401`):
- **`t = 0.00s – 0.55s` (`Sustain`):** Continuous figure-S / sweeping slipstream across `DP-1` grazing the edge of an open neighboring KWin window so volumetric `smoke_ribbon` plumes visibly wrap around the window corner and curl into Karman-style vortices.
- **`t = 0.60s` (`CastOnset` / `Impact`):** Crisp diagonal **Wind Slash** launches `wind_slash` 64-frame arc + `wind_shear_normal` air distortion + `wind_debris` swirling motes; triggers round-robin `onset_01..04.wav` (`<= 25 ms` sync) + synthesized `sub_weight.wav` pressure thump + `accent_whoosh.wav`.
- **`t = 0.60s – 1.45s` (`Sustain` -> `Decay`):** Condensation arc dissolves into trailing curling smoke eddies deflecting off window borders while `loop_bed.wav` sweeps pitch & LPF smoothly with cursor velocity and X-position pan.
- **`t = 1.45s – 2.00s` (`Decay` -> Idle):** Vortices dampen smoothly to `< 1e-4` kinetic energy -> `0.0 ms` idle GPU; `tail_decay.wav` whispers to silence by `t = 2.00s`.

---

## 4. Blender Asset Targets (Astra 6.3 Deliverables)

All assets compile to KTX2 under `assets/02_wind_smoke/` per `docs/PRODUCTION_BIBLE.md` Section 4 (using corrected `Front` = `bbf_e.B` / `Back` = `bbf_e.G` 6-way rig and single-component clean debris silhouettes):

| Asset Package | Source Authoring (Headless Blender 5.2+ Cycles HIP) | Runtime KTX2 Files | Preview Tier | Hero Tier |
| :--- | :--- | :--- | :--- | :--- |
| **`smoke_ribbon`** | High-vorticity Mantaflow curling vapor/smoke shear simulation (`density`, `velocity` -> OpenVDB) with wispy Kelvin-Helmholtz curls, peak coverage `68–82%`, clean fade by frame 64. | `smoke_ribbon_rlt_a.ktx2` (`BC7`), `smoke_ribbon_bbf_e.ktx2` (`BC7`), `smoke_ribbon_emissive_hdr.ktx2` (`BC6H`, subtle cool rim `2.5–4.5`), `smoke_ribbon_mv.ktx2` (`BC5`) | `8x8` (64f), `256px` tile (`>=4px` gutter), 32 spp | `8x8` (64f), `512px` tile (`>=4px` gutter), 128 spp |
| **`wind_slash`** | Sweeping curved aerodynamic Mach-condensation crescent + trailing vortex wake simulated via Mantaflow/Geometry Nodes hybrid -> 6-way Cycles HIP + subtle pearlescent HDR edge (`5.5–8.5` linear) + optical flow. Peak coverage `65–82%`, clean fade to clear by frame 64. Also outputs `qa/02_wind_smoke/wind_slash_preview.mp4` for picture Foley. | `wind_slash_rlt_a.ktx2` (`BC7`), `wind_slash_bbf_e.ktx2` (`BC7`), `wind_slash_emissive_hdr.ktx2` (`BC6H`), `wind_slash_mv.ktx2` (`BC5`) | `8x8` (64f), `256px` tile (`>=4px` gutter), 32 spp | `8x8` (64f), `512px` tile (`>=4px` gutter), 128 spp |
| **`wind_debris`** | Single tumbling aerodynamic silver-green leaf / windswept translucent vapor sliver per tile (one connected component, high aspect ratio, clean silhouette, zero detached crumbs) rendered in Cycles + 6-way + subtle HDR sheen (`2.0–4.0`) + motion vectors. | `wind_debris_rlt_a.ktx2` (`BC7`), `wind_debris_bbf_e.ktx2` (`BC7`), `wind_debris_emissive_hdr.ktx2` (`BC6H`), `wind_debris_mv.ktx2` (`BC5`) | `4x4` (16f), `128px` tile (`>=4px` gutter), 32 spp | `4x4` (16f), `256px` tile (`>=4px` gutter), 128 spp |
| **`wind_shear_normal`** | Headless Blender torus-mapped tileable anisotropic slipstream air-distortion tangent-space normal map (**OpenGL Y-up**, zero wrap seams in X/Y) for aerodynamic lensing along wind slashes. | `wind_shear_normal.ktx2` (`BC5_UNORM_BLOCK`, OpenGL Y-up) | `512x512` | `1024x1024` |

---

## 5. Audio Frequency & Stem Budget (`assets/02_wind_smoke/audio/`)

Format: `48000 Hz / 24-bit` PCM WAV, EBU R128 `-14.0 ± 1.0 LUFS`, `<= -1.0 dBTP`, indexed in `audio_manifest.json`. Onset sync target: **`<= 25 ms`**.

| Band | Frequency Allocation | Owned Stem(s) | Channels | Source / Synthesis Role | Mastering & Engine DSP Rules |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Sub-Bass Weight** | `20 Hz – 80 Hz` | `sub_weight.wav` (~0.75s) | Mono (`corr >= +0.95`) | **Pure deterministic synthesis** (atmospheric pressure-wave drop `64 Hz -> 30 Hz` + smooth sub-gale chest swell) — **AI sub-bass banned** | Clean rolloff above `90 Hz`; triggers phase-locked with `onset_01..04.wav` on Wind Slash (`<= 25 ms`) |
| **Gale & Vortex Body** | `100 Hz – 4 kHz` | `loop_bed.wav` (~2.40s), `tail_decay.wav` (~1.30s) | Stereo | **Stable Audio 3.0** / approved local **MMAudio** fallback + picture-locked Foley from `wind_slash_preview.mp4` | Steep `100 Hz` `24 dB/oct` HPF; `loop_bed.wav` MUST maintain continuous stationary `100–700 Hz` airflow body (`<= 2.5 dB` RMS variation across `100 ms` windows including the `250 ms` zero-cross splice) |
| **Air-Cleave & Slipstream Air** | `100 Hz – 20 kHz` (peak `4 kHz+`) | `onset_01..04.wav` (~0.40s), `accent_whoosh.wav` (~0.35s) | Mono (positional) | **ElevenLabs SFX v2** / approved local **MMAudio** / **Stable Audio** razor-sharp air-whip cleave & high-speed Doppler swoosh | Steep `100 Hz` `24 dB/oct` HPF; `<= 5 ms` attack on `onset_*`; round-robin + `±5%` micro-pitch + `±8 ms` jitter; live `DP-1` X-panning (`-0.75..+0.75`) + Haas (`<= 12 ms`) |
