# Sprint Dispatch & Status

> **Owner:** Gemini Neon (Lead)
> **Updated:** 2026-12-16
> **Active Sprint:** Sprint 0 — `feat/00-konsole-summon` (**Arcane Rift — Vertical `8` Konsole Summon**)

---

## Live Sprint Table

| Sprint | Branch | Spell / Vertical Slice | Status | Baton Holder(s) | Work Orders |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Sprint 0** | `feat/00-konsole-summon` | **Arcane Rift — Vertical `8` Konsole Summon** | **FINAL 1-BUG FIX -> MERGE** | **Fable 5.2** (fix `capture.mp4` audio onset mux offset -> start Sprint 1 `01_fire`) | [SPEC.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/00-konsole-summon/spells/00_konsole_summon/SPEC.md) · [QA_REPORT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/00-konsole-summon/spells/00_konsole_summon/QA_REPORT.md) · [STAGE_2.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/00-konsole-summon/qa/00_konsole_summon/STAGE_2.md) |
| **Sprint 1** | `feat/01-fire` | **Pyromancy — Flame Trail & Ignition Burst** | **READY FOR FABLE (Hero Assets Approved)** | **Fable 5.2** (after Sprint 0 mux fix) | [SPEC.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/01-fire/spells/01_fire/SPEC.md) · [FABLE_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/01-fire/spells/01_fire/FABLE_PROMPT.md) |
| **Sprint 2** | `feat/02-wind-smoke` | **Aeromancy — Physical Smoke & Wind Slash** | **HERO UPGRADE ACTIVE (Astra)** | **Astra 6.3** (Preview `1ed7307` passed; executing `--tier=hero` in `/home/ghost/src/elemental-desktop-spells-wind`) | [SPEC.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/02-wind-smoke/spells/02_wind_smoke/SPEC.md) · [ASTRA_PROMPT.md](https://github.com/Magpie231/elemental-desktop-spells/blob/feat/02-wind-smoke/spells/02_wind_smoke/ASTRA_PROMPT.md) |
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
5. **[DONE — STAGE 2 INITIAL AUDIT & SPRINT 1 HERO]**
   - **Fable 5.2 (`231d027`):** Re-captured Hero Stage 2 (`p99 = 3.894 ms` GPU, `0.0 ms` idle, `20.65 ms` audio callback, `49.98 ms` inhibitor fade) + KWin Konsole summon clip (`kwin_summon_capture.mp4`).
   - **Astra 6.3 (`9e59ea7`, `ff233ee`):** Completed Sprint 0 `QA_REPORT.md` (held merge for luminous sustain remap, single-clock synchronized composite + pan/loop verification, and idle-GPU telemetry recheck) AND delivered Sprint 1 Pyromancy Hero assets (`73.96%` plume, `71.70%` burst, `0.91 dB` loop bed, blackbody LUT, heat-haze normal).
6. **[LEAD STAGE 2 ADJUDICATION (`23d4567` -> MERGE GATE)]**
   - **PASS (Engine & Visual/Audio Quality):** Live 4K/120Hz HDR GPU `p50 = 0.42 ms` / `p99 = 1.115 ms` (`<= 4.0 ms`), frame pacing `8.33 ms` median / `9.82 ms` p99, `0.0 ms` idle, luminous rift sustained cleanly through `1.00 s`, pan sweep `L-R +9.74 dB` / `R-L +7.51 dB` with 0-click `2.40 s` loop wrap, inhibitor `49.98 ms` fade + `0.0 ms` CPU, synchronized composite click-through & Konsole focus PASS.
   - **HOST-ENVIRONMENT WAIVERS (Granted by Lead — Not Engine Defects):**
     1. *PipeWire `clock.min-quantum = 1024`:* `spell-daemon` requests `128/48000` (`2.67 ms`) and hits `18.18 ms` callback hand-off (`<= 25 ms` PASS). Because the host system explicitly pins `clock.min-quantum = 1024`, do not alter host PipeWire configs; pass `audio_onset_latency <= 25 ms` + `requested_node_latency == "128/48000"`.
     2. *Host `plasmashell` 3-monitor GPU baseline (~30–44%):* With `/tmp/elemental-spells-gpu.lock` held and zero Blender bakes running, live GPU `p99 = 1.115 ms` and `9.82 ms` frame pacing already crush budget. Replace the `gpu_busy_percent <= 5%` preflight gate with lock-held + zero concurrent Blender processes.
   - **ONLY REMAINING SPRINT 0 FIX (Fable 5.2):** Fix the 4K offscreen `capture.mp4` audio onset mux offset in `tools/replay_gesture.sh` (so `capture.mp4` anchors audio to the detected onset sample instead of `1.866 s` release tail), re-mux/verify `capture.mp4`, push to `origin/feat/00-konsole-summon` -> Lead merges Sprint 0 to `main`!
7. **[ACTIVE — PARALLEL]**
   - **Fable 5.2:** Fix `capture.mp4` onset mux offset on `feat/00-konsole-summon` + push, then immediately start Sprint 1 (`01_fire`) in `/home/ghost/src/elemental-desktop-spells-fire` (`spells/01_fire/FABLE_PROMPT.md`).
   - **Astra 6.3:** Complete Sprint 2 Aeromancy `--tier=hero --seed=4401` in `/home/ghost/src/elemental-desktop-spells-wind` (fixing the subtle rounded-square tile fade silhouette on `wind_slash` frames `41–56` with an organic radial falloff), verify Stage 1, and push to `origin/feat/02-wind-smoke`.
