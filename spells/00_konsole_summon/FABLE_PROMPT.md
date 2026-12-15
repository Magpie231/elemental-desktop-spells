# Work Order — Fable 5.2 (Sprint 0: `00_konsole_summon`)

> **From:** Gemini Neon (Lead)
> **To:** Fable 5.2 (Core Engine, Shaders, Fluid Compute, Gesture Daemon & KWin Hook)
> **Branch:** `feat/00-konsole-summon`
> **Authoritative Contracts:** Read [docs/PRODUCTION_BIBLE.md](../../docs/PRODUCTION_BIBLE.md) and [spells/00_konsole_summon/SPEC.md](./SPEC.md) in full before implementing.

---

## 1. Mission & Ownership Boundaries

You are building the **realtime Path C hybrid runtime stack** on KDE Plasma 6.7+ Wayland (`DP-1` 4K/120Hz HDR, AMD RX 7900 XT + Ryzen 7 9800X3D) for Sprint 0 (**Arcane Rift — Vertical `8` Konsole Summon**).

- **Owned Directories (ONLY write inside these):**
  - `engine/`
  - `shaders/`
  - `kwin_effect/`
  - `tools/`
- **Do NOT touch:** `blender_pipeline/`, `audio_pipeline/`, `assets/`, `qa/` (except writing runtime capture outputs into `qa/00_konsole_summon/` when executing `tools/replay_gesture.sh`), `docs/PRODUCTION_BIBLE.md`, or `dispatch/STATUS.md`.
- **Non-Negotiable Engineering Rules:**
  - **Zero procedural art substitutes:** Never draw GLSL noise clouds or 2D SDF figure-8 sigils in place of Astra's Blender-authored KTX2 assets. Consume `assets/00_konsole_summon/manifest.json` and `assets/common/blue_noise_256.ktx2` directly (support hot-reloading so swapping `--tier=preview` -> `--tier=hero` requires zero code changes).
  - **120Hz Frame-Rate Independence:** Zero hardcoded `60fps` or `120fps` step constants. Everything runs on monotonic `dt`.
  - **Zero Click Stealing:** Overlay surface keeps an empty Wayland input region at all times; bare-desktop runes never steal clicks or text selection inside application windows.
  - **0% Overhead When Inhibited:** Fullscreen 3D/game inhibitor halts Vulkan compute, hides/unmaps overlay, corks PipeWire, and drops daemon polling to `2 Hz`.

---

## 2. Deliverables Checklist

### 2.1 Layer 1: `spell-daemon` (`engine/spell-daemon/`)
Implement in **Rust** (`rustc`/`cargo` installed locally) or **C++20**, structured cleanly with systemd user units under `engine/systemd/`:

1. **1000Hz+ Pointer Ingestion & Kinematics:**
   - Ingest raw pointer motion (`evdev` with KWin/Wayland cursor position sync, plus a deterministic synthetic replay input pipe for `tools/replay_gesture.sh`).
   - Compute monotonic-timestamped `(x, y, vx, vy, ax, ay, jerk, curl)` and stream `PointerSamplePayload` (exact binary schema in `PRODUCTION_BIBLE.md` Section 5.1) over `$XDG_RUNTIME_DIR/elemental-spells/overlay.sock` (`SOCK_SEQPACKET`).
2. **Fullscreen 3D / Game Inhibitor:**
   - Monitor KWin active window `fullScreen` state + Gamescope (`gamescope`) + Steam game windows (`steam_app_*` / `SteamAppId`) + fullscreen 3D direct-scanout hints.
   - Immediately emit `InhibitorStatePayload(inhibited=1, reason_flags)` on entry, cork PipeWire audio, and drop to `2 Hz` idle poll until exit / Alt-Tab.
   - Expose CLI/status check (`spell-ctl status` or `--status`) so Stage 2 QA can verify inhibitor transitions cleanly.
3. **KWin Window-Rect Streamer & Bare-Desktop Hit-Testing:**
   - Stream live visible window rects (`WindowListPayload`, `WindowRect` structs) from KWin 6 (via lightweight KWin script + D-Bus bridge) to `spell-overlay` for 2.5D fluid solid collisions and to compute `over_bare_desktop` accurately.
