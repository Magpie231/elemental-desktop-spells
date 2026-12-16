//! spell-overlay: assembly VFX, with an archived Vulkan rift renderer.
//!
//! Asleep (no surface, no swapchain, no frames) until spell-daemon reports a
//! trace preview or a cast; asleep again as soon as the spell has played out
//! and the fluid grid is still, and at once when the inhibitor engages.

mod assembly;
mod assets;
mod choreo;
mod gpu;
mod hdr;
mod ktx;
mod render;
mod wl;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use spell_ipc::sock::{self, Conn};
use spell_ipc::{now_ns, phase, winflag, Msg, PointerSamplePayload, SpellEventPayload, WindowRect};

use choreo::Cast;
use render::{FrameDesc, Light, Renderer, Spawn, Swap, POOL_SIZE};

const SPELL_DIR: &str = "00_konsole_summon";
/// Trace wisps keep trailing the cursor this long after a preview event.
const PREVIEW_HOLD_NS: u64 = 800_000_000;
/// Longest a shard lives (particles.comp: 1.2 s at life scale 1).
const SHARD_MAX_LIFE_NS: u64 = 1_250_000_000;
/// The fluid grid is asleep below this mean energy (kinetic + dye).
const ENERGY_SLEEP: f32 = 1e-4;
const CANCEL_FADE_S: f32 = 0.15;

struct Args {
    legacy: bool,
    hero: String,
    assets: PathBuf,
    hdr: Option<bool>,
    direct_sdr: bool,
    peak_nits: f32,
    sdr_white_nits: f32,
    offscreen: Option<PathBuf>,
    size: (u32, u32),
    seed: u32,
    keys: Vec<f32>,
    raw_video: Option<PathBuf>,
}

fn usage() -> ! {
    eprintln!(
        "spell-overlay [options]\n\
         \x20 --legacy               archived Vulkan rift renderer (also used by --offscreen)\n\
         \x20 --hero NAME            hero output (default DP-1)\n\
         \x20 --assets DIR           spell assets directory (default: $SPELL_ASSETS or ./assets)\n\
         \x20 --hdr auto|on|sdr|off  prefer scRGB, force Vulkan SDR or use shared memory\n\
         \x20 --peak-nits N          display peak for the highlight shoulder (default 1000)\n\
         \x20 --sdr-white-nits N     reference white (default 203)\n\
         \x20 --offscreen DIR        no window: render one cast at a fixed 120 Hz step, write\n\
         \x20                        keyframes (t_<s>s.ppm, SDR over black) and offscreen.json to DIR\n\
         \x20 --size WxH --seed N    offscreen target size (default 3840x2160) and cast seed (4201)\n\
         \x20 --keys T,T,...         offscreen keyframe times in seconds (default 0.0,0.2,0.5,1.0,2.0)\n\
         \x20 --raw-video FILE       offscreen: also write every frame to FILE (a FIFO, usually) as raw RGBA8, 120 fps"
    );
    std::process::exit(2)
}

fn parse_args() -> Args {
    let mut a = Args {
        legacy: false,
        hero: "DP-1".into(),
        assets: std::env::var_os("SPELL_ASSETS").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("assets")),
        hdr: None,
        direct_sdr: false,
        peak_nits: 1000.0,
        sdr_white_nits: 203.0,
        offscreen: None,
        size: (3840, 2160),
        seed: 4201,
        keys: vec![0.0, 0.2, 0.5, 1.0, 2.0],
        raw_video: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut val = || it.next().unwrap_or_else(|| usage());
        match arg.as_str() {
            "--legacy" => a.legacy = true,
            "--hero" => a.hero = val(),
            "--assets" => a.assets = PathBuf::from(val()),
            "--hdr" => {
                let choice = val();
                a.direct_sdr = choice == "sdr";
                a.hdr = match choice.as_str() {
                    "auto" => None,
                    "on" => Some(true),
                    "off" | "sdr" => Some(false),
                    _ => usage(),
                }
            }
            "--peak-nits" => a.peak_nits = val().parse().unwrap_or_else(|_| usage()),
            "--sdr-white-nits" => a.sdr_white_nits = val().parse().unwrap_or_else(|_| usage()),
            "--offscreen" => a.offscreen = Some(PathBuf::from(val())),
            "--keys" => a.keys = val().split(',').map(|k| k.parse().unwrap_or_else(|_| usage())).collect(),
            "--raw-video" => a.raw_video = Some(PathBuf::from(val())),
            "--seed" => a.seed = val().parse().unwrap_or_else(|_| usage()),
            "--size" => {
                let v = val();
                let (w, h) = v.split_once('x').unwrap_or_else(|| usage());
                a.size = (w.parse().unwrap_or_else(|_| usage()), h.parse().unwrap_or_else(|_| usage()));
            }
            _ => usage(),
        }
    }
    a
}

