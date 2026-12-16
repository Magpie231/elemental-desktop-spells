# Elemental Desktop Spells — Production Bible

## Solar preview · 2026-12-16

The shared host still accepts reference-space pointer positions, held state
and a one-tick cast edge. Preserve its 60 Hz timeline, seeded emission order,
input policy, audio banks and IPC. The optional 120 Hz presentation pass may
extrapolate a view of the current simulation. It must never fire a second
cast, advance an orbit or deposit droplet impacts twice.

The original assembly kernels remain the CPU path. Solar adds AVX2 and
AVX-512 kernels at the CPU/GPU boundary, with pressure, persistent
volumetric transport, particles and optical response on Vulkan. Measure
the actual dispatch or host loop before choosing a specialization. Test
both solvers, both output curves and the CPU fallback. Distinguish a
renderer fence from a displayed frame when reporting performance.

Fire's gesture controls duration. Holding builds a local sunrise in a
moving field of combustion. Release tears the smoke apart and clears the
field behind the pressure wave. Give the skull and Gale's three figures
depth through extinction and scattering in that field. Keep a smoke-only
switch. The optional shore belongs to the player and offline review. The
desktop always preserves transparency and never captures the applications
beneath it.

See the [implementation guide](../blender_pipeline/pyre_asm/README.md),
[desktop controls](../engine/README.md) and [measurement protocol](../qa/solar/README.md).

## Assembly VFX standard · v0.2.1

The project owner selected the hand-written assembly Pyre treatment over all
earlier fire passes after comparing the rendered effects. Its rolling front,
gold core, red cooling edge, ember drag and lit smoke are the visual reference
for subsequent work. This is an art-direction decision. Benchmark changes on
the target machine before making performance claims.

**New visual effects start in assembly.** Write a dedicated x86-64 System V
kernel for the distinctive physics or optical response. Keep projection,
per-spell choreography and composition in the shared host. Reuse the exact
same kernels for live playback, interactive review and offline export. Keep
linear radiance above 1 through bloom, map into FP16 scRGB for compatible
desktops and supply a tested transparent SDR path.

Every new spell needs scalar reference checks for its assembly math, bounds
and alpha tests, a reproducible seeded review, and a live interaction test
covering activation, cancellation, inhibition and idle. Measure playback
separately from offline capture. Check SDR and HDR negotiation separately
from physical HDR panel calibration. Inspect the result in motion.

For the unified release the artist and runtime work meet in
`blender_pipeline/pyre_asm`, `engine/`, `packaging/` and `qa/assembly`.
The new default replaces the older baked visual pipeline for spells 00–04.
The numbered Sprint 0 requirements below remain historical references for
that pipeline, including its ownership, asset gates and frame budgets.
The assembly player uses monotonic elapsed time and fixed 1/60 s substeps.
The audio manifests, IPC, inhibitor and side-button policy remain in use.
Holding the middle button on the hero display opens the live selector.
Point up for fire, right for water, down for wind or left for Confluence.
Release to select or return to the center to cancel. The selector stays
click-through and never casts. Side Back still invokes the Konsole gesture.
Confluence latches with Side Forward and a fresh right-button press fuses
the three bodies. See [the roadmap](ROADMAP.md) and [release checks](../qa/assembly/README.md).

## Sprint 0 reference

---

## 1. Platform, Hardware & Performance Envelope

### 1.1 Target Runtime Environment
- **OS:** Debian (`forky/sid`) x86_64
- **Compositor / Desktop:** KDE Plasma 6.7+ (`plasma-desktop 4:6.7.4+`), KWin 6 Wayland (`kwin-common 4:6.7.4+`), Konsole, PipeWire
- **GPU:** AMD Radeon RX 7900 XT (20 GB VRAM, RDNA3, Vulkan 1.4+, ROCm/HIP Cycles)
- **CPU:** AMD Ryzen 7 9800X3D
- **Authoring Toolchain (Local):** Blender 5.2+ LTS (`bpy` + Cycles HIP + Mantaflow + OpenVDB + OIDN), `ffmpeg`, `sox` / Python `scipy`, `toktx` / `basisu` / `compressonatorcli`, `wf-recorder`

### 1.2 Display Topology & Hero Budget
| Output | Resolution & Refresh | Color / HDR | Compute Tier |
| :--- | :--- | :--- | :--- |
| **`DP-1`** (Hero) | `3840x2160` @ `120Hz` | HDR10 / scRGB wide-gamut OLED | Full AAA pass (half-res 2.5D fluid `1920x1080`, 4K flipbooks/particles, 3-layer analytical HDR bloom, blue-noise dithering) |
| **`DP-2`** (Side) | `1920x1080` @ 60–120Hz (landscape) | SDR | Lightweight only — no heavy fluid/refraction hero passes |
| **`HDMI-A-1`** (Side) | `1080x1920` @ 60Hz (portrait) | SDR | Lightweight only — no heavy fluid/refraction hero passes |

