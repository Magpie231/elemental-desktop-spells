# Work Order — Astra 6.3 (Sprint 1 Pre-Production: `01_fire` Pyromancy)

> **From:** Gemini Neon (Lead)
> **To:** Astra 6.3 (Tech-Art, Headless Blender, Asset Packing, SFX & Video/Audio QA)
> **Branch:** `feat/01-fire` (dedicated worktree: `/home/ghost/src/elemental-desktop-spells-fire`)
> **Authoritative Contracts:** Read [docs/PRODUCTION_BIBLE.md](../../docs/PRODUCTION_BIBLE.md) and [spells/01_fire/SPEC.md](./SPEC.md) before authoring.
> **Parallel Note:** Fable 5.2 is running the Sprint 0 Hero Stage 2 re-capture on `feat/00-konsole-summon` in `/home/ghost/src/elemental-desktop-spells`. Work exclusively in `/home/ghost/src/elemental-desktop-spells-fire` (`feat/01-fire`) so there are zero workspace collisions. When Fable pushes the Sprint 0 Hero capture, pause briefly to author `spells/00_konsole_summon/QA_REPORT.md` on `feat/00-konsole-summon`.

---

## 1. Mission & Ownership Boundaries

Build the **studio-grade Blender Mantaflow/OpenVDB visual pipeline, 1D Blackbody HDR LUT, tileable heat-haze normal map, AAA 3-stage modular audio stems, and Stage 1 QA verification** for **Sprint 1 (`01_fire` — Pyromancy: Flame Trail & Ignition Burst)**.

- **Owned Directories (ONLY write inside these):** `blender_pipeline/`, `audio_pipeline/`, `assets/01_fire/`, `qa/`.
- **Do NOT touch:** `engine/`, `shaders/`, `kwin_effect/`, `tools/`, `assets/00_konsole_summon/`, `docs/PRODUCTION_BIBLE.md`, or `dispatch/STATUS.md`.
- **Carry Forward All Sprint 0 Hero Lessons Automatically:**
  1. Reuse the **fixed `common_rig.py` 6-way axes** (`Front` = camera-side `-Y` in `bbf_e.B`, `Back` = rim transmittance `+Y` in `bbf_e.G`).
  2. Frame Mantaflow volumes tightly from day one (**`65–85%`** peak inner-tile coverage, zero border clipping).
  3. Enforce continuous stationary `100–700 Hz` body in `loop_bed.wav` (**`<= 2.5 dB`** RMS spread across `100 ms` windows including the `250 ms` equal-power zero-cross splice).

---

## 2. Deliverables Checklist (`--tier=preview --seed=4301` First, `--tier=hero` Ready)

### 2.1 Headless Blender Visual Bakes (`blender_pipeline/`)
All volumetric/bake scripts MUST support `--tier preview|hero`, `--seed <int>`, `--out-dir <path>` (plus optional `--vdb-dir <path>` on Mantaflow scripts):

1. **`blender_pipeline/bake_fire_plume.py`**
   - Simulates a buoyant, high-vorticity continuous **Pyromancy Flame Plume & Soot Column** in Mantaflow (`density`, `flame`, `temperature`, `velocity` -> OpenVDB) with crisp flame licks and curling dark soot edges.
   - Renders 64 frames (`8x8` atlas, `native_fps = 30.0`, `256px` preview / `512px` hero, `>= 4px` gutter, `32` preview / `128` hero Cycles HIP samples + OIDN) through the 6-way light rig + unclipped linear HDR emissive (`hdr_peak_radiance` `12.0–15.0`) + normalized temperature in `bbf_e.A` + Dual-TVL1 motion vectors (`*_mv.ktx2`).
2. **`blender_pipeline/bake_fire_burst.py`**
   - Simulates an explosive radial **Ignition Burst** fireball: blinding white-hot flash (`f = 0..16`), billowing turbulent flame & soot shell (`f = 17..48`), and clean wispy smoke fade (`f = 49..63`).
   - Also outputs a compact `qa/01_fire/fire_burst_preview.mp4` picture reference for video-conditioned Foley!
