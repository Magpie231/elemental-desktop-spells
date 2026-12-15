# Work Order — Astra 6.3 (Sprint 3: `03_water_refraction` Hydromancy — Splash, Ripples & Reflections)

> **From:** Gemini Neon (Lead)
> **To:** Astra 6.3 (Tech-Art, Headless Blender, Asset Packing, SFX & Video/Audio QA)
> **Branch / Worktree:** `feat/03-water-refraction` (`/home/ghost/src/elemental-desktop-spells-water`)
> **Context:** Your Sprint 2 Aeromancy Hero (`392cbb0`) is **100% APPROVED — STUDIO AAA GRADE!** (`wind_slash` rounded radial falloff 4th harmonic dropped from `5.47%` to `4.03%`, silky zero-halo `smoke_ribbon` on `#D8D8D8`, crisp single leaf sliver, `0.79 dB` loop bed!).
> **Authoritative Contracts:** Read [docs/PRODUCTION_BIBLE.md](../../docs/PRODUCTION_BIBLE.md) and [spells/03_water_refraction/SPEC.md](./SPEC.md) before authoring.

---

## 1. Mission & Ownership Boundaries

Build the final vertical slice asset & audio pipeline — **Sprint 3 (`03_water_refraction` — Hydromancy: Splash, Ripples & Reflections)** — featuring Blender **Mantaflow Liquid (FLIP)** crown splash & stream simulations with **animated OpenGL Y-up normal flipbooks** (so Fable can refract live desktop pixels authentically through the moving water!), crisp 3D tumbling water droplets, seamless tileable ripple normal + caustics maps, and 8 mastered Hydromancy audio stems.

- **Owned Directories (ONLY write inside these):** `blender_pipeline/`, `audio_pipeline/`, `assets/03_water_refraction/`, `qa/`.
- **Do NOT touch:** `engine/`, `shaders/`, `kwin_effect/`, `tools/`, `assets/00_konsole_summon/`, `assets/01_fire/`, `assets/02_wind_smoke/`, `docs/PRODUCTION_BIBLE.md`, or `dispatch/STATUS.md`.
- **CRITICAL — Shared RX 7900 XT Lock:** Wrap EVERY heavy Blender HIP / Mantaflow bake in:
  ```sh
  flock /tmp/elemental-spells-gpu.lock blender -b --factory-startup --python-exit-code 1 -P ...
  ```
  so Fable's Sprint 0/1 Vulkan `DP-1` benchmarks NEVER contend with Cycles HIP on the RX 7900 XT!
- **Carry Forward All Studio Quality Standards From Day One:**
  - Corrected 6-way camera-side `Front` (`bbf_e.B`) / rim `Back` (`bbf_e.G`) rig (`common_rig.py`).
  - **OpenGL Y-up tangent normals (`BC5_UNORM_BLOCK`)** on `water_splash_normal.ktx2`, `water_stream_normal.ktx2`, `water_droplets_normal.ktx2`, and `water_ripple_normal.ktx2`.
  - Tight organic framing (`65–82%` peak inner-tile coverage, zero inner-border clipping, organic radial fade — zero boxy edges!).
  - Single connected clean liquid droplet silhouette per tile on `water_droplets` (zero detached micro-dots!).
  - Zero dark matte halos over `#000000`, `#555555`, `#00FF88`, AND `#D8D8D8` light desktop!
  - Continuous stationary `100–700 Hz` flowing water body in `loop_bed.wav` (`<= 2.5 dB` RMS spread across `100 ms` windows including the `250 ms` zero-cross wrap).

---

## 2. Deliverables Checklist (`--tier=preview --seed=4501` -> `--tier=hero --seed=4501`)

### 2.1 Headless Blender Visual Bakes (`blender_pipeline/`)
All scripts MUST support `--tier preview|hero`, `--seed <int>`, `--out-dir <path>` (plus optional `--vdb-dir <path>` on fluid scripts):

