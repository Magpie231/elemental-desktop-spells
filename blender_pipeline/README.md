# Arcane Rift asset build

The Sprint 0 Hero build uses seed 4201. See the [Stage 1 report](../qa/00_konsole_summon/STAGE_1.md) for measurements and contact sheets. Run commands from the repository root. Git LFS stores the runtime textures, WAV files and picture reference. Use `git lfs pull` before validation.

## Environment

Use Python 3.12 in a virtual environment for packing, mastering and QA.

```sh
python3.12 -m venv blender_pipeline/.venv
. blender_pipeline/.venv/bin/activate
python -m pip install -r blender_pipeline/requirements.txt
```

The Hero bake used Blender 5.2.6 LTS on an RX 7900 XT with HIP 6.4, Khronos KTX-Software 4.4.2, FFmpeg and SoX. Put the executables on PATH. Blender uses its own Python. Set OCIO to Blender's colormanagement/config.ocio if it is outside /usr/share/blender/datafiles. Inspect the Blender log for HIP fallback warnings.

## Rebuild Hero with local audio

```sh
set -e
tier=hero
out="blender_pipeline/cache/$tier"
for name in rift_vortex sigil_eight spark_embers
do
  blender -b --factory-startup --python-exit-code 1 -P "blender_pipeline/bake_$name.py" -- \
    --tier "$tier" --seed 4201 --out-dir "$out"
done
python blender_pipeline/gen_blue_noise.py --seed 4201
python blender_pipeline/pack_assets.py --tier "$tier" --seed 4201 --in-dir "$out"
python audio_pipeline/build_konsole_summon_audio.py --tier "$tier" --seed 4201 \
  --local-mmaudio --video-ref "$out/rift_preview.mp4"
cp "$out/rift_preview.mp4" qa/00_konsole_summon/rift_preview.mp4
python qa/verify_assets.py --spell 00_konsole_summon
python qa/verify_audio.py --spell 00_konsole_summon
python qa/test_astra.py
```

Set up the MMAudio environment below before running the audio step. For smaller textures and 32 samples, use `tier=preview`. Use a fresh output directory for each tier and seed. The packer replaces the runtime set in assets/00_konsole_summon. The render cache stays under blender_pipeline/cache. To render an external simulation, append `--vdb-dir /path/to/sequence` to the rift bake only. Supply 64 lexically ordered, centered, Z-up VDBs in a 4 m domain. The material uses density and flame. The Mantaflow cache also stores velocity and temperature. Dual TV-L1 measures forward motion in the rendered planes.

Hero uses 128 fixed Cycles samples, a 160-cell Mantaflow domain with 3× noise and a 2.54 m orthographic span. The camera looks along +Y. The blue channel of `bbf_e` holds direct illumination from the camera side (−Y). Green holds far-side transmission (+Y). In the 504 px inner rift tile, four offset smoke layers from the same simulation extend the plume. They sample the current frame and frames 2, 4 and 6 steps earlier. Quarter turns remap the four in-plane light channels. Opacity and light composite behind the single hot core before optical flow, gutter replication and compression. The same composition drives the Foley reference.

The atlas includes 4 edge texels per side at mip zero. At runtime clamp animated UVs to each inner rectangle, including the filter footprint. For bilinear filtering with a full texel of replicated margin, cap LOD at 2. Lower resolution mip levels exist to complete the KTX2 chain. Sampling the tail where multiple frames share a texel cannot preserve frame isolation.

## Isolated sound sources

The approved Hero fallback uses local MMAudio `small_44k`. The paid ElevenLabs key and Hunyuan weights were unavailable, and Stable Audio small-sfx access returned HTTP 401 during Preview. The command above keeps paid services off. This build reused the isolated seed-4201 onset, whoosh, air and tail sources, generated a fresh stationary wind layer and conditioned new Foley on the Hero video. The timed Foley plays in the accent and release. Two leveled bands from the wind give the sustain a continuous low-mid body under the airy layer. A deterministic synthesized pitch drop provides the separate sub.

Mastering uses SoX resampling, fourth-order high-pass filtering on generated material, pedalboard compression, stereo reflections, a 250 ms equal-power loop splice, peak control and FFmpeg R128 metering. The 1.15 s tail starts at 0.85 s. QA checks low-mid RMS in 100 ms windows every 25 ms, including windows that span the splice and a simulated 400 Hz low-pass sweep endpoint.

