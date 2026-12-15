# Spell 03 Specification — Hydromancy: Splash, Ripples & Reflections

> **Owner:** Gemini Neon (Lead)
> **Sprint:** Sprint 3 (`feat/03-water-refraction`)
> **Spell ID:** `3` (`03_water_refraction`)
> **Mode:** Continuous Channeling (Fluid Water Stream & Refraction Wake) + Impact (Crown Splash & Window-Top Ripples)
> **Target Display:** `DP-1` (`3840x2160` @ `120Hz` HDR)

---

## 1. Concept & Visual Direction

Hydromancy proves **physically convincing optical liquid refraction, Fresnel specular highlights, and dynamic reflections along KWin window borders**. Sweeping the cursor trails a glistening, refracting **liquid stream** that bends desktop wallpaper and text underneath via baked OpenGL Y-up normal maps and casts bright caustic glints. A crisp downward strike or rapid stop detonates an explosive **FLIP/Mantaflow Water Crown Splash**, spraying glistening 3D droplets that arc under gravity, bounce off open KWin window top edges, and leave shimmering **specular ripple reflections** along window borders.

### Optical Water & Caustics Palette (Scene-Referred Linear Rec.709)
- **Clear Transmissive Liquid Body:** Very low absorption tint (`deep glacial aqua (0.04, 0.22, 0.30)` in thick crests, crystal-clear `(0.75, 0.92, 0.98)` in thin spray foam) so desktop pixels refract authentically through the water rather than looking like opaque blue paint!
- **Fresnel Specular & Caustic Glints (HDR Emissive):** Crisp, pinpoint diamond-white / ice-aqua specular highlights `(3.5, 6.8, 9.0)` linear (`BC6H` peak `6.0–9.5`) confined tightly to liquid crest rims and droplet edges so the 43" 4K HDR OLED sparkles like real sunlit water without hazy bloom washout.
- **Prohibited Look:** Zero opaque cartoon cyan blobs, zero procedural sin-wave ripples, zero dark matte borders around mist/spray on `#D8D8D8` light desktops.

---

## 2. Activation & Interaction Contract

1. **Continuous Water Stream (`Sustain`):**
   - Deliberate flowing cursor sweeps emit overlapping `water_stream` 6-way + normal-mapped sprites, scrolling `water_ripple_normal.ktx2` refraction over the live desktop/composite background and animating `water_caustics.ktx2` shimmer.
2. **Impact Crown Splash (`CastOnset` / `Impact`):**
   - Triggered on a crisp downward plunge/flick or sharp deceleration stop (`cooldown 0.80 s`), erupting `water_splash` at `(originX, originY)` (or directly atop the top border of a neighboring KWin window!), launching `200–320` gravity-affected `water_droplets` that bounce off KWin `WindowRect` top edges and trigger shimmering specular ripple reflections along the struck window's top border!
3. **Zero Click Stealing & Fullscreen 3D Inhibitor:**
   - Identical guarantees to Sprints 0–2 (`empty wl_region` click-through, `0%` GPU/CPU and `50 ms` audio fade-out when inhibited).

---

## 3. Master Timeline (`0.00 s – 2.00 s` Deterministic Replay Sequence)

For Stage 2 QA (`tools/replay_gesture.sh --spell 03_water_refraction --seed 4501`):
- **`t = 0.00s – 0.55s` (`Sustain`):** Flowing arc sweep across `DP-1` over split light/dark backdrop + textured desktop content, showcasing real-time normal-mapped screen-space refraction and shimmering water stream spray.
- **`t = 0.60s` (`CastOnset` / `Impact`):** Sharp impact right above/beside an open neighboring KWin window top border detonates `water_splash` (64-frame flipbook mapped smoothly across `t = 0.60s -> 2.00s`), sprays `200–320` bouncing `water_droplets` along the window's top edge, triggers specular ripple reflections along that window's top border, and fires round-robin `onset_01..04.wav` (`<= 25 ms`) + synthesized `sub_weight.wav` hydrostatic thump + `accent_whoosh.wav`.
- **`t = 0.60s – 1.50s` (`Sustain` -> `Decay`):** Crown splash collapses into mist & bouncing droplets; window-top ripple reflections shimmer and decay smoothly.
- **`t = 1.50s – 2.00s` (`Decay` -> Idle):** Refraction dampens cleanly to `0.0`, droplets settle/evaporate, GPU returns to `0.0 ms` idle, and `tail_decay.wav` droplet trickles fade cleanly to silence by `t = 2.00s`.

---

## 4. Blender Asset Targets (Astra 6.3 Deliverables)

All assets compile to KTX2 under `assets/03_water_refraction/` per `docs/PRODUCTION_BIBLE.md` Section 4 (corrected `Front` = `bbf_e.B` / `Back` = `bbf_e.G` 6-way rig, OpenGL Y-up normals, single-component droplets, light-backdrop `#D8D8D8` matte-halo verified):

