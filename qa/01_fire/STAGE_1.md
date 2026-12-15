# Pyromancy · Stage 1 Hero

**Hero polish passed with seed 4301 on 16 December 2026.** The [Preview package and measurements](https://github.com/Magpie231/elemental-desktop-spells/blob/8f1f85025c4a36a016f481f78b936903b8100c17/qa/01_fire/STAGE_1.md) remain available for comparison. The [asset manifest](../../assets/01_fire/manifest.json) covers 14 KTX2 files and references the existing shared blue noise. The [audio manifest](../../assets/01_fire/audio/audio_manifest.json) indexes eight stereo or mono 48 kHz, 24-bit PCM masters. The [build guide](../../blender_pipeline/README.md) includes Preview and Hero commands.

## Decoded visual evidence

Blender 5.2.6 rendered 128 Cycles samples per pixel with HIP and OIDN. Mantaflow used 160 cells and 3× noise. The Hero burst uses a 432 px central region of the 504 px render. The packer applies the same animated curl to all camera passes while scaling to the inner tile, before optical flow. Exposure stays fixed across the sequence. Coverage counts inner pixels with decoded alpha above 0.05, excluding the four-pixel gutters. No border reached 0.01 alpha.

| Sequence | Frames × tile | Peak coverage | HDR peak | Flow component SD in px | AgX over black, grey and green | Other passes |
| --- | --- | --- | --- | --- | --- | --- |
| Plume | 64 × 512 px | 73.96% | 13.85 | 1.58 | [Black](fire_plume_000000.png) · [Grey](fire_plume_555555.png) · [Green](fire_plume_00FF88.png) | [Light](fire_plume_lights.png) · [Flow](fire_plume_motion.png) |
| Burst | 64 × 512 px | 73.88% | 15.63 | 2.04 | [Black](fire_burst_000000.png) · [Grey](fire_burst_555555.png) · [Green](fire_burst_00FF88.png) | [Light](fire_burst_lights.png) · [Flow](fire_burst_motion.png) |
| Cinders | 16 × 256 px | One flake per tile | 10.95 | 2.89 | [Black](fire_embers_000000.png) · [Grey](fire_embers_555555.png) · [Green](fire_embers_00FF88.png) | [Light](fire_embers_lights.png) · [Flow](fire_embers_motion.png) |

The burst opens white, breaks into hot lobes and a cooler shell, then fades to clear. The plume keeps burning through the final tile. Six directional passes put camera-side direct light in blue and far-side transmission in green of `bbf_e`. The [temperature ramp](blackbody_lut.png) uses Planck spectra with scene exposure calibrated to the spec. The [2 × 2 heat-haze study](heat_haze_normal.png) shows the wrapped normal field. Mean boundary differences were 0.96× and 1.06× the interior differences across rows and columns.

## Hero polish

The [first Hero package](https://github.com/Magpie231/elemental-desktop-spells/tree/ff233ee/qa/01_fire) showed separate round sources around a dark center. A bent ignition core now feeds staggered radial jets and crossing ribbons of fuel. Each jet curls, drifts and cuts off independently. In frames 16–44, the mean linear max-RGB value in the center rose from 0.396 to 4.350. The ratio to the surrounding annulus changed from 0.23 to 3.78. The measurement uses a disk of radius 8% of the inner width and an annulus at 12–24%.

The cinder is a single folded charcoal mesh with a chipped, incandescent lip. At alpha above 0.5, each of the 16 tiles contains one connected component of four or more pixels, down from three to five. The median aspect ratio of the largest component's oriented bounding box increased from 1.63 to 5.55. Run [measure_polish.py](measure_polish.py) from the repository root to reproduce both measurements.

**For Fable.** The atlas stores 64 samples at 30 fps. To reach the final clear frame between the 0.70 s ignition and the 2.00 s idle deadline, map the burst to the available 1.30 s using elapsed time and optical flow. Playing all frames at source speed would overrun the deadline.

## Mastering and QA

The approved MMAudio fallback supplied the dry recordings and Foley conditioned on the [original Hero picture](https://github.com/Magpie231/elemental-desktop-spells/blob/ff233ee/qa/01_fire/fire_burst_preview.mp4). Both that clip and the [new preview](fire_burst_preview.mp4) start at ignition and run 64 frames at 30 fps. The area above half-scale grayscale peaks one frame later (frame 13 versus 12). Its normalized time series correlates at 0.983 with the original. The new core stays brighter through cooldown, with mean linear emission above 10% of peak through frame 30 versus 27. The impact and release cues at 0.00 and +0.60 s remain in place, so I retained the approved Foley. The plume, LUT, heat haze and all eight audio masters match their original SHA-256 hashes. Only the deterministic pressure sweep supplies sub weight. The 2.40 s bed wraps at zero after a 250 ms equal-power crossfade. Linked gain keeps 100–700 Hz RMS variation at **0.91 dB** across 100 ms windows every 25 ms, including the splice. The 400 Hz low-pass spread is 1.21 dB. All eight masters measure −14.0 LUFS. The highest true peak is −1.4 dBTP. All four ignition attacks are within 5 ms. See [waveforms and spectra](audio.png) and [loop continuity](loop_continuity.png).

Both spell verifiers passed for Pyromancy and Arcane Rift. Four fire regression tests cover LUT mip corruption, normal orientation, bed dropout and sub pitch. All five Arcane Rift tests passed. Native Stage 2 performance, synchronization and inhibitor checks await runtime integration.
