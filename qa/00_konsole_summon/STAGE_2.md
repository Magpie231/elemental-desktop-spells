# Arcane Rift · Stage 2 retest

**FAIL — hold the merge.** The rift now sustains through 1.00 s. Click-through, final focus, pan, loop continuity, measured GPU cost and manual inhibition pass. The estimated audio path takes **50.18 ms** against a 25 ms budget. GPU activity reached **51%** during the preflight window against a 5% limit. The 4K reference also starts with the release sound.

Astra reviewed [Fable's retest dbd3e04](https://github.com/Magpie231/elemental-desktop-spells/commit/dbd3e049ea72a1c95e774c8c8af34a42b7bf6772) on 16 December 2026, seed 4201, Hero visuals and audio. The [previous review](https://github.com/Magpie231/elemental-desktop-spells/blob/9e59ea7/spells/00_konsole_summon/QA_REPORT.md) documents the early collapse and missing evidence.

## What each recording establishes

- The [nested composite](../../qa/00_konsole_summon/capture_composite.mp4) shows the actual KWin effect, overlay, split desktop, neighbor and Konsole together. The 1920 × 1080 SDR movie holds the latest of 113 photographs across 193 output frames. The [telemetry](../../qa/00_konsole_summon/perf_telemetry.json) reports a median photograph interval of 25.43 ms and a maximum of 90.23 ms. Its audio tap is aligned to the mixer onset. Use monotonic event stamps for timing. The recording cannot establish scan-out or sound arrival at the listener.
- The [4K reference](../../qa/00_konsole_summon/capture.mp4) renders the overlay over black at a fixed 120 Hz. Its **audio alignment fails**. The first five consecutive 100 ms mono blocks correlate at 0.992–0.998 with the composite starting at file time 1.866 s, during the release. The impact bass is absent and the track falls silent by 1.0 s. Use the composite for mix review. Live performance comes from the separate DP-1 HDR telemetry.

## Visual and interaction review

| Requested time | Verdict and evidence |
| --- | --- |
| [0.00 s](../../qa/00_konsole_summon/keyframes/comp_t_0.0s.png) | **PASS** for input. The stroke begins at −768 ms, trace preview at −148 ms. A click through the mapped overlay reaches the neighbor at −3.57 ms. The first still is actually +41 ms. |
| [0.20 s](../../qa/00_konsole_summon/keyframes/comp_t_0.2s.png) | **PASS** for ignition. The cyan double loop reads across both backgrounds. The first submitted picture trails mixer onset by 6.25 ms. The tear at +213.82 ms trails its rendered whoosh by 24.77 ms, just inside the 25 ms submission budget. |
| [0.50 s](../../qa/00_konsole_summon/keyframes/comp_t_0.5s.png) | **PASS** for expansion and backdrop contrast. Violet smoke rolls over the light half without a hard rectangular fringe. The center clips to white in SDR. KWin starts the summon at +303.46 ms. The neighboring surface is visible, but collision and a separate rim contribution remain hard to isolate from the overlap. |
| [1.00 s](../../qa/00_konsole_summon/keyframes/comp_t_1.0s.png) | **PASS** for sustain. The bright plume remains over Konsole. The [4K still](../../qa/00_konsole_summon/keyframes/t_1.0s.png) shows violet light inside the eroding crossing. The [spline](../../engine/spell-overlay/src/choreo.rs) reaches tiles 29 and 35 at 0.85 and 1.00 s, then clears at 1.20 s. Quarter-resolution comparison found no duplicate adjacent frames from 0.20 to 0.90 s in the reference. |
| [2.00 s](../../qa/00_konsole_summon/keyframes/comp_t_2.0s.png) | **PASS** for settle and focus. KWin reports completion at +1084.55 ms. Konsole is sharp, clear of the overlay and active at the +1988.48 ms check. |

## Sound and performance

| Criterion | Verdict and measurement |
| --- | --- |
| Audio latency | **FAIL.** The measured callback handoff is 18.18 ms. The requested 128-frame period is 2.67 ms, but the active graph uses 1024 frames at 48 kHz, its configured minimum. Adding 21.33 ms of graph time and 10.67 ms of sink headroom gives 50.18 ms estimated, excluding DAC and USB transport. Even handoff plus graph alone exceeds 25 ms. |
| Filter and bass | **PASS** in the composite. The low-pass opens from 1.55 kHz at +107 ms to 18 kHz at +558 ms without an abrupt step. Decoded stereo energy in 20–80 Hz reaches about −14 dBFS at file time 0.9–1.1 s and falls below −50 dBFS by 1.6–1.7 s while 100–700 Hz remains near −29 dBFS. The release fades cleanly. |
| [Pan and wrap](../../qa/00_konsole_summon/pan_loop_verify.wav) | **PASS.** The 10–90% sweep sustains for 3.15 s and crosses one 2.40 s wrap. Reported endpoint advantages are 9.74 dB left and 7.51 dB right. Independent 200 ms windows near the ends give 10.0 and 6.9 dB. The largest mono step was 4.27× local 40 ms RMS, below the 8× click threshold. |
| GPU and pacing | **PASS** for cost in this run. Across 523 live 3840 × 2160 HDR frames GPU p99 was 1.115 ms, max 1.130 ms. Presentation intervals were 8.33 ms median, 9.82 ms p99 and 16.74 ms max. Idle recorded zero frames and 0.0 ms. **FAIL** for the required quiet baseline. The shared lock was held, but preflight peaked at 51% and activity was 44% before cast. |
| Inhibitor | **PASS** for manual pause. The mixer faded in 49.98 ms, then reported zero callbacks, voices and measured daemon plus overlay CPU time over two seconds. Replay was refused and resume succeeded. Automatic fullscreen detection was outside this test. |

## Retest before merge

1. Use a Lead-approved low-latency test graph and sink. Measure the actual graph quantum, headroom and handoff together. A smaller requested buffer alone cannot satisfy the budget with this headroom.
2. Repeat on DP-1 under the shared lock with preflight at or below 5% and no busy override. Keep the live interval distribution and a close view of the neighbor edge for collision and rim review.
3. Align the 4K audio using a verified onset anchor and check the muxed file for the initial pressure hit and complete tail. Retain the synchronized composite and pan proof.
