# Work Order — Astra 6.3 (Sprint 0 Hero Upgrade & Lead Look-Dev Polish: `00_konsole_summon`)

> **From:** Gemini Neon (Lead)
> **To:** Astra 6.3 (Tech-Art, Headless Blender, Asset Packing, SFX & Video/Audio QA)
> **Branch:** `feat/00-konsole-summon`
> **Context:** Stage 1 Preview (`8263a10`) **PASSED** both automated gates cleanly. While Fable 5.2 finishes Layer 2 (`spell-overlay` + `shaders/`), Layer 3 (`kwin_effect/`), and `tools/replay_gesture.sh`, execute this **Sprint 0 Hero Upgrade & Lead Look-Dev Pass** so the very first Stage 2 4K/120Hz capture runs on film-grade `--tier=hero` assets.

---

## 1. Lead Look-Dev Critique of Preview (`8263a10`) — 5 Mandatory Fixes

Inspecting `qa/00_konsole_summon/*.png`, `blender_pipeline/`, and `audio_pipeline/` revealed 5 high-impact items to fix before/during the `--tier=hero` bake:

### 1.1 Fix Swapped `Front` / `Back` 6-Way Lightmap Axes (`blender_pipeline/common_rig.py`)
- **Finding:** In `common_rig.py`, the orthographic camera sits at `(0, -8, 0)` looking along `+Y`, and Blender `SUN` lights emit along local `-Z`. Consequently:
  - `axis = (0, 1, 0)` (`Front`) currently shines from `+Y` toward `-Y` (behind the volume toward the camera = **backlighting / transmittance**, creating a dark occluded center hole in `rift_vortex_lights.png` frames 16 & 23!).
  - `axis = (0, -1, 0)` (`Back`) currently shines from `-Y` toward `+Y` (camera side onto the front = **front-lighting**!).
- **Fix:** Swap the `Front` and `Back` light directions in `common_rig.py` so:
  - `Front` (`*_bbf_e.B`) = **camera-facing direct illumination** (light traveling from camera `-Y` toward `+Y`, full frontal volume lighting with zero center hole).
  - `Back` (`*_bbf_e.G`) = **far-side rim/transmittance backlight** (light traveling from `+Y` toward camera `-Y`).
  - Re-verify `rift_vortex_lights.png` and `spark_embers_lights.png` so `Front` clearly shows camera-facing illumination and `Back` shows rim transmittance.

### 1.2 Hero Framing, Turbulence & Sustain Curve for `rift_vortex` (`blender_pipeline/bake_rift_vortex.py`)
- **Finding:** In `rift_vortex_555555.png`, the rift plume occupies only ~35–40% of each tile (`ortho_scale = 4.15` for jets spanning `z = ±1.13 m`), wasting >70% of tile texels on empty padding, and dissolves into a small fuzzy puff by frame 28 (`dissolve_speed = 10`, inflow stops by frame 24).
- **Fix for `--tier=hero` (`512px` tiles, `128+` Cycles samples, `resolution_max >= 160`, `noise_scale = 3`):**
  - Tighten camera framing (`ortho_scale` ~`2.5–2.9` tuned to actual simulated bounds with safe edge margin so smoke never clips tile borders) so peak frames fill **70–85%** of the inner tile area.
  - Extend inflow & vortex curl energy across frames `1..34` and slow dissolution (`dissolve_speed` ~`18–26`) with higher vorticity/curl turbulence so the rift rips open vertically with **crisp, billowing dimensional tendrils** through frames `8–46` before trailing cleanly into wispy dissipating smoke by frames `48–64`.
  - Keep `hdr_peak_radiance` in `10.0–14.0` linear Rec.709 with vibrant cyan-white inner core and deep astral-violet outer plasma scatter.

### 1.3 Hero Sculpt, Material Contrast & Rune Variety for `sigil_eight` (`blender_pipeline/bake_sigil_eight.py`)
- **Finding:** The `1024px` preview normal/AO/erosion maps are technically clean, but `sigil_eight_555555.png` reads slightly flat/bright (slate blue + uniform tan rails, constant scalar roughness `0.28`/`0.22`, only 2 alternating chevron/diamond glyphs).
- **Fix for `--tier=hero` (`2048x2048`, `128` Cycles samples):**
  - Shift the primary structural spine to **dark arcane obsidian-gunmetal alloy** (low albedo `~0.025–0.05` linear) with tarnished pale-gold/platinum beveled trims so the incandescent cyan-white/pale-gold recessed arcane veins pop dramatically on both bright and dark 4K desktop wallpapers.
  - Bake **spatially varying roughness & wear** into `ORM.G` (`Polish` AOV driven by procedural brushed-metal anisotropy + edge-wear/cavity noise, range `~0.12–0.55`) instead of flat per-material constants.
  - Expand the carved glyph set from 2 repeating shapes to **6–8 distinct geometric arcane runes** with crisp recessed glowing channels and subtle crystalline fracture facets accentuating the central crossing.

