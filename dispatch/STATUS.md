# Sprint Dispatch & Status

> **Owner:** Gemini Neon (Lead)
> **Updated:** 2026-12-16
> **Active Sprint:** Sprint 0 — `feat/00-konsole-summon` (**Arcane Rift — Vertical `8` Konsole Summon**)

---

## Live Sprint Table

| Sprint | Branch | Spell / Vertical Slice | Status | Baton Holder(s) | Work Orders |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Sprint 0** | `feat/00-konsole-summon` | **Arcane Rift — Vertical `8` Konsole Summon** | **IN PROGRESS (Preview Stage 1 Passed; Hero Upgrade + Overlay/KWin Active)** | **Astra 6.3** (Sprint 0 `--tier=hero` Look-Dev Upgrade) & **Fable 5.2** (`spell-overlay`, `shaders/`, `kwin_effect/`, `replay_gesture.sh`) | [SPEC.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/00-konsole-summon/spells/00_konsole_summon/SPEC.md) · [ASTRA_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/00-konsole-summon/spells/00_konsole_summon/ASTRA_PROMPT.md) · [ASTRA_HERO_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/00-konsole-summon/spells/00_konsole_summon/ASTRA_HERO_PROMPT.md) · [FABLE_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/00-konsole-summon/spells/00_konsole_summon/FABLE_PROMPT.md) |
| **Sprint 1** | `feat/01-fire` | **Pyromancy — Flame Trail & Ignition Burst** | Queued | Gemini Neon | Pending Sprint 0 QA Pass |
| **Sprint 2** | `feat/02-wind-smoke` | **Aeromancy — Physical Smoke & Wind Slash** | Queued | Gemini Neon | Pending Sprint 1 QA Pass |
| **Sprint 3** | `feat/03-water-refraction` | **Hydromancy — Splash, Ripples & Reflections** | Queued | Gemini Neon | Pending Sprint 2 QA Pass |

---

## Sprint 0 Execution Checkpoints (`feat/00-konsole-summon`)

1. **[DONE]** Repo initialized (`Magpie231/elemental-desktop-spells`), Git LFS configured (`*.ktx2`, `*.exr`, `*.vdb`, `*.wav`, `*.ir`, `*.mp4`), `docs/PRODUCTION_BIBLE.md` frozen on `main` (updated with the **AAA Audio Production & Real-Time DSP Standard**).
2. **[DONE]** Sprint 0 `SPEC.md`, `ASTRA_PROMPT.md`, and `FABLE_PROMPT.md` dispatched and synced to the AAA Audio Standard on `feat/00-konsole-summon`.
3. **[DONE — STAGE 1 PREVIEW & LAYER 1]**
   - **Astra 6.3 (`8263a10`):** Completed `--tier=preview` KTX2 pack (15 files), 8 mastered 48kHz/24-bit WAV stems, and passed `qa/verify_assets.py` + `qa/verify_audio.py` + `qa/test_astra.py` (`qa/00_konsole_summon/STAGE_1.md`).
   - **Fable 5.2 (`9d647dd`):** Completed Layer 1 (`spell-ipc`, `spell-daemon`, `engine/audio/`, `spell-ctl`, KWin bridge script, fullscreen inhibitor, vertical-`8` recognizer; 49 unit tests passing).
4. **[ACTIVE — PARALLEL]**
   - **Astra 6.3:** Execute [ASTRA_HERO_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/00-konsole-summon/spells/00_konsole_summon/ASTRA_HERO_PROMPT.md) — fix swapped `Front`/`Back` 6-way lightmap axes in `common_rig.py`, tighten `rift_vortex` framing & high-vorticity sustain, upgrade `sigil_eight` (`2048px` obsidian/titanium + roughness variation + 6–8 runes) and `rift_burn_mask` (organic vertical tear), fix `loop_bed.wav` `100–700 Hz` continuity, bake & verify `--tier=hero`.
   - **Fable 5.2:** Complete Layer 2 (`engine/spell-overlay/` + `shaders/`), Layer 3 (`kwin_effect/`), and `tools/replay_gesture.sh`, then capture `qa/00_konsole_summon/capture.mp4` + keyframes.
5. **[NEXT]** Stage 2 Look-Dev Audit: Astra inspects Fable's `capture.mp4` + keyframes and authors `spells/00_konsole_summon/QA_REPORT.md`.
6. **[GATE]** Lead sign-off & merge `feat/00-konsole-summon` -> `main`.