### 1.3 Performance & Latency Budgets
- **Active Spell GPU Frame Time (`DP-1` 4K/120Hz):** `<= 4.0 ms` total overlay pass on RX 7900 XT (leaves `> 4.3 ms` headroom inside the `8.33 ms` 120Hz budget for KWin and desktop apps).
- **Idle Desktop (No Active Spell):** `0.0 ms` GPU compute (overlay surface unmapped or empty damage region; fluid solver sleeps when velocity/density energy decays below `1e-4`).
- **Fullscreen 3D / Game Inhibited State:** `0%` GPU, `< 0.1%` CPU (`spell-daemon` drops to `2 Hz` inhibitor poll; overlay hidden/unmapped; PipeWire stream corked).
- **Pointer Ingestion Rate:** `>= 1000 Hz` raw evdev/Wayland input sampling with monotonic `CLOCK_MONOTONIC` timestamps.
- **Audio-Visual Sync Latency:** `<= 25 ms` from gesture recognition / cast onset to PipeWire audio onset.
- **Frame-Rate Independence:** Zero hardcoded `60fps` or `120fps` step constants. All fluid steps, particle integration, optical-flow flipbook playback, and KWin summon shaders advance strictly by clamped `dt` (in seconds) derived from monotonic presentation timestamps.

---

## 2. Directory Ownership & Multi-Agent Rules

| Path | Owner | Scope |
| :--- | :--- | :--- |
| `docs/PRODUCTION_BIBLE.md` | **Gemini Neon** | Global technical contracts, schemas, Ban List, Done Means |
| `dispatch/STATUS.md` | **Gemini Neon** | Live sprint roadmap, baton holder, PR/branch tracking |
| `spells/<nn_spell>/SPEC.md` | **Gemini Neon** | Spell art/interaction/timing/audio/shader specification |
| `spells/<nn_spell>/ASTRA_PROMPT.md` | **Gemini Neon** | Self-contained work order for Astra 6.3 |
| `spells/<nn_spell>/FABLE_PROMPT.md` | **Gemini Neon** | Self-contained work order for Fable 5.2 |
| `blender_pipeline/` | **Astra 6.3** | Headless `bpy` generators, Mantaflow/OpenVDB rigs, `pack_assets.py` |
| `audio_pipeline/` | **Astra 6.3** | 4-stem SFX layering, DSP mastering, zero-cross loop scripts |
| `assets/` | **Astra 6.3** | Compiled KTX2 atlases, PBR maps, Blue Noise, WAV stems, `manifest.json` |
| `qa/` | **Astra 6.3** | `verify_assets.py`, Stage 1 contact sheets, Stage 2 QA artifacts |
| `spells/<nn_spell>/QA_REPORT.md` | **Astra 6.3** | Stage 2 video + audio look-dev critique back to Neon/Fable |
| `engine/` | **Fable 5.2** | `spell-daemon`, gesture recognizer, fullscreen inhibitor, `spell-overlay`, PipeWire SFX |
| `shaders/` | **Fable 5.2** | Vulkan/WGPU compute & fragment shaders (fluid, 6-way flipbook, refraction, bloom) |
| `kwin_effect/` | **Fable 5.2** | Minimal KWin 6 C++ `kwin-summon-effect` plugin + CMake build |
| `tools/` | **Fable 5.2** | `replay_gesture.sh` deterministic macro, `wf-recorder` capture, still scrubber |

### 2.1 Git & LFS Policy
- Binary assets (`*.ktx2`, `*.exr`, `*.vdb`, `*.wav`, `*.ir`, `*.mp4`) MUST be tracked via Git LFS (`.gitattributes`).
- Raw intermediate `.vdb` or uncompacted multi-GB render caches stay outside git (`.gitignore` covers `blender_pipeline/cache/`, `work/`, `tmp/`). Committed masters under `assets/` are final runtime KTX2/WAV/JSON packages (plus compact reference EXRs/contact sheets under `qa/` where needed for audit).
- Every vertical slice sprint develops on its feature branch (`feat/00-konsole-summon`, `feat/01-fire`, etc.) and merges to `main` only after passing both QA Gates.

---

## 3. Color Management, Coordinate Space & HDR Contract

### 3.1 Scene-Referred Linear HDR Pipeline
- **Authoring Space (Blender Cycles):** `Linear Rec.709` (D65 white point) with `view_transform = 'Raw'`, `look = 'None'`, `exposure = 0.0` for all production color, emissive, 6-way lightmap, alpha, normal, ORM, and motion-vector EXR outputs (`16-bit half-float` multi-layer OpenEXR, `DWAA` or `PIZ` compression).
- **QA Contact Sheets Only:** `AgX` view transform is permitted strictly for human-viewable PNG/JPG QA contact sheets—never for production runtime textures.
- **Runtime Working Space (`spell-overlay`):** `VK_FORMAT_R16G16B16A16_SFLOAT` linear Rec.709 (scRGB-compatible) render target.
- **Emissive Radiance Range:**
  - Diffuse/reflected albedo & 6-way directional irradiance reside in `[0.0, 1.0]`.
  - Unclipped linear emissive radiance (arcane core, fire, lightning, hot embers) retains true scene-referred values in `[1.0, 16.0]` linear (soft ceiling `16.0` for Sprint 0; peak documented per asset in `manifest.json -> hdr_peak_radiance`).
  - Reference white `1.0` linear maps to SDR paper white (`203 nits` on HDR10 / `wp_color_management_v1`, adjustable via runtime config `sdr_white_nits`). Peak HDR display output targets `1000 nits` (`~4.9x` reference white) with an analytical soft shoulder (ACES/AgX-like highlight roll-off) so `2.0–16.0` emissive cores drive realistic 3-layer analytical HDR bloom without flat neon clipping.
  - On SDR monitors (`DP-2`, `HDMI-A-1`) or when HDR is disabled on `DP-1`, apply filmic tone-mapping + sRGB OETF before presentation.