/// What the IPC thread has received since the main loop last looked.
#[derive(Default)]
struct Inbox {
    pointer: Option<PointerSamplePayload>,
    windows: Option<Vec<WindowRect>>,
    events: Vec<SpellEventPayload>,
    inhibited: Option<bool>,
    controls: Vec<String>,
    connected: bool,
    disconnected: bool,
    writer: Option<Conn>,
}

fn ipc_thread(inbox: Arc<Mutex<Inbox>>, wake_fd: i32) {
    let wake = || {
        let one = 1u64;
        unsafe { libc::write(wake_fd, &one as *const u64 as *const _, 8) };
    };
    loop {
        let Ok(conn) = Conn::connect(&sock::socket_path()) else {
            std::thread::sleep(Duration::from_secs(1));
            continue;
        };
        {
            let mut g = inbox.lock().unwrap();
            g.connected = true;
            g.writer = conn.try_clone().ok();
        }
        // Asleep by default: no pointer stream until the overlay wakes.
        let _ = conn.send(&Msg::Control(json!({"cmd": "subscribe", "pointer": false}).to_string()), 0);
        loop {
            match conn.recv() {
                Ok(Some(m)) => {
                    let mut g = inbox.lock().unwrap();
                    match m {
                        Msg::Pointer(p) => {
                            g.pointer = Some(p);
                            continue;
                        }
                        Msg::Windows { rects, .. } => g.windows = Some(rects),
                        Msg::Event(e) => g.events.push(e),
                        Msg::Inhibitor(i) => g.inhibited = Some(i.inhibited != 0),
                        Msg::Control(s) => g.controls.push(s),
                    }
                    drop(g);
                    wake();
                }
                Err(e) if e.kind() == std::io::ErrorKind::InvalidData => continue,
                _ => break,
            }
        }
        {
            let mut g = inbox.lock().unwrap();
            g.connected = false;
            g.disconnected = true;
            g.writer = None;
        }
        wake();
        std::thread::sleep(Duration::from_secs(1));
    }
}

struct Running {
    cast: Cast,
    t0_ns: u64,
    spawned: u32,
    cancelled_ns: Option<u64>,
    first_frame_ms: Option<f32>,
    /// Onset to the first frame that draws the rift (the tear).
    first_tear_ms: Option<f32>,
}

/// What is playing, independent of where it is presented.
#[derive(Default)]
struct Stage {
    run: Option<Running>,
    pointer: [f32; 2],
    preview_until_ns: u64,
    last_wisp_ns: u64,
    pool_head: u32,
    shards_until_ns: u64,
    fluid_on: bool,
    fluid_fresh: bool,
    last_impulse_ns: u64,
}

struct Plan {
    spawn: Spawn,
    impulses: Vec<render::Impulse>,
    half_life: [f32; 3],
    light: Light,
    sigil: Option<render::SigilDraw>,
    rift: Option<render::RiftDraw>,
    shard_opacity: f32,
    particles: bool,
    fluid: bool,
    clear_fluid: bool,
    finished: bool,
}

