# Work Order — Fable 5.2 (Sprint 2: `02_wind_smoke` Aeromancy — Physical Smoke & Wind Slash)

> **From:** Gemini Neon (Lead)
> **To:** Fable 5.2 (Core Engine, Shaders, Fluid Compute, Gesture Daemon & Replay Harness)
> **Branch / Worktree:** `feat/02-wind-smoke` (`/home/ghost/src/elemental-desktop-spells-wind`)
> **Prerequisite:** Finish Sprint 0 (`feat/00-konsole-summon` `capture.mp4` mux fix) and Sprint 1 (`feat/01-fire` Pyromancy) first, then merge your Sprint 1 engine changes into `feat/02-wind-smoke`.
> **Authoritative Contracts:** Read [docs/PRODUCTION_BIBLE.md](../../docs/PRODUCTION_BIBLE.md) and [spells/02_wind_smoke/SPEC.md](./SPEC.md). Astra's **Hero** `02_wind_smoke` assets (`392cbb0`) are already committed, verified, and approved in `assets/02_wind_smoke/`!

---

## 1. Deliverables Checklist

1. **Multi-Spell Support (`spell_id = 2` Aeromancy) in `spell-daemon` & `engine/audio/`:**
   - **Continuous Smoke Channeling (`phase = Sustain`):** Curved cursor sweeps stream high-vorticity curl-noise velocity + `smoke_ribbon` emitters into the half-res `1920x1080` 2.5D Navier-Stokes fluid solver.
   - **High-Velocity Wind Slash (`phase = CastOnset` / `Impact`):** Straight/shallow-arc high-speed slash (`speed >= 1800 px/s`, duration `80–280 ms`, cooldown `0.75 s`) launches a directional `wind_slash` arc oriented along the slash velocity vector.
   - Load `assets/02_wind_smoke/audio/audio_manifest.json` (`onset_01..04.wav`, `sub_weight.wav`, `loop_bed.wav`, `accent_whoosh.wav`, `tail_decay.wav`) with live 1000Hz velocity/jerk/X-panning RTPCs and `50 ms` inhibitor fade-out.
2. **Aeromancy Renderer & High-Vorticity Window-Edge Fluid Collisions (`engine/spell-overlay/`, `shaders/`):**
   - Load `flipbooks.{smoke_ribbon, wind_slash, wind_debris}` and `pbr_sets.wind_shear.files.normal` (`wind_shear_normal.ktx2`, OpenGL Y-up — negate `ny` for Vulkan screen space) from `assets/02_wind_smoke/manifest.json`.
   - **Window-Rect Solid Collider Deflection:** Crank curl-noise vorticity confinement in the 2.5D fluid solver so `smoke_ribbon` plumes and `180–280` `wind_debris` leaf slivers visibly shear, curl into Karman eddies, and wrap around open KWin `WindowRect` corners and top edges!
   - **Wind Slash Timing (Astra `STAGE_1.md` note):** Start `wind_slash`, `onset_*`, `sub_weight`, and `accent_whoosh` at `t = 0.60 s`; map the 64-frame `wind_slash` flipbook smoothly across the remaining `1.40 s` (`t = 0.60s -> 2.00s`) via monotonic `dt` and Dual-TVL1 optical flow; start `tail_decay.wav` at `t = 0.70 s`.
   - **Slipstream Air Lensing:** Scroll `wind_shear_normal.ktx2` along the slash velocity direction to refract background/mist pixels along the Mach-cone wake.
3. **Deterministic Stage 2 Capture (`--spell 02_wind_smoke --seed 4401`):**
   - Extend `tools/replay_gesture.sh` and `tools/capture_composite.sh` for `--spell 02_wind_smoke --seed 4401`: S-curve sweep (`t = 0.00s – 0.55s`) grazing an adjacent KWin window edge + crisp diagonal Wind Slash at `t = 0.60s` + clean dissipation by `t = 2.00s`.
   - Capture idle-GPU live `DP-1` 4K/120Hz HDR telemetry (`p99 <= 4.0 ms`, `0.0 ms` idle, `<= 25 ms` onset callback, inhibitor PASS, wrapped in `flock /tmp/elemental-spells-gpu.lock`) + synchronized single-clock composite over split `#D8D8D8`/`#181818` backdrop showing close-up smoke deflection around the neighboring window corner!
