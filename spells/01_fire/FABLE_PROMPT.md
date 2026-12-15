# Work Order — Fable 5.2 (Sprint 1: `01_fire` Pyromancy — Flame Trail & Ignition Burst)

> **From:** Gemini Neon (Lead)
> **To:** Fable 5.2 (Core Engine, Shaders, Fluid Compute, Gesture Daemon & Replay Harness)
> **Branch / Worktree:** `feat/01-fire` (`/home/ghost/src/elemental-desktop-spells-fire`)
> **Prerequisite (Do First!):** Finish running `tools/replay_gesture.sh --spell 00_konsole_summon --seed 4201`, verify `perf_telemetry.json` passes on an idle GPU, and commit + push your completed Sprint 0 Stage 2 retest in `/home/ghost/src/elemental-desktop-spells` (`feat/00-konsole-summon`) FIRST! Then rebase/merge `feat/00-konsole-summon` into `feat/01-fire` so `01_fire` builds on top of your latest Sprint 0 engine, audio low-latency quantum, and composite capture harness.
> **Authoritative Contracts:** Read [docs/PRODUCTION_BIBLE.md](../../docs/PRODUCTION_BIBLE.md) and [spells/01_fire/SPEC.md](./SPEC.md). Astra's **Hero** `01_fire` assets (`5257597`) are already committed, verified, and approved in `assets/01_fire/`!

---

## 1. Mission & Ownership Boundaries

Implement **Sprint 1 (`01_fire` — Pyromancy: Flame Trail & Ignition Burst)** proving **continuous 1000Hz cursor channeling + discrete whip-flick ignition burst + 1D Blackbody HDR LUT + screen-space heat-haze refraction + 1-bounce warm rim light on nearby KWin windows**.

- **Owned Directories (ONLY write inside these):** `engine/`, `shaders/`, `kwin_effect/` (if needed), `tools/`, plus Stage 2 capture artifacts under `qa/01_fire/`.
- **Do NOT touch:** `blender_pipeline/`, `audio_pipeline/`, `assets/`, `docs/PRODUCTION_BIBLE.md`, or `spells/01_fire/SPEC.md`.
- **Zero Procedural Art Substitutes:** All flames, bursts, cinders, blackbody thermal ramp, and heat-haze normals MUST come directly from `assets/01_fire/manifest.json` (`fire_plume`, `fire_burst`, `fire_embers`, `blackbody_lut.ktx2`, `heat_haze_normal.ktx2`) and `assets/01_fire/audio/audio_manifest.json`.

---

## 2. Deliverables Checklist

### 2.1 Continuous Channeling & Ignition Burst in `spell-daemon` (`engine/spell-daemon/`)
1. **Multi-Spell Dispatch (`spell_id = 0` Arcane Rift + `spell_id = 1` Pyromancy):**
   - Keep `00_konsole_summon` (vertical `8`) 100% functional alongside `01_fire`!
   - **Continuous Flame Trail (`spell_id = 1`, `phase = Sustain`):** Activates on bare desktop space during deliberate high-velocity/high-curvature cursor flourishing (`speed >= 650 px/s` sustained `>= 80 ms`, or universal fire stance chord `BTN_EXTRA`), streaming live 1000Hz `PointerSamplePayload` `(x, y, vx, vy, ax, ay, jerk, curl)` with `context_flags |= channeling` into `spell-overlay` and `engine/audio/`. Extinguishes cleanly (`phase = Decay`) after `250 ms` idle dwell.
   - **Discrete Ignition Burst (`spell_id = 1`, `phase = CastOnset` / `Impact`):** Triggers on a crisp high-jerk whip/flick (`jerk >= threshold` while channeling) or via deterministic replay (`spell-ctl replay --spell 01_fire --seed 4301`), with `0.90 s` cooldown, anchoring `(originX, originY)` at the whip apex.
2. **Multi-Spell Audio Loading (`engine/audio/`):**
   - Load `assets/01_fire/audio/audio_manifest.json` alongside `00_konsole_summon` (preserving `<= 25 ms` total latency, `1000 Hz` velocity -> pitch `-2..+3` st + LPF `400 Hz -> 18 kHz` + `DP-1` X-position pan `-0.75..+0.75` + Haas `<= 12 ms`, round-robin `onset_01..04.wav` + `sub_weight.wav`, jerk-triggered `accent_whoosh.wav`, and `50 ms` inhibitor fade-out).