impl Plan {
    fn desc<'a>(&'a self, dt: f32, rects: Option<&'a [[i32; 4]]>) -> FrameDesc<'a> {
        FrameDesc {
            dt,
            fluid: self.fluid,
            impulses: &self.impulses,
            half_life: self.half_life,
            rects,
            particles: self.particles,
            spawn: self.spawn,
            shard_opacity: self.shard_opacity,
            light: self.light,
            sigil: self.sigil,
            rift: self.rift,
            clear_fluid: self.clear_fluid,
        }
    }
}

impl Stage {
    fn active(&self, now: u64) -> bool {
        self.run.is_some() || now < self.preview_until_ns || now < self.shards_until_ns || self.fluid_on
    }

    fn stop(&mut self) {
        self.run = None;
        self.preview_until_ns = 0;
        self.shards_until_ns = 0;
        self.fluid_on = false;
    }

    fn start(&mut self, cast: Cast, t0_ns: u64) {
        self.run = Some(Running {
            cast,
            t0_ns,
            spawned: 0,
            cancelled_ns: None,
            first_frame_ms: None,
            first_tear_ms: None,
        });
        self.preview_until_ns = 0;
    }

    /// Decide what the frame at `now` contains.
    fn plan(&mut self, now: u64, rift_frames: f32) -> Plan {
        let mut p = Plan {
            spawn: Spawn::default(),
            impulses: Vec::new(),
            half_life: [0.15, 0.11, 0.06],
            light: Light::default(),
            sigil: None,
            rift: None,
            shard_opacity: 0.25,
            particles: false,
            fluid: false,
            clear_fluid: false,
            finished: false,
        };
        if let Some(r) = self.run.as_mut() {
            let t = (now.saturating_sub(r.t0_ns)) as f32 * 1e-9;
            let fade = match r.cancelled_ns {
                Some(c) => 1.0 - ((now - c) as f32 * 1e-9 / CANCEL_FADE_S).min(1.0),
                None => 1.0,
            };
            let c = &r.cast;
            p.light = c.light(t);
            p.light.color.iter_mut().for_each(|v| *v *= fade);
            p.sigil = c.sigil(t).map(|mut s| {
                s.opacity *= fade;
                s
            });
            p.rift = c.rift(t, rift_frames).map(|mut q| {
                q.opacity *= fade;
                q
            });
            p.shard_opacity = fade;
            p.half_life = c.half_life(t);
            if r.cancelled_ns.is_none() {
                p.impulses = c.impulses(t);
                let due = c.shards_by(t);
                if due > r.spawned {
                    let h = c.sigil_h();
                    p.spawn = Spawn {
                        start: self.pool_head,
                        count: due - r.spawned,
                        origin: c.origin,
                        radii: [0.16 * h, 0.36 * h],
                        speed: 900.0 + 500.0 * (c.intensity * 0.5).clamp(0.0, 1.0),
                        seed: c.seed.wrapping_add(r.spawned),
                        life_scale: 1.0,
                        size_scale: 1.0,
                    };
                    r.spawned = due;
                }
            } else {
                p.half_life = [0.05, 0.04, 0.03];
            }
            if r.first_frame_ms.is_none() {
                r.first_frame_ms = Some((now.saturating_sub(r.t0_ns)) as f32 * 1e-6);
            }
            if r.first_tear_ms.is_none() && p.rift.is_some() {
                r.first_tear_ms = Some((now.saturating_sub(r.t0_ns)) as f32 * 1e-6);
            }
            p.finished = t >= choreo::T_END || fade <= 0.0;
        } else if now < self.preview_until_ns && now - self.last_wisp_ns >= 16_000_000 {
            // TracePreview: faint shard wisps trailing the cursor.
            self.last_wisp_ns = now;
            p.spawn = Spawn {
                start: self.pool_head,
                count: 1,
                origin: self.pointer,
                radii: [6.0, 6.0],
                speed: 110.0,
                seed: (now / 1_000_000) as u32,
                life_scale: 0.45,
                size_scale: 0.45,
            };
        }
        if p.spawn.count > 0 {
            self.pool_head = (self.pool_head + p.spawn.count) % POOL_SIZE;
            self.shards_until_ns = now + (SHARD_MAX_LIFE_NS as f32 * p.spawn.life_scale) as u64;
        }
        if !p.impulses.is_empty() {
            if !self.fluid_on {
                self.fluid_on = true;
                p.clear_fluid = true;
            }
            self.fluid_fresh = true;
            self.last_impulse_ns = now;
        }
        p.particles = now < self.shards_until_ns;
        p.fluid = self.fluid_on;
        p
    }