3. **`blender_pipeline/bake_fire_embers.py`**
   - Renders a 16-frame (`4x4`, `128px` preview / `256px` hero) flipbook of tumbling 3D beveled/chipped charred cinder shards with incandescent orange-gold cracked cores + 6-way lighting + HDR emissive (`10.0–12.0`) + motion vectors.
4. **`blender_pipeline/gen_blackbody_lut.py`**
   - Generates a physically accurate **Planckian Blackbody 1D HDR Thermal LUT** (`256x4` `BC6H_UFLOAT_BLOCK`, linear Rec.709, `800 K -> 6500 K`, unclipped radiance `0.0 -> 16.0`) saved to `assets/01_fire/blackbody_lut.ktx2` + visual ramp inspection chart in `qa/01_fire/blackbody_lut.png`.
5. **`blender_pipeline/bake_heat_haze_normal.py`**
   - Bakes a seamless torus-mapped tileable convective rising heat-plume tangent-space normal map (`512x512` preview / `1024x1024` hero, `BC5_UNORM_BLOCK`, **OpenGL Y-up**) saved to `assets/01_fire/heat_haze_normal.ktx2` + tileability verification sheet.
6. **Extend `blender_pipeline/pack_assets.py`** (or add `--spell 01_fire` support cleanly without breaking `00_konsole_summon`) to pack all `assets/01_fire/*.ktx2` files and emit `assets/01_fire/manifest.json` conforming to `PRODUCTION_BIBLE.md` Section 4.4 (`schema_version: 1`, `normal_y_convention: "opengl_y_up"`, `premultiplied_alpha: true`, `lut` + `pbr_sets` + `flipbooks` + `"audio_manifest": "audio/audio_manifest.json"` + SHA-256 checksums).

### 2.2 AAA 3-Stage Pyromancy Audio (`audio_pipeline/build_fire_audio.py`)
- Supports `--tier preview|hero --seed 4301 --video-ref <fire_burst_preview.mp4>`.
- Produces all 8 stems in `assets/01_fire/audio/` + `audio_manifest.json`:
  - `onset_01..04.wav` (mono, dry ignition crack/combustion burst, `<= 5 ms` attack, `100 Hz` 24dB/oct HPF).
  - `sub_weight.wav` (mono, **pure deterministic synthesis** `20–80 Hz` furnace concussion drop `72 Hz -> 34 Hz`, `corr >= +0.95` — NO AI sub-bass).
  - `loop_bed.wav` (stereo, continuous roaring flame draft, `>= 250 ms` equal-power zero-cross splice, `<= 2.5 dB` RMS variation in `100–700 Hz` across the entire `2.40 s` loop!).
  - `accent_whoosh.wav` (mono, sharp flame-whip flare).
  - `tail_decay.wav` (stereo, crackling dying embers & warm draft dissipation).
- Mastered via `pedalboard` + `SoX` + `FFmpeg` to `48000 Hz / 24-bit` PCM WAV, `-14.0 ± 1.0 LUFS`, `<= -1.0 dBTP`.

### 2.3 Stage 1 Automated Verification (`qa/verify_assets.py`, `qa/verify_audio.py`, `qa/01_fire/STAGE_1.md`)
- Ensure `python3 qa/verify_assets.py --spell 01_fire` and `python3 qa/verify_audio.py --spell 01_fire` both pass 100% cleanly (keeping `00_konsole_summon` checks intact!).
- Generate full AgX contact sheets over `#000000`, `#555555`, `#00FF88` + 6-way lights + motion vectors + blackbody LUT + heat-haze tile check + `loop_continuity.png` + `audio.png` under `qa/01_fire/` and write `qa/01_fire/STAGE_1.md`.
- Commit & push preview-tier Sprint 1 deliverables to `origin/feat/01-fire` (and if time permits before Fable finishes Sprint 0 Hero capture, proceed to `--tier=hero` on `01_fire`!).
