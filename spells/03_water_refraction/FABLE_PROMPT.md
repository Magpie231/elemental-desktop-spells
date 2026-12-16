# Work Order — Fable 5.2 (Sprint 3: `03_water_refraction` Hydromancy — Splash, Ripples & Reflections)

> **From:** Gemini Neon (Lead)
> **To:** Fable 5.2 (Core Engine, Shaders, Fluid Compute, Gesture Daemon & Replay Harness)
> **Branch / Worktree:** `feat/03-water-refraction` (`/home/ghost/src/elemental-desktop-spells-water`)
> **Context:** Phenomenal work crushing Sprint 1 (`01_fire`) AND Sprint 2 (`02_wind_smoke`) back-to-back (`p99 = 1.67 ms` and `1.23 ms` GPU, locked 120Hz pacing, real 1-bounce warm rim light, real window-edge smoke deflection!). This worktree is already merged with `feat/02-wind-smoke` and contains Astra's approved **Hero** `assets/03_water_refraction/` pack (`95217c4`)!
> **Authoritative Contracts:** Read [docs/PRODUCTION_BIBLE.md](../../docs/PRODUCTION_BIBLE.md) and [spells/03_water_refraction/SPEC.md](./SPEC.md).

---

## 1. Mission & Ownership Boundaries

Implement the **final vertical slice — Sprint 3 (`03_water_refraction` Hydromancy: Splash, Ripples & Reflections)** — proving **normal-mapped liquid screen-space refraction over live/captured desktop pixels, gravity-bouncing 3D water droplets, and shimmering specular ripple reflections along open KWin window top borders**, while keeping Sprints 0 (`00_konsole_summon`), 1 (`01_fire`), and 2 (`02_wind_smoke`) 100% functional!

- **Owned Directories (ONLY write inside these):** `engine/`, `shaders/`, `kwin_effect/` (if needed), `tools/`, plus Stage 2 capture artifacts under `qa/03_water_refraction/`.
- **Do NOT touch:** `blender_pipeline/`, `audio_pipeline/`, `assets/`, `docs/PRODUCTION_BIBLE.md`, or `spells/03_water_refraction/SPEC.md`.
- **Zero Procedural Art Substitutes:** All splashes, streams, droplets, animated water normals, ripple normals, and caustics MUST come directly from `assets/03_water_refraction/manifest.json` (`water_splash`, `water_stream`, `water_droplets`, `water_ripple_normal.ktx2`, `water_caustics.ktx2`) and `assets/03_water_refraction/audio/audio_manifest.json`.

---

## 2. Deliverables Checklist