    /// Bookkeeping once the frame is submitted. `energy` is the read-back
    /// of the frame before.
    fn settle(&mut self, now: u64, energy: [f32; 2], finished: bool) {
        // Ignore the energy until a solve that includes the newest impulses has been measured.
        if self.fluid_on && now.saturating_sub(self.last_impulse_ns) > 100_000_000 {
            if self.fluid_fresh {
                self.fluid_fresh = false;
            } else if energy[0] + energy[1] < ENERGY_SLEEP {
                self.fluid_on = false;
            }
        }
        if finished {
            // End of the spell: whatever is left in the grid is cut.
            self.run = None;
            self.fluid_on = false;
        }
    }
}

#[derive(Default)]
struct Stats {
    gpu_ms: Vec<f32>,
    interval_ms: Vec<f32>,
    wakes: u64,
    sleeps: u64,
    casts: u64,
    last_first_frame_ms: Option<f32>,
    last_wake_ms: Option<f32>,
    last_swapchain: Option<Value>,
    last_first_tear_ms: Option<f32>,
    last_cast_onset_ns: Option<u64>,
    /// When the layer surface and swapchain last came into being.
    last_wake_ns: Option<u64>,
}

fn percentile(v: &[f32], p: f32) -> Option<f32> {
    if v.is_empty() {
        return None;
    }
    let mut s = v.to_vec();
    s.sort_by(f32::total_cmp);
    Some(s[((s.len() - 1) as f32 * p).round() as usize])
}

struct App {
    args: Args,
    wl: wl::Wl,
    renderer: Renderer,
    swap: Option<Swap>,
    inbox: Arc<Mutex<Inbox>>,
    // world
    inhibited: bool,
    rects: Vec<[i32; 4]>,
    rects_dirty: bool,
    stage: Stage,
    last_frame_ns: u64,
    stats: Stats,
}

impl App {
    fn send(&self, v: Value) {
        if let Some(w) = &self.inbox.lock().unwrap().writer {
            let _ = w.send(&Msg::Control(v.to_string()), 0);
        }
    }

    fn wants_frames(&self, now: u64) -> bool {
        !self.inhibited && self.stage.active(now)
    }

    fn wake(&mut self) -> Result<(), String> {
        let t = now_ns();
        let (display, surface, info) = self.wl.show()?;
        if (info.w, info.h) != (self.renderer.w, self.renderer.h) {
            return Err(format!("hero output is now {}x{}; restart spell-overlay", info.w, info.h));
        }
        let vk_surface = self.renderer.gpu.wl_surface(display, surface)?;
        let swap = self.renderer.create_swap(vk_surface, self.args.hdr.unwrap_or(true))?;
        self.stats.last_swapchain =
            Some(json!({"format": format!("{:?}", swap.format), "hdr": swap.hdr, "extent_px": [swap.extent.width, swap.extent.height]}));
        self.swap = Some(swap);
        self.rects_dirty = true;
        self.last_frame_ns = 0;
        self.stats.wakes += 1;
        self.stats.last_wake_ms = Some((now_ns() - t) as f32 * 1e-6);
        self.stats.last_wake_ns = Some(now_ns());
        self.send(json!({"cmd": "subscribe", "pointer": true}));
        Ok(())
    }

    fn sleep(&mut self) {
        if let Some(s) = self.swap.take() {
            self.renderer.destroy_swap(s);
            self.wl.hide();
            self.stats.sleeps += 1;
            self.send(json!({"cmd": "subscribe", "pointer": false}));
            self.write_telemetry();
        }
        self.stage.stop();
    }

