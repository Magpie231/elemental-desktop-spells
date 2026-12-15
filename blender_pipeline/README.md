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