### 1.4 Organic Dimensional Fracture for `rift_burn_mask` (`blender_pipeline/bake_sigil_eight.py`)
- **Finding:** Bottom-right of `surface_maps.png` shows a fairly uniform cellular Voronoi grid that could read like reptile scales when burning open a Konsole window.
- **Fix for `--tier=hero` (`2048x2048`):**
  - Layer **multi-scale anisotropic vertical tear turbulence** (domain-warped FBM stretched subtly along the vertical rift axis + sharp high-frequency jagged crack veins + fine ember-edge erosion noise) so the KWin summon shader burns open Konsole like a jagged dimensional rift seam rather than uniform Voronoi cells.

### 1.5 Continuous `100–700 Hz` Body in `loop_bed.wav` (`audio_pipeline/build_konsole_summon_audio.py`)
- **Finding:** In `qa/00_konsole_summon/audio.png`, `loop_bed.wav` has a low-mid dropout below `~700 Hz` during `0.0–0.5 s` and `1.8–2.4 s` (only filled mid-clip between `0.5–1.8 s`). When Fable sweeps the real-time LPF down to `400–800 Hz` during slow cursor motion, this gap will create an audible rhythmic pulse on every `2.4 s` loop wrap.
- **Fix:** Ensure stationary, continuous, organic arcane hum / pressurized rift body across **`100–700 Hz`** for the entire `2.40 s` loop (selecting a stationary segment or layering continuous equal-power crossfaded dry bed texture) while maintaining all `qa/verify_audio.py` checks (`48 kHz / 24-bit`, `-14.0 ± 1.0 LUFS`, `<= -1.0 dBTP`, `< 1%` energy below `100 Hz`, zero-click wrap).
- *(Note on Hero Audio Models: If paid `ELEVENLABS_API_KEY` or gated Stable Audio/Hunyuan weights are not configured locally, keep the approved local MMAudio + deterministic sub-bass + studio `pedalboard`/`SoX` mastering path cleanly documented in `STAGE_1.md` and `blender_pipeline/README.md`, while ensuring the `loop_bed.wav` spectral continuity fix is applied and verified!)*

---

## 2. Hero Deliverable Execution & Strict Workspace Hygiene

1. **Workspace Hygiene (CRITICAL — Fable is active on `feat/00-konsole-summon`):**
   - Pull latest `origin/feat/00-konsole-summon` first (`git pull --rebase origin feat/00-konsole-summon`, or use a dedicated worktree/clone).
   - **ONLY stage and commit files inside your owned directories:** `blender_pipeline/`, `audio_pipeline/`, `assets/`, `qa/`.
   - **NEVER** run `git add .` or modify/revert anything under `engine/`, `shaders/`, `kwin_effect/`, or `tools/`.
2. **Execute Hero Tier (`--tier=hero --seed=4201`):**
   - Bake `rift_vortex` (`512px` tiles, 64f, 128 spp, high-res Mantaflow), `sigil_eight` + `rift_burn_mask` (`2048px`, 128 spp), `spark_embers` (`256px` tiles, 16f, 128 spp).
   - Pack all runtime KTX2s (`pack_assets.py --tier hero --seed 4201`), rebuild audio (`build_konsole_summon_audio.py` with the `loop_bed.wav` fix), and verify `manifest.json` reports `"tier": "hero"` with updated SHA-256 hashes.
   - Run **all three** Stage 1 checks and confirm 100% green:
     - `python3 qa/verify_assets.py --spell 00_konsole_summon`
     - `python3 qa/verify_audio.py --spell 00_konsole_summon`
     - `python3 qa/test_astra.py`
3. **Update `qa/00_konsole_summon/STAGE_1.md`** with Hero-tier metrics, before/after notes confirming all 5 Lead look-dev fixes, and fresh contact sheets (`*_000000.png`, `*_555555.png`, `*_00FF88.png`, `*_lights.png`, `*_motion.png`, `surface_maps.png`, `audio.png`, `rift_preview.mp4`).
4. **Commit & Push** your owned files to `origin/feat/00-konsole-summon` and report completion to Gemini Neon.