| Asset Package | Source Authoring (Headless Blender 5.2+ Cycles HIP) | Runtime KTX2 Files | Preview Tier | Hero Tier |
| :--- | :--- | :--- | :--- | :--- |
| **`water_splash`** | Headless Blender **Mantaflow Liquid (FLIP)** crown splash & spray mesh + fine foam particles -> 6-way Cycles HIP shading + **animated tangent-space normal flipbook** (`*_normal.ktx2`, OpenGL Y-up) + Fresnel specular HDR glints (`BC6H`, peak `6.5–9.5`) + Dual-TVL1 optical flow. Peak coverage `65–82%`, zero inner-border clip, clean fade by frame 64. Also outputs `qa/03_water_refraction/water_splash_preview.mp4` for picture Foley. | `water_splash_rlt_a.ktx2` (`BC7`), `water_splash_bbf_e.ktx2` (`BC7`), `water_splash_emissive_hdr.ktx2` (`BC6H`), `water_splash_normal.ktx2` (`BC5`), `water_splash_mv.ktx2` (`BC5`) | `8x8` (64f), `256px` tile (`>=4px` gutter), 32 spp | `8x8` (64f), `512px` tile (`>=4px` gutter), 128 spp |
| **`water_stream`** | Headless Blender Mantaflow Liquid / Geometry Nodes swirling aqua fluid ribbon & mist wake -> 6-way + animated tangent-space normal flipbook + Fresnel HDR specular glints (`5.0–8.0`) + optical flow. Peak coverage `65–82%`, clean fade by frame 64. | `water_stream_rlt_a.ktx2` (`BC7`), `water_stream_bbf_e.ktx2` (`BC7`), `water_stream_emissive_hdr.ktx2` (`BC6H`), `water_stream_normal.ktx2` (`BC5`), `water_stream_mv.ktx2` (`BC5`) | `8x8` (64f), `256px` tile (`>=4px` gutter), 32 spp | `8x8` (64f), `512px` tile (`>=4px` gutter), 128 spp |
| **`water_droplets`** | Single glistening 3D sculpted/subdivided tumbling liquid droplet/teardrop per tile (one connected component at alpha > 0.5, clean organic silhouette, zero detached crumbs) with 6-way + Fresnel HDR glint (`6.0–9.0`) + OpenGL Y-up normal flipbook + motion vectors. | `water_droplets_rlt_a.ktx2` (`BC7`), `water_droplets_bbf_e.ktx2` (`BC7`), `water_droplets_emissive_hdr.ktx2` (`BC6H`), `water_droplets_normal.ktx2` (`BC5`), `water_droplets_mv.ktx2` (`BC5`) | `4x4` (16f), `128px` tile (`>=4px` gutter), 32 spp | `4x4` (16f), `256px` tile (`>=4px` gutter), 128 spp |
| **`water_surface`** | Torus-mapped seamless tileable **concentric/interference water ripple normal map** (`BC5`, OpenGL Y-up) + physically traced/sculpted seamless **optical caustics & thickness map** (`BC7`, `R`=Caustic Intensity, `G`=Ripple Height, `B`=Foam Micro-Mask, `A`=Transmission Thickness). | `water_ripple_normal.ktx2` (`BC5`), `water_caustics.ktx2` (`BC7`) | `512x512` | `1024x1024` |

---

## 5. Audio Frequency & Stem Budget (`assets/03_water_refraction/audio/`)

Format: `48000 Hz / 24-bit` PCM WAV, EBU R128 `-14.0 ± 1.0 LUFS`, `<= -1.0 dBTP`, indexed in `audio_manifest.json`. Onset sync target: **`<= 25 ms`**.

| Band | Frequency Allocation | Owned Stem(s) | Channels | Source / Synthesis Role | Mastering & Engine DSP Rules |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Sub-Bass Weight** | `20 Hz – 80 Hz` | `sub_weight.wav` (~0.80s) | Mono (`corr >= +0.95`) | **Pure deterministic synthesis** (hydrostatic plunge pressure boom `68 Hz -> 32 Hz` + resonant water-cavity sub drop) — **AI sub-bass banned** | Clean rolloff above `90 Hz`; triggers phase-locked with `onset_01..04.wav` on Splash Impact (`<= 25 ms`) |
| **Stream & Cascade Body** | `100 Hz – 4 kHz` | `loop_bed.wav` (~2.40s), `tail_decay.wav` (~1.35s) | Stereo | **Stable Audio 3.0** / approved local **MMAudio** fallback + picture-locked Foley from `water_splash_preview.mp4` | Steep `100 Hz` `24 dB/oct` HPF; `loop_bed.wav` MUST maintain continuous stationary `100–700 Hz` flowing water body (`<= 2.5 dB` RMS variation across `100 ms` windows including the `250 ms` zero-cross splice) |
| **Splash Slap & Droplet Sparkle** | `100 Hz – 20 kHz` (peak `4 kHz+`) | `onset_01..04.wav` (~0.42s), `accent_whoosh.wav` (~0.35s) | Mono (positional) | **ElevenLabs SFX v2** / approved local **MMAudio** / **Stable Audio** crisp liquid slap/crown burst & whipping water-sheet swoosh | Steep `100 Hz` `24 dB/oct` HPF; `<= 5 ms` attack on `onset_*`; round-robin + `±5%` micro-pitch + `±8 ms` jitter; live `DP-1` X-panning (`-0.75..+0.75`) + Haas (`<= 12 ms`) |
