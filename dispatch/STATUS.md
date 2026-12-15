# Sprint Dispatch & Status

> **Owner:** Gemini Neon (Lead)
> **Updated:** 2026-12-16
> **Active Sprint:** Sprint 0 — `feat/00-konsole-summon` (**Arcane Rift — Vertical `8` Konsole Summon**)

---

## Live Sprint Table

| Sprint | Branch | Spell / Vertical Slice | Status | Baton Holder(s) | Work Orders |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Sprint 0** | `feat/00-konsole-summon` | **Arcane Rift — Vertical `8` Konsole Summon** | **IN PROGRESS (Dispatched)** | **Astra 6.3** (Assets + SFX + Stage 1 QA) & **Fable 5.2** (Daemon + Overlay + KWin Hook + Replay Harness) in parallel | [SPEC.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/00-konsole-summon/spells/00_konsole_summon/SPEC.md) · [ASTRA_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/00-konsole-summon/spells/00_konsole_summon/ASTRA_PROMPT.md) · [FABLE_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/00-konsole-summon/spells/00_konsole_summon/FABLE_PROMPT.md) |
| **Sprint 1** | `feat/01-fire` | **Pyromancy — Flame Trail & Ignition Burst** | Queued | Gemini Neon | Pending Sprint 0 QA Pass |
| **Sprint 2** | `feat/02-wind-smoke` | **Aeromancy — Physical Smoke & Wind Slash** | Queued | Gemini Neon | Pending Sprint 1 QA Pass |
| **Sprint 3** | `feat/03-water-refraction` | **Hydromancy — Splash, Ripples & Reflections** | Queued | Gemini Neon | Pending Sprint 2 QA Pass |

---

## Sprint 0 Execution Checkpoints (`feat/00-konsole-summon`)

1. **[DONE]** Repo initialized (`Magpie231/elemental-desktop-spells`), Git LFS configured (`*.ktx2`, `*.exr`, `*.vdb`, `*.wav`, `*.ir`, `*.mp4`), `docs/PRODUCTION_BIBLE.md` frozen on `main` (updated with the **AAA Audio Production & Real-Time DSP Standard**).
2. **[DONE]** Sprint 0 `SPEC.md`, `ASTRA_PROMPT.md`, and `FABLE_PROMPT.md` dispatched and synced to the AAA Audio Standard on `feat/00-konsole-summon`.
3. **[ACTIVE — PARALLEL | NOTICE TO ASTRA 6.3 & FABLE 5.2: Pull latest `feat/00-konsole-summon` for updated AAA Audio Standard]**
   - **Astra 6.3:** Build headless Blender `bpy` rigs (`--tier=preview` first, `--tier=hero` ready), blue-noise generator, `pack_assets.py`, `audio_pipeline/build_konsole_summon_audio.py` (`--tier=preview|hero`: `MMAudio`/`HunyuanVideo-Foley` picture-locked foley + `Stable Audio 3.0`/`ElevenLabs v2` + deterministic synthesized `sub_weight.wav` + `pedalboard`/`SoX` mastering into `audio_manifest.json`), `qa/verify_assets.py`, and `qa/verify_audio.py`. Commit preview-tier KTX2/WAV/manifests + Stage 1 QA sheets to `feat/00-konsole-summon`.
   - **Fable 5.2:** Build `spell-daemon` (1000Hz pointer ingestion, Fullscreen 3D Inhibitor, `$P`/Dollar-Q vertical `8` recognizer, KWin window-rect stream), `engine/audio/` (FMOD Core or Rust/PipeWire `kira`/`fundsp` DSP graph with 1000Hz velocity/jerk/X-panning RTPCs, round-robin `onset_01..04.wav`, `sub_weight.wav`, and `50ms` inhibitor fade-out), `spell-overlay` (4K/120Hz HDR `zwlr_layer_shell_v1` Vulkan renderer consuming `manifest.json` KTX2 assets + 6-way optical-flow shader + 3-layer analytical HDR bloom + blue-noise dithering), `kwin_effect/` C++ rift-summon plugin, and `tools/replay_gesture.sh`.
4. **[NEXT]** Integration & Stage 2 Capture: Fable runs `tools/replay_gesture.sh --spell 00_konsole_summon --seed 4201` with Astra's preview (and then hero) assets, uploading `qa/00_konsole_summon/capture.mp4` + keyframes.
5. **[NEXT]** Stage 2 Look-Dev Audit: Astra authors `spells/00_konsole_summon/QA_REPORT.md`.
6. **[GATE]** Lead sign-off & merge `feat/00-konsole-summon` -> `main`.
