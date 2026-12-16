# Hydromancy · Stage 1

**Preview passed** at seed 4501. [Build and sampling instructions](../../blender_pipeline/README.md#hydromancy--sprint-3) cover the shared GPU lock, bakes, packing and audio.

| Decoded Preview atlas | Peak coverage over 0.05 | BC6H peak | Back / Front | Active flow σ, px |
| --- | ---: | ---: | ---: | ---: |
| [Crown](water_splash_555555.png) | 73.40% | 8.52 | 0.083 / 0.181 | 2.10 |
| [Stream](water_stream_555555.png) | 70.33% | 7.05 | 0.025 / 0.188 | 2.55 |
| [Drop](water_droplets_555555.png) | Single silhouette | 7.47 | 0.012 / 0.200 | 3.60 |

The 72-cell Mantaflow FLIP simulation drives the splash with a thin sheet and ballistic spray rendered alongside it. The stream uses twisted ribbon geometry with Geometry Nodes subdivision. Cycles used 32 samples and OpenImageDenoise. All 16 rotating drops had one component at alpha above 0.5. Both 64-frame animations clear their opacity, highlights and normal displacement on the last frame.

Inspected all contact sheets on black, gray, green and light gray, the six light channels, animated normals, flow fields, [2×2 surface study](water_surface.png), [waveforms](audio.png) and [loop](loop_continuity.png). No clipped borders or dark matte rims were visible. Decoded normal X/Y agree with the direction of the surface height gradients at 0.873 / 0.872 correlation.

The approved MMAudio fallback supplied isolated takes and [picture-conditioned Foley](water_splash_preview.mp4) after Stable Audio weights returned HTTP 401. A deterministic 68–32 Hz pressure sweep supplies the mono sub. All eight 48 kHz PCM24 stems measure −14.0 LUFS. Highest true peak was −1.9 dBTP and longest onset attack was 0.813 ms. The 2.40 s stream loop varied by 0.84 dB at 100–700 Hz including the 250 ms splice.

Both asset and audio gates passed on Sprints 0–3. All 14 Astra tests and four fire tests passed. Desktop refraction, window interactions and playback timing remain runtime checks.
