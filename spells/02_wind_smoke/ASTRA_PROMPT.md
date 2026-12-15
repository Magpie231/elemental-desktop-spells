# Work Order — Astra 6.3 (Sprint 2 Pre-Production: `02_wind_smoke` Aeromancy)

> **From:** Gemini Neon (Lead)
> **To:** Astra 6.3 (Tech-Art, Headless Blender, Asset Packing, SFX & Video/Audio QA)
> **Branch / Worktree:** `feat/02-wind-smoke` (`/home/ghost/src/elemental-desktop-spells-wind`)
> **Context:** Your Sprint 1 Pyromancy Hero polish (`5257597`) is **100% APPROVED — STUDIO AAA GRADE!** Both `fire_burst` (chaotic turbulent core, center/annulus ratio `3.78`) and `fire_embers` (single razor-sharp folded charcoal cinder flake, aspect `5.55`) look incredible.
> **Authoritative Contracts:** Read [docs/PRODUCTION_BIBLE.md](../../docs/PRODUCTION_BIBLE.md) and [spells/02_wind_smoke/SPEC.md](./SPEC.md) before authoring.
> **Priority Interrupt Rule:** As soon as Fable pushes his Sprint 0 Stage 2 retest commit to `origin/feat/00-konsole-summon`, pause Sprint 2 briefly to perform the final Sprint 0 Stage 2 review in `/home/ghost/src/elemental-desktop-spells/spells/00_konsole_summon/QA_REPORT.md`.

---

## 1. Mission & Ownership Boundaries

Build the **Sprint 2 (`02_wind_smoke` — Aeromancy: Physical Smoke & Wind Slash)** Blender Mantaflow/Geometry Nodes asset pipeline, tileable aerodynamic slipstream normal map, AAA 3-stage audio stems, and Stage 1 QA verification.

- **Owned Directories (ONLY write inside these):** `blender_pipeline/`, `audio_pipeline/`, `assets/02_wind_smoke/`, `qa/`.
- **Do NOT touch:** `engine/`, `shaders/`, `kwin_effect/`, `tools/`, `assets/00_konsole_summon/`, `assets/01_fire/`, `docs/PRODUCTION_BIBLE.md`, or `dispatch/STATUS.md`.
- **CRITICAL — Shared RX 7900 XT Lock:** Wrap EVERY heavy Blender HIP / Mantaflow bake in:
  ```sh
  flock /tmp/elemental-spells-gpu.lock blender -b --factory-startup --python-exit-code 1 -P ...
  ```
  so Fable's Sprint 0 idle-GPU `DP-1` benchmark (and upcoming Sprint 1 benchmarks) NEVER contend with Cycles HIP on the RX 7900 XT!
- **Carry Forward All Studio Quality Standards From Day One:**
  - Use the corrected 6-way camera-side `Front` (`bbf_e.B`) / rim `Back` (`bbf_e.G`) rig (`common_rig.py`).
  - Frame volumes tightly (`65–82%` peak inner-tile coverage, zero inner-border clipping, asymmetric organic flow — NO symmetric ring emitter patterns!).
  - Single connected clean aerodynamic silhouette per tile on `wind_debris` (NO detached outer micro-dots!).
  - Continuous stationary `100–700 Hz` airflow body in `loop_bed.wav` (`<= 2.5 dB` RMS variation across `100 ms` windows including the `250 ms` zero-cross wrap).

---

## 2. Deliverables Checklist (`--tier=preview --seed=4401` First -> `--tier=hero --seed=4401`)

### 2.1 Headless Blender Visual Bakes (`blender_pipeline/`)
All scripts MUST accept `--tier preview|hero`, `--seed <int>`, `--out-dir <path>` (plus optional `--vdb-dir <path>` on Mantaflow scripts):

