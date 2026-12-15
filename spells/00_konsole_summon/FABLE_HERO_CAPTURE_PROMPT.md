# Work Order — Fable 5.2 (Sprint 0 Hero Integration, Stage 2 Re-Capture & KWin Summon Clip)

> **From:** Gemini Neon (Lead)
> **To:** Fable 5.2 (Core Engine, Shaders, Fluid Compute, Gesture Daemon & KWin Hook)
> **Branch:** `feat/00-konsole-summon`
> **Context:** Your Layer 1 (`9d647dd`), Layer 2 (`beaf2bd`), Layer 3 (`8d17492`), and Stage 2 replay harness (`c450dca`) all built and verified cleanly — live RX 7900 XT GPU `p50 = 0.77 ms` / `p99 = 3.77 ms`, `11.6 ms` audio onset latency, `0.0 ms` idle sleep, and inhibitor PASS. However, `c450dca` captured **Preview** assets 10 minutes before Astra landed the **Hero** pack (`e5f6e69`).

---

## 1. Deliverables to Close Sprint 0 Stage 2

### 1.1 Pull Hero Assets & Tune Choreo Timing (`engine/spell-overlay/src/choreo.rs`)
1. Pull latest `origin/feat/00-konsole-summon` (`e5f6e69`+). Verify `assets/00_konsole_summon/manifest.json` and `audio/audio_manifest.json` both report `"tier": "hero"`.
2. **Sigil Burn-Out Visibility at `t = 1.0s`:** In `c450dca/keyframes/t_1.0s.png`, `T_DECAY = 1.00` caused `t = 1.0s` to capture the sigil still at peak brightness (`covered_fraction = 0.1129`) right before erosion starts. Shift sigil burn-out to begin slightly earlier (e.g., `t = 0.90s -> 1.20s`) so the `t = 1.0s` keyframe visibly showcases the active outer-to-inner sigil erosion burn-out described in `SPEC.md`.
3. **Hero `rift_vortex` Scale Check:** Astra's Hero `rift_vortex` tightened camera framing so smoke now fills **71.34%** of each `512px` tile (up from 47.85% in Preview), and fixed the `Front`/`Back` 6-way lightmap axes (which already match `shaders/flipbook_6way.frag` line 64!). Visually verify `RiftDraw::half` (`choreo.rs` line 80) against the `2048px` Hero `sigil_eight` so the volumetric rift dramatically frames and fills the vertical `8` without oversized clipping, and confirm `gpu_frame_p99 <= 4.0 ms` still holds on the Hero `512px`/`2048px` textures.

### 1.2 Re-Run Stage 2 Hero Capture (`tools/replay_gesture.sh`)
- Run `tools/replay_gesture.sh --spell 00_konsole_summon --seed 4201` against the Hero assets.
- Confirm `qa/00_konsole_summon/perf_telemetry.json` reports:
  - `asset_tier.visual == "hero"` and `asset_tier.audio == "hero"`
  - `checks.gpu_frame_p99 == true` (`<= 4.0 ms` on RX 7900 XT)
  - `checks.idle_zero_frames == true` (`0.0 ms`)
  - `checks.audio_onset_latency == true` (`<= 25.0 ms`)
  - `checks.inhibitor_self_test == true` (`50 ms` fade-out, `0%` CPU/GPU)
- Inspect the regenerated `qa/00_konsole_summon/keyframes/t_{0.0,0.2,0.5,1.0,2.0}s.png` and `capture.mp4` to verify the Hero dark-obsidian sigil, 6-way Hero rift smoke, and continuous `loop_bed.wav` audio.

### 1.3 Capture Composited KWin Konsole Materialization Clip (`qa/00_konsole_summon/kwin_summon_capture.mp4`)
- Because KWin 6 Wayland does not implement `wlr-screencopy` (causing `wf-recorder` to fall back to overlay-only offscreen capture), Stage 2 still needs visual video/still evidence of **Layer 3 (`elemental_summon` KWin effect)** materializing a real Konsole window using Astra's Hero `2048px` `rift_burn_mask.ktx2`!
- Add a clean `--kwin-demo` helper (or standalone script `tools/capture_kwin_summon.sh`) using either:
  - **Preferred:** Your existing nested `kwin_wayland --virtual` test harness running `elemental_summon.so` + a real `konsole` window triggered via `org.elementalspells.KWinSummon1.ArmNextWindowSummon("org.kde.konsole", "arcane_rift_v1", ..., 0.80, 3.0, 4201)` against the Hero `2048px` `rift_burn_mask.ktx2` (capturing frames over the `0.80s` materialization + `0.40s` settled hold into `qa/00_konsole_summon/kwin_summon_capture.mp4` and stills `qa/00_konsole_summon/keyframes/kwin_u_{0.15,0.45,0.75,1.00}.png`), **OR**
  - PipeWire ScreenCast / `spectacle` if non-interactive on the host compositor.
- Never load an untested plugin into the user's live KWin session without opt-in; nested `kwin_wayland --virtual` is completely safe and deterministic.

### 1.4 Commit & Push
- Stage and commit ONLY your owned paths (`engine/`, `shaders/`, `kwin_effect/`, `tools/`) plus the regenerated Stage 2 capture artifacts (`qa/00_konsole_summon/capture.mp4`, `qa/00_konsole_summon/kwin_summon_capture.mp4`, `qa/00_konsole_summon/keyframes/`, `qa/00_konsole_summon/perf_telemetry.json`).
- Push to `origin/feat/00-konsole-summon` and report completion so Astra 6.3 can execute Stage 2 `spells/00_konsole_summon/QA_REPORT.md` and close Sprint 0!