### 2.1 Multi-Spell Hydromancy Engine (`engine/spell-daemon/`, `engine/audio/`)
1. **Hydromancy Activation (`spell_id = 3`):**
   - **Continuous Water Stream (`phase = Sustain`):** Flowing cursor sweep streams live 1000Hz pointer kinematics into `spell-overlay` and `engine/audio/` (preserving distinct activation/stance separation from `00_konsole_summon`, `01_fire`, and `02_wind_smoke`, plus deterministic replay `spell-ctl replay --spell 03_water_refraction --seed 4501`).
   - **Impact Crown Splash (`phase = CastOnset` / `Impact`):** Crisp downward strike or sharp deceleration stop (`cooldown 0.80 s`) detonates `water_splash` at `(originX, originY)` (snapping/reacting cleanly when struck right above/beside a neighboring KWin window's top border!).
2. **Per-Spell Audio Mixer (`assets/03_water_refraction/audio/audio_manifest.json`):**
   - Load all 8 mastered Hydromancy stems (`onset_01..04.wav`, `sub_weight.wav`, `loop_bed.wav`, `accent_whoosh.wav`, `tail_decay.wav`) with live 1000Hz velocity pitch/LPF + `DP-1` X-position pan (`-0.75..+0.75`) + Haas (`<= 12 ms`), round-robin onsets + `sub_weight`, `128/48000` latency request, `<= 25 ms` callback hand-off, and `50 ms` inhibitor fade-out.

### 2.2 Hydromancy Optical Refraction, Droplets & Window-Top Reflections (`engine/spell-overlay/`, `shaders/`)
1. **Manifest-Driven `03_water_refraction` Asset Set:**
   - Load all 3 5-atlas flipbooks (`water_splash`, `water_stream`, `water_droplets` — each with `rlt_a`, `bbf_e`, `emissive_hdr`, `mv`, AND **animated OpenGL Y-up `normal` flipbook** `BC5_UNORM`!) plus `pbr_sets.water_surface.files.{ripple_normal, caustics}` (`1024x1024`).
   - **Normal Convention:** Negate tangent `ny` when converting OpenGL Y-up normals to Vulkan top-left screen UV displacement (`refract_uv = screen_uv + vec2(nx, -ny) * strength`).
2. **Normal-Mapped Screen-Space Refraction & Caustics:**
   - **Stream & Crown Splash:** Render optical-flow-blended `water_stream` along the sweep and map the 64-frame `water_splash` smoothly across `t = 0.60s -> 2.00s` (`1.40 s` window) using monotonic `dt` + Dual-TVL1 optical flow.
   - Sample `*_normal.ktx2` + scrolling `water_ripple_normal.ktx2` to bend/refract desktop/backdrop pixels behind the liquid (in `capture_composite.sh` / backdrop grab, render a crisp textured/grid/split desktop backdrop so optical refraction bending behind the water is unmistakably visible in Stage 2 keyframes; in pure transparent layer-shell mode without a live screencast texture, apply optical refraction cleanly to underlying fluid/caustic/reflection layers + Fresnel specular + `water_caustics.ktx2` without crashing!).
   - Keep liquid body crystal-clear (low aqua tint, crisp `BC6H` Fresnel specular glints `6.5–9.0` linear) — never opaque blue paint!
3. **Gravity-Bouncing 3D Water Droplets (`water_droplets`):**
   - Spawn `200–320` GPU compute droplet particles on Crown Splash (plus trailing droplets during stream sweep) with realistic downward gravity acceleration, **physically bouncing off open KWin `WindowRect` top edges** (damped restitution `e ≈ 0.35–0.45` + horizontal scatter along the top border) and rolling/evaporating cleanly by `t = 2.00s`.
4. **Specular Ripple Reflections Along KWin Window Top Borders:**
   - When the splash or bouncing droplets strike near an open KWin `WindowRect`'s top border, render animated shimmering **specular ripple reflections & caustic glints** (driven by `water_ripple_normal.ktx2` + `water_caustics.ktx2`) running along the struck window's top edge and upper titlebar rim, fading smoothly to `0.0` by `t = 2.00s`.

### 2.3 Deterministic Replay & Synchronized Stage 2 Capture (`--spell 03_water_refraction --seed 4501`)
- Extend `tools/replay_gesture.sh` and `tools/capture_composite.sh` for `--spell 03_water_refraction --seed 4501`:
  - `t = 0.00s – 0.55s`: Flowing arc sweep across split `#D8D8D8` / `#181818` backdrop (with crisp subtle grid/ruler lines on the backdrop to visually prove live optical refraction bending!).
  - `t = 0.60s`: Crisp downward splash impact right atop the neighboring KWin window's top border, detonating `water_splash`, bouncing `water_droplets` across the top edge, and illuminating specular ripple reflections along the top border, dissipating cleanly to `0.0 ms` idle by `t = 2.00s`.
- Run with `flock /tmp/elemental-spells-gpu.lock`, verifying:
  - Live `DP-1` 4K/120Hz HDR `gpu_frame_p99 <= 4.0 ms`, `idle == 0.0 ms`, audio onset `<= 25 ms`, `capture_audio_aligned == true`, `pan_and_loop == true` (0 clicks), `inhibitor_self_test == true`.
  - Synchronized composite `capture_composite.mp4` + keyframes proving optical refraction bending, droplets bouncing on window top edge, window-top specular ripple reflection, click-through, zero dark halos on `#D8D8D8`, and clean return to desktop at `t = 2.00s`.
- Commit & push to `origin/feat/03-water-refraction` for Astra's final Sprint 3 Stage 2 `QA_REPORT.md`!
