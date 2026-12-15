# Work Order — Astra 6.3 (Sprint 0: `00_konsole_summon`)

> **From:** Gemini Neon (Lead)
> **To:** Astra 6.3 (Tech-Art, Headless Blender, Asset Packing, SFX & Video/Audio QA)
> **Branch:** `feat/00-konsole-summon`
> **Authoritative Contracts:** Read [docs/PRODUCTION_BIBLE.md](../../docs/PRODUCTION_BIBLE.md) and [spells/00_konsole_summon/SPEC.md](./SPEC.md) in full before writing a single line of code.

---

## 1. Mission & Ownership Boundaries

You are building the **studio-grade offline visual, audio, and automated QA asset pipeline** for Sprint 0 (**Arcane Rift — Vertical `8` Konsole Summon**).

- **Owned Directories (ONLY write inside these):**
  - `blender_pipeline/`
  - `audio_pipeline/`
  - `assets/`
  - `qa/`
  - `spells/00_konsole_summon/QA_REPORT.md` (during Stage 2 after Fable's capture)
- **Do NOT touch:** `engine/`, `shaders/`, `kwin_effect/`, `tools/`, `docs/PRODUCTION_BIBLE.md`, or `dispatch/STATUS.md`.
- **Non-Negotiable Quality Mandate:** Zero programmer art, zero 8-bit sRGB PNG runtime exports, zero unpadded atlas tiles, zero dark matte halos. Every hero visual comes from headless **Blender 5.2+ LTS (`bpy` + Cycles HIP + Mantaflow/OpenVDB + Geometry Nodes + OIDN)** rendered to **16-bit half-float Linear Rec.709 OpenEXR (`view_transform = 'Raw'`)** and compiled into GPU-native **KTX2 (`BC6H` / `BC7` / `BC5` / `BC4`)** with full mipmap chains.

---

## 2. Deliverables Checklist

### 2.1 Shared Blender Rig & Blue Noise (`blender_pipeline/`)
1. **`blender_pipeline/common_rig.py`**
   - Auto-configures Cycles HIP on AMD RX 7900 XT (falls back gracefully to CPU only if HIP device enumeration fails, logging a clear warning).
   - Locks color management: `display_device = 'sRGB'`, `view_transform = 'Raw'`, `look = 'None'`, `exposure = 0.0`, `sequencer_colorspace_settings.name = 'Linear Rec.709'`.
   - Configures 16-bit half-float OpenEXR output (`DWAA` or `PIZ`) + **OpenImageDenoise (OIDN)** with albedo/normal auxiliary passes where applicable.
   - Implements the reusable **6-Way Directional Lighting Rig** (`+X` Right, `-X` Left, `+Z` Top, `-Z` Bottom, `+Y` Front, `-Y` Back) plus isolated **Emissive/Blackbody** and **Alpha/Transmittance** passes.
   - Supports optional `--vdb-dir <path>` drop-in ingestion so external Houdini/EmberGen OpenVDB caches (`density`, `flame`, `temperature`, `velocity`) render through the exact same rig without code edits.
2. **`blender_pipeline/gen_blue_noise.py`**
   - Generates a mathematically verified, tileable `256x256` **Void-and-Cluster Blue Noise** texture and packs it to `assets/common/blue_noise_256.ktx2` (`R8_UNORM` or `BC4_UNORM`).

### 2.2 Sprint 0 Headless Blender Bake Scripts (`blender_pipeline/`)
Every bake script MUST accept `--tier preview|hero`, `--seed <int>`, and `--out-dir <path>` (plus optional `--vdb-dir <path>` on volumetric scripts):

1. **`blender_pipeline/bake_rift_vortex.py`**
   - Simulates a swirling vertical dimensional rift smoke/plasma vortex using headless Blender **Mantaflow** (adaptive domain, vorticity confinement, buoyancy, physical dissolution, high-res noise up-res `2x` preview / `3x–4x` hero) cached to OpenVDB (`.vdb`) containing `density`, `flame`, `temperature`, `velocity`.
   - Renders 64 frames (`8x8` atlas, `native_fps = 30.0`) through the 6-way directional rig + unclipped linear HDR emissive pass (`hdr_peak_radiance` in `8.0–14.0` linear Rec.709, arcane cyan-white core + violet-indigo plasma) + Cycles Vector pass (and/or linear EXR sequence for dense Dual-TVL1 optical flow).
   - `--tier=preview`: `256px` tiles, 32 Cycles samples + OIDN (~30–90s on RX 7900 XT).
   - `--tier=hero`: `512px` tiles, 128–256 Cycles samples + OIDN, high-voxel Mantaflow.
2. **`blender_pipeline/bake_sigil_eight.py`**
   - Builds the sculpted **Vertical `8` Arcane Sigil** in headless Blender via **Geometry Nodes + Subdivision + Physical Displacement + Bevel** (interlocking crystalline/metallic arcane bands with etched runes and beveled depth—never a flat 2D curve).
   - Bakes via Cycles cage/orthographic rig to 16-bit linear EXRs (`1024x1024` preview / `2048x2048` hero):
     - Albedo (`linear_rec709`)
     - Tangent-Space Normal Map (**OpenGL/Vulkan Y-up** pinned in `PRODUCTION_BIBLE.md`)
     - ORM / Surface Mask (`R = AO`, `G = Roughness`, `B = Curvature/Edge-Wear`, `A = Height/Erosion Mask` radiating monotonically from the central crossing `1.0` to outer rune tips `0.0`)
     - Unclipped HDR Emissive (`2.0–12.0` linear cyan-white/pale-gold arcane veins)
     - Thickness / Transmission map (`BC4`)
   - Also bakes **`rift_burn_mask`** (`1024x1024` preview / `2048x2048` hero): seamless organic arcane fracture & vertical-seam burn mask (`R` = fine crack erosion, `G` = organic rift noise, `B` = edge curvature, `A` = vertical center-seam distance field) for Fable's `kwin-summon-effect`.
3. **`blender_pipeline/bake_spark_embers.py`**
   - Renders a 16-frame (`4x4`) flipbook of tumbling 3D beveled arcane crystal/ember shards with unclipped HDR emissive tips + 6-way lighting + motion vectors (`128px` tiles preview / `256px` tiles hero).

### 2.3 GPU-Native Asset Packer (`blender_pipeline/pack_assets.py`)
- Reads the 16-bit linear EXR renders and compiles all final KTX2 assets under `assets/00_konsole_summon/`:
  - Enforces **>= 4px mip-safe tile gutter** around every flipbook tile.
  - Performs **alpha-dilated (edge-padded) premultiplied alpha** on all color/6-way tiles so bilinear sampling and mipmaps never create dark matte halos or cross-tile bleed.
  - Computes / normalizes optical-flow motion vectors (`*_mv.ktx2`, `BC5_UNORM_BLOCK`) using Cycles Vector pass and/or OpenCV Dual-TVL1 on linear EXRs, recording exact `mv_max_displacement_px`.
  - Encodes KTX2 with full mipmap chains via `toktx` / `basisu` / `compressonatorcli` (if not in `$PATH`, check `/usr/bin`, `/home/ghost/.local/bin`, or build/install `KTX-Software` locally to `~/.local/`—never downgrade to PNG):
    - `BC6H_UFLOAT_BLOCK`: `*_emissive_hdr.ktx2`
    - `BC7_UNORM_BLOCK`: `*_rlt_a.ktx2`, `*_bbf_e.ktx2`, `*_albedo.ktx2`, `*_orm.ktx2`, `rift_burn_mask.ktx2`
    - `BC5_UNORM_BLOCK`: `*_normal.ktx2`, `*_mv.ktx2`
    - `BC4_UNORM_BLOCK` (or `R8_UNORM`): `*_thickness.ktx2`, `assets/common/blue_noise_256.ktx2`
  - Writes strict `assets/00_konsole_summon/manifest.json` matching `PRODUCTION_BIBLE.md` Section 4.4 verbatim (including SHA-256 checksums for every KTX2 file and linking `"audio_manifest": "audio/audio_manifest.json"`).

### 2.4 AAA 3-Stage Modular Audio Pipeline (`audio_pipeline/`)
Implement **`audio_pipeline/build_konsole_summon_audio.py`** supporting `--tier preview|hero`, `--seed <int>`, and `--video-ref <path/to/rift_preview.mp4>` following the frozen Audio Standard in `PRODUCTION_BIBLE.md` Section 4.5:

1. **Isolated Dry Source Generation (Split by Acoustic Role — NO single mixed AI clips):**
   - **Picture-Locked Hero Foley (rift tear, arcane crackle, Konsole impact):**
     - `--tier=hero`: **HunyuanVideo-Foley** (`48 kHz` audio VAE + Synchformer) driven directly off the Blender rift vortex preview MP4 (and re-runnable on Fable's `replay_gesture.sh` MP4).
     - `--tier=preview`: **MMAudio** (~157M params, fast local generation) picture-locked to the preview MP4.
   - **Round-Robin One-Shot Transients (`onset_01.wav`, `onset_02.wav`, `onset_03.wav`, optional `onset_04.wav`; mono, `<= 5 ms` attack):**
     - `--tier=hero`: **ElevenLabs Sound Effects v2** API (dry, crisp arcane glass-stone fracture & electric spark bursts).
     - `--tier=preview`: **Stable Audio 3.0 `small-sfx`** (local CPU/GPU reproducible).
   - **Elemental Sustain Bed (`loop_bed.wav`, stereo) & Dissipation Tail (`tail_decay.wav`, stereo):**
     - `--tier=hero`: **Stable Audio 3.0 `medium`** (GPU).
     - `--tier=preview`: **Stable Audio 3.0 `small-sfx`** (CPU/GPU).
   - **Sub-Bass Weight (`sub_weight.wav`, `20–80 Hz`, mono, phase correlation `>= +0.95`):**
     - **Pure deterministic synthesis ONLY** (headless **SuperCollider**, **Faust**, or Python `scipy`/`numpy` sine/triangle pitch sweep + controlled soft saturation). **AI-generated sub-bass below `80 Hz` is strictly banned.**
2. **Headless Studio Mastering Chain (`pedalboard` + `SoX` + `FFmpeg`, optional headless REAPER):**
   - Apply a steep **`100 Hz` high-pass filter (`24 dB/oct`)** to ALL AI-generated mid/high stems so they never collide with `sub_weight.wav` (`20–80 Hz`).
   - Apply transient shaping and subtle studio convolution reverb IRs (`*.ir`, tracked in Git LFS) sparingly so dry stems remain responsive to Fable's real-time DSP modulation.
   - Engineer `loop_bed.wav` with **zero-crossing equal-power crossfading (`>= 250 ms` overlap)** for mathematically click-free wraparound.
   - Master every stem to **EBU R128 `-14.0 ± 1.0 LUFS` integrated** and **`<= -1.0 dBTP` true peak** at **`48000 Hz / 24-bit` uncompressed PCM WAV (`pcm_s24le`)** — **mono** for positional one-shots (`onset_*.wav`, `accent_whoosh.wav`) and `sub_weight.wav`, **stereo** for `loop_bed.wav` and `tail_decay.wav`.
   - Output `assets/00_konsole_summon/audio/audio_manifest.json` conforming verbatim to `PRODUCTION_BIBLE.md` Section 4.5 (sample rate, bit depth, channels, LUFS, true peak, loop points, RTPC defaults, SHA-256).

### 2.5 Stage 1 Automated Visual & Audio Gates (`qa/verify_assets.py` & `qa/verify_audio.py`)
1. **`qa/verify_assets.py`** (`python3 qa/verify_assets.py --spell 00_konsole_summon`) — exits non-zero on ANY failure:
   - Validates `manifest.json` schema version `1`, required fields, `premultiplied_alpha == true`, `normal_y_convention == "opengl_y_up"`, and SHA-256 integrity of every KTX2 file.
   - Parses KTX2 headers to confirm exact Vulkan formats (`BC6H` / `BC7` / `BC5` / `BC4` / `R8`), dimensions, and full mipmap chains.
   - Verifies `gutter_px >= 4`, non-zero tile border alpha-dilation sanity, non-degenerate motion vector distribution (`mv_max_displacement_px > 0` and realistic spread), and unclipped HDR peak radiance `> 1.0` (`2.0–16.0` expected).
   - Renders **AgX-toned QA contact sheets** under `qa/00_konsole_summon/` composited over `#000000` (black), `#555555` (neutral grey — exposes dark matte halos), and `#00FF88` (chroma-key green — exposes edge bleed), plus motion-vector visualization and 6-way lightmap channel sheets.
2. **`qa/verify_audio.py`** (`python3 qa/verify_audio.py --spell 00_konsole_summon`) — exits non-zero on ANY failure:
   - Verifies `audio_manifest.json` schema version `1` and SHA-256 checksums for every stem (`onset_01..03/04.wav`, `sub_weight.wav`, `loop_bed.wav`, `accent_whoosh.wav`, `tail_decay.wav`).
   - Enforces strictly **`48000 Hz`, `24-bit` PCM WAV** (`mono` for positional one-shots & `sub_weight.wav`; `stereo` for `loop_bed.wav` & `tail_decay.wav`) — fails if any `.mp3`/`.ogg` exists under `assets/`.
   - Enforces **EBU R128 `-14.0 ± 1.0 LUFS` integrated** and **`<= -1.0 dBTP` true peak** (zero digital clipping).
   - Verifies `onset_*.wav` leading silence `<= 5 ms` before transient peak.
   - Verifies `loop_bed.wav` wraparound discontinuity check (zero sample-step clicks at loop boundary).
   - Verifies `sub_weight.wav` stereo phase correlation **`>= +0.95`** (strictly mono-compatible below `80 Hz`) and verifies AI mid/high stems have clean `< 100 Hz` rolloff (`24 dB/oct` HPF verified).
   - Emits waveform/spectrogram QA sheet under `qa/00_konsole_summon/`.

---

## 3. Execution Order & Handoff Protocol

1. **Preview Pass First (Unblocks Fable Immediately):**
   - Run all Blender bakes with `--tier=preview --seed=4201` (also rendering a compact rift preview MP4 to feed picture-locked foley), run `pack_assets.py`, run `audio_pipeline/build_konsole_summon_audio.py --tier=preview --seed=4201 --video-ref <preview_mp4>`, and run BOTH `python3 qa/verify_assets.py --spell 00_konsole_summon` and `python3 qa/verify_audio.py --spell 00_konsole_summon`.
   - Inspect your own generated contact sheets over `#000000`, `#555555`, and `#00FF88` (and audio spectrogram/loop checks) to verify **zero dark matte halos**, **zero cross-tile bleed**, crisp 3D sigil normal relief, convincing volumetric smoke, and clean `< 80 Hz` vs `100 Hz+` spectral separation.
   - Commit and push your scripts, preview-tier KTX2/WAV/manifests, and Stage 1 QA sheets to `feat/00-konsole-summon` (LFS tracks `*.ktx2`, `*.wav`, `*.ir`, `*.exr`).
2. **Hero Tier Readiness:**
   - Ensure `--tier=hero --seed=4201` works cleanly for both Blender bakes and `build_konsole_summon_audio.py` (`HunyuanVideo-Foley` + `ElevenLabs v2` + `Stable Audio 3.0 medium` + deterministic `sub_weight.wav` + `pedalboard`/REAPER master).
3. **Stage 2 Video + Audio QA Audit (After Fable Captures `capture.mp4`):**
   - Once Fable runs `tools/replay_gesture.sh --spell 00_konsole_summon --seed 4201` and pushes `qa/00_konsole_summon/capture.mp4` + keyframes (`t = 0.0s, 0.2s, 0.5s, 1.0s, 2.0s`), inspect the actual rendered video, stills, and audio track and author `spells/00_konsole_summon/QA_REPORT.md` explicitly auditing:
     - Visual look-dev (halos, optical-flow 120Hz smoothness, 3D sigil bevels, KWin rift-burn unfurl).
     - Audio-visual onset alignment (`<= 25 ms` perceived sync on rift tear and Konsole materialization).
     - Smoothness of velocity-to-filter sweeps and stereo panning across the 43" `DP-1` display.
     - Low-end clarity (zero mud between synthesized `sub_weight` and elemental mids) and absence of loop seams.
     - Clear **PASS / FAIL** gate verdict.