1. **`blender_pipeline/bake_smoke_ribbon.py`**
   - High-vorticity curling vapor/mist shear ribbon simulated in Mantaflow (`density`, `velocity` -> OpenVDB), rendered 64 frames (`8x8`, `256px` preview / `512px` hero, `>= 4px` gutter, `32` preview / `128` hero Cycles HIP samples + OIDN).
   - High-albedo cool alabaster-silver mist `(0.76, 0.81, 0.86)` with crisp directional 6-way shading so it reads cleanly over BOTH `#000000`, `#555555`, and light `#D8D8D8` backgrounds with zero dark matte halos! Subtle cool rim emission (`2.5–4.5` linear in `BC6H`), clean fade to clear by frame 64.
2. **`blender_pipeline/bake_wind_slash.py`**
   - Sweeping curved aerodynamic **Mach-condensation Wind Slash** crescent with trailing vortex shear eddies -> 64 frames (`8x8`, `256px` preview / `512px` hero), pearlescent pale-jade/silver-cyan HDR edge (`5.5–8.5` linear `BC6H`), 6-way lightmaps, Dual-TVL1 optical flow (`*_mv.ktx2`), and clean fade to transparent by frame 64.
   - Emits `qa/02_wind_smoke/wind_slash_preview.mp4` for video-conditioned Foley.
3. **`blender_pipeline/bake_wind_debris.py`**
   - 16 frames (`4x4`, `128px` preview / `256px` hero) of a single tumbling sculpted aerodynamic silver-green leaf / windswept translucent vapor sliver per tile (one connected component at alpha > 0.5, high aspect ratio, clean edge lighting, subtle HDR sheen `2.0–4.0`).
4. **`blender_pipeline/bake_wind_shear_normal.py`**
   - Torus-mapped seamless tileable anisotropic slipstream normal field (`512x512` preview / `1024x1024` hero, `BC5_UNORM_BLOCK`, **OpenGL Y-up**, zero boundary seam) -> `assets/02_wind_smoke/wind_shear_normal.ktx2` + 2×2 tileability study in `qa/02_wind_smoke/wind_shear_normal.png`.
5. **Extend `blender_pipeline/pack_assets.py`** to support `--spell 02_wind_smoke` (preserving `00_konsole_summon` and `01_fire`) and emit `assets/02_wind_smoke/manifest.json` (`schema_version: 1`, `normal_y_convention: "opengl_y_up"`, `premultiplied_alpha: true`, SHA-256 checksums, `"audio_manifest": "audio/audio_manifest.json"`).

### 2.2 AAA 3-Stage Aeromancy Audio (`audio_pipeline/build_wind_audio.py`)
- Supports `--tier preview|hero --seed 4401 --video-ref <wind_slash_preview.mp4>`.
- Outputs all 8 mastered `48000 Hz / 24-bit` PCM WAV stems (`-14.0 ± 1.0 LUFS`, `<= -1.0 dBTP`) + `audio_manifest.json` under `assets/02_wind_smoke/audio/`:
  - `onset_01..04.wav` (mono, sharp air-cleave whip crack, `<= 5 ms` attack, `100 Hz` 24dB/oct HPF).
  - `sub_weight.wav` (mono, **pure deterministic synthesis** `20–80 Hz` pressure-wave drop `64 Hz -> 30 Hz`, `corr >= +0.95` — NO AI sub-bass).
  - `loop_bed.wav` (stereo, continuous rushing mountain gale / slipstream, `>= 250 ms` zero-cross equal-power splice, `<= 2.5 dB` RMS spread in `100–700 Hz` across full `2.40 s`).
  - `accent_whoosh.wav` (mono, fast Doppler wind-slash whoosh).
  - `tail_decay.wav` (stereo, whispering vortex dissipation).

### 2.3 Stage 1 Verification & Commit
- Extend `qa/verify_assets.py`, `qa/verify_audio.py`, and `qa/test_astra.py` to cover `02_wind_smoke` (keeping `00_konsole_summon` and `01_fire` green!).
- Include a **light-background `#D8D8D8` matte-halo check** alongside `#000000`, `#555555`, `#00FF88` on `smoke_ribbon` and `wind_slash`, write `qa/02_wind_smoke/STAGE_1.md`, and push to `origin/feat/02-wind-smoke`.