### 3.2 Coordinate & Normal-Map Conventions (Pinned)
- **Screen Coordinates:** Physical pixels on target output; origin `(0, 0)` at **top-left**, `+X` right, `+Y` down (`3840x2160` on `DP-1`).
- **Texture UV Space:** Standard Vulkan/KTX2 top-left `(0, 0)` to bottom-right `(1, 1)`.
- **Tangent-Space Normal Maps (`*_normal.ktx2`):**
  - Convention: **OpenGL / Blender Y-up (`+X` Right, `+Y` Up, `+Z` Out of surface toward viewer)**.
  - Stored in `BC5_UNORM_BLOCK` (2-channel `RG`): `nx = R * 2.0 - 1.0`, `ny = G * 2.0 - 1.0`, `nz = sqrt(max(0.0, 1.0 - nx*nx - ny*ny))`.
  - When computing screen-space lighting or refraction offsets in Vulkan top-left UV coordinates (`+v` downward), Fable's shaders MUST negate `ny` when converting tangent `+Y` to screen `+Y` (`refract_uv_offset = vec2(nx, -ny) * strength`).
- **Blue Noise Dithering:**
  - Canonical asset: `assets/common/blue_noise_256.ktx2` (`256x256`, tileable Void-and-Cluster, `R8_UNORM` or `BC4_UNORM`, linear, no mipmaps needed or mip0 sampled via `texelFetch(ivec2(gl_FragCoord.xy) & 255, 0)`).
  - Applied in final composite pass to eliminate OLED/HDR dark-gradient banding and for stochastic alpha where used.

---

## 4. Frozen Asset Contracts (Astra 6.3 -> Fable 5.2)

### 4.1 6-Way Directional Lightmap Flipbook Contract
All volumetric effects (arcane rift smoke, fire, wind smoke, water mist) ship as synchronized KTX2 atlases with full mipmap chains, minimum **4px mip-safe tile gutter** around every tile, and **alpha-dilated (edge-padded) premultiplied alpha**:

| File Suffix | KTX2 Format | Color Space | Channel Layout |
| :--- | :--- | :--- | :--- |
| `*_rlt_a.ktx2` | `BC7_UNORM_BLOCK` | Linear | `R = Right (+X)`, `G = Left (-X)`, `B = Top (+Z)`, `A = Alpha / Transmittance` |
| `*_bbf_e.ktx2` | `BC7_UNORM_BLOCK` | Linear | `R = Bottom (-Z)`, `G = Back (-Y)`, `B = Front (+Y)`, `A = Normalized Emissive / Temperature` (`linear_emissive = A * hdr_peak_radiance`) |
| `*_emissive_hdr.ktx2` *(required for hero polychromatic HDR fire/plasma/rifts)* | `BC6H_UFLOAT_BLOCK` | Linear HDR Float | `RGB = Unclipped Linear Emissive Radiance (0.0 – 16.0+)` |
| `*_mv.ktx2` | `BC5_UNORM_BLOCK` | Linear Data | `R = (dx / mv_max_displacement_px) * 0.5 + 0.5`, `G = (dy / mv_max_displacement_px) * 0.5 + 0.5` (`+dx` right, `+dy` down in UV/pixel space from frame `N` -> `N+1`) |

