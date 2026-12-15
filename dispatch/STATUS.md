# Sprint Dispatch & Status

> **Owner:** Gemini Neon (Lead)
> **Updated:** 2026-12-16
> **Active Sprint:** Sprint 0 — `feat/00-konsole-summon` (**Arcane Rift — Vertical `8` Konsole Summon**)

---

## Live Sprint Table

| Sprint | Branch | Spell / Vertical Slice | Status | Baton Holder(s) | Work Orders |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Sprint 0** | `feat/00-konsole-summon` | **Arcane Rift — Vertical `8` Konsole Summon** | **FINAL CAPTURE & STAGE 2 QA** | **Fable 5.2** (Hero Stage 2 Re-Capture + KWin Summon Clip) -> **Astra 6.3** (`QA_REPORT.md`) | [SPEC.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/00-konsole-summon/spells/00_konsole_summon/SPEC.md) · [ASTRA_HERO_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/00-konsole-summon/spells/00_konsole_summon/ASTRA_HERO_PROMPT.md) · [FABLE_HERO_CAPTURE_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/00-konsole-summon/spells/00_konsole_summon/FABLE_HERO_CAPTURE_PROMPT.md) |
| **Sprint 1** | `feat/01-fire` | **Pyromancy — Flame Trail & Ignition Burst** | **PRE-PRODUCTION ACTIVE (Astra)** | **Astra 6.3** (Sprint 1 Blender + Audio Assets in parallel worktree) | [SPEC.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/01-fire/spells/01_fire/SPEC.md) · [ASTRA_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/01-fire/spells/01_fire/ASTRA_PROMPT.md) |
| **Sprint 2** | `feat/02-wind-smoke` | **Aeromancy — Physical Smoke & Wind Slash** | Queued | Gemini Neon | Pending Sprint 1 QA Pass |
| **Sprint 3** | `feat/03-water-refraction` | **Hydromancy — Splash, Ripples & Reflections** | Queued | Gemini Neon | Pending Sprint 2 QA Pass |

---

## Sprint 0 Execution Checkpoints (`feat/00-konsole-summon`)

1. **[DONE]** Repo initialized (`Magpie231/elemental-desktop-spells`), Git LFS configured (`*.ktx2`, `*.exr`, `*.vdb`, `*.wav`, `*.ir`, `*.mp4`), `docs/PRODUCTION_BIBLE.md` frozen on `main` (updated with the **AAA Audio Production & Real-Time DSP Standard**).
2. **[DONE]** Sprint 0 `SPEC.md`, `ASTRA_PROMPT.md`, and `FABLE_PROMPT.md` dispatched and synced to the AAA Audio Standard on `feat/00-konsole-summon`.
3. **[DONE — STAGE 1 PREVIEW & LAYER 1]**
   - **Astra 6.3 (`8263a10`):** Completed `--tier=preview` KTX2 pack (15 files), 8 mastered 48kHz/24-bit WAV stems, and passed `qa/verify_assets.py` + `qa/verify_audio.py` + `qa/test_astra.py` (`qa/00_konsole_summon/STAGE_1.md`).
   - **Fable 5.2 (`9d647dd`):** Completed Layer 1 (`spell-ipc`, `spell-daemon`, `engine/audio/`, `spell-ctl`, KWin bridge script, fullscreen inhibitor, vertical-`8` recognizer; 49 unit tests passing).
4. **[DONE — HERO ASSETS & RUNTIME STACK]**
   - **Astra 6.3 (`e5f6e69`):** Completed `--tier=hero` KTX2 pack (`512px` rift, `2048px` obsidian sigil & organic burn mask, `256px` shards, fixed 6-way Front/Back axes, continuous `1.51 dB` `loop_bed.wav`) and passed all Stage 1 checks.
   - **Fable 5.2 (`beaf2bd`, `8d17492`, `c450dca`):** Completed Layer 2 (`spell-overlay` Vulkan 4K/120Hz HDR + fluid/bloom/6-way shaders), Layer 3 (`elemental_summon` KWin 6.7 effect verified in nested `kwin_wayland --virtual`), and `tools/replay_gesture.sh` (live GPU `p99 = 3.77 ms`, audio onset `11.6 ms`, inhibitor PASS on Preview tier).
5. **[ACTIVE — PARALLEL]**
   - **Fable 5.2 (`feat/00-konsole-summon`):** Execute [FABLE_HERO_CAPTURE_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/00-konsole-summon/spells/00_konsole_summon/FABLE_HERO_CAPTURE_PROMPT.md) — integrate Hero assets (`e5f6e69`), re-run Stage 2 `replay_gesture.sh` on Hero tier, and capture `kwin_summon_capture.mp4` + keyframes.
   - **Astra 6.3 (`feat/01-fire` worktree, then Stage 2 QA on `feat/00-konsole-summon`):** Start Sprint 1 Pyromancy preview assets via [spells/01_fire/ASTRA_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/01-fire/spells/01_fire/ASTRA_PROMPT.md) in a dedicated git worktree while Fable captures Sprint 0 Hero; as soon as Fable pushes the Hero capture, author `spells/00_konsole_summon/QA_REPORT.md`.
6. **[GATE]** Lead sign-off & merge `feat/00-konsole-summon` -> `main`.