    fn write_telemetry(&self) {
        let s = &self.stats;
        let pct = |v: &[f32]| json!({"p50": percentile(v, 0.5), "p95": percentile(v, 0.95), "p99": percentile(v, 0.99), "max": percentile(v, 1.0), "frames": v.len()});
        let out = json!({
            "state": if self.swap.is_some() { "awake" } else { "asleep" },
            "inhibited": self.inhibited,
            "gpu": self.renderer.gpu.device_name,
            "output_px": [self.renderer.w, self.renderer.h],
            "last_swapchain": s.last_swapchain,
            "asset_tier": self.renderer.assets.tier,
            "gpu_frame_ms": pct(&s.gpu_ms),
            "frame_interval_ms": pct(&s.interval_ms),
            "wakes": s.wakes,
            "sleeps": s.sleeps,
            "casts": s.casts,
            "last_wake_ms": s.last_wake_ms,
            "last_wake_ns": s.last_wake_ns,
            "last_cast_onset_to_first_frame_ms": s.last_first_frame_ms,
            "last_cast_onset_to_first_tear_frame_ms": s.last_first_tear_ms,
            "last_cast_onset_ns": s.last_cast_onset_ns,
        });
        let path = sock::runtime_dir().join("overlay_telemetry.json");
        let _ = std::fs::write(path, serde_json::to_string_pretty(&out).unwrap());
    }

    fn drain_inbox(&mut self) {
        let (pointer, windows, events, inhibited, controls, lost) = {
            let mut g = self.inbox.lock().unwrap();
            (
                g.pointer.take(),
                g.windows.take(),
                std::mem::take(&mut g.events),
                g.inhibited.take(),
                std::mem::take(&mut g.controls),
                std::mem::take(&mut g.disconnected),
            )
        };
        if let Some(p) = pointer {
            self.stage.pointer = [p.x_px, p.y_px];
        }
        if let Some(w) = windows {
            // Colliders: windows on the hero output, in hero px.
            self.rects = w
                .iter()
                .filter(|r| r.output_id == 0 && r.flags & winflag::COLLIDER_ENABLED != 0 && r.flags & winflag::MINIMIZED == 0)
                .map(|r| [r.x_px, r.y_px, r.w_px, r.h_px])
                .collect();
            self.rects_dirty = true;
        }
        if let Some(i) = inhibited {
            self.inhibited = i;
        }
        if lost {
            // No daemon, no spells.
            self.stage.run = None;
            self.stage.preview_until_ns = 0;
        }
        for e in events {
            match e.phase {
                phase::TRACE_PREVIEW => {
                    self.stage.pointer = [e.origin_x_px, e.origin_y_px];
                    self.stage.preview_until_ns = now_ns() + PREVIEW_HOLD_NS;
                }
                phase::CAST_ONSET => {
                    self.stage.start(
                        Cast {
                            origin: [e.origin_x_px, e.origin_y_px],
                            bbox_h: e.bbox_h_px,
                            intensity: e.intensity,
                            rotation: e.param1,
                            seed: e.seed,
                        },
                        e.timestamp_ns,
                    );
                    self.stats.casts += 1;
                }
                phase::CANCEL => {
                    if let Some(r) = self.stage.run.as_mut() {
                        r.cancelled_ns.get_or_insert(now_ns());
                    }
                }
                // The other phases are derived from the onset time.
                _ => {}
            }
        }
        for c in controls {
            let Ok(v) = serde_json::from_str::<Value>(&c) else { continue };
            match v["cmd"].as_str() {
                Some("reload_assets") => match assets::Assets::load(&self.renderer.gpu, &self.args.assets, SPELL_DIR) {
                    Ok(a) => {
                        eprintln!("spell-overlay: assets reloaded (tier {})", a.tier);
                        self.renderer.replace_assets(a);
                    }
                    Err(e) => eprintln!("spell-overlay: reload failed, keeping the loaded set: {e}"),
                },
                Some("dump_telemetry") => self.write_telemetry(),
                _ => {}
            }
        }
    }