Use a separate [MMAudio](https://github.com/hkchengrex/MMAudio/tree/974010a026c731054592d8f777218bd9d85a6c24) environment with soundfile. This build used CPU PyTorch and torchaudio 2.8.0, torchvision 0.23.0 and torchcodec 0.7. Set `MMAUDIO_DIR` to that checkout and `MMAUDIO_PYTHON` to its absolute Python path. First use downloads weights. For remastering, replace `--local-mmaudio` with `--source-dir DIR` containing `onset_01` through `onset_04`, `accent_whoosh`, `loop_bed`, `body`, `tail_decay` and `foley` as separate WAVs. Regenerate `foley.wav` when the picture changes. Dry files and simulation caches stay local.

## Optional licensed path

For [Stable Audio](https://github.com/Stability-AI/stable-audio-3) Preview sources, set `STABLE_AUDIO_PYTHON` and replace `--local-mmaudio` with `--stable-preview`. For licensed Hero generation, omitting both `--local-mmaudio` and `--source-dir` invokes the medium model, [HunyuanVideo-Foley](https://github.com/Tencent-Hunyuan/HunyuanVideo-Foley) via `HUNYUAN_DIR`, `HUNYUAN_PYTHON` and `HUNYUAN_WEIGHTS`, and **four paid text requests** via `ELEVENLABS_API_KEY` to the [ElevenLabs sound effects API](https://elevenlabs.io/docs/api-reference/text-to-sound-effects/convert). External model outputs can vary.

## Pyromancy · Sprint 1

Use the environment above with the updated requirements, including Colour Science for integration against the CIE 1931 2° observer. This build uses the approved local MMAudio fallback for both tiers. Use a fresh directory per seed and tier.

```sh
set -e
tier=preview
out="blender_pipeline/cache/01_fire/$tier"
for name in fire_burst fire_plume fire_embers heat_haze_normal
do
  flock /tmp/elemental-spells-gpu.lock blender -b --factory-startup --python-exit-code 1 \
    -P "blender_pipeline/bake_$name.py" -- \
    --tier "$tier" --seed 4301 --out-dir "$out"
done
python3 blender_pipeline/pack_assets.py --spell 01_fire --tier "$tier" --seed 4301 --in-dir "$out"
mkdir -p qa/01_fire
cp "$out/fire_burst_preview.mp4" qa/01_fire/
python3 audio_pipeline/build_fire_audio.py --tier "$tier" --seed 4301 \
  --video-ref qa/01_fire/fire_burst_preview.mp4
python3 qa/verify_assets.py --spell 01_fire
python3 qa/verify_audio.py --spell 01_fire
python3 qa/test_fire.py
```

Set `tier=hero` for 128 samples, a 160-cell domain, 3× noise and doubled tile and haze dimensions. Both volume scripts also accept `--vdb-dir` with 64 centered, Z-up VDB files in frame order. Each volume has a separate simulation cache. When baking in parallel use separate working directories for Mantaflow's wavelet tile and gather the EXRs into the packer's input directory. The packer emits the LUT and converts the torus-mapped Cycles height pass into a wrapped OpenGL normal map. To regenerate only the lookup table, run `python3 blender_pipeline/gen_blackbody_lut.py` and repack before committing to update the manifest.

### Rebuild the burst and cinders only

Start from the existing Hero package. Use a fresh output folder and the shared lock for each bake so a runtime benchmark can use the GPU between jobs. The selective pack checks the tier, seed, channel conventions and shared noise hash against the existing manifest. It preserves the plume, haze, LUT and audio entries. Review timing against the approved picture before deciding whether to regenerate Foley.

```sh
set -e
out="blender_pipeline/cache/01_fire/polish"
for name in fire_burst fire_embers
do
  flock /tmp/elemental-spells-gpu.lock blender -b --factory-startup -t 12 --python-exit-code 1 \
    -P "blender_pipeline/bake_$name.py" -- --tier hero --seed 4301 --out-dir "$out"
done
python3 blender_pipeline/pack_assets.py --spell 01_fire --tier hero --seed 4301 \
  --in-dir "$out" --only fire_burst fire_embers
cp "$out/fire_burst_preview.mp4" qa/01_fire/
python3 qa/verify_assets.py --spell 01_fire
python3 qa/01_fire/measure_polish.py
python3 qa/verify_audio.py --spell 01_fire
python3 qa/test_fire.py
python3 qa/test_astra.py
```

### Runtime channels

The LUT samples 800–6500 K at 256 uniformly spaced temperatures. Four identical rows fit a BC6H block. Sample the center row at `u = (0.5 + 255 * temperature) / 256` with clamping. The volume `bbf_e.A` channel stores normalized artistic temperature calibrated from the integrated Cycles flame pass. It drives the LUT. The RGB atlas already contains premultiplied HDR emission. The cinder scalar is normalized peak emission. The renderer should spawn successive plume instances while channeling. These are finite sequences, so wrapping the last frame back to the first would restart ignition.

Audio uses isolated combustion snaps, draft, roaring bed, whip, ember release and burst-conditioned Foley. The 72–34 Hz pressure drop is synthesized locally. For repeat mastering, supply the same nine dry WAV roles as above via `--source-dir`. Keep each tier's picture-conditioned Foley separate.

## Aeromancy · Sprint 2

Use the same Blender, KTX, audio and Python environments as above. Start with `tier=preview`, then repeat with `tier=hero` and its own cache. Run from the repository root. The GPU lock is shared with the live desktop benchmark.

```sh
set -e
tier=preview
out="blender_pipeline/cache/02_wind_smoke/$tier"
for name in smoke_ribbon wind_slash wind_debris wind_shear_normal
do
  flock /tmp/elemental-spells-gpu.lock blender -b --factory-startup -t 12 --python-exit-code 1 \
    -P "blender_pipeline/bake_$name.py" -- --tier "$tier" --seed 4401 --out-dir "$out"
done
python3 blender_pipeline/pack_assets.py --spell 02_wind_smoke --tier "$tier" --seed 4401 --in-dir "$out"
mkdir -p qa/02_wind_smoke
cp "$out/wind_slash_preview.mp4" qa/02_wind_smoke/
python3 audio_pipeline/build_wind_audio.py --tier "$tier" --seed 4401 \
  --video-ref qa/02_wind_smoke/wind_slash_preview.mp4
python3 qa/verify_assets.py --spell 02_wind_smoke
python3 qa/verify_audio.py --spell 02_wind_smoke
python3 qa/test_astra.py
python3 qa/test_fire.py
```

The 64-frame bakes accept `--vdb-dir` with 64 centered Z-up density volumes sorted in frame order. The slash adds a tapered Geometry Nodes profile to the wake. The packer rolls the projected camera passes together before calculating optical flow. The emission scalar is max RGB divided by the declared peak. The slipstream normal uses the same wrapped OpenGL tangent convention as heat haze. Its fine striations run along U.

The approved local MMAudio path uses `MMAUDIO_DIR` and `MMAUDIO_PYTHON`. The eight dry recordings can be reused across tiers. Generate fresh video-conditioned Foley for each picture. To master from cached sources, pass `--source-dir DIR` with those nine WAV files. Pressure below 80 Hz comes from the deterministic pitch sweep alone.

## Hydromancy · Sprint 3

Run each tier in a fresh output directory. Review Preview before setting `tier=hero`. The liquid bake places its FLIP cache under `$out/crown`. Pass `--vdb-dir DIR` to the splash bake to relocate the cache.

```sh
set -e
tier=preview
out="blender_pipeline/cache/03_water_refraction/$tier"
export OMP_NUM_THREADS=12
for name in water_splash water_stream water_droplets water_surface
do
  flock /tmp/elemental-spells-gpu.lock blender -b --factory-startup -t 12 --python-exit-code 1 \
    -P "blender_pipeline/bake_$name.py" -- --tier "$tier" --seed 4501 --out-dir "$out"
done
python3 blender_pipeline/pack_assets.py --spell 03_water_refraction --tier "$tier" --seed 4501 --in-dir "$out"
mkdir -p qa/03_water_refraction
cp "$out/water_splash_preview.mp4" qa/03_water_refraction/
python3 audio_pipeline/build_water_audio.py --tier "$tier" --seed 4501 \
  --video-ref qa/03_water_refraction/water_splash_preview.mp4
python3 qa/verify_assets.py --spell 03_water_refraction
python3 qa/verify_audio.py --spell 03_water_refraction
python3 qa/test_astra.py
python3 qa/test_fire.py
```

Sample each animated `normal` at the same tile coordinates as `rlt_a`. Decode XY as `2 * rg - 1` and reconstruct Z with a clamped square root. X follows world X, Y follows world Z. Convert positive Y to decreasing row numbers only when addressing top-left screen pixels. The alpha channel carries liquid coverage and spray, with the specular contribution already premultiplied. Keep the live desktop visible through the liquid. End the 64-frame sequences on their clear tile.

The `water_surface` set pairs a repeating `ripple_normal` map with `caustics` at the same UV. RGBA stores focused light, height, foam and transmission thickness. The pressure field evolves on a periodic grid. Collimated light refracts through each surface normal at water IOR 1.333.

The approved local MMAudio workflow uses the same environment as Aeromancy. For repeat mastering, pass `--source-dir DIR` containing the eight isolated takes from `water_prompts.py` plus `foley.wav` generated from that tier's splash clip. Only the synthesized plunge feeds the sub stem.
