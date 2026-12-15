# Pyromancy · Stage 1 Hero

**Hero passed with seed 4301 on 16 December 2026.** The [Preview package and measurements](https://github.com/Magpie231/elemental-desktop-spells/blob/8f1f85025c4a36a016f481f78b936903b8100c17/qa/01_fire/STAGE_1.md) remain available for comparison. The [asset manifest](../../assets/01_fire/manifest.json) covers 14 KTX2 files and references the existing shared blue noise. The [audio manifest](../../assets/01_fire/audio/audio_manifest.json) indexes eight stereo or mono 48 kHz, 24-bit PCM masters. The [build guide](../../blender_pipeline/README.md) includes Preview and Hero commands.

## Decoded visual evidence

Blender 5.2.6 rendered 128 Cycles samples per pixel with HIP and OIDN. Mantaflow used 160 cells and 3× noise. The Hero burst uses a fixed 432 px central crop of the 504 px render across every pass. The packer scales that crop to the inner tile before optical flow and uses one exposure calibration for the whole sequence. Coverage counts inner pixels with decoded alpha above 0.05, excluding the four-pixel gutters. No border reached 0.01 alpha.

| Sequence | Frames × tile | Peak coverage | HDR peak | Flow component SD in px | AgX over black, grey and green | Other passes |
| --- | --- | --- | --- | --- | --- | --- |
| Plume | 64 × 512 px | 73.96% | 13.85 | 1.58 | [Black](fire_plume_000000.png) · [Grey](fire_plume_555555.png) · [Green](fire_plume_00FF88.png) | [Light](fire_plume_lights.png) · [Flow](fire_plume_motion.png) |
| Burst | 64 × 512 px | 71.70% | 15.63 | 1.70 | [Black](fire_burst_000000.png) · [Grey](fire_burst_555555.png) · [Green](fire_burst_00FF88.png) | [Light](fire_burst_lights.png) · [Flow](fire_burst_motion.png) |
| Cinders | 16 × 256 px | Individual shards | 11.03 | 4.47 | [Black](fire_embers_000000.png) · [Grey](fire_embers_555555.png) · [Green](fire_embers_00FF88.png) | [Light](fire_embers_lights.png) · [Flow](fire_embers_motion.png) |

The burst opens white, breaks into hot lobes and a cooler shell, then fades to clear. The plume keeps burning through the final tile. Six directional passes put camera-side direct light in blue and far-side transmission in green of `bbf_e`. The [temperature ramp](blackbody_lut.png) uses Planck spectra with scene exposure calibrated to the spec. The [2 × 2 heat-haze study](heat_haze_normal.png) shows the wrapped normal field. Mean boundary differences were 0.96× and 1.06× the interior differences across rows and columns.

**For Fable.** The central pockets form a visible ring during the middle of the burst. Review that pattern at playback speed with the live fluid and cinder passes. The atlas stores 64 samples at 30 fps. To reach the final clear frame between the 0.70 s ignition and the 2.00 s idle deadline, map the burst to the available 1.30 s using elapsed time and optical flow. Playing all frames at source speed would overrun the deadline.

## Mastering and QA

The approved MMAudio fallback supplied separate dry recordings and new Foley conditioned on the [Hero burst render](fire_burst_preview.mp4). Only the deterministic pressure sweep supplies sub weight. The 2.40 s bed wraps at zero after a 250 ms equal-power crossfade. Linked gain keeps 100–700 Hz RMS variation at **0.91 dB** across 100 ms windows every 25 ms, including the splice. The 400 Hz low-pass spread is 1.21 dB. All eight masters measure −14.0 LUFS. The highest true peak is −1.4 dBTP. All four ignition attacks are within 5 ms. See [waveforms and spectra](audio.png) and [loop continuity](loop_continuity.png).

Both spell verifiers passed for Pyromancy and Arcane Rift. Four fire regression tests cover LUT mip corruption, normal orientation, bed dropout and sub pitch. All five Arcane Rift tests passed. Native Stage 2 performance, synchronization and inhibitor checks await runtime integration.