    /// Build and present one frame. Returns false when the swapchain must be rebuilt.
    fn frame(&mut self) -> Result<bool, String> {
        let now = now_ns();
        let fb = self.renderer.feedback();
        if let Some(ms) = fb.gpu_ms {
            self.stats.gpu_ms.push(ms);
        }
        // Clamped monotonic dt: the first frame after waking uses one 120 Hz step.
        let dt = if self.last_frame_ns == 0 {
            1.0 / 120.0
        } else {
            ((now - self.last_frame_ns) as f32 * 1e-9).clamp(1.0 / 1000.0, 1.0 / 20.0)
        };
        if self.last_frame_ns != 0 {
            self.stats.interval_ms.push((now - self.last_frame_ns) as f32 * 1e-6);
        }
        self.last_frame_ns = now;
        for v in [&mut self.stats.gpu_ms, &mut self.stats.interval_ms] {
            if v.len() > 8192 {
                v.drain(..4096);
            }
        }

        let p = self.stage.plan(now, self.renderer.assets.rift.frame_count);
        if let Some(ms) = self.stage.run.as_ref().and_then(|r| r.first_frame_ms) {
            self.stats.last_first_frame_ms = Some(ms);
        }
        if let Some(r) = self.stage.run.as_ref() {
            self.stats.last_cast_onset_ns = Some(r.t0_ns);
            if r.first_tear_ms.is_some() {
                self.stats.last_first_tear_ms = r.first_tear_ms;
            }
        }
        let ok = self
            .renderer
            .frame(self.swap.as_ref().unwrap(), &p.desc(dt, self.rects_dirty.then_some(&self.rects[..])))?;
        self.rects_dirty = false;
        self.stage.settle(now, fb.energy, p.finished);
        Ok(ok)
    }
}

/// One cast rendered with no compositor: fixed 120 Hz steps on a virtual
/// clock, the same passes as the live path, composited through the SDR path.
fn offscreen(args: &Args, dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let (w, h) = args.size;
    let gpu = gpu::Gpu::new()?;
    let assets = assets::Assets::load(&gpu, &args.assets, SPELL_DIR)?;
    let mut r = Renderer::new(gpu, assets, w, h)?;
    r.clear_pool();
    let mut stage = Stage::default();
    let cast = Cast {
        origin: [w as f32 * 0.5, h as f32 * 0.5],
        bbox_h: 560.0,
        intensity: 1.0,
        rotation: 0.0,
        seed: args.seed,
    };
    let base = 1_000_000_000u64;
    stage.start(cast, base);
    let step_ns = 1_000_000_000u64 / 120;
    let (mut gpu_ms, mut keys, mut idle_at) = (Vec::new(), Vec::new(), None);
    let mut rects_once = Some(Vec::<[i32; 4]>::new());
    let mut video = match &args.raw_video {
        Some(path) => Some(
            std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(path)
                .map_err(|e| format!("{}: {e}", path.display()))?,
        ),
        None => None,
    };
    for i in 0..=260u64 {
        let now = base + i * step_ns;
        let t = (i * step_ns) as f32 * 1e-9;
        let fb = r.feedback();
        gpu_ms.extend(fb.gpu_ms);
        if !stage.active(now) {
            idle_at.get_or_insert(t);
        }
        let p = stage.plan(now, r.assets.rift.frame_count);
        // Key frames: the first step at or past each key time.
        let key = args
            .keys
            .iter()
            .copied()
            .find(|k| t + 0.5 / 120.0 >= *k && !keys.iter().any(|(q, _): &(f32, f64)| q == k));
        let rects = rects_once.take();
        let px = r.frame_offscreen(&p.desc(1.0 / 120.0, rects.as_deref()), key.is_some() || video.is_some())?;
        stage.settle(now, fb.energy, p.finished);
        if let (Some(v), Some(px)) = (video.as_mut(), px.as_ref()) {
            use std::io::Write;
            v.write_all(px).map_err(|e| format!("raw video: {e}"))?;
        }
        let px = if key.is_some() { px } else { None };
        if let (Some(k), Some(px)) = (key, px) {
            let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
            out.reserve(px.len() / 4 * 3);
            let mut lit = 0u64;
            for c in px.chunks_exact(4) {
                out.extend_from_slice(&c[..3]);
                lit += (c[3] > 0) as u64;
            }
            let path = dir.join(format!("t_{k:.1}s.ppm"));
            std::fs::write(&path, out).map_err(|e| format!("{}: {e}", path.display()))?;
            keys.push((k, lit as f64 / (w as f64 * h as f64)));
        }
    }
    let pct = |p: f32| percentile(&gpu_ms, p);
    let report = json!({
        "mode": "offscreen",
        "gpu": r.gpu.device_name,
        "size_px": [w, h],
        "seed": args.seed,
        "asset_tier": r.assets.tier,
        "step_hz": 120,
        "frames": 261,
        "gpu_frame_ms": {"p50": pct(0.5), "p95": pct(0.95), "p99": pct(0.99), "max": pct(1.0), "frames": gpu_ms.len()},
        "idle_at_s": idle_at,
        "keyframes": keys.iter().map(|(k, cov)| json!({"t_s": k, "covered_fraction": cov})).collect::<Vec<_>>(),
    });
    let text = serde_json::to_string_pretty(&report).unwrap();
    std::fs::write(dir.join("offscreen.json"), &text).map_err(|e| e.to_string())?;
    println!("{text}");
    Ok(())
}