**Optical-Flow 120Hz Blending Rule (Shader Contract):**
Given continuous frame index `f = time * native_fps`, let `f0 = floor(f)`, `f1 = min(f0 + 1, frame_count - 1)`, and `blend = fract(f)`.
1. Sample motion vector `mv0` at tile `f0` and `mv1` at tile `f1`, decode to tile-UV displacement `d = (mv * 2.0 - 1.0) * (mv_max_displacement_px / tile_inner_px)`.
2. Advect `uv0 = tile_uv - d0 * blend` and `uv1 = tile_uv + d1 * (1.0 - blend)` (clamped strictly inside the tile's inner safe rect excluding the 4px gutter).
3. Blend color/lightmap/emissive/alpha samples linearly by `blend`.

### 4.2 Hero 3D Geometry PBR & Erosion Map Contract
Baked in headless Blender Cycles from high-poly Geometry Nodes + Subdivision + Physical Displacement + Bevel meshes:
- `*_albedo.ktx2`: `BC7_UNORM_BLOCK` (linear) or `BC7_SRGB_BLOCK` (declared explicitly in `manifest.json`).
- `*_normal.ktx2`: `BC5_UNORM_BLOCK`, OpenGL Y-up tangent space.
- `*_orm.ktx2`: `BC7_UNORM_BLOCK` linear — `R = Ambient Occlusion`, `G = Roughness`, `B = Curvature / Edge-Wear`, `A = Height / Erosion Mask` (`0.0` = erodes first / outer tip, `1.0` = erodes last / core).
- `*_emissive_hdr.ktx2`: `BC6H_UFLOAT_BLOCK`, linear HDR float for glowing runes/rift edges.
- `*_thickness.ktx2` *(when refraction/transmission applies)*: `BC4_UNORM_BLOCK` linear thickness/transmission map.

### 4.3 Dual-Tier Headless Blender CLI Contract
Every `blender_pipeline/bake_*.py` script MUST support:
```bash
blender --background --python blender_pipeline/bake_<name>.py -- \
  --tier preview|hero \
  --seed <int> \
  --out-dir <path>
```
- `--tier=preview`: Runs on local RX 7900 XT (Cycles HIP, fallback CPU only if HIP unavailable with warning), `256px` inner tile size (+ `4px` gutter = `264px` or `256px` padded tile with `248px` inner region — exact `tile_px` and `gutter_px` recorded in `manifest.json`), `32` Cycles samples + OIDN, completes in `<= 90s`.
- `--tier=hero`: Local overnight or cloud GPU runner, `512px–1024px` tiles, `128–256` Cycles samples + OIDN, high-voxel Mantaflow/OpenVDB (`upres 2x–4x`), deterministic `--seed`.
- **External VDB Drop-In:** Every volumetric bake script must accept optional `--vdb-dir <path>` to render external Houdini/EmberGen OpenVDB caches (`density`, `flame`, `temperature`, `velocity`) through the identical 6-way Cycles rig without modifying the script.

### 4.4 Asset Manifest Schema (`assets/<spell>/manifest.json`)
Every spell asset folder MUST ship a valid `manifest.json` conforming to schema version `1`:

```json
{
  "schema_version": 1,
  "spell_id": "00_konsole_summon",
  "tier": "preview",
  "seed": 4201,
  "color_space": "linear_rec709",
  "normal_y_convention": "opengl_y_up",
  "premultiplied_alpha": true,
  "flipbooks": {
    "rift_vortex": {
      "atlas_grid": { "rows": 8, "cols": 8 },
      "tile_px": 256,
      "gutter_px": 4,
      "frame_count": 64,
      "native_fps": 30.0,
      "looping": false,
      "mv_max_displacement_px": 18.5,
      "hdr_peak_radiance": 10.5,
      "files": {
        "rlt_a": "rift_vortex_rlt_a.ktx2",
        "bbf_e": "rift_vortex_bbf_e.ktx2",
        "emissive_hdr": "rift_vortex_emissive_hdr.ktx2",
        "mv": "rift_vortex_mv.ktx2"
      },
      "sha256": {
        "rift_vortex_rlt_a.ktx2": "<hex>",
        "rift_vortex_bbf_e.ktx2": "<hex>",
        "rift_vortex_emissive_hdr.ktx2": "<hex>",
        "rift_vortex_mv.ktx2": "<hex>"
      }
    }
  },
  "pbr_sets": {
    "sigil_eight": {
      "resolution_px": [1024, 1024],
      "hdr_peak_radiance": 12.0,
      "albedo_color_space": "linear_rec709",
      "files": {
        "albedo": "sigil_eight_albedo.ktx2",
        "normal": "sigil_eight_normal.ktx2",
        "orm": "sigil_eight_orm.ktx2",
        "emissive_hdr": "sigil_eight_emissive_hdr.ktx2"
      },
      "sha256": {}
    }
  },
  "audio_manifest": "audio/audio_manifest.json"
}
```

### 4.5 AAA Audio Production & Mastering Standard (`audio_pipeline/`)

Every spell follows the **AAA Studio 3-Stage Audio Pipeline**: (1) Isolated Dry Source Generation split by acoustic role + deterministic sub-bass synthesis, (2) Headless Studio Layering & Mastering (`Astra 6.3`), and (3) Real-Time 1000Hz Cursor-Driven DSP Modulation (`Fable 5.2`).

#### Approved Model & Synthesis Stack (Split by Acoustic Role)
| Stem / Role | Primary Model / Tool | Preview / Fallback | Rationale |
| :--- | :--- | :--- | :--- |
| **Picture-Locked Hero Foley** (discrete runes, portal rifts, window-summon impacts) | **HunyuanVideo-Foley** (open weights, local 20GB VRAM or cloud GPU) | **MMAudio** (~157M params, ~1s/clip) | Native `48kHz` audio VAE with Synchformer frame-level temporal alignment driven directly by Blender preview MP4s or `replay_gesture.sh` captures |
| **Punchy One-Shot Transients** (ignitions, crackles, glass/ice fractures, whip cracks) | **ElevenLabs Sound Effects v2** (API) | **Stable Audio 3.0 `small-sfx`** | Cleanest high-frequency transient definition for short one-shots and round-robin impact variants |
| **Long Elemental Sustain Beds** (fire roar, wind rush, water flow, arcane hum) | **Stable Audio 3.0** (`medium` GPU / `small-sfx` CPU, open weights) | `Stable Audio 3.0 small-sfx` (CPU-only) | Reproducible local/CI generation of long, non-repetitive elemental textures (2–6+ min) |
| **Sub-Bass Weight (`20–80Hz`)** (portal drops, thunderous weight, physical impact) | **Pure Synthesis** (headless **SuperCollider**, **Faust**, or Python `scipy`/`numpy` DSP) | **None — AI sub-bass is banned** | Deterministic sine/triangle sweeps with controlled soft saturation hit with cinema-grade phase clarity |

#### Headless Studio Mastering Toolchain & Chain
- **Primary Stack:** **Spotify `pedalboard`** (Python C++ VST3/LV2 & studio DSP host) + **`SoX`** + **`FFmpeg`** (optional pro upgrade: headless **REAPER** `reaper -renderproject` + ReaScript for complex multi-bus VST3 chains).
- **Mandatory 4-Step Mastering Chain:**
  1. **Frequency Allocation (Zero Mud):** Apply a steep **`100 Hz` high-pass filter (`24 dB/oct`)** to all AI-generated mid/high stems so they never collide with the synthesized `sub_weight.wav` layer (`20–80 Hz`).
  2. **Transient Shaping & Spatial Polish:** Sculpt attack/sustain per stem and apply studio convolution reverb IRs (`*.ir`, tracked in Git LFS) sparingly so dry stems remain responsive to real-time DSP modulation.
  3. **Seamless Loop Engineering:** All `loop_bed.wav` stems use zero-crossing equal-power crossfading (`>= 250 ms` overlap) with verified zero-click wraparound.
  4. **Broadcast / Game Loudness Normalization:** Master every deliverable stem to **EBU R128 `-14.0 LUFS` integrated (`±1.0 LU`)** and **`<= -1.0 dBTP` true peak** at **`48000 Hz / 24-bit` uncompressed PCM WAV (`pcm_s24le`)** — **mono** for positional one-shots (`onset_*.wav`, `accent_whoosh.wav`) and `sub_weight.wav`, **stereo** for wide beds/tails (`loop_bed.wav`, `tail_decay.wav`).

#### Dual-Tier Reproducible Audio CLI Contract
Every `audio_pipeline/build_<spell>_audio.py` script MUST accept `--tier preview|hero`, `--seed <int>`, and optional `--video-ref <mp4_path>` (for picture-locked foley):
- `--tier=preview`: Fast local generation (`MMAudio` + `Stable Audio 3.0 small-sfx` + deterministic Python sub-bass synth + `pedalboard`/`SoX` master) so Fable can immediately wire up real stems and manifests.
- `--tier=hero`: Full `48 kHz` `HunyuanVideo-Foley` (picture-locked to the hero Blender/replay MP4), `ElevenLabs v2` round-robin transients, `Stable Audio 3.0 medium` beds, and full `pedalboard`/REAPER mastering.

#### Frozen Modular Stem Layout (`assets/<spell>/audio/`)
```text
assets/<spell>/audio/
├── onset_01.wav          # Round-robin transient variant 1 (mono, dry + crisp, <=5ms attack)
├── onset_02.wav          # Round-robin transient variant 2 (mono)
├── onset_03.wav          # Round-robin transient variant 3 (mono)
├── onset_04.wav          # Round-robin transient variant 4 (mono, optional)
├── sub_weight.wav        # Synthesized 20–80Hz phase-coherent sub layer (mono / corr >= +0.95)
├── loop_bed.wav          # Seamless zero-crossing sustain loop (stereo, >=250ms equal-power xfade)
├── accent_whoosh.wav     # Velocity-spike whip/flourish accent layer (mono)
├── tail_decay.wav        # Natural acoustic/rift dissipation tail (stereo)
└── audio_manifest.json   # Sample rate, LUFS, true peak, loop points, RTPC defaults, SHA-256
```

#### Frozen `audio_manifest.json` Schema (Version `1`)
```json
{
  "schema_version": 1,
  "spell_id": "00_konsole_summon",
  "tier": "preview",
  "seed": 4201,
  "sample_rate_hz": 48000,
  "bit_depth": 24,
  "loudness_standard": "EBU_R128",
  "target_lufs": -14.0,
  "true_peak_dbtp": -1.0,
  "rtpc_defaults": {
    "velocity_px_s_min": 150.0,
    "velocity_px_s_max": 3200.0,
    "pitch_shift_semitones_range": [-2.0, 3.0],
    "lpf_cutoff_hz_range": [400.0, 18000.0],
    "pan_range": [-0.75, 0.75],
    "haas_delay_max_ms": 12.0,
    "round_robin_micro_pitch_pct": 5.0,
    "round_robin_env_jitter_ms": 8.0,
    "inhibitor_fade_out_ms": 50.0
  },
  "stems": {
    "onset": [
      { "file": "onset_01.wav", "channels": 1, "duration_sec": 0.45, "integrated_lufs": -14.0, "true_peak_dbtp": -1.1, "attack_ms": 2.4, "sha256": "<hex>" },
      { "file": "onset_02.wav", "channels": 1, "duration_sec": 0.44, "integrated_lufs": -13.9, "true_peak_dbtp": -1.1, "attack_ms": 2.1, "sha256": "<hex>" },
      { "file": "onset_03.wav", "channels": 1, "duration_sec": 0.46, "integrated_lufs": -14.1, "true_peak_dbtp": -1.0, "attack_ms": 2.6, "sha256": "<hex>" }
    ],
    "sub_weight": { "file": "sub_weight.wav", "channels": 1, "duration_sec": 0.85, "integrated_lufs": -14.0, "true_peak_dbtp": -1.0, "phase_correlation": 1.0, "sha256": "<hex>" },
    "loop_bed": { "file": "loop_bed.wav", "channels": 2, "duration_sec": 2.40, "integrated_lufs": -14.0, "true_peak_dbtp": -1.1, "seamless_loop": true, "loop_start_sample": 0, "loop_end_sample": 115200, "xfade_ms": 250.0, "sha256": "<hex>" },
    "accent_whoosh": { "file": "accent_whoosh.wav", "channels": 1, "duration_sec": 0.35, "integrated_lufs": -14.0, "true_peak_dbtp": -1.0, "sha256": "<hex>" },
    "tail_decay": { "file": "tail_decay.wav", "channels": 2, "duration_sec": 1.60, "integrated_lufs": -14.0, "true_peak_dbtp": -1.2, "sha256": "<hex>" }
  }
}
```

---

## 5. Frozen Runtime IPC & D-Bus Contracts (Fable 5.2)

### 5.1 `spell-daemon` <-> `spell-overlay` Binary IPC Protocol
- **Transport:** Unix Domain Socket `SOCK_SEQPACKET` at `$XDG_RUNTIME_DIR/elemental-spells/overlay.sock` (`0600` permissions).
- **Endianness:** Little-endian, explicitly packed `#[repr(C)]` / C++20 `alignas` structs.
- **Frame Envelope (`MsgHeader`, 16 bytes):**
  ```c
  struct MsgHeader {
      uint32_t magic;       // 0x5350454C ("SPEL")
      uint16_t version;     // 1
      uint16_t msg_type;    // 1=PointerSample, 2=WindowList, 3=SpellEvent, 4=InhibitorState, 5=ControlJson
      uint32_t payload_len; // bytes following header
      uint32_t seq;         // monotonic sequence number
  };
  ```
- **Message Type 1 — `PointerSamplePayload` (56 bytes, streamed up to 1000Hz during active motion):**
  ```c
  struct PointerSamplePayload {
      uint64_t timestamp_ns;   // CLOCK_MONOTONIC
      float    x_px;           // Hero output physical px (0..3840)
      float    y_px;           // Hero output physical px (0..2160)
      float    vx_px_s;        // Velocity px/s
      float    vy_px_s;
      float    ax_px_s2;       // Acceleration px/s^2
      float    ay_px_s2;
      float    jerk_px_s3;     // Scalar jerk magnitude
      float    curl_rad_s;     // Signed angular velocity (rad/s)
      uint32_t buttons_mask;   // Bit0=LMB, Bit1=RMB, Bit2=MMB, Bit3=SideBack, Bit4=SideFwd
      uint32_t context_flags;  // Bit0=over_bare_desktop, Bit1=chord_active, Bit2=channeling, Bit3=replay_synthetic
      uint8_t  output_id;      // 0=DP-1 (hero), 1=DP-2, 2=HDMI-A-1
      uint8_t  reserved[3];
  };
  ```
- **Message Type 2 — `WindowListPayload` (`WindowRect` = 32 bytes each, sent on change or <= 30Hz):**
  ```c
  struct WindowRect {
      uint64_t window_hash;    // FNV-1a 64-bit hash of KWin internalId UUID
      int32_t  x_px;
      int32_t  y_px;
      int32_t  w_px;
      int32_t  h_px;
      uint32_t flags;          // Bit0=active, Bit1=fullscreen, Bit2=minimized, Bit3=collider_enabled, Bit4=summon_target
      uint16_t z_order;
      uint8_t  output_id;
      uint8_t  reserved;
  };
  struct WindowListPayload {
      uint64_t timestamp_ns;
      uint32_t count;          // Max 128 rects
      uint32_t reserved;
      // followed by WindowRect rects[count]
  };
  ```
- **Message Type 3 — `SpellEventPayload` (64 bytes):**
  ```c
  struct SpellEventPayload {
      uint64_t event_id;
      uint64_t timestamp_ns;
      uint64_t target_window_hash; // 0 if none
      uint16_t spell_id;           // 0=konsole_summon, 1=fire, 2=wind_smoke, 3=water_refraction
      uint8_t  phase;              // 0=TracePreview, 1=CastOnset, 2=Sustain, 3=PortalTear, 4=Impact, 5=Decay, 6=Cancel
      uint8_t  output_id;          // 0=DP-1
      uint32_t seed;               // Deterministic replay seed
      float    origin_x_px;
      float    origin_y_px;
      float    bbox_w_px;
      float    bbox_h_px;
      float    intensity;          // 0.0..2.0 normalized kinematic energy
      float    duration_sec;       // Expected phase/spell duration
      float    param0;             // Spell-specific (e.g. gesture recognition confidence 0..1)
      float    param1;             // Spell-specific (e.g. stroke rotation rad)
  };
  ```
- **Message Type 4 — `InhibitorStatePayload` (16 bytes):**
  ```c
  struct InhibitorStatePayload {
      uint64_t timestamp_ns;
      uint8_t  inhibited;      // 0=active, 1=inhibited (0% GPU/CPU)
      uint8_t  reserved[3];
      uint32_t reason_flags;   // Bit0=kwin_fullscreen, Bit1=gamescope, Bit2=steam_app, Bit3=vulkan_direct, Bit4=manual_pause
  };
  ```
- **Message Type 5 — `ControlJsonPayload`:** UTF-8 JSON object for non-realtime commands (`reload_assets`, `set_debug_overlay`, `inject_replay_start`, `inject_replay_stop`).

### 5.2 `spell-daemon` <-> `kwin-summon-effect` D-Bus Contract
- **Bus:** Session D-Bus
- **Service:** `org.kde.KWin`
- **Object Path:** `/Effects/ElementalSummon`
- **Interface:** `org.elementalspells.KWinSummon1`

| Member | Kind | Signature | Description |
| :--- | :--- | :--- | :--- |
| `SummonWindow` | Method | `(s windowUuid, s effectType, d originX, d originY, d durationSec, u seed) -> (b accepted)` | Trigger summon animation immediately on an existing mapped KWin window. |
| `ArmNextWindowSummon` | Method | `(s resourceClass, s effectType, d originX, d originY, d durationSec, d ttlSec, u seed) -> (b armed)` | Arm KWin to intercept the very first frame of the next newly mapped window matching `resourceClass` (e.g., `org.kde.konsole`) within `ttlSec` (default `3.0s`), placing its center/anchor at `(originX, originY)` and running the rift materialization shader from `t = 0.0`. |
| `CancelSummon` | Method | `(s windowUuid) -> ()` | Immediately abort animation and restore normal compositing. |
| `GetVersion` | Method | `() -> (u protocolVersion)` | Returns `1`. |
| `SummonStarted` | Signal | `(s windowUuid, s effectType, d originX, d originY)` | Emitted on frame 0 when the window actually maps and begins materializing. |
| `SummonCompleted` | Signal | `(s windowUuid, s effectType)` | Emitted when the effect finishes and releases the window. |

### 5.3 Fullscreen 3D / Game Inhibitor Contract
`spell-daemon` MUST immediately assert `inhibited = 1` when **any** of the following holds:
1. KWin reports active window `fullScreen == true` (excluding desktop/overlay surfaces).
2. An active Gamescope (`gamescope`) or Steam game process (`steam_app_*` window class / `SteamAppId` environment) is focused or fullscreen.
3. Active compositor/DRM hint indicates direct scanout / fullscreen 3D client.

When `inhibited == 1`:
- `spell-overlay` unmaps/hides its layer surface (or renders 0 frames and stops its Wayland frame callback loop) and halts all Vulkan compute queues.
- `spell-daemon` triggers a smooth `50 ms` audio voice fade-out, suspends the audio DSP graph (`0%` CPU), corks PipeWire streams, and drops polling to `2 Hz` until the inhibitor clears (e.g., game exit or Alt-Tab to non-fullscreen desktop).

### 5.4 Real-Time Audio Engine & Live 1000Hz Cursor-to-DSP Contract (`engine/audio/`)
- **Approved Engine Architectures:**
  - **Preferred Option A:** **FMOD Core** (Linux-native, PipeWire-compatible, RTPC parameter curves).
  - **Preferred Option B:** Lean **Rust + PipeWire DSP Graph** (`kira` or `fundsp`) for zero proprietary runtime dependencies.
- **End-to-End Latency:** `<= 25 ms` from gesture recognition / cast onset to PipeWire audio onset.
- **Mandatory Live 1000Hz Telemetry-to-DSP Mappings (Static playback is prohibited):**

| Live Telemetry Input | Real-Time Audio Parameter Mapping | Purpose |
| :--- | :--- | :--- |
| **Cursor Velocity (`px/s`)** | Pitch shift (`-2` to `+3` semitones), low-pass filter cutoff (`400 Hz -> 18 kHz`), and crossfade gain from `loop_bed` into `accent_whoosh` | Fast sweeps sound sharp, airy, and energetic; slow drags sound warm and heavy |
| **Cursor Jerk / Acceleration Spike** | Triggers velocity-scaled `accent_whoosh.wav` one-shot with dynamic gain | Rewards crisp flicks and sudden directional reversals |
| **Cursor X-Position (`0.0–1.0` on 43" 4K `DP-1`)** | Real-time stereo panning (`-0.75` to `+0.75`) + subtle Haas delay (`<= 12 ms`) | Spells cast on left or right edges physically localize across the 43" display |
| **Repeated Trigger Guard** | Round-robin selection across `onset_01..04.wav` + `±5%` micro-pitch and `±8 ms` envelope jitter | Eliminates robotic "machine-gun" repetition |
| **Fullscreen 3D Inhibitor** | Smooth `50 ms` voice fade-out and DSP suspension (`0%` CPU) | Zero background audio leaks or CPU drain while gaming |

### 5.5 Side-Button-Only Live Activation Policy (Updated Default)
- **Live Mouse Activation:** By default, **no spell activates from freehand mouse motion alone**. Live spells ONLY activate while holding a mouse side button on `DP-1`:
  - **Side-Back (`BTN_SIDE`):** Discrete runes (e.g., draw vertical `8` anywhere on `DP-1` -> Arcane Rift Konsole Summon).
  - **Side-Forward (`BTN_EXTRA`):** Continuous elemental channeling & flourish triggers (Pyromancy Flame Trail + whip Ignition Burst, Aeromancy Smoke + straight Wind Slash, Hydromancy Water Stream + Crown Splash).
- **Opt-In Freehand & Deterministic Replays:** Bare-desktop freehand triggering is disabled by default and available only when explicitly launched with `--freehand`. Synthetic QA replays (`replay_synthetic` / `spell-ctl replay`) remain unaffected.

---

## 6. Explicit Ban List (Hard Fail in QA)

1. **NO procedural art substitutes:** No raw GLSL noise smoke/fire blobs, no programmer-art 2D SDF sigils/circles, no synthetic sine-wave beeps substituting for Blender-authored KTX2 assets or mastered 4-stem WAV audio.
2. **NO 8-bit sRGB PNG exports** for emissive/HDR flipbooks, 6-way lightmaps, normal maps, ORM maps, or motion vectors. All runtime textures MUST be compiled KTX2 (`BC6H` / `BC7` / `BC5` / `BC4`).
3. **NO unpadded atlas tiles or un-dilated alpha edges:** Any tile missing `>= 4px` mip-safe gutters or showing dark matte fringes over `#555555` neutral grey / `#00FF88` key green fails Stage 1 QA automatically.
4. **NO hardcoded 60fps timers or frame-step assumptions:** All animation, optical-flow blending, fluid steps, and KWin summon curves MUST run frame-rate independently for locked 120Hz HDR.
5. **NO cross-directory edits:** No agent may edit files outside its Section 2 ownership without a Lead update to `docs/PRODUCTION_BIBLE.md`.
6. **NO false-positive click stealing:** The Wayland overlay MUST keep an empty `wl_region` input mask (`click-through` at all times), and bare-desktop runes must never steal text selection or clicks inside active application windows.
7. **NO single mixed raw AI audio clips:** Raw AI audio must never be dropped into the engine without role-separated stems, `100 Hz` HPF frequency allocation, and studio mastering.
8. **NO AI-generated sub-bass below `80 Hz`:** All `20–80 Hz` sub-bass weight (`sub_weight.wav`) MUST be deterministically synthesized (SuperCollider, Faust, or Python `scipy`/`numpy` DSP) with stereo phase correlation `>= +0.95`.
9. **NO lossy `.mp3` / `.ogg` master assets in `assets/`:** All deliverable audio stems MUST be uncompressed `48000 Hz / 24-bit` PCM WAV (`pcm_s24le`).
10. **NO static, unmodulated audio playback:** Every spell MUST modulate real-time DSP parameters from live 1000Hz cursor velocity, jerk, and `DP-1` X-position.

---

## 7. Mandatory Two-Stage QA Gate & Definition of Done

A Vertical Slice Sprint is **NOT DONE** until both stages pass on `DP-1` (`3840x2160` @ `120Hz` HDR):

### Stage 1 — Automated Asset & Audio Gate (Astra 6.3, before Fable handoff)
- **Visual Gate:** Run `python3 qa/verify_assets.py --spell <spell_id>`.
  - Validates `manifest.json` schema + SHA-256 hashes, KTX2 header formats (`BC6H`/`BC7`/`BC5`/`BC4`), mipmap counts, `gutter_px >= 4`, non-zero valid motion-vector distribution, and unclipped HDR radiance `> 1.0`.
  - Emits composite contact sheets over `#000000` (black), `#555555` (neutral grey), and `#00FF88` (chroma key green) in `qa/<spell_id>/` verifying zero dark halos and zero cross-tile bleed.
- **Audio Gate:** Run `python3 qa/verify_audio.py --spell <spell_id>`.
  - Fails CI/review if any stem violates:
    - Strictly `48000 Hz`, `24-bit` PCM WAV (`mono` for positional one-shots `onset_*.wav`, `accent_whoosh.wav`, and `sub_weight.wav`; `stereo` for wide beds/tails `loop_bed.wav`, `tail_decay.wav`).
    - Loudness within `-14.0 ± 1.0 LUFS` integrated and true peak `<= -1.0 dBTP` (zero digital clipping).
    - `onset_*.wav` transient attack `<= 5 ms` leading silence.
    - `loop_bed.wav` wraparound discontinuity check (zero sample-step clicks at loop boundary).
    - `sub_weight.wav` stereo phase correlation `>= +0.95` (strictly mono-compatible below `80 Hz`) and verified `< 80 Hz` dominance; AI mid/high stems verified clean below `100 Hz`.
    - `audio_manifest.json` schema version `1` and SHA-256 checksums match every WAV file.

### Stage 2 — Native Video + Audio Look-Dev Gate (Fable capture -> Astra audit)
- Fable runs `tools/replay_gesture.sh --spell <spell_id> --seed <seed>`, which replays a deterministic 1000Hz pointer path into `spell-daemon`, records `4K/120Hz` (or native 4K/60–120fps) desktop video + PipeWire audio via `wf-recorder` into `qa/<spell_id>/capture.mp4`, and extracts keyframe stills at `t = 0.0s, 0.2s, 0.5s, 1.0s, 2.0s`.
- Astra audits the real recorded video, stills, and audio waveform/spectrum and writes `spells/<spell_id>/QA_REPORT.md` with concrete visual/physical art-direction findings (Pass/Fail per criterion), specifically auditing:
  - Visual-to-audio onset alignment (`<= 25 ms` perceived sync on the rift tear and window materialization).
  - Smoothness of velocity-to-filter sweeps and stereo panning across the 43" `DP-1` display.
  - Low-end clarity (zero mud between synthesized `sub_weight` and elemental mids) and absence of loop seams.
- Sprint merges to `main` only when `QA_REPORT.md` records **PASS** on all visual, audio, performance, and inhibitor criteria.
