# Aeromancy · Stage 1 Hero

**Hero passed with seed 4401 on 16 December 2026.** [Preview measurements](https://github.com/Magpie231/elemental-desktop-spells/blob/1ed730726ede629268f8ce0e143566d80c3d24dd/qa/02_wind_smoke/STAGE_1.md) · [Asset manifest](../../assets/02_wind_smoke/manifest.json) · [Audio manifest](../../assets/02_wind_smoke/audio/audio_manifest.json) · [Build guide](../../blender_pipeline/README.md)

## Decoded visual evidence

| Sequence | Frames × tile | Peak coverage | HDR peak | Flow SD in px | Contact sheets |
| --- | --- | --- | --- | --- | --- |
| `smoke_ribbon` | 64 × 512 px | 71.67% | 3.40 | 2.03 | [Black](smoke_ribbon_000000.png) · [Grey](smoke_ribbon_555555.png) · [Green](smoke_ribbon_00FF88.png) · [Light](smoke_ribbon_D8D8D8.png) · [Lighting](smoke_ribbon_lights.png) · [Flow](smoke_ribbon_motion.png) |
| `wind_slash` | 64 × 512 px | 66.96% | 7.25 | 2.11 | [Black](wind_slash_000000.png) · [Grey](wind_slash_555555.png) · [Green](wind_slash_00FF88.png) · [Light](wind_slash_D8D8D8.png) · [Lighting](wind_slash_lights.png) · [Flow](wind_slash_motion.png) |
| `wind_debris` | 16 × 256 px | One leaf | 2.89 | 2.67 | [Black](wind_debris_000000.png) · [Grey](wind_debris_555555.png) · [Green](wind_debris_00FF88.png) · [Lighting](wind_debris_lights.png) · [Flow](wind_debris_motion.png) |

Blender 5.2.6 baked two Mantaflow domains at 128 cells with 2× OpenVDB noise and 128 Cycles HIP samples per pixel with OIDN. Counterflow shapes the S-curve. Overlapping inlet sheets trail five tapered Geometry Nodes filaments along the crescent. The packer applies a shared vortex field to the projected passes before Dual-TV-L1 optical flow. In dense mist, the camera-side light in `bbf_e.B` exceeds the far-side pass in `bbf_e.G`.

The [wake comparison](wake_falloff.png) shows frames 41–56 against the [first Hero render](https://github.com/Magpie231/elemental-desktop-spells/blob/8208262/qa/02_wind_smoke/wind_slash_000000.png). The finer simulation expands into the margin after the stroke. From frame 30 to 41 the slash transitions to a radial fade with slowly rotating lobes. The first 30 decoded alpha tiles are unchanged. Across frames 41–56, the median fourth harmonic of the outer silhouette fell from 5.47% to 4.03% of mean radius. This measures the four-sided pattern using 360 rays per tile and an alpha threshold of 0.05. The revised video supplied fresh Foley for the accent and tail.

Coverage counts decoded alpha above 0.05 inside the four-pixel gutters. Both volumes clear by frame 64. Every inner border stays below 0.01 alpha. The light-background check measures straight luminance in translucent edges before compositing over #D8D8D8. The leaf remains one connected component at alpha above 0.5 in all 16 tiles, with a median aspect ratio of 3.96.

The [2 × 2 slipstream study](wind_shear_normal.png) shows the wrapped OpenGL Y-up BC5 normal. Mean differences across the row and column seams were 1.018× and 1.264× the corresponding interior differences. Negate tangent Y when converting to screen displacement.

## Sound and handoff

The approved MMAudio fallback supplied isolated wind recordings and Foley conditioned on the [Hero slash](wind_slash_preview.mp4). A deterministic mono sweep from 64 to 30 Hz supplies the pressure hit. The other seven stems use a fourth-order 100 Hz high-pass. The 2.40 s stereo gale has a 250 ms equal-power splice with joint zero endpoints. The 100–700 Hz RMS spread was **0.79 dB** across 100 ms windows stepped by 25 ms through the wrap.

The eight 48 kHz, 24-bit PCM masters measured -14.0 LUFS each, with a highest true peak of -1.4 dBTP. Maximum onset attack was 0.75 ms. See [waveforms and spectra](audio.png) and [loop continuity](loop_continuity.png).

Start the slash, accent, onset and sub at 0.60 s. The 1.30 s tail can start at 0.70 s and decay under the sustained wind. Map the finite 64-frame slash over the 1.40 s remaining before idle. Use elapsed time and motion vectors to interpolate between the 30 fps source samples. Native collision, latency, performance and inhibitor checks remain with Stage 2.
