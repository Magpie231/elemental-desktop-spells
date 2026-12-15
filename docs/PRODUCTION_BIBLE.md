# Elemental Desktop Spells — Production Bible

> **Owner:** Gemini Neon (Lead)
> **Status:** Frozen for Sprint 0 (`feat/00-konsole-summon`)
> **Modification Rule:** Neither Astra 6.3 nor Fable 5.2 may alter contracts in this document or modify files outside their owned directories without a Lead revision commit here.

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
- Binary assets (`*.ktx2`, `*.exr`, `*.vdb`, `*.wav`, `*.mp4`) MUST be tracked via Git LFS (`.gitattributes`).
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
  "audio": {
    "sample_rate_hz": 48000,
    "bit_depth": 24,
    "channels": 2,
    "target_lufs": -14.0,
    "true_peak_dbtp": -1.0,
    "stems": {
      "onset": { "file": "audio/onset.wav", "duration_sec": 0.45, "sha256": "<hex>" },
      "loop_bed": { "file": "audio/loop_bed.wav", "duration_sec": 2.40, "seamless_loop": true, "sha256": "<hex>" },
      "accent_whoosh": { "file": "audio/accent_whoosh.wav", "duration_sec": 0.35, "sha256": "<hex>" },
      "tail_decay": { "file": "audio/tail_decay.wav", "duration_sec": 1.60, "sha256": "<hex>" }
    }
  }
}
```

### 4.5 Audio Pipeline Contract (`audio_pipeline/`)
- **Format:** `48 kHz / 24-bit` stereo PCM WAV (`pcm_s24le`).
- **Loudness Master:** `-14.0 LUFS` integrated (±1.0 LU), `-1.0 dBTP` true-peak ceiling via `ffmpeg loudnorm` / `sox` / Python `scipy` DSP.
- **4 Mandatory Stems per Spell:**
  1. `onset.wav` — crisp transient ignition / rift tear (`<= 5ms` leading silence before transient peak).
  2. `loop_bed.wav` — mathematically seamless zero-crossing crossfaded sustain loop (zero click at wrap point).
  3. `accent_whoosh.wav` — acceleration-spike whip/crack/flick layer.
  4. `tail_decay.wav` — natural acoustic & sub-bass dissipation tail.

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
- `spell-daemon` corks PipeWire audio streams and drops polling to `2 Hz` until the inhibitor clears (e.g., game exit or Alt-Tab to non-fullscreen desktop).

---

## 6. Explicit Ban List (Hard Fail in QA)

1. **NO procedural art substitutes:** No raw GLSL noise smoke/fire blobs, no programmer-art 2D SDF sigils/circles, no synthetic sine-wave beeps substituting for Blender-authored KTX2 assets or mastered 4-stem WAV audio.
2. **NO 8-bit sRGB PNG exports** for emissive/HDR flipbooks, 6-way lightmaps, normal maps, ORM maps, or motion vectors. All runtime textures MUST be compiled KTX2 (`BC6H` / `BC7` / `BC5` / `BC4`).
3. **NO unpadded atlas tiles or un-dilated alpha edges:** Any tile missing `>= 4px` mip-safe gutters or showing dark matte fringes over `#555555` neutral grey / `#00FF88` key green fails Stage 1 QA automatically.
4. **NO hardcoded 60fps timers or frame-step assumptions:** All animation, optical-flow blending, fluid steps, and KWin summon curves MUST run frame-rate independently for locked 120Hz HDR.
5. **NO cross-directory edits:** No agent may edit files outside its Section 2 ownership without a Lead update to `docs/PRODUCTION_BIBLE.md`.
6. **NO false-positive click stealing:** The Wayland overlay MUST keep an empty `wl_region` input mask (`click-through` at all times), and bare-desktop runes must never steal text selection or clicks inside active application windows.

---

## 7. Mandatory Two-Stage QA Gate & Definition of Done

A Vertical Slice Sprint is **NOT DONE** until both stages pass on `DP-1` (`3840x2160` @ `120Hz` HDR):

### Stage 1 — Automated Asset Gate (Astra 6.3, before Fable handoff)
- Run `python3 qa/verify_assets.py --spell <spell_id>`.
- Validates `manifest.json` schema + SHA-256 hashes, KTX2 header formats (`BC6H`/`BC7`/`BC5`), mipmap counts, `gutter_px >= 4`, non-zero valid motion-vector distribution, unclipped HDR radiance `> 1.0`, and WAV `48kHz/24-bit` + loudness (`-14 LUFS`, `<= -1.0 dBTP`) + zero-click loop seam.
- Emits composite contact sheets over `#000000` (black), `#555555` (neutral grey), and `#00FF88` (chroma key green) in `qa/<spell_id>/` verifying zero dark halos and zero cross-tile bleed.

### Stage 2 — Native Video + Audio Look-Dev Gate (Fable capture -> Astra audit)
- Fable runs `tools/replay_gesture.sh --spell <spell_id> --seed <seed>`, which replays a deterministic 1000Hz pointer path into `spell-daemon`, records `4K/120Hz` (or native 4K/60–120fps) desktop video + PipeWire audio via `wf-recorder` into `qa/<spell_id>/capture.mp4`, and extracts keyframe stills at `t = 0.0s, 0.2s, 0.5s, 1.0s, 2.0s`.
- Astra audits the real recorded video, stills, and audio waveform/spectrum and writes `spells/<spell_id>/QA_REPORT.md` with concrete visual/physical art-direction findings (Pass/Fail per criterion).
- Sprint merges to `main` only when `QA_REPORT.md` records **PASS** on all visual, audio, performance, and inhibitor criteria.