fn main() {
    let args = parse_args();
    if let Some(dir) = args.offscreen.clone() {
        if let Err(e) = offscreen(&args, &dir) {
            die(&e);
        }
        return;
    }
    if !args.legacy {
        return assembly::run(&args).unwrap_or_else(|e| die(&e));
    }
    let wl = wl::Wl::connect(&args.hero).unwrap_or_else(|e| die(&e));
    let info = wl.hero_info().unwrap_or_else(|| die("no outputs"));
    let gpu = gpu::Gpu::new().unwrap_or_else(|e| die(&e));
    let assets = assets::Assets::load(&gpu, &args.assets, SPELL_DIR).unwrap_or_else(|e| die(&e));
    eprintln!(
        "spell-overlay: {} on {}x{} ({}), assets tier {}",
        gpu.device_name, info.w, info.h, args.hero, assets.tier
    );
    let mut renderer = Renderer::new(gpu, assets, info.w, info.h).unwrap_or_else(|e| die(&e));
    renderer.hdr_peak = (args.peak_nits / args.sdr_white_nits).max(1.0);
    renderer.clear_pool();

    let wake_fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
    let inbox = Arc::new(Mutex::new(Inbox::default()));
    {
        let inbox = inbox.clone();
        std::thread::Builder::new()
            .name("ipc".into())
            .spawn(move || ipc_thread(inbox, wake_fd))
            .unwrap();
    }

    let mut app = App {
        args,
        wl,
        renderer,
        swap: None,
        inbox,
        inhibited: false,
        rects: Vec::new(),
        rects_dirty: true,
        stage: Stage::default(),
        last_frame_ns: 0,
        stats: Stats::default(),
    };
    app.write_telemetry();

    loop {
        if app.swap.is_none() {
            // Asleep: block until the daemon or the compositor has something to say.
            let mut fds = [
                libc::pollfd {
                    fd: app.wl.fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: wake_fd,
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) };
        }
        let mut drained = 0u64;
        unsafe { libc::read(wake_fd, &mut drained as *mut u64 as *mut _, 8) };
        if let Err(e) = app.wl.pump() {
            die(&e);
        }
        app.drain_inbox();
        let want = app.wants_frames(now_ns());
        if want && app.swap.is_none() {
            if let Err(e) = app.wake() {
                eprintln!("spell-overlay: cannot show the overlay: {e}");
                app.sleep();
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
        }
        if app.swap.is_some() {
            if !want || app.wl.closed() {
                app.sleep();
                continue;
            }
            match app.frame() {
                Ok(true) => {}
                Ok(false) => {
                    // Output mode changed under us: rebuild on the next wake.
                    app.sleep();
                }
                Err(e) => {
                    eprintln!("spell-overlay: {e}");
                    app.sleep();
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
        }
    }
}

fn die(msg: &str) -> ! {
    eprintln!("spell-overlay: {msg}");
    std::process::exit(1)
}
