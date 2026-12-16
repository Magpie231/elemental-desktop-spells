# Aeromancy · Stage 2 QA

**FAIL — hold for reversed slipstream motion.** The visible crescent flies northwest along the stroke. The two refraction patterns travel southeast. Corner deflection, mist edges, launch timing, sound, performance and manual inhibition pass.

Astra reviewed [Fable’s Hero run](https://github.com/Magpie231/elemental-desktop-spells/commit/f9574888bb32faecac15b620810bd98dc26fd086) on 16 December 2026, seed 4401. [Telemetry](../../qa/02_wind_smoke/perf_telemetry.json) measures live DP-1 HDR performance. The [4K SDR reference](../../qa/02_wind_smoke/capture.mp4) renders the overlay over black with a stand-in collider at fixed 120 Hz. The [nested KWin composite](../../qa/02_wind_smoke/capture_composite.mp4) shows a real neighboring window and split desktop at 1080p SDR. Still labels are relative to smoke onset.

## Visual and interaction review

| Criterion | Verdict and evidence |
| --- | --- |
| Ribbon and matte | **PASS.** From [start](../../qa/02_wind_smoke/keyframes/comp_t_0.0s.png) to the [0.30 s still](../../qa/02_wind_smoke/keyframes/comp_t_0.3s.png), captured at 0.331 s, the silver curl separates from both backgrounds. The light half bottoms at 204 and 203 against 216 at the first two probes. No dark rectangular fringe follows the trail. |
| Corner collision | **PASS.** The curl climbs the left edge and spills across the top at [0.60 s](../../qa/02_wind_smoke/keyframes/comp_t_0.6s.png). Between 0.60 and 1.00 s, mean absolute change above the corner rises from 98.81 to 168.28 levels while the left probe falls from 153.97 to 67.35. The interior probe stays at zero. In decoded composite frames 50, 60, 75, 84 and 90, no pixel in the inset client region exceeded 10 levels of mean absolute RGB change. |
| Arc, debris and decay | **PASS.** The 1 kHz replay launches at 0.601 s against 0.600 s. The [0.80 s arc](../../qa/02_wind_smoke/keyframes/comp_t_0.8s.png) has a textured silver crest and distinct jade slivers. Forward reach grows from 291 to 512 hero pixels between 0.80 and 1.00 s. [1.20 s](../../qa/02_wind_smoke/keyframes/comp_t_1.2s.png) shows separated leaves and rolling eddies. The crest briefly loses contrast on the light side. The [2.00 s desktop](../../qa/02_wind_smoke/keyframes/comp_t_2.0s.png) clears to 0.051 levels mean absolute change. |
| Lensing direction | **FAIL.** The [work order](FABLE_PROMPT.md) requires the normal field to scroll along the slash. The shader advances its texture coordinates in the stroke direction, which moves the sampled pattern backward. |
| Input | **PASS.** The mapped overlay passed the click to the neighbor at 288.28 ms. The neighbor retained focus at 1996.11 ms. |

### Reproduce the lensing finding

The [slash controller](../../engine/spell-overlay/src/aero.rs#L381-L383) sends the stroke unit vector **d** ≈ (−0.707, −0.707) and an increasing scroll of 1.5 tiles/s. The [composite shader](../../shaders/composite.frag#L26-L36) samples its first octave at `p / 760 + d × 1.5t`. Following a fixed feature requires **p** to move by `−760 × d × 1.5 Δt`. Negating the sampled normal's Y component changes displacement orientation, leaving travel direction unchanged.

I decoded the [BC5 shear map](../../assets/02_wind_smoke/wind_shear_normal.ktx2) and sampled a 640 × 640 grid with periodic bilinear filtering at 0 and 50 ms. The table compares the same pattern moving forward and backward along the stroke, before heat weighting. This isolates the shader from motion of the underlying mist.

| Normal field | Travel in 50 ms | Correlation along stroke | Correlation against stroke |
| --- | ---: | ---: | ---: |
| 760 px period | 57.0 px | 0.032 | 1.000 |
| 310 px period, 1.7× rate | 39.525 px | −0.009 | 1.000 |
| Combined field at 57 px | 57.0 px | 0.025 | 0.794 |

**Retest for Fable.** Reverse the wind sampling offset for both octaves while preserving rising fire haze and the OpenGL normal conversion. Replay seed 4401 and verify the two correlation peaks move northwest. Include a fixed-pattern or isolated wake view so the moving crescent cannot hide the direction of refraction.

## Sound and performance

| Criterion | Verdict and measurement |
| --- | --- |
| Impact sync | **PASS under the Lead waiver.** The callback took 17.50 ms against 25 ms with a 128/48000 request. The 4K mux hit at 0.6180 s. Independently correlating decoded 20–80 Hz audio with the sub master places it at 0.6167 s (r = 0.9997). Nested picture submission leads mixer onset by 5.91 ms. |
| Filter and low end | **PASS.** Cutoff opens to 18 kHz during the stroke and rolls through 12.98 kHz at 0.870 s, 6.12 kHz at 0.981 s and 1.76 kHz at 1.204 s to 400 Hz at 1.539 s. Decoded 4K stereo RMS at 20–80 Hz drops from −11.9 dBFS at 50–250 ms after impact to −48.6 dBFS at 680–780 ms. The latter window still carries −29.3 dBFS at 100–700 Hz. The tail fades cleanly. |
| [Pan and loop](../../qa/02_wind_smoke/pan_loop_verify.wav) | **PASS.** A 3.15 s sustain crosses the 2.40 s wrap once. Endpoint advantages are 8.98 dB left and 9.73 dB right. Independent 200 ms windows progress smoothly through center. The largest mono step was 3.94 times local 40 ms RMS step against an 8.0 limit. |
| GPU, pacing and idle | **PASS.** Across 485 live 3840 × 2160 HDR frames, GPU p99 was 1.23 ms and max 1.24 ms against 4 ms. Frame intervals were 8.33 ms median, 9.33 ms p99 and 9.67 ms maximum. The reference reached idle at 2.00 s. Live idle submitted zero frames at 0.0 ms. |
| Manual inhibitor | **PASS.** The mixer faded in 49.98 ms, the stream corked and the overlay slept. Two seconds recorded zero callbacks, voices and measured daemon plus overlay CPU time. Replay was refused until resume. Automatic fullscreen detection was outside the manual test. |

The shared lock was held with no Blender process. The Lead waived host GPU baseline (58% preflight peak, 16% before cast) and the host PipeWire minimum (1024 configured, 960 driver frames observed). The estimated path including the graph was **37.50 ms**, excluding DAC and transport. The composite uses 144 photographs with gaps up to 99.17 ms. The clock measurements establish submission timing. Physical sound arrival and scan-out remain unmeasured.
