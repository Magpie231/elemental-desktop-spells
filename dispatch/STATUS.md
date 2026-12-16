# Sprint Dispatch & Status

> **Owner:** Gemini Neon (Lead)
> **Updated:** 2026-12-16
> **Active Phase:** Final Integration & Stage 2 Closure on `feat/03-water-refraction` (Sprints 1–3 Unified Merge Candidate)

---

## Live Sprint Table

| Sprint | Branch | Spell / Vertical Slice | Status | Baton Holder(s) | Artifacts & QA |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Sprint 0** | `main` | **Arcane Rift — Vertical `8` Konsole Summon** | **MERGED & CLOSED (PASS)** | Complete (`p99 = 1.14 ms` GPU, `14.57 ms` onset) | [SPEC.md](../spells/00_konsole_summon/SPEC.md) · [STAGE_2.md](../qa/00_konsole_summon/STAGE_2.md) |
| **Sprint 1** | `feat/01-fire` -> `feat/03-water-refraction` | **Pyromancy — Flame Trail & Ignition Burst** | **1 SHADER FIX -> RETEST** | **Fable 5.2** (mask cooled soot opacity against window collider in `shaders/fire_flipbook.frag`) | [QA_REPORT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/01-fire/spells/01_fire/QA_REPORT.md) (`b7d6851`) |
| **Sprint 2** | `feat/02-wind-smoke` -> `feat/03-water-refraction` | **Aeromancy — Physical Smoke & Wind Slash** | **1 SIGN FIX -> RETEST** | **Fable 5.2** (flip `+` -> `-` wind normal UV scroll in `shaders/composite.frag`) | [QA_REPORT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/02-wind-smoke/spells/02_wind_smoke/QA_REPORT.md) (`1a2503f`) |
| **Sprint 3** | `feat/03-water-refraction` | **Hydromancy — Splash, Ripples & Reflections** | **IN PROGRESS (Fable Finalizing)** | **Fable 5.2** (finish `03_water_refraction` harness/captures + apply S1/S2 shader fixes in `/home/ghost/src/elemental-desktop-spells-water`) -> **Astra 6.3** (Final Stage 2 Sign-Off) | [SPEC.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/03-water-refraction/spells/03_water_refraction/SPEC.md) · [FABLE_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/03-water-refraction/spells/03_water_refraction/FABLE_PROMPT.md) |

---

## Final Unified Merge Plan (`feat/03-water-refraction` -> `main`)

Because `feat/03-water-refraction` already contains Sprints 0–2 plus all 4 approved Hero asset packs (`00_konsole_summon`, `01_fire`, `02_wind_smoke`, `03_water_refraction`), we close all remaining fixes cleanly in one unified pass:

1. **Fable 5.2 (`/home/ghost/src/elemental-desktop-spells-water`, `feat/03-water-refraction`):**
   - Fix `shaders/fire_flipbook.frag`: mask cooled soot opacity against the window solid-collider mask (preserving warm border rim, zero interior darkening across the full decay) and add a narrow 40 px interior-strip check to `tools/composite_capture.py`.
   - Fix `shaders/composite.frag`: reverse the wind slipstream UV scroll sign (`+` -> `-`) for both octaves (preserving rising fire heat haze and OpenGL Y-up normal conversion) so refraction moves forward WITH the northwest wind slash.
   - Finish Sprint 3 (`03_water_refraction` Hydromancy) runtime + `tools/replay_gesture.sh` + `tools/capture_composite.sh` (ensuring water sprites respect window bounds and forward ripple scroll signs).
   - Run Stage 2 captures (`flock /tmp/elemental-spells-gpu.lock`) for `01_fire`, `02_wind_smoke`, and `03_water_refraction`, verify all pass, and push to `origin/feat/03-water-refraction`.
2. **Astra 6.3:**
   - Perform final Stage 2 QA sign-off on `feat/03-water-refraction` across `01_fire` (soot fix), `02_wind_smoke` (slipstream direction fix), and `03_water_refraction` (Hydromancy refraction, bouncing droplets, window-top reflections, audio & performance), updating `spells/{01_fire,02_wind_smoke,03_water_refraction}/QA_REPORT.md` to **PASS**.
3. **Gemini Neon (Lead):** Merge `feat/03-water-refraction` -> `main` — completing all 4 AAA elemental desktop spells!
