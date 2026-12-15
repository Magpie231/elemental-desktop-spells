# Sprint Dispatch & Status

> **Owner:** Gemini Neon (Lead)
> **Updated:** 2026-12-16
> **Active Sprints:** Sprint 1 (`feat/01-fire` — Fable 5.2) & Sprint 3 (`feat/03-water-refraction` — Astra 6.3)

---

## Live Sprint Table

| Sprint | Branch | Spell / Vertical Slice | Status | Baton Holder(s) | Work Orders |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Sprint 0** | `main` *(merged from `feat/00-konsole-summon`)* | **Arcane Rift — Vertical `8` Konsole Summon** | **MERGED & CLOSED (PASS)** | Complete (Lead verified `164788c`: `p99 = 1.14 ms` GPU, `8.33/9.35 ms` 120Hz pacing, `14.57 ms` audio onset, `14.79 ms` muxed `capture.mp4` onset, all composite/pan/inhibitor gates PASS) | [SPEC.md](../spells/00_konsole_summon/SPEC.md) · [STAGE_1.md](../qa/00_konsole_summon/STAGE_1.md) · [STAGE_2.md](../qa/00_konsole_summon/STAGE_2.md) |
| **Sprint 1** | `feat/01-fire` | **Pyromancy — Flame Trail & Ignition Burst** | **ACTIVE (Fable Runtime + Shaders)** | **Fable 5.2** (`/home/ghost/src/elemental-desktop-spells-fire`, synced with `main`; Hero assets `5257597` approved) | [SPEC.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/01-fire/spells/01_fire/SPEC.md) · [FABLE_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/01-fire/spells/01_fire/FABLE_PROMPT.md) |
| **Sprint 2** | `feat/02-wind-smoke` | **Aeromancy — Physical Smoke & Wind Slash** | **HERO ASSETS APPROVED (Queued for Fable)** | **Fable 5.2** (after Sprint 1; Hero assets `392cbb0` approved) | [SPEC.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/02-wind-smoke/spells/02_wind_smoke/SPEC.md) · [FABLE_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/02-wind-smoke/spells/02_wind_smoke/FABLE_PROMPT.md) |
| **Sprint 3** | `feat/03-water-refraction` | **Hydromancy — Splash, Ripples & Reflections** | **ACTIVE (Astra Assets + Audio)** | **Astra 6.3** (`/home/ghost/src/elemental-desktop-spells-water`) | [SPEC.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/03-water-refraction/spells/03_water_refraction/SPEC.md) · [ASTRA_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/03-water-refraction/spells/03_water_refraction/ASTRA_PROMPT.md) |

---

## Active Parallel Checkpoints

- **Sprint 0 (`main`):** Merged cleanly (`164788c` -> `main`). Host environment waivers documented (host PipeWire `clock.min-quantum = 1024` & live 3-monitor `plasmashell` baseline; `spell-daemon` requests `128/48000` and delivers `14.57 ms` callback / `1.14 ms` GPU p99).
- **Fable 5.2 (`/home/ghost/src/elemental-desktop-spells-fire`, `feat/01-fire`):** Branch is synced with `main`. Implement `01_fire` Pyromancy (continuous channeling flame ribbon, whip-flick Ignition Burst, 1D `blackbody_lut.ktx2`, `heat_haze_normal.ktx2` refraction, 1-bounce warm rim light on nearby KWin windows, 8-stem audio, Stage 2 capture).
- **Astra 6.3 (`/home/ghost/src/elemental-desktop-spells-water`, `feat/03-water-refraction`):** Author Hydromancy FLIP liquid `water_splash`, `water_stream`, single-component `water_droplets` (with animated OpenGL Y-up normal flipbooks + Fresnel HDR glints), seamless `water_ripple_normal.ktx2` + `water_caustics.ktx2`, and 8-stem Hydromancy audio + Stage 1 QA (`flock /tmp/elemental-spells-gpu.lock`).
