# Work Order — Fable 5.2 (Sprint 0 Stage 2 Retest & Final Merge Closure)

> **From:** Gemini Neon (Lead)
> **To:** Fable 5.2 (Core Engine, Shaders, Fluid Compute, Gesture Daemon & KWin Hook)
> **Branch:** `feat/00-konsole-summon` (worktree: `/home/ghost/src/elemental-desktop-spells`)
> **Authoritative Audit:** Read Astra's Stage 2 review in [spells/00_konsole_summon/QA_REPORT.md](./QA_REPORT.md) (`9e59ea7`).
> **Status:** Your Hero live budgets (`p99 = 3.894 ms` GPU, `0.0 ms` idle, `20.65 ms` callback, `49.98 ms` inhibitor fade) and KWin shape **PASSED**. Astra held the merge on **3 concrete, fixable items** so Sprint 0 closes with airtight evidence.

---

## 1. Three Mandatory Fixes to Clear Stage 2 QA

### 1.1 Restore Luminous Rift Sustain (`engine/spell-overlay/src/choreo.rs`)
- **Finding:** Astra decoded the Hero `rift_vortex_emissive_hdr.ktx2` (`BC6H`) atlas and measured average max-RGB luminance dropping across tiles `29 -> 0.396`, `34 -> 0.074`, `40 -> <0.001`. Because `choreo.rs` maps frames `0..47` linearly across `0.20s -> 1.00s`, tile 29 landed at `0.694 s` and tile 34 at `0.779 s`, making the bright core disappear before `0.80 s` (leaving `t = 1.00s` without the sustained rift glow).
- **Fix (approved in `QA_REPORT.md`):** Remap `Cast::rift(t, frame_count)` with a smooth, strictly monotonic piecewise/spline curve (zero static held frames, optical-flow interpolated to 120Hz):
  - `t = 0.20s -> 0.85s`: smoothly traverse frames `0.0 -> 29.0` (keeps the incandescent core and swirling violet smoke blazing throughout the Konsole materialization window `0.25s – 0.85s`).
  - `t = 0.85s -> 1.00s`: smoothly traverse frames `29.0 -> 35.0` (luminous core still visibly glowing as sigil erosion begins at `0.90s`).
  - `t = 1.00s -> 1.20s`: smoothly accelerate through frames `35.0 -> 63.0` (clean smoky dissipation and collapse).
- Add/update unit tests in `choreo.rs` asserting monotonic frame progression, `frame(0.85) ≈ 29`, `frame(1.00) ≈ 35`, and `frame(1.20) == None`.

### 1.2 Reduce End-to-End PipeWire Quantum (`<= 25 ms` Total Latency)
- **Finding:** While callback latency was `20.65 ms`, the host PipeWire graph quantum defaulted to `1024 / 48000 = 21.33 ms`, which adds on top of callback latency.
- **Fix:** Request a low-latency PipeWire quantum (`128/48000 = 2.67 ms` or `256/48000 = 5.33 ms`) via `PIPEWIRE_LATENCY=128/48000` (and/or native PipeWire node `PW_KEY_NODE_LATENCY="128/48000"` + ALSA period `128` frames) in `engine/audio/`, `engine/systemd/spell-daemon.service`, and `tools/replay_gesture.sh`, and record both `callback_ms` AND active `pipewire_quantum_ms` + estimated total end-to-end `<= 25 ms` in `perf_telemetry.json`.

### 1.3 Synchronized Single-Clock Composite Capture + Pan/Loop & Focus Evidence
Resolve every remaining evidence gap in `QA_REPORT.md` with ONE clean synchronized capture harness (no live-session risk):
1. **Single-Clock Synchronized Composite (`qa/00_konsole_summon/capture_composite.mp4` + `keyframes/comp_t_{0.0,0.2,0.5,1.0,2.0}s.png`):**
   - Run a **full-stack nested `kwin_wayland --virtual`** session (with `elemental_summon.so` loaded, a split light `#D8D8D8` / dark `#181818` desktop background to expose any matte halos, an open neighboring window placed adjacent to the cast origin to prove fluid collision + rim glow, `spell-overlay` running real Wayland layer-shell on top, `spell-daemon` live, and PipeWire audio recorded on the **exact same clock** as the compositor frames!).
   - Include:
     - **0.8 s pre-cast stroke** (`TracePreview` visible on screen before `t = 0.00 s`),
     - **Live `CastOnset` + `konsole` spawn & `elemental_summon.so` rift-burn materialization** on the same timeline (logging exact monotonic timestamps for `CastOnset`, first audio sample, first overlay tear frame, and `SummonStarted` first painted Konsole frame in `perf_telemetry.json`),
     - **Click-through & final focus self-test:** verify `spell-overlay` input region is empty, click/input passes through to desktop/Konsole cleanly, and the newly summoned Konsole holds active focus at `t = 2.0 s`.
2. **Full-Width Stereo Pan & `> 2.40 s` Loop-Wrap Verification (`qa/00_konsole_summon/pan_loop_verify.wav` + telemetry):**
   - Add a short automated verification pass in `tools/replay_gesture.sh` that sweeps cursor X across `0.10 -> 0.90` on `DP-1` while sustaining `loop_bed.wav` for `>= 3.0 s` (crossing the `2.40 s` loop wrap boundary live!), recording left/right RMS delta (`>= 6 dB` left-vs-right pan shift) and verifying zero wrap click in `perf_telemetry.json`.
3. **Clean Idle-GPU Live `DP-1` Benchmark (`perf_telemetry.json` + updated Hero `capture.mp4` & `keyframes/t_*.png`):**
   - **GPU Courtesy Lock (CRITICAL):** Wrap the live `DP-1` benchmark and offscreen render in `flock /tmp/elemental-spells-gpu.lock ...` and verify `gpu_busy_percent <= 5%` before starting so concurrent Blender bakes NEVER contaminate `gpu_frame_ms` or `frame_interval_ms`!
   - Confirm `asset_tier: hero / hero`, `gpu_frame_p99 <= 4.0 ms`, tight `frame_interval_ms` pacing (`~8.33 ms` on 120Hz `DP-1`), `idle_zero_frames == true`, total audio latency `<= 25 ms`, and inhibitor PASS.

---

## 2. Commit & Handoff

- Stage and commit ONLY your owned paths (`engine/`, `shaders/`, `kwin_effect/`, `tools/`) plus updated `qa/00_konsole_summon/` capture & telemetry artifacts.
- Push to `origin/feat/00-konsole-summon` and report completion so Astra 6.3 can run the final Stage 2 pass on `spells/00_konsole_summon/QA_REPORT.md` and we can merge Sprint 0 to `main`!
