# Pyromancy · Stage 2 QA

**FAIL — hold for window collision.** A patch of soot visibly darkens the neighboring window after the bright burst recedes. The automated whole-window average hides this local defect. The rim, trail, ignition, mix, performance and manual inhibitor pass.

Astra reviewed [Fable’s Hero run](https://github.com/Magpie231/elemental-desktop-spells/commit/f77b69d35649e6a541bf4703e94a39c7e50fa911) on 16 December 2026, seed 4301. [Telemetry](../../qa/01_fire/perf_telemetry.json) measures live DP-1 HDR performance. The [4K reference](../../qa/01_fire/capture.mp4) renders the overlay over black in SDR at a fixed 120 Hz with a stand-in collider. The [nested KWin composite](../../qa/01_fire/capture_composite.mp4) records a real neighboring window over light and dark backgrounds at 1080p SDR. Still labels use trail time. Movie timestamps below use file time.

## Visual and interaction review

| Criterion | Verdict and evidence |
| --- | --- |
| Trail and heat | **PASS.** From [start](../../qa/01_fire/keyframes/comp_t_0.0s.png) through [0.20 s](../../qa/01_fire/keyframes/comp_t_0.2s.png) and [0.50 s](../../qa/01_fire/keyframes/comp_t_0.5s.png), amber knots follow the S-curve and fade into irregular charcoal wisps. No rectangular matte or dark outline tracks the tile boundary. The [transparent-layer fallback](../../shaders/composite.frag) distorts the spell layers. Wallpaper refraction is outside this capture. |
| Ignition and cooling | **PASS.** The 1 kHz replay fired at 0.696 s against 0.700 s. A distinct white head forms at [0.80 s](../../qa/01_fire/keyframes/comp_t_0.8s.png). At [1.00 s](../../qa/01_fire/keyframes/t_1.0s.png) fine cinders separate from the core. The center loses some detail in SDR, then cools through amber and red. [2.00 s](../../qa/01_fire/keyframes/comp_t_2.0s.png) matches the starting desktop. |
| Rim and input | **PASS.** At 0.78 s, warmth rose 41.11 code values along the left border versus zero in the nearby backdrop strip. The mapped overlay passed a click through at 310.17 ms and the neighbor retained focus at 1998.81 ms. |
| Smoke deflection | **FAIL.** At composite file time 1.433–1.717 s a dark patch persists just inside the left edge of the gray client. It remains after the bright lobe withdraws. The late whole-window scores of 0.242 and 0.183 alone cannot establish an untouched interior. |

### Reproduce the collision finding

Decode the composite to 8-bit RGB. Subtract frame 0 from each frame in signed arithmetic and average the three channel differences per pixel. At zero-based frame **95** (1.583 s), inspect rows 270–649 and columns 1240–1399. The window starts at x = 1228.

- **3,396 pixels** darken by more than 10 levels. The patch reaches **49 px** inside the window. The largest drop is 32.7 levels at (1240, 452).
- The first 40 columns of that region average −5.40 levels. The control strip at x = 1320–1359 stays unchanged. The mean absolute difference over the harness's large interior region is only 0.286.
- The [fluid projection](../../shaders/fluid_project.comp) rejects flow into walls. The [thermal sprite pass](../../shaders/fire_flipbook.frag) still draws cooled coverage without a window mask. Isolate sprite soot from fluid dye on retest.

**Retest for Fable.** Preserve the thin warm rim and stop cooled opacity at the window boundary. Repeat seed 4301 and check a narrow interior strip through the full decay, alongside the existing full-window metric. Include a close view of the plume rolling along the edge.

## Sound and performance

| Criterion | Verdict and measurement |
| --- | --- |
| Impact sync | **PASS under the Lead waiver.** The callback took 17.68 ms against 25 ms with a 128/48000 request. The 4K mux hit at 0.7137 s. Independently correlating decoded 20–80 Hz audio with the sub master places it at 0.7134 s (r = 0.9992). Nested picture submission trails mixer onset by 5.84 ms. |
| Filter and low end | **PASS.** The cutoff follows repeated acceleration, reaching 18 kHz at 0.648 s, then 3.31 kHz at 0.948 s, 819 Hz at 1.087 s and 400 Hz at 1.246 s. In the decoded 4K stereo mix, 20–80 Hz RMS falls from −12.0 dBFS at 50–250 ms after impact to −87.2 dBFS at 940–1040 ms. The latter window retains −43.8 dBFS at 100–700 Hz. The release clears. |
| [Pan and loop](../../qa/01_fire/pan_loop_verify.wav) | **PASS.** The 3.15 s sustain crossed the 2.40 s wrap once. Endpoint advantages were 10.71 dB left and 7.93 dB right. Independent 200 ms windows moved smoothly across center. The largest mono step was 8.59 times local 40 ms RMS step, within the source crackle maximum of 8.65 and below the harness limit of 10.81. |
| GPU, pacing and idle | **PASS for cost.** Across 468 live 3840 × 2160 HDR frames, GPU p99 was 1.67 ms and max 1.72 ms against 4 ms. Median frame interval was 8.34 ms, p99 18.48 ms and max 20.97 ms. Investigate those long intervals on the next run. The fixed-step reference cannot establish live smoothness. Offscreen idle began at 1.992 s. Live idle submitted zero frames at 0.0 ms. |
| Manual inhibitor | **PASS.** The mixer faded in 49.98 ms, the stream corked and the overlay slept. Two seconds recorded zero callbacks, voices and measured daemon plus overlay CPU time. Replay was refused until resume. Automatic fullscreen detection was outside the manual test. |

The shared lock was held with no Blender process. The Lead waived host GPU baseline (49% preflight peak, 61% before cast) and the host PipeWire minimum (1024 configured, 960 driver frames observed). The estimated path including the graph was **37.68 ms**, excluding DAC and transport. The nested take uses 149 photographs with gaps up to 100.64 ms. Neither submission timestamps nor this movie measure physical sound arrival against display scan-out.
