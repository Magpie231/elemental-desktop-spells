# Arcane Rift preview · Stage 1

**Passed on 16 December 2026 with seed 4201.** Both automated gates passed. The [rendered reference](rift_preview.mp4) is the Blender input to the foley model. Fable's native desktop capture and Stage 2 review remain pending.

## Visual checks

The pack contains 15 KTX2 files, including common R8 blue noise. The two atlases contain 64 rift frames and 16 ember frames. Decoded peak radiance was 11.49 for the rift, 8.52 for the embers and 11.03 for the sigil. The active motion components had standard deviations of 0.75 and 1.51 pixels per source frame for the rift and embers respectively.

| Sheet | Black | Neutral grey | Green | Additional checks |
| --- | --- | --- | --- | --- |
| Rift | [View](rift_vortex_000000.png) | [View](rift_vortex_555555.png) | [View](rift_vortex_00FF88.png) | [Lighting](rift_vortex_lights.png) · [Motion](rift_vortex_motion.png) |
| Shards | [View](spark_embers_000000.png) | [View](spark_embers_555555.png) | [View](spark_embers_00FF88.png) | [Lighting](spark_embers_lights.png) · [Motion](spark_embers_motion.png) |
| Sigil | [View](sigil_eight_000000.png) | [View](sigil_eight_555555.png) | [View](sigil_eight_00FF88.png) | [Surface maps](surface_maps.png) |

I saw no obvious dark matte fringes or adjacent frame bleed on the three backgrounds. The cyan core separates into violet lobes as the smoke expands. The normal map preserves the crossing and raised outer rails. These sheets show decoded base-level assets under diagnostic lighting. The live compositor still needs a check for motion interpolation, bloom and contact with window edges.

## Audio checks

All eight stems are 48 kHz, 24-bit PCM. Integrated loudness ranges from −14.8 to −14.0 LUFS, with a highest true peak of −1.3 dBTP. Each onset reaches its peak within 5 ms. The 115,200-sample stereo bed wraps at zero in both channels. Over 99% of sub energy lies between 20 and 80 Hz. The highest fraction below 100 Hz in any other stem is 0.35% in the whoosh. See the [waveforms and spectra](audio.png).

The preview uses the approved MMAudio substitution for the isolated transients, bed and tail. Stable Audio model access was unavailable. See the [build notes](../../blender_pipeline/README.md) for details.

## Scope

Hero-size sigil, burn mask and shards were rendered separately. The 64-frame hero-size external VDB test used the preview simulation. The full high-resolution fluid simulation and licensed hero audio chain remain unverified. No runtime performance, audio latency or inhibitor verdict is implied by Stage 1.
