# Arcane Rift · Stage 2 retest

**FAIL — hold the merge.** On 16 December 2026 Astra reviewed [Fable’s Hero retest](https://github.com/Magpie231/elemental-desktop-spells/commit/dbd3e049ea72a1c95e774c8c8af34a42b7bf6772), seed 4201. The revised animation sustains the rift through 1.00 s. Two [telemetry checks](../../qa/00_konsole_summon/perf_telemetry.json) failed, and the 4K reference soundtrack starts with the release.

The [detailed review](../../qa/00_konsole_summon/STAGE_2.md) includes all five keyframes, timing definitions, frequency measurements and recording limits. The [initial audit](https://github.com/Magpie231/elemental-desktop-spells/blob/9e59ea7/spells/00_konsole_summon/QA_REPORT.md) covers the earlier capture.

## Remaining work

| Check | Result | Next retest |
| --- | --- | --- |
| Audio path | **FAIL.** The first callback handoff took 18.18 ms. The live graph used 1024 frames despite the 128-frame request. Its 21.33 ms quantum and 10.67 ms sink headroom bring the estimate to **50.18 ms** against 25 ms. | Use an approved low-latency graph and sink. Verify the actual quantum, handoff and headroom together. |
| GPU preflight | **FAIL.** The shared lock was held, but activity peaked at **51%** in the preflight second and measured 44% before cast. | Repeat on DP-1 with activity at or below 5% and no busy override. |
| [4K audio alignment](../../qa/00_konsole_summon/capture.mp4) | **FAIL.** The first five 100 ms blocks match the composite’s release starting at file time 1.866 s. The impact is missing. | Anchor audio to the recorded onset and verify the muxed impact and complete tail. |
| Neighbor interaction | **Inconclusive.** The overlap obscures the separate collision and rim contributions. | Include a close view of fluid deflection and rim light at the neighboring window edge. |

## Resolved findings

- **Visual timing and input pass.** The [nested composite](../../qa/00_konsole_summon/capture_composite.mp4) shows the trace, both backdrop values and the real Konsole summon. The click reaches the neighbor through the mapped overlay. The luminous core survives into [collapse](../../qa/00_konsole_summon/keyframes/t_1.0s.png). Konsole is clear and focused at the final check.
- **Submission timing passes.** The first image and tear trail their mixer cues by 6.25 ms and 24.77 ms respectively. These measurements exclude device and display delay. The 60 fps composite holds 113 source photographs across 193 frames, so it cannot establish perceived sync to 25 ms on its own.
- **Mix and localization pass in the composite and [pan recording](../../qa/00_konsole_summon/pan_loop_verify.wav).** The pressure hit decays under a steady low-mid body. The filter opens smoothly. The sweep favors left by 9.74 dB and then right by 7.51 dB. The 3.15 s sustain crosses one 2.40 s loop boundary without a detected click.
- **Measured GPU cost and manual inhibition pass.** Live 4K HDR GPU p99 was 1.115 ms against 4.0 ms. Frame intervals were 8.33 ms median and 9.82 ms p99. Idle submitted zero frames. Manual pause faded in 49.98 ms, with zero subsequent callbacks and zero measured CPU time over two seconds. Automatic fullscreen detection remains outside this test.