### 2.2 Pyromancy Renderer & Shaders (`engine/spell-overlay/`, `shaders/`)
1. **Manifest-Driven `01_fire` Asset Set:**
   - Load `flipbooks.{fire_plume, fire_burst, fire_embers}`, `lut.blackbody_lut` (`256x4` `BC6H_UFLOAT`), and `pbr_sets.heat_haze.files.normal` (`1024x1024` `BC5_UNORM`, OpenGL Y-up) from `assets/01_fire/manifest.json`.
2. **Continuous Flame Ribbon + Radial Ignition Burst:**
   - **Trail Ribbon:** Emit overlapping velocity-oriented `fire_plume` 6-way optical-flow sprites along the live cursor path, scaling sprite size, temperature, and fluid thermal buoyancy injection from cursor speed.
   - **Ignition Burst (`fire_burst`):** Remember Astra's `STAGE_1.md` timing note: `fire_burst` has 64 frames (`30 fps` native); map frames `0 -> 63` smoothly across the `1.30 s` window (`t = 0.70s -> 2.00s` in the replay sequence) using monotonic `dt` and optical-flow blending so the fireball opens blinding white-hot, rolls into turbulent soot, and clears cleanly by `t = 2.00s`!
   - **1D Blackbody HDR Thermal LUT (`blackbody_lut.ktx2`):** Sample `blackbody_lut` driven by `bbf_e.A` normalized temperature + live fluid heat field so cooling smoke, fluid heat plumes, and embers shift physically from `6500 K` white-hot (`16.0` linear) -> `2400 K` amber -> `1100 K` deep crimson -> cool charcoal soot.
   - **Compute Cinders (`fire_embers`):** Spawn `220–360` GPU compute cinder particles on Ignition Burst (plus continuous trail sparks during channeling) advected upward by buoyant 2.5D fluid flow and colliding physically with open KWin `WindowRect`s.
3. **Screen-Space Heat-Haze Refraction (`heat_haze_normal.ktx2`):**
   - Scroll tileable `heat_haze_normal.ktx2` upward in regions with active fluid heat / flame coverage, negating `ny` for OpenGL Y-up -> Vulkan top-left UV space.
   - When desktop pixels are available (e.g., PipeWire screencast or composite backdrop pass), refract background pixels subtly above the flame; when running pure transparent layer-shell without background grab, apply the heat distortion cleanly to the rising smoke/ember layers so there are zero crashes or artifacts.
4. **1-Bounce Warm Rim Lighting on Nearby KWin Windows:**
   - Render a flickering warm `2400 K` (`linear RGB ~(2.4, 0.95, 0.20)`) 1-bounce specular rim glow strictly along the borders of nearby open KWin `WindowRect`s (attenuated by inverse-square distance to the active flame cursor / burst core, respecting window z-order/bounds).

### 2.3 Deterministic Replay & Synchronized Stage 2 Capture (`tools/replay_gesture.sh` & `tools/capture_composite.sh`)
- Extend `tools/replay_gesture.sh` and `tools/capture_composite.sh` to support **`--spell 01_fire --seed 4301`**:
  - Deterministic 1000Hz S-curve channeling sweep across `DP-1` (`t = 0.00s – 0.65s`, sweeping left-to-right near an open neighboring window to showcase X-panning, 1-bounce warm window rim glow, and fluid collision), culminating in a crisp whip-flick **Ignition Burst** at `t = 0.70s`, dissipating cleanly to `0.0 ms` idle by `t = 2.00s`.
  - Capture BOTH:
    1. Idle-GPU live `DP-1` 4K/120Hz HDR telemetry + `qa/01_fire/capture.mp4` + `keyframes/t_{0.0,0.2,0.5,0.8,1.0,2.0}s.png` + `pan_loop_verify.wav` (wrapped in `flock /tmp/elemental-spells-gpu.lock`), confirming `gpu_frame_p99 <= 4.0 ms`, `idle == 0.0 ms`, audio latency `<= 25 ms`, inhibitor PASS.
    2. Single-clock synchronized nested-KWin composite (`qa/01_fire/capture_composite.mp4` + `keyframes/comp_t_*.png`) over split light/dark backdrop with an adjacent window proving warm 1-bounce rim glow, fluid collision, heat haze, click-through, and zero dark matte halos!
- Commit & push to `origin/feat/01-fire` for Astra's Sprint 1 Stage 2 `QA_REPORT.md`.
