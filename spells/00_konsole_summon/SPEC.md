# Spell 00 Specification — Arcane Rift: Vertical `8` Konsole Summon

> **Owner:** Gemini Neon (Lead)
> **Sprint:** Sprint 0 (`feat/00-konsole-summon`)
> **Spell ID:** `0` (`00_konsole_summon`)
> **Mode:** Discrete Rune (Vertical `8` / Infinity) + Physical Window Materialization
> **Target Display:** `DP-1` (`3840x2160` @ `120Hz` HDR)

---

## 1. Concept & Visual Direction

Drawing a deliberate **vertical figure-`8`** (`8`) on bare desktop space (or anywhere via a non-intrusive drag chord) carves a sculpted, incandescent 3D arcane rune into mid-air, tears open a volumetric dimensional rift radiating unclipped HDR cyan-white plasma and deep violet-obsidian smoke, erupts tangential spark shards that advect through the live 2.5D fluid grid around neighboring desktop windows, and **physically warps and burns a freshly spawned Konsole window into reality** out of the rift seam.

### Palette & Lighting Target (Scene-Referred Linear Rec.709)
- **Inner Rift Plasma Core (HDR Emissive):** Incandescent cyan-white `(1.8, 7.5, 14.0)` linear (peaks `8.0–12.0` linear in `BC6H` HDR emissive maps to drive 3-layer analytical HDR bloom cleanly on the 43" OLED).
- **Arcane Rune Edge & Sparks (HDR Emissive):** Electric ice-blue `(0.9, 3.8, 9.5)` shifting to pale arcane gold `(6.5, 4.8, 1.8)` at high-curvature spark tips.
- **Volumetric Rift Smoke (6-Way Lightmap):** Deep astral-obsidian / charcoal-indigo base albedo `(0.05, 0.04, 0.09)` lit dramatically from the center rift light source (front/back/top/bottom/left/right 6-way directional irradiance) so smoke billows catch blinding cyan-violet internal scatter and subtle cool rim light.
- **Prohibited Look:** Zero flat neon rings, zero smoothstep GLSL circles, zero noisy procedural GLSL clouds, zero dark matte halos around smoke or runes.

---

## 2. Gesture Geometry & Activation Contract

### 2.1 Vertical `8` Rune Geometry
- **Template Shape:** Continuous single-stroke vertical figure-`8` with an upper closed loop, central self-intersection, and lower closed loop.
- **Supported Stroke Directions:** All 4 natural human variations MUST be included in the `$P` / Dollar-Q template bank:
  1. Start top-center -> upper loop CCW -> cross center -> lower loop CW -> close.
  2. Start top-center -> upper loop CW -> cross center -> lower loop CCW -> close.
  3. Start center crossing -> upper loop first -> lower loop second.
  4. Start bottom-center -> lower loop -> upper loop.
- **Geometric & Kinematic Gating (False-Positive Rejection):**
  - Bounding-box aspect ratio `height / width` in `[1.30, 3.30]`.
  - Minimum vertical span: `>= 160 px` on `DP-1` (`>= 7.4%` of output height).
  - Self-intersection check: Stroke polyline MUST exhibit at least one genuine crossing inside `y ∈ [0.30, 0.70]` of the stroke bounding box.
  - Stroke duration: `0.22 s <= T_stroke <= 1.80 s` (rejects accidental fast twitch and idle wandering).
  - Recognition confidence (`$P` / Dollar-Q normalized score): `>= 0.82`.
  - Cooldown between triggers: `1.20 s` (prevents double-spawning Konsole).
- **Activation Contexts (Zero Click-Stealing Guarantee):**
  1. **Bare-Desktop Freehand Mode (Default Always-On):** When `over_bare_desktop == true` and no mouse buttons are pressed, deliberate figure-`8` cursor motion (`mean speed >= 250 px/s`, closed self-intersecting path) triggers the spell without ever intercepting or blocking mouse clicks.
  2. **Universal Drag Chord:** Holding `Side-Back` (`BTN_SIDE`, configurable to `RMB` drag chord) allows drawing the vertical `8` anywhere—even over maximized non-fullscreen windows—without stealing normal LMB clicks or text selection.
  3. **Fullscreen 3D Inhibitor:** Completely suspended (`0%` GPU/CPU) whenever a fullscreen 3D app, Steam game, or Gamescope session is active.

---

## 3. Master Timeline & Choreographed Phases (`0.00 s – 2.00 s`)

All animation curves advance strictly via monotonic `dt` (120Hz frame-rate independent).

| Time (`t`) | IPC Phase | Overlay Visuals (`spell-overlay`) | KWin Window Hook (`kwin-summon-effect`) | Audio Stems (PipeWire) |
| :--- | :--- | :--- | :--- | :--- |
| `t < 0.00s` | `TracePreview` | Once partial upper-loop + crossing confidence `>= 0.60`, emit subtle trailing spark wisps from `spark_embers` along the cursor path (`intensity = 0.25`). | Idle. | Subtle filtered air shimmer (`-24 dB`). |
| `t = 0.00s` | `CastOnset` | Anchor spell at gesture bounding-box center `(originX, originY)` (clamped inside `DP-1` safe workarea). Inject radial swirl impulse into 2.5D fluid solver. | `spell-daemon` calls `ArmNextWindowSummon("org.kde.konsole", "arcane_rift_v1", originX, originY, 0.80, 3.0, seed)` and spawns `konsole`. | Trigger round-robin **`onset_01..04.wav`** (`±5%` pitch, `±8 ms` env jitter) + **`sub_weight.wav`** (`<= 25 ms` sync latency), panned to `originX` (`-0.75..+0.75` + `<= 12 ms` Haas). Crossfade in **`loop_bed.wav`**. |
| `t = 0.00s – 0.20s` | `CastOnset` -> `Sustain` | **3D Sigil Ignition:** Render `sigil_eight` PBR + HDR emissive quad scaled to gesture height (`min 420 px`, `max 760 px`). Sweep `erosion_threshold` (`ORM.A`) from `1.0 -> 0.0` so sculpted rune bevels burn in from the central crossing outward, with an incandescent HDR burn-front band (`+8.0` linear cyan-white). | Waiting for Konsole window map (typically maps around `t = 0.12s – 0.25s`). | `loop_bed.wav` pitch (`-2..+3` st) & LPF cutoff (`400 Hz -> 18 kHz`) sweep smoothly with cursor/rift velocity. At `t = 0.18s`, trigger velocity-scaled **`accent_whoosh.wav`** for the dimensional tear. |
| `t = 0.20s – 0.50s` | `PortalTear` | **Volumetric Rift & Sparks:** Trigger `rift_vortex` 64-frame 6-way optical-flow flipbook (`native_fps = 30`, blended to locked `120Hz`). Dynamic virtual core point light illuminates the 6-way smoke channels (`+X/-X/+Z/-Z/+Y/-Y`). Spawn `180–320` GPU compute particles sampling `spark_embers` flipbook, ejected tangentially and advected by the 2.5D fluid grid (colliding with surrounding open KWin `WindowRect`s). Apply subtle screen-space rift refraction around the vertical tear using `sigil_eight_normal.ktx2`. | **Konsole Materialization Begins (`u = 0.0 -> 0.35`):** Intercepts frame 0 of mapped Konsole window centered on `(originX, originY)`. Applies vertical rift-slit vertex pinch + wave warp and starts outward burn-in dissolve using `rift_burn_mask.ktx2` with HDR cyan-white burn edge. | Full stereo rift resonance (`loop_bed.wav` at peak LPF openness) + clean `20–80 Hz` **`sub_weight.wav`** pressure drop (zero low-end mud against HPF'd rift mids). |
| `t = 0.50s – 1.00s` | `Sustain` -> `Impact` | Rift vortex reaches peak expansion (`t ≈ 0.55s`), casting warm/cool 1-bounce specular rim glow onto nearby KWin window borders. Fluid smoke plumes curl outward and wrap physically around adjacent window rects. | **Konsole Unfurls & Locks (`u = 0.35 -> 0.95`):** Vertex displacement elastically settles into exact 1:1 rectangle; rift-burn mask reaches full opacity across window corners; 1-bounce specular rim glow sweeps the Konsole window perimeter. | `loop_bed.wav` crossfades out (`t = 0.85s – 1.05s`) into **`tail_decay.wav`**. |
| `t = 1.00s – 1.20s` | `Decay` | **Sigil Burn-Out & Rift Collapse:** `sigil_eight` erodes away (`erosion_threshold` `0.0 -> 1.0`, outer tips first, center last). `rift_vortex` completes closing frames (`f = 48..63`). | **Materialization Complete (`u = 1.0` at `t ≈ 1.05s`):** KWin emits `SummonCompleted`, releases Konsole cleanly to normal compositing with zero visual pop or geometry offset. | `tail_decay.wav` crystalline crackle & sub-bass fade. |
| `t = 1.20s – 2.00s` | `Decay` -> Idle | Remaining volumetric smoke ribbons and dying embers drift and dissipate in the 2.5D fluid grid. Once fluid kinetic energy `< 1e-4` and particle count `== 0`, overlay returns to `0.0 ms` idle sleep. | Idle. | `tail_decay.wav` fades cleanly to `-inf dB` by `t = 2.00s`. |

---

## 4. Blender Asset Targets (Astra 6.3 Deliverables)

All assets compile to KTX2 under `assets/common/` and `assets/00_konsole_summon/` per `docs/PRODUCTION_BIBLE.md` Section 4:

| Asset Package | Source Authoring (Headless Blender 5.2+) | Runtime KTX2 Files | Preview Tier | Hero Tier |
| :--- | :--- | :--- | :--- | :--- |
| **`blue_noise_256`** | Deterministic Void-and-Cluster generator (`gen_blue_noise.py`) | `assets/common/blue_noise_256.ktx2` (`R8_UNORM` or `BC4_UNORM`) | `256x256` | `256x256` |
| **`rift_vortex`** | Mantaflow adaptive domain + vorticity confinement + swirling inflow vortex -> OpenVDB -> 6-way Cycles HIP rig + OIDN + Vector/Optical Flow | `rift_vortex_rlt_a.ktx2` (`BC7`), `rift_vortex_bbf_e.ktx2` (`BC7`), `rift_vortex_emissive_hdr.ktx2` (`BC6H`), `rift_vortex_mv.ktx2` (`BC5`) | `8x8` (64f), `256px` tile (`>=4px` gutter), 32 spp | `8x8` (64f), `512px` tile (`>=4px` gutter), 128–256 spp |
| **`sigil_eight`** | Geometry Nodes vertical-`8` twin-interlocked arcane rune ring + Subdivision + Physical Displacement + Bevel -> Cycles 16-bit EXR cage bake | `sigil_eight_albedo.ktx2` (`BC7`), `sigil_eight_normal.ktx2` (`BC5` OpenGL Y-up), `sigil_eight_orm.ktx2` (`BC7` R=AO G=Rough B=Curv A=Erosion), `sigil_eight_emissive_hdr.ktx2` (`BC6H`), `sigil_eight_thickness.ktx2` (`BC4`) | `1024x1024`, 32 spp | `2048x2048`, 128 spp |
| **`spark_embers`** | 3D beveled crystalline arcane shards tumbling in Cycles + HDR emissive core + motion vectors | `spark_embers_rlt_a.ktx2` (`BC7`), `spark_embers_bbf_e.ktx2` (`BC7`), `spark_embers_emissive_hdr.ktx2` (`BC6H`), `spark_embers_mv.ktx2` (`BC5`) | `4x4` (16f), `128px` tile (`>=4px` gutter), 32 spp | `4x4` (16f), `256px` tile (`>=4px` gutter), 128 spp |
| **`rift_burn_mask`** | Blender Cycles baked high-detail organic rift tear & arcane fracture height/distance map for `kwin-summon-effect` | `rift_burn_mask.ktx2` (`BC7`: `R`=Fine Crack Erosion, `G`=Organic Rift Noise, `B`=Edge Curvature, `A`=Vertical Seam Distance) | `1024x1024` | `2048x2048` |

---

## 5. Audio Frequency & Stem Budget (Astra 6.3 & Fable 5.2 Deliverables)

Directory: `assets/00_konsole_summon/audio/` (`48000 Hz / 24-bit` PCM WAV, EBU R128 `-14.0 ± 1.0 LUFS`, `<= -1.0 dBTP` true peak, indexed in `audio_manifest.json`). End-to-end gesture-to-audio onset sync target: **`<= 25 ms`**.

### 5.1 Frequency & Stem Budget Table
| Band | Frequency Allocation | Owned Stem(s) | Channels | Source / Synthesis Role | Mastering & Engine DSP Rules |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Sub-Bass Weight** | `20 Hz – 80 Hz` | `sub_weight.wav` (~0.85s) | Mono (`corr >= +0.95`) | **Pure deterministic synthesis** (SuperCollider / Faust / Python `scipy`/`numpy` sine/triangle pitch drop + gentle harmonic saturation) — **AI sub-bass banned** | Phase-coherent mono foundation; clean low-pass rolloff above `90 Hz`; triggers phase-aligned with `onset_01..04.wav` at `t = 0.00s` (`<= 25 ms` sync) |
| **Arcane Rift Body** | `100 Hz – 4 kHz` | `loop_bed.wav` (~2.40s), `tail_decay.wav` (~1.60s) | Stereo | **Stable Audio 3.0** (`medium` hero / `small-sfx` preview) + **HunyuanVideo-Foley** (`MMAudio` preview) picture-locked to Blender rift render | Steep `100 Hz` `24 dB/oct` HPF (zero sub collision); `loop_bed.wav` uses `>= 250 ms` zero-crossing equal-power crossfade; live cursor velocity drives pitch (`-2..+3` st) & LPF (`400 Hz -> 18 kHz`) |
| **Electric / Spark Air & Transients** | `100 Hz – 20 kHz` (peak energy `4 kHz+`) | `onset_01.wav`, `onset_02.wav`, `onset_03.wav`, `onset_04.wav` (~0.45s), `accent_whoosh.wav` (~0.35s) | Mono (positional) | **ElevenLabs SFX v2** (`hero`) / **Stable Audio 3.0 `small-sfx`** (`preview`) + **HunyuanVideo-Foley** rift tear crack | Steep `100 Hz` `24 dB/oct` HPF; `<= 5 ms` attack on `onset_*`; round-robin selection + `±5%` micro-pitch + `±8 ms` envelope jitter; real-time stereo pan (`-0.75..+0.75`) + Haas delay (`<= 12 ms`) from `DP-1` cursor X-position |

### 5.2 Real-Time DSP & Inhibitor Contract
- Every active voice fades smoothly over `50 ms` and suspends to `0%` CPU when the Fullscreen 3D Inhibitor triggers.
- High-jerk cursor flicks dynamically trigger `accent_whoosh.wav` scaled by jerk magnitude and crossfaded smoothly with `loop_bed.wav`.

---

## 6. Stage 2 QA Keyframe Verification Rubric (`0.0s, 0.2s, 0.5s, 1.0s, 2.0s`)

When Fable captures `qa/00_konsole_summon/capture.mp4` via `tools/replay_gesture.sh --spell 00_konsole_summon --seed 4201`, Astra evaluates these exact timestamps in `spells/00_konsole_summon/QA_REPORT.md`:
- **`t = 0.0s`:** Gesture path completes cleanly; sigil center ignition begins; round-robin `onset_*` + synthesized `sub_weight.wav` synchronized within `<= 25 ms` and localized to cursor X-position; zero desktop click interference.
- **`t = 0.2s`:** Sculpted 3D vertical-`8` sigil visibly eroded in with crisp beveled specular/normal relief and HDR cyan-white bloom; volumetric rift beginning to tear open; velocity-to-LPF sweep and `accent_whoosh.wav` rift crack audible with clean low-end separation.
- **`t = 0.5s`:** Peak volumetric 6-way rift vortex with silky optical-flow motion (zero 30fps stepping on 120Hz), sparkling shards colliding/advecting around adjacent windows, Konsole visibly unfurling through the glowing rift-burn KWin shader with zero sudden pop-in, and zero mud between `20–80 Hz` sub-bass and `100 Hz+` rift mids.
- **`t = 1.0s`:** Konsole settled cleanly into sharp, readable 1:1 window geometry with fading 1-bounce specular rim; sigil burning out cleanly; zero dark matte halos on smoke over bright/dark desktop regions; zero loop seams in `loop_bed.wav`.
- **`t = 2.0s`:** Residual fluid smoke dissipated; overlay back to `0.0 ms` idle; Konsole interactive and focused; `tail_decay.wav` cleanly silent.