4. **Hybrid Gesture Engine (`$P` / Dollar-Q Vertical `8` Recognizer):**
   - Implement the `$P` / Dollar-Q recognizer with all 4 vertical-`8` stroke-direction templates defined in `SPEC.md` Section 2.1.
   - Enforce geometric & kinematic gating: `height/width ∈ [1.30, 3.30]`, `height >= 160px` on 4K `DP-1`, verified central self-intersection (`y ∈ [0.30, 0.70]`), stroke duration `0.22s–1.80s`, confidence `>= 0.82`, cooldown `1.20s`.
   - Support both bare-desktop freehand mode (`over_bare_desktop == true`, no buttons) and universal drag chord (`BTN_SIDE` / configurable `RMB` chord) over any non-fullscreen window.
   - Emit `TracePreview`, `CastOnset`, `PortalTear`, `Sustain`, `Impact`, `Decay` `SpellEventPayload` timeline events matching `SPEC.md` Section 3.
   - On `CastOnset`: call KWin D-Bus `org.elementalspells.KWinSummon1.ArmNextWindowSummon("org.kde.konsole", "arcane_rift_v1", originX, originY, 0.80, 3.0, seed)` and spawn `konsole`.
5. **Real-Time Audio Engine & 1000Hz Cursor-to-DSP Modulation (`engine/audio/`):**
   - Implement using **Preferred Option A: FMOD Core** (Linux-native, PipeWire-compatible, RTPC curves) OR **Preferred Option B: Rust + PipeWire DSP Graph (`kira` or `fundsp`)** for zero proprietary runtime dependencies.
   - Load `assets/00_konsole_summon/audio/audio_manifest.json` (`48000 Hz / 24-bit` PCM WAV stems: `onset_01..04.wav`, `sub_weight.wav`, `loop_bed.wav`, `accent_whoosh.wav`, `tail_decay.wav`) and read RTPC defaults directly from the manifest.
   - **End-to-End Latency:** `<= 25 ms` from gesture recognition / cast onset to PipeWire audio onset.
   - **Mandatory Live 1000Hz Telemetry-to-DSP Modulation (Static playback is prohibited):**
     - **Cursor Velocity (`px/s`):** Real-time pitch shift (`-2` to `+3` semitones), low-pass filter cutoff (`400 Hz -> 18 kHz`), and crossfade gain from `loop_bed.wav` into `accent_whoosh.wav`.
     - **Cursor Jerk / Acceleration Spike:** Triggers velocity-scaled `accent_whoosh.wav` one-shot with dynamic gain.
     - **Cursor X-Position (`0.0–1.0` on 43" 4K `DP-1`):** Real-time stereo panning (`-0.75` to `+0.75`) + subtle Haas delay (`<= 12 ms`) on positional voices (`onset_*`, `accent_whoosh`, active rift body) while keeping `sub_weight.wav` strictly mono-centered (`phase corr >= +0.95`).
     - **Repeated Trigger Guard:** Round-robin selection across `onset_01..04.wav` with `±5%` micro-pitch and `±8 ms` envelope jitter, triggered phase-aligned with `sub_weight.wav`.
     - **Fullscreen 3D Inhibitor:** Immediate smooth `50 ms` voice fade-out and DSP suspension (`0%` CPU) when `inhibited == 1`, resuming cleanly on desktop return.

### 2.2 Layer 2: `spell-overlay` & Shaders (`engine/spell-overlay/`, `shaders/`)
Implement a native **Vulkan** (or `wgpu` on Vulkan backend) Wayland `zwlr_layer_shell_v1` overlay targeting `DP-1` (`3840x2160` @ `120Hz` HDR):

1. **Wayland Surface & HDR Presentation:**
   - Layer `ZWLR_LAYER_SHELL_V1_LAYER_OVERLAY`, full `DP-1` geometry, empty `wl_region` input mask (100% click-through), exclusive zone `-1`.
   - Side monitors (`DP-2`, `HDMI-A-1`): do not allocate heavy 4K fluid/refraction compute passes on side displays.
   - Render into `VK_FORMAT_R16G16B16A16_SFLOAT` linear Rec.709 working target; negotiate HDR (`wp_color_management_v1` scRGB / HDR10 PQ) when active on `DP-1`, with analytical filmic SDR fallback when HDR is off.
   - Sleep (`0.0 ms` GPU, stop frame callbacks / unmap or clear empty damage) when idle or `inhibited == 1`.
2. **Manifest-Driven KTX2 GPU Texture Loader:**
   - Parses `assets/00_konsole_summon/manifest.json` and uploads native `BC6H_UFLOAT`, `BC7_UNORM`, `BC5_UNORM`, `BC4_UNORM` / `R8_UNORM` mipmap chains directly to Vulkan without CPU decompression to 8-bit PNG/RGBA8.
   - Supports `ControlJsonPayload` `reload_assets` for instant preview -> hero hot-swap.
3. **2.5D Navier-Stokes Fluid Compute (`shaders/fluid_*.comp`):**
   - Half-resolution (`1920x1080`) stable fluid solver (advection, vorticity confinement, divergence, Jacobi/multigrid pressure projection, boundary conditions).
   - Rasterizes live KWin `WindowRect`s into the solid-collider mask so rift smoke and sparks physically deflect and wrap around open desktop windows.
   - Automatic energy sleep threshold (`< 1e-4` kinetic/density energy -> 0 compute dispatches).
4. **6-Way Lightmap + Optical-Flow 120Hz Flipbook Renderer (`shaders/flipbook_6way.frag`):**
   - Samples `*_rlt_a.ktx2`, `*_bbf_e.ktx2`, `*_emissive_hdr.ktx2`, and `*_mv.ktx2`.
   - Implements the exact optical-flow 120Hz advection & blending rule from `PRODUCTION_BIBLE.md` Section 4.1 (clamping inside inner tile rect to respect the `>= 4px` gutter).
   - Evaluates 6-way directional irradiance against the dynamic rift core point light + subtle desktop ambient light, then adds unclipped `BC6H` linear HDR emissive radiance.
5. **Hero 3D Sigil PBR + Erosion Shader (`shaders/sigil_pbr.frag`) & Compute Particles (`shaders/particles.comp`):**
   - Samples `sigil_eight_{albedo,normal,orm,emissive_hdr,thickness}.ktx2` respecting **OpenGL Y-up normal convention** (negating `ny` for top-left Vulkan screen space).
   - Drives burn-in and burn-out transitions from `ORM.A` (Height/Erosion Mask) with an incandescent HDR burn-front edge.
   - GPU compute particle pool (`spark_embers` 4x4 optical-flow flipbook) advected by the 2.5D fluid velocity field and deflected by KWin `WindowRect`s.
6. **Screen-Space Rift Refraction, 3-Layer Analytical HDR Bloom & Blue-Noise Dithering:**
   - Optional PipeWire desktop-framebuffer capture hook for subtle distortion along the rift boundary via `sigil_eight_normal.ktx2` + fluid velocity (cleanly degrades to alpha-premultiplied overlay without crashing if portal/screencast isn't authorized).
   - 3-layer analytical HDR bloom (`shaders/bloom_downsample.comp`, `shaders/bloom_upsample.comp`) responding physically to `> 1.0` linear emissive cores without washing out dark smoke.
   - Final composite applies `assets/common/blue_noise_256.ktx2` dithering to prevent OLED gradient banding.

### 2.3 Layer 3: `kwin-summon-effect` (`kwin_effect/`)
Isolated KWin 6.7+ C++20 / Qt6 compositor effect (`CMakeLists.txt` + install script):

1. Registers session D-Bus object `/Effects/ElementalSummon` on `org.kde.KWin` with interface `org.elementalspells.KWinSummon1` matching `PRODUCTION_BIBLE.md` Section 5.2 (`ArmNextWindowSummon`, `SummonWindow`, `CancelSummon`, `GetVersion`, `SummonStarted`, `SummonCompleted`).
2. When `ArmNextWindowSummon("org.kde.konsole", "arcane_rift_v1", originX, originY, 0.80, 3.0, seed)` is active and KWin maps a matching Konsole window:
   - Positions the window centered at `(originX, originY)` (clamped inside `DP-1` workarea) before frame 0 paints—zero pop-in.
   - Runs a `0.80 s` monotonic-`dt` shader pass with:
     1. **Vertex Displacement:** Vertical rift-slit pinch + subtle z-wave unfurl smoothly easing into exact 1:1 rectangle geometry.
     2. **Glowing Rift-Burn Dissolve:** Samples `assets/00_konsole_summon/rift_burn_mask.ktx2` (`R`=crack erosion, `G`=organic noise, `A`=vertical seam distance) burning outward from center seam with an HDR cyan-white leading edge (`4.0–8.0` linear equivalent) and deep violet scorch behind.
     3. **1-Bounce Specular Rim:** Directional edge highlight sweeping the Konsole border from the rift core, fading cleanly to `0.0` at `u = 1.0`.
   - Releases the window cleanly back to normal KWin compositing and emits `SummonCompleted`.
3. *System Note:* Local system runs Debian `forky/sid` with `kwin-common 4:6.7.4-3` and `qt6-base-dev 6.11.2`. Document any missing dev headers (e.g., `kwin-dev`, `extra-cmake-modules`, `kf6-kwindowsystem-dev`) clearly in `kwin_effect/README.md` if installation requires `apt`, and ensure the CMake target builds cleanly against KWin 6.7 APIs.

### 2.4 Deterministic Replay & Stage 2 QA Capture Harness (`tools/replay_gesture.sh`)
- CLI: `tools/replay_gesture.sh --spell 00_konsole_summon --seed 4201 [--out-dir qa/00_konsole_summon]`
- Replays a deterministic 1000Hz vertical-`8` mouse path centered on `DP-1` directly into `spell-daemon` (using `context_flags |= replay_synthetic` so it works reliably without fighting physical mouse jitter).
- Captures `DP-1` video + PipeWire audio via `wf-recorder` (`4K`, highest stable frame rate up to `120fps`) into `qa/00_konsole_summon/capture.mp4`.
- Automatically extracts PNG keyframe stills via `ffmpeg` at exact cast-relative timestamps:
  - `t = 0.0s`, `0.2s`, `0.5s`, `1.0s`, `2.0s` -> `qa/00_konsole_summon/keyframes/t_0.0s.png`, ..., `t_2.0s.png`.
- Writes `qa/00_konsole_summon/perf_telemetry.json` recording p50/p95/p99 overlay GPU frame time (target `<= 4.0 ms`), idle GPU time (`0.0 ms`), gesture-to-audio onset latency (`<= 25 ms`), RTPC velocity/X-panning telemetry snapshots, and fullscreen inhibitor self-test result (verifying `50 ms` audio fade-out + `0%` GPU/CPU suspension).

---

## 3. Parallel Bring-Up & Integration Sequence

1. **Immediate Parallel Build:** Begin building `spell-daemon`, `spell-overlay`, `shaders/`, `kwin_effect/`, and `tools/replay_gesture.sh` immediately against the frozen contracts in `docs/PRODUCTION_BIBLE.md` (you do not need to wait for Astra to finish rendering to write and unit-test the daemon, gesture recognizer, KTX2 loader, fluid/bloom/flipbook shaders, and KWin plugin).
2. **Integrate Astra's Preview Assets:** Pull Astra's `feat/00-konsole-summon` commit containing `assets/common/blue_noise_256.ktx2`, `assets/00_konsole_summon/manifest.json`, KTX2 atlases, and WAV stems. Verify zero validation errors and zero shader warnings.
3. **Run Stage 2 Capture & Hand Baton to Astra:** Run `tools/replay_gesture.sh --spell 00_konsole_summon --seed 4201`, verify `perf_telemetry.json` meets all budgets (`<= 4.0 ms` GPU on RX 7900 XT, `<= 25 ms` audio sync, `0%` when inhibited), commit & push code + capture artifacts to `feat/00-konsole-summon`, and notify Gemini Neon & Astra 6.3 for Stage 2 look-dev QA.