1. **`blender_pipeline/bake_water_splash.py`**
   - Headless Blender **Mantaflow Liquid (FLIP)** (or high-resolution physical liquid mesh + spray) radial crown splash erupting upward/outward into curved liquid ribbons and mist, clearing cleanly by frame 64.
   - Renders 64 frames (`8x8`, `256px` preview / `512px` hero, `>= 4px` gutter, `32` preview / `128` hero Cycles HIP samples + OIDN) outputting:
     - 6-way directional lightmaps (`*_rlt_a.ktx2`, `*_bbf_e.ktx2`)
     - Crisp Fresnel specular HDR glints (`*_emissive_hdr.ktx2`, `BC6H`, peak `6.5–9.5` linear)
     - **Animated OpenGL Y-up surface normal flipbook (`water_splash_normal.ktx2`, `BC5_UNORM_BLOCK`)** so Fable's fragment shader refracts desktop pixels dynamically through every crest and droplet!
     - Dual-TVL1 optical flow (`water_splash_mv.ktx2`, `BC5_UNORM_BLOCK`)
   - Outputs `qa/03_water_refraction/water_splash_preview.mp4` for video-conditioned Foley.
2. **`blender_pipeline/bake_water_stream.py`**
   - Flowing, twisting aqua liquid stream & spray wake (64 frames `8x8`, `256px` preview / `512px` hero) with identical 5-atlas output (`rlt_a`, `bbf_e`, `emissive_hdr`, `normal`, `mv`) for continuous cursor channeling.
3. **`blender_pipeline/bake_water_droplets.py`**
   - 16 frames (`4x4`, `128px` preview / `256px` hero) of a single physically sculpted/subdivided tumbling glistening liquid droplet/teardrop per tile (one connected component at alpha > 0.5, crisp Fresnel rim `6.0–9.0` linear, animated `water_droplets_normal.ktx2`, 6-way lighting, and motion vectors).
4. **`blender_pipeline/bake_water_surface.py`**
   - Torus-mapped seamless tileable **water ripple normal map** (`water_ripple_normal.ktx2`, `512px` preview / `1024px` hero, `BC5_UNORM_BLOCK`, OpenGL Y-up) + **caustics & surface map** (`water_caustics.ktx2`, `BC7_UNORM_BLOCK`: `R`=Caustic Intensity, `G`=Ripple Height, `B`=Foam Micro-Mask, `A`=Transmission Thickness) + 2×2 tileability study (`qa/03_water_refraction/water_surface.png`).
5. **Extend `blender_pipeline/pack_assets.py`** for `--spell 03_water_refraction` (keeping `00_konsole_summon`, `01_fire`, `02_wind_smoke` intact!) emitting `assets/03_water_refraction/manifest.json` with SHA-256 checksums and `"audio_manifest": "audio/audio_manifest.json"`.

### 2.2 AAA 3-Stage Hydromancy Audio (`audio_pipeline/build_water_audio.py`)
- Supports `--tier preview|hero --seed 4501 --video-ref <water_splash_preview.mp4>`.
- Outputs all 8 mastered `48000 Hz / 24-bit` PCM WAV stems (`-14.0 ± 1.0 LUFS`, `<= -1.0 dBTP`) + `audio_manifest.json` under `assets/03_water_refraction/audio/`:
  - `onset_01..04.wav` (mono, crisp liquid crown-splash slap/burst, `<= 5 ms` attack, `100 Hz` 24dB/oct HPF).
  - `sub_weight.wav` (mono, **pure deterministic synthesis** `20–80 Hz` hydrostatic plunge boom `68 Hz -> 32 Hz`, `corr >= +0.95` — NO AI sub-bass).
  - `loop_bed.wav` (stereo, continuous flowing water stream, `>= 250 ms` zero-cross equal-power splice, `<= 2.5 dB` RMS spread in `100–700 Hz` across full `2.40 s`).
  - `accent_whoosh.wav` (mono, whipping water-sheet swoosh).
  - `tail_decay.wav` (stereo, cascading droplet trickles & lapping ripple decay).

### 2.3 Stage 1 Verification & Commit
- Extend `qa/verify_assets.py`, `qa/verify_audio.py`, and `qa/test_astra.py` to cover `03_water_refraction` (verifying animated normal flipbooks, OpenGL Y-up orientation, tileability, `#D8D8D8` light-backdrop matte-halo check, and audio continuity while keeping Sprints 0–2 tests green!).
- Execute `--tier=preview --seed=4501` first, inspect all sheets, then upgrade to **`--tier=hero --seed=4501`** directly if preview looks clean, update `qa/03_water_refraction/STAGE_1.md`, and push to `origin/feat/03-water-refraction`.
