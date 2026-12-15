# Pyromancy · Stage 1 Preview

**Passed with seed 4301 on 16 December 2026.** The [asset manifest](../../assets/01_fire/manifest.json) covers 14 KTX2 files and references the existing shared blue noise. The [audio manifest](../../assets/01_fire/audio/audio_manifest.json) indexes eight stereo or mono 48 kHz, 24-bit PCM masters. The [build guide](../../blender_pipeline/README.md) includes Preview and Hero commands.

## Decoded visual evidence

Blender 5.2.6 rendered 32 Cycles samples per pixel with HIP and OIDN. Mantaflow used 68 cells and 2× noise. The plume took 64 s and the burst 56 s. Coverage counts inner pixels with decoded alpha above 0.05, excluding the four-pixel gutters. No border reached 0.01 alpha.

| Sequence | Frames × tile | Peak coverage | HDR peak | Flow component SD in px | AgX over black, grey and green | Other passes |
| --- | --- | --- | --- | --- | --- | --- |
| Plume | 64 × 256 px | 71.24% | 13.85 | 0.89 | [Black](fire_plume_000000.png) · [Grey](fire_plume_555555.png) · [Green](fire_plume_00FF88.png) | [Light](fire_plume_lights.png) · [Flow](fire_plume_motion.png) |
| Burst | 64 × 256 px | 70.61% | 15.61 | 0.61 | [Black](fire_burst_000000.png) · [Grey](fire_burst_555555.png) · [Green](fire_burst_00FF88.png) | [Light](fire_burst_lights.png) · [Flow](fire_burst_motion.png) |
| Cinders | 16 × 128 px | Individual shards | 11.01 | 2.94 | [Black](fire_embers_000000.png) · [Grey](fire_embers_555555.png) · [Green](fire_embers_00FF88.png) | [Light](fire_embers_lights.png) · [Flow](fire_embers_motion.png) |

The burst opens white, breaks into hot lobes and a cooler shell, then fades to clear. The plume keeps burning through the final tile. Six directional passes put camera-side direct light in blue and far-side transmission in green of `bbf_e`. The [temperature ramp](blackbody_lut.png) uses Planck spectra with scene exposure calibrated to the spec. The [2 × 2 heat-haze study](heat_haze_normal.png) shows the wrapped normal field. Mean boundary differences were 0.89× and 1.06× the interior differences across rows and columns.

## Mastering and QA

The approved MMAudio fallback supplied separate dry recordings and Foley conditioned on the [burst render](fire_burst_preview.mp4). Only the deterministic pressure sweep supplies sub weight. The 2.40 s bed wraps at zero after a 250 ms equal-power crossfade. Linked gain keeps 100–700 Hz RMS variation at **0.91 dB** across 100 ms windows every 25 ms, including the splice. The 400 Hz low-pass spread is 1.21 dB. The masters measure −14.5 to −14.0 LUFS with a highest peak of −1.3 dBTP. All four ignition attacks are within 5 ms. See [waveforms and spectra](audio.png) and [loop continuity](loop_continuity.png).

Both spell verifiers passed for Pyromancy and Arcane Rift. Four fire regression tests cover LUT mip corruption, normal orientation, bed dropout and sub pitch. All five Arcane Rift tests passed. Native Stage 2 performance, synchronization and inhibitor checks await runtime integration.
