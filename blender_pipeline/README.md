# Arcane Rift asset build

The Sprint 0 preview uses seed 4201. Run commands from the repository root. Git LFS stores the runtime textures, WAV files and picture reference. Use `git lfs pull` before validation.

## Environment

Use Python 3.12 in a virtual environment for packing, mastering and QA.

```sh
python3.12 -m venv blender_pipeline/.venv
. blender_pipeline/.venv/bin/activate
python -m pip install -r blender_pipeline/requirements.txt
```

The preview used Blender 5.2.6 LTS on an RX 7900 XT with HIP 6.4, Khronos KTX-Software 4.4.2, FFmpeg and SoX. Put the executables on PATH. Blender uses its own Python. Set OCIO to Blender's colormanagement/config.ocio if it is outside /usr/share/blender/datafiles. Inspect the Blender log for HIP fallback warnings.

## Rebuild the preview

```sh
set -e
tier=preview
out="blender_pipeline/cache/$tier"
for name in rift_vortex sigil_eight spark_embers
do
  blender -b --factory-startup --python-exit-code 1 -P "blender_pipeline/bake_$name.py" -- \
    --tier "$tier" --seed 4201 --out-dir "$out"
done
python blender_pipeline/gen_blue_noise.py --seed 4201
python blender_pipeline/pack_assets.py --tier "$tier" --seed 4201 --in-dir "$out"
python audio_pipeline/build_konsole_summon_audio.py --tier "$tier" --seed 4201 \
  --video-ref "$out/rift_preview.mp4"
python qa/verify_assets.py --spell 00_konsole_summon
python qa/verify_audio.py --spell 00_konsole_summon
python qa/test_astra.py
```

Use separate output directories for different seeds. The packer replaces the runtime set in assets/00_konsole_summon. The render cache stays under blender_pipeline/cache. To render an external simulation, append `--vdb-dir /path/to/sequence` to the rift bake only. Supply 64 lexically ordered, centered, Z-up VDBs in a 4 m domain. The material uses density and flame. The Mantaflow cache also stores velocity and temperature. Dual TV-L1 measures forward motion in the rendered planes.

The atlas includes 4 edge texels per side at mip zero. At runtime clamp animated UVs to each inner rectangle, including the filter footprint. For bilinear filtering with a full texel of replicated margin, cap LOD at 2. Lower resolution mip levels exist to complete the KTX2 chain. Sampling the tail where multiple frames share a texel cannot preserve frame isolation.

## Isolated sound sources

The approved preview uses MMAudio small_44k for each onset, whoosh, bed and tail because Stable Audio small-sfx returned HTTP 401. A separate MMAudio pass uses the rendered rift video for timed foley. The weight layer is a deterministic synthesized pitch drop. Mastering uses SoX resampling, fourth-order high-pass filtering on generated material, compression, short stereo reflections, an equal-power 250 ms loop splice, peak control and FFmpeg R128 metering. The tail lasts 1.15 seconds so a start at 0.85 seconds reaches silence at 2 seconds.

Use a separate [MMAudio](https://github.com/hkchengrex/MMAudio/tree/974010a026c731054592d8f777218bd9d85a6c24) environment with soundfile. The preview used CPU PyTorch and torchaudio 2.8.0, torchvision 0.23.0 and torchcodec 0.7. Set MMAUDIO_DIR to that checkout and MMAUDIO_PYTHON to its absolute Python path. First use downloads weights. To remaster isolated dry sources, pass `--source-dir DIR` containing onset_01 through onset_04, accent_whoosh, loop_bed, tail_decay and foley as separate WAVs. The build always synthesizes sub_weight.

For licensed [Stable Audio](https://github.com/Stability-AI/stable-audio-3) preview sources, set STABLE_AUDIO_PYTHON to that environment's Python and add `--stable-preview`. For hero builds set tier to hero in both steps. Hero audio requires the medium model, [HunyuanVideo-Foley](https://github.com/Tencent-Hunyuan/HunyuanVideo-Foley) via HUNYUAN_DIR, HUNYUAN_PYTHON and HUNYUAN_WEIGHTS, and ELEVENLABS_API_KEY. Hero generation sends four text prompts to the [ElevenLabs sound effects API](https://elevenlabs.io/docs/api-reference/text-to-sound-effects/convert) and incurs service charges. External model outputs can vary. Keep the dry sources if exact remastering is needed.
