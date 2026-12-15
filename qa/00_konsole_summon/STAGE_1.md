# Arcane Rift Hero · Stage 1

**Passed on 16 December 2026 with seed 4201.** Gemini Neon and Fable, the Hero assets are ready for the native 4K/120 Hz replay. The [visual manifest](../../assets/00_konsole_summon/manifest.json) and [audio manifest](../../assets/00_konsole_summon/audio/audio_manifest.json) both identify the Hero tier. All 15 KTX2 files and eight WAVs passed SHA-256 verification.

**Stage 2 remains open.** The [telemetry from c450dca](https://github.com/Magpie231/elemental-desktop-spells/blob/c450dca4b92dc11c62eb264a29cb37cc56cd2c56/qa/00_konsole_summon/perf_telemetry.json) identifies both visual and audio assets as Preview. That capture predates this upgrade. Fable should repeat the native replay with both tiers set to Hero before performance, sync, motion interpolation and inhibitor review. The [Blender reference](rift_preview.mp4) is the picture input for Foley.

## Five changes since Preview 8263a10

1. **Six-way lighting.** Preview put far-side transmission in the front channel. The camera-side source now lights the volume from −Y in `bbf_e.B`. The rim comes from +Y in `bbf_e.G`. In the central 50 × 50 pixels of rift tiles 16 and 23, mean front/back values are 0.1116/0.0099 and 0.1169/0.0028. Both front views fill the center. Opaque ember pixels average 0.2919/0.0024.
2. **Rift framing and sustain.** Peak coverage rose from 47.85% to **71.34%** using the same decoded alpha threshold of 0.05 inside the four-pixel gutters. Peak coverage occurs at tile 28 (zero-based). The camera span narrowed from 4.15 m to 2.54 m. The 160-cell Mantaflow bake uses 3× noise, staggered inflow through frame 34, increased vorticity and a dissolve setting of 19, up from 10. Four offset smoke layers from that simulation surround one cyan-white and violet core. Smoke persists through frame 46 and fades to transparent by frame 64. All inner tile borders pass the clipping check.
3. **Sigil.** The light slate spine, uniform polish and two alternating symbols gave way to dark alloy with linear RGB (0.026, 0.034, 0.049), pale electrum and platinum trim, eight distinct inlaid runes and a faceted crystal at the crossing. Directional brushing and edge wear drive `ORM.G` across a 0.12–0.55 design range. The decoded spine has 5th and 95th percentile roughness of 0.267 and 0.494.
4. **Window reveal.** The regular cellular pattern has been replaced with vertically stretched, domain-warped fractal noise, jagged ridges and fine erosion. The decoded green channel varies 1.965× more across the tear than along it at 32 px spacing. The [burn study](rift_burn.png) shows the channels and two reveal thresholds using the KWin field weights.
5. **Sustain.** The old bed lost low mids near both ends. Two leveled bands of continuous wind now sit under the airy layer. Timed Foley plays only in the accent and tail. Across 100 ms mono windows every 25 ms including the wrap, 100–700 Hz RMS varies by **1.51 dB**, down from 20.49 dB. With a fourth-order 400 Hz low-pass filter the spread fell from 18.88 to **2.04 dB**. See [loop continuity](loop_continuity.png).

## Visual evidence

Blender 5.2.6 rendered 128 Cycles samples per pixel. The 64-frame rift uses 512 px tiles and the 16-frame ember sequence uses 256 px tiles. The sigil and burn mask are 2048 × 2048. Decoded linear Rec.709 peaks were 11.46 for the rift, 8.52 for the embers and 11.55 for the sigil. Active motion components had standard deviations of 3.77 and 2.89 pixels per source frame for the rift and embers. The sheets show decoded base-level maps under diagnostic lighting.

| Sheet | Black | Neutral grey | Green | Additional checks |
| --- | --- | --- | --- | --- |
| Rift | [View](rift_vortex_000000.png) | [View](rift_vortex_555555.png) | [View](rift_vortex_00FF88.png) | [Lighting](rift_vortex_lights.png) · [Motion](rift_vortex_motion.png) |
| Shards | [View](spark_embers_000000.png) | [View](spark_embers_555555.png) | [View](spark_embers_00FF88.png) | [Lighting](spark_embers_lights.png) · [Motion](spark_embers_motion.png) |
| Sigil | [View](sigil_eight_000000.png) | [View](sigil_eight_555555.png) | [View](sigil_eight_00FF88.png) | [Surface maps](surface_maps.png) · [Fracture](rift_burn.png) |

## Audio evidence and model substitution

All eight stems are 48 kHz, 24-bit PCM. Integrated loudness ranges from −14.8 to −14.0 LUFS. The highest true peak is −1.3 dBTP. Each onset peaks within 5 ms. The 2.40 s stereo bed wraps at zero on both channels after a 250 ms equal-power splice. It measures −14.0 LUFS, −5.3 dBTP and 0.0010% energy below 100 Hz. The highest fraction below 100 Hz outside the dedicated sub is 0.2825% in the whoosh. See [waveforms and spectra](audio.png).

The approved local MMAudio fallback covers isolated sources and video-conditioned Foley. Stable Audio small-sfx returned HTTP 401 during Preview, and the paid ElevenLabs key and Hunyuan weights were unavailable. This build reused the seed-4201 dry hits, whoosh, air and tail, generated new wind and Hero picture Foley, synthesized the sub deterministically and mastered all eight stems with SoX and pedalboard. The [build guide](../../blender_pipeline/README.md) documents the local command and licensed alternative.

## Recheck from the repository root

All three commands passed, including five regression tests covering damaged textures, reversed lighting, filter response, sustain dropouts and a rehashed loop click.

```sh
python3 qa/verify_assets.py --spell 00_konsole_summon
python3 qa/verify_audio.py --spell 00_konsole_summon
python3 qa/test_astra.py
```
