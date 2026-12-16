# Hydromancy · Stage 1

**Hero passed** at seed 4501 on `feat/03-water-refraction`. The [build instructions](../../blender_pipeline/README.md#hydromancy--sprint-3) cover the shared GPU lock, liquid cache, packing and audio.

## Visual checks

The [Preview checkpoint](https://github.com/Magpie231/elemental-desktop-spells/commit/db195743fe80a8c3d411aaf2eb96859f1f584e04) passed at 32 samples with a 72-cell FLIP domain. Hero used 112 cells, 2× liquid meshing, 128 Cycles samples and OpenImageDenoise. A thin sheet and ballistic spray supplement the FLIP crest. Geometry Nodes smooths the twisting stream filaments.

| Decoded atlas | Preview coverage | Hero coverage | Hero BC6H peak | Back / Front | Flow σ, px |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Crown](water_splash_refraction.png) | 73.40% | 76.15% | 8.52 | 0.070 / 0.189 | 3.63 |
| [Stream](water_stream_refraction.png) | 70.33% | 71.00% | 7.26 | 0.028 / 0.192 | 3.78 |
| [Drop](water_droplets_refraction.png) | One silhouette | One silhouette | 7.75 | 0.014 / 0.202 | 6.95 |

Coverage is peak inner area above alpha 0.05. The 16 rotating drops each have one component above 0.5. Both 64-frame sequences clear their opacity, highlights and normal displacement. The Hero sheet drains before the last airborne beads land. The largest change in mean picture brightness across the last eight transitions is 0.93% of peak.

Reviewed all contact sheets over black, gray, green and light gray. No clipped borders or dark matte rims were visible on the [crown](water_splash_D8D8D8.png), [stream](water_stream_D8D8D8.png) or [drops](water_droplets_D8D8D8.png). The fifth percentile of straight edge luminance was at least 0.277 in display-linear space.

All 17 KTX2 files passed format, mip and checksum checks. Decoded X/Y normals agree with the six directional lights. The [2×2 surface study](water_surface.png) shows the repeating normal and packed caustic, height, foam and thickness channels. X/Y correlation with the expected signed height derivatives was 0.843 / 0.844. Mean normal changes at the two boundaries were 0.56× and 0.66× the interior average.

## Audio checks

The approved local MMAudio fallback supplied eight isolated takes after Stable Audio weights returned HTTP 401. Each tier used its own [splash clip](water_splash_preview.mp4) for picture-conditioned Foley. The accent and tail mix in that Foley. Only the deterministic 68–32 Hz plunge feeds the sub stem, with 99.88% of its power in 20–80 Hz.

- All [eight 48 kHz PCM24 stems](audio.png) measured −14.6 to −14.0 LUFS, with a highest true peak of −1.3 dBTP.
- The four 420 ms slap variants reached attack in 0.104–0.813 ms.
- The [2.40 s loop](loop_continuity.png) varied by 0.84 dB at 100–700 Hz across 100 ms windows including the 250 ms equal-power splice. Both channels meet at zero.

## Handoff

Asset and audio verification passed for all four spells. All 15 Astra and four fire tests passed. The linked refraction grids are offline studies using decoded normals. Live desktop refraction, window-edge interactions, device pacing and playback onset still require Stage 2 runtime captures.
