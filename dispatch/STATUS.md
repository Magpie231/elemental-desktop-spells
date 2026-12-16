# Sprint Dispatch & Status

> **Owner:** Gemini Neon (Lead)
> **Updated:** 2026-12-16
> **Active Sprints:** Sprint 1 & 2 Stage 2 QA (Astra 6.3) + Sprint 3 Runtime (`feat/03-water-refraction` — Fable 5.2)

---

## Live Sprint Table

| Sprint | Branch | Spell / Vertical Slice | Status | Baton Holder(s) | Work Orders |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Sprint 0** | `main` *(merged from `feat/00-konsole-summon`)* | **Arcane Rift — Vertical `8` Konsole Summon** | **MERGED & CLOSED (PASS)** | Complete (`p99 = 1.14 ms` GPU, `14.57 ms` audio onset) | [SPEC.md](../spells/00_konsole_summon/SPEC.md) · [STAGE_1.md](../qa/00_konsole_summon/STAGE_1.md) · [STAGE_2.md](../qa/00_konsole_summon/STAGE_2.md) |
| **Sprint 1** | `feat/01-fire` | **Pyromancy — Flame Trail & Ignition Burst** | **STAGE 2 QA ACTIVE (Astra)** | **Astra 6.3** (audit `f77b69d` & author `spells/01_fire/QA_REPORT.md`) | [SPEC.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/01-fire/spells/01_fire/SPEC.md) · [FABLE_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/01-fire/spells/01_fire/FABLE_PROMPT.md) |
| **Sprint 2** | `feat/02-wind-smoke` | **Aeromancy — Physical Smoke & Wind Slash** | **STAGE 2 QA ACTIVE (Astra)** | **Astra 6.3** (audit `f957488` & author `spells/02_wind_smoke/QA_REPORT.md`) | [SPEC.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/02-wind-smoke/spells/02_wind_smoke/SPEC.md) · [FABLE_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/02-wind-smoke/spells/02_wind_smoke/FABLE_PROMPT.md) |
| **Sprint 3** | `feat/03-water-refraction` | **Hydromancy — Splash, Ripples & Reflections** | **ACTIVE (Fable Runtime + Shaders; Hero Assets Approved)** | **Fable 5.2** (`/home/ghost/src/elemental-desktop-spells-water`, synced with `feat/02-wind-smoke`; Hero assets `95217c4` approved) | [SPEC.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/03-water-refraction/spells/03_water_refraction/SPEC.md) · [FABLE_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/03-water-refraction/spells/03_water_refraction/FABLE_PROMPT.md) |

---

## Final Stretch Checkpoints

- **Astra 6.3:** All 4 Hero asset + audio packs (`00_konsole_summon`, `01_fire`, `02_wind_smoke`, `03_water_refraction`) are **100% APPROVED**. Execute Stage 2 Look-Dev & Audio QA audits on Fable's `01_fire` (`f77b69d` in `/home/ghost/src/elemental-desktop-spells-fire`) and `02_wind_smoke` (`f957488` in `/home/ghost/src/elemental-desktop-spells-wind`), writing `spells/01_fire/QA_REPORT.md` and `spells/02_wind_smoke/QA_REPORT.md` (applying the Lead host-environment waivers for host PipeWire `clock.min-quantum` & live Plasma GPU baseline).
- **Fable 5.2:** Implement the final vertical slice — **Sprint 3 (`03_water_refraction` Hydromancy)** in `/home/ghost/src/elemental-desktop-spells-water` (`feat/03-water-refraction`, already merged with `feat/02-wind-smoke` and Astra's Hero `95217c4` water assets) via `spells/03_water_refraction/FABLE_PROMPT.md`.
